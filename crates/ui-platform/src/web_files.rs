//! [`FileTransfer`]s on the Web: a hidden `<input type="file">` for opens, a download
//! through an `<a download>` for saves.
//!
//! The browser shows its file chooser only while the page has transient activation (a
//! click or key press moments ago), which the transfers a screen asks for while
//! handling input have. Only one chooser is open at a time; a newer open replaces one
//! still waiting, which then ends as cancelled.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::js_sys::{self, Array, Uint8Array};
use web_sys::{Blob, BlobPropertyBag, Document, HtmlAnchorElement, HtmlInputElement, Url};
use web_time::{Duration, Instant};

use crate::files::{FileTransfer, FileTransferResult, OpenedFile, accept, media_type};
use crate::wake::Waker;

type Callback = Closure<dyn FnMut(JsValue)>;

/// How long a download's object URL is kept: revoking it before the browser has read
/// the blob cancels the download in some browsers.
const DOWNLOAD_LIFETIME: Duration = Duration::from_secs(60);

pub(crate) struct WebFiles {
    document: Document,
    shared: Rc<RefCell<Shared>>,
    /// The chooser waiting for the user, if any.
    open: Option<Chooser>,
    /// Object URLs of downloads and when they started, revoked once the browser has
    /// had time to fetch them.
    downloads: Vec<(String, Instant)>,
}

#[derive(Default)]
struct Shared {
    finished: VecDeque<FileTransferResult>,
    /// The chooser has answered (and its closures may be dropped).
    answered: bool,
    /// The names of the files chosen, for the contents read.
    names: Vec<String>,
}

/// An open in progress. Its closures live until it has answered.
struct Chooser {
    input: HtmlInputElement,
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
            open: None,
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
                self.shared.borrow_mut().finished.push_back(result);
            }
            FileTransfer::Open {
                filters, multiple, ..
            } => {
                if let Some(old) = self.open.take() {
                    old.remove();
                    let mut shared = self.shared.borrow_mut();
                    if !shared.answered {
                        shared.finished.push_back(FileTransferResult::Cancelled);
                    }
                }
                self.shared.borrow_mut().answered = false;
                match self.choose(&accept(&filters), multiple, waker) {
                    Ok(chooser) => self.open = Some(chooser),
                    Err(e) => {
                        let mut shared = self.shared.borrow_mut();
                        shared.answered = true;
                        shared
                            .finished
                            .push_back(FileTransferResult::Failed(format!("{e:?}")));
                    }
                }
            }
        }
    }

    /// The transfers that have ended since the last call, in order.
    pub(crate) fn take_finished(&mut self) -> Vec<FileTransferResult> {
        self.downloads.retain(|(url, started)| {
            let keep = started.elapsed() < DOWNLOAD_LIFETIME;
            if !keep {
                let _ = Url::revoke_object_url(url);
            }
            keep
        });
        if self.shared.borrow().answered
            && let Some(chooser) = self.open.take()
        {
            // Outside the chooser's own callbacks, which may now be dropped.
            chooser.remove();
        }
        self.shared.borrow_mut().finished.drain(..).collect()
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

    fn choose(&self, accept: &str, multiple: bool, waker: &Waker) -> Result<Chooser, JsValue> {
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
                let mut state = shared.borrow_mut();
                state.answered = true;
                state.finished.push_back(result);
                drop(state);
                waker.nudge();
            }
        };
        let on_read: Rc<Callback> = Rc::new(Closure::new({
            let (shared, finish) = (self.shared.clone(), finish.clone());
            move |buffers: JsValue| {
                let names = std::mem::take(&mut shared.borrow_mut().names);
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
            let (input, shared, finish) = (input.clone(), self.shared.clone(), finish.clone());
            let (on_read, on_error) = (on_read.clone(), on_error.clone());
            move |_: JsValue| {
                let Some(list) = input.files().filter(|l| l.length() > 0) else {
                    finish(FileTransferResult::Cancelled);
                    return;
                };
                let reads = Array::new();
                let mut names = Vec::new();
                for i in 0..list.length() {
                    if let Some(file) = list.get(i) {
                        names.push(file.name());
                        reads.push(&file.array_buffer());
                    }
                }
                shared.borrow_mut().names = names;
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
            input,
            on_change,
            on_cancel,
            _on_read: on_read,
            _on_error: on_error,
        })
    }
}

impl Drop for WebFiles {
    fn drop(&mut self) {
        if let Some(chooser) = self.open.take() {
            chooser.remove();
        }
        for (url, _) in self.downloads.drain(..) {
            let _ = Url::revoke_object_url(&url);
        }
    }
}
