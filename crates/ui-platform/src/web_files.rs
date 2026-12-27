//! [`FileTransfer`]s on the Web: a hidden `<input type="file">` for opens, a download
//! through an `<a download>` for saves.
//!
//! The browser shows its file chooser only while the page has transient activation (a
//! click or key press moments ago), which the transfers a screen asks for while
//! handling input have. Only one chooser is open at a time; a newer open replaces one
//! still waiting for the user, which then ends as cancelled. One whose files are being
//! read goes on.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::js_sys::{self, Array, Uint8Array};
use web_sys::{Blob, BlobPropertyBag, Document, HtmlAnchorElement, HtmlInputElement, Url};
use web_time::{Duration, Instant};

use crate::files::{FileTransfer, FileTransferResult, InOrder, OpenedFile, accept, media_type};
use crate::wake::Waker;

type Callback = Closure<dyn FnMut(JsValue)>;

/// How long a download's object URL is kept: revoking it before the browser has read
/// the blob cancels the download in some browsers.
const DOWNLOAD_LIFETIME: Duration = Duration::from_secs(60);

pub(crate) struct WebFiles {
    document: Document,
    shared: Rc<RefCell<Shared>>,
    /// The chooser waiting for the user, if any, after those whose files are being read.
    open: Vec<Chooser>,
    /// Object URLs of downloads and when they started, revoked once the browser has
    /// had time to fetch them.
    downloads: Vec<(String, Instant)>,
}

#[derive(Default)]
struct Shared {
    /// Results, handed out in the order the transfers started.
    finished: InOrder<FileTransferResult>,
}

/// An open in progress. Its closures live until it has answered.
struct Chooser {
    /// Where its result goes in `Shared::finished`.
    ticket: u64,
    input: HtmlInputElement,
    /// The user has chosen, and the files' contents are on their way.
    reading: Rc<Cell<bool>>,
    on_change: Callback,
    on_cancel: Callback,
    _on_read: Rc<Callback>,
    _on_error: Rc<Callback>,
}

impl Chooser {
    fn remove(&self) {
        let _ = self
            .input
            .remove_event_listener_with_callback("change", self.on_change.as_ref().unchecked_ref());
        let _ = self
            .input
            .remove_event_listener_with_callback("cancel", self.on_cancel.as_ref().unchecked_ref());
        self.input.remove();
    }
}

impl WebFiles {
    pub(crate) fn new() -> Option<Self> {
        Some(Self {
            document: web_sys::window()?.document()?,
            shared: Rc::default(),
            open: Vec::new(),
            downloads: Vec::new(),
        })
    }

    /// Start `transfer`. Saves finish at once, opens once the user has chosen.
    pub(crate) fn start(&mut self, transfer: FileTransfer, waker: &Waker) {
        match transfer {
            FileTransfer::Save {
                file_name,
                contents,
                ..
            } => {
                let result = match self.download(&file_name, &contents) {
                    Ok(()) => FileTransferResult::Saved {
                        name: file_name,
                        path: None,
                    },
                    Err(e) => FileTransferResult::Failed(format!("{e:?}")),
                };
                let mut shared = self.shared.borrow_mut();
                let ticket = shared.finished.reserve();
                shared.finished.fill(ticket, result);
            }
            FileTransfer::Open {
                filters, multiple, ..
            } => {
                for old in self.open.extract_if(.., |c| !c.reading.get()) {
                    old.remove();
                    // Unless it has answered already.
                    self.shared
                        .borrow_mut()
                        .finished
                        .fill(old.ticket, FileTransferResult::Cancelled);
                }
                let ticket = self.shared.borrow_mut().finished.reserve();
                match self.choose(ticket, &accept(&filters), multiple, waker) {
                    Ok(chooser) => self.open.push(chooser),
                    Err(e) => {
                        let failed = FileTransferResult::Failed(format!("{e:?}"));
                        self.shared.borrow_mut().finished.fill(ticket, failed);
                    }
                }
            }
        }
    }

    /// The transfers that have ended since the last call, in the order they started:
    /// one that ended stays until those started before it have ended too.
    pub(crate) fn take_finished(&mut self) -> Vec<FileTransferResult> {
        self.downloads.retain(|(url, started)| {
            let keep = started.elapsed() < DOWNLOAD_LIFETIME;
            if !keep {
                let _ = Url::revoke_object_url(url);
            }
            keep
        });
        // Outside the choosers' own callbacks, which may now be dropped.
        self.open.retain(|chooser| {
            let answered = self.shared.borrow().finished.is_filled(chooser.ticket);
            if answered {
                chooser.remove();
            }
            !answered
        });
        self.shared.borrow_mut().finished.take_ready()
    }

    fn download(&mut self, file_name: &str, contents: &[u8]) -> Result<(), JsValue> {
        let parts = Array::of1(&Uint8Array::from(contents));
        let options = BlobPropertyBag::new();
        options.set_type(media_type(file_name));
        let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
        let url = Url::create_object_url_with_blob(&blob)?;
        let link: HtmlAnchorElement = self.document.create_element("a")?.dyn_into()?;
        link.set_href(&url);
        link.set_download(file_name);
        link.style().set_property("display", "none")?;
        let body = self.document.body().ok_or("no document body")?;
        body.append_child(&link)?;
        link.click();
        link.remove();
        self.downloads.push((url, Instant::now()));
        Ok(())
    }

    fn choose(
        &self,
        ticket: u64,
        accept: &str,
        multiple: bool,
        waker: &Waker,
    ) -> Result<Chooser, JsValue> {
        let input: HtmlInputElement = self.document.create_element("input")?.dyn_into()?;
        input.set_type("file");
        input.set_accept(accept);
        input.set_multiple(multiple);
        input.style().set_property("display", "none")?;
        self.document
            .body()
            .ok_or("no document body")?
            .append_child(&input)?;

        let finish = {
            let (shared, waker) = (self.shared.clone(), waker.clone());
            move |result: FileTransferResult| {
                shared.borrow_mut().finished.fill(ticket, result);
                waker.nudge();
            }
        };
        let reading = Rc::new(Cell::new(false));
        // The names of the files chosen, for the contents read.
        let names: Rc<RefCell<Vec<String>>> = Rc::default();
        let on_read: Rc<Callback> = Rc::new(Closure::new({
            let (names, finish) = (names.clone(), finish.clone());
            move |buffers: JsValue| {
                let names = names.take();
                let files = Array::from(&buffers)
                    .iter()
                    .zip(names)
                    .map(|(buffer, name)| OpenedFile {
                        name,
                        path: None,
                        contents: Uint8Array::new(&buffer).to_vec(),
                    })
                    .collect();
                finish(FileTransferResult::Opened(files));
            }
        }));
        let on_error: Rc<Callback> = Rc::new(Closure::new({
            let finish = finish.clone();
            move |error: JsValue| {
                let reason = error
                    .dyn_ref::<js_sys::Error>()
                    .map_or_else(|| format!("{error:?}"), |e| String::from(e.message()));
                finish(FileTransferResult::Failed(reason));
            }
        }));
        let on_change: Callback = Closure::new({
            let (input, reading, finish) = (input.clone(), reading.clone(), finish.clone());
            let (on_read, on_error) = (on_read.clone(), on_error.clone());
            move |_: JsValue| {
                let Some(list) = input.files().filter(|l| l.length() > 0) else {
                    finish(FileTransferResult::Cancelled);
                    return;
                };
                let reads = Array::new();
                let mut names = names.borrow_mut();
                for i in 0..list.length() {
                    if let Some(file) = list.get(i) {
                        names.push(file.name());
                        reads.push(&file.array_buffer());
                    }
                }
                reading.set(true);
                let _ = js_sys::Promise::all(&reads).then2(&on_read, &on_error);
            }
        });
        let on_cancel: Callback = Closure::new(move |_: JsValue| {
            finish(FileTransferResult::Cancelled);
        });
        input.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref())?;
        input.add_event_listener_with_callback("cancel", on_cancel.as_ref().unchecked_ref())?;
        input.click();
        Ok(Chooser {
            ticket,
            input,
            reading,
            on_change,
            on_cancel,
            _on_read: on_read,
            _on_error: on_error,
        })
    }
}

impl Drop for WebFiles {
    fn drop(&mut self) {
        for chooser in &self.open {
            chooser.remove();
        }
        for (url, _) in self.downloads.drain(..) {
            let _ = Url::revoke_object_url(&url);
        }
    }
}
