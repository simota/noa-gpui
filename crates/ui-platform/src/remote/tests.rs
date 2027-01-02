//! Both sides over sockets in one process. The window is played by [`Window`], which does
//! what [`crate::App`] does with a screen. Nothing waits for a fixed time: a test goes on
//! when what it waits for is there, and fails after [`PATIENCE`].

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use noa_gpui_core::clipboard::MemoryClipboard;
use noa_gpui_core::widgets::{Button, ButtonClicked, Container, Label, TextField};
use noa_gpui_core::{Event, ImeContext, Key, Message, Modifiers, PointerButton, UiTree, WidgetId};
use noa_gpui_render_wgpu::{RgbaImage, Viewport};
use noa_gpui_scene::{Point, Rect};
use noa_gpui_text::TextStore;

use super::message::{self, Ended, FromHost, FromViewer, View};
use super::{RemoteLabels, RemoteScreen, ServeOptions};
use crate::{
    AlertLevel, AlertRequest, AlertResult, FileDialogRequest, FileDialogResult, FileTransfer,
    FileTransferResult, Headless, OpenedFile, Screen, Waker,
};

const PATIENCE: Duration = Duration::from_secs(30);
const SIZE: (u32, u32) = (320, 200);

/// What the app on the host was told, for the test to see.
#[derive(Debug, Default, Clone, PartialEq)]
struct Seen {
    text: String,
    composition: String,
    /// Clicks on the counting button.
    clicks: usize,
    /// Input events so far.
    inputs: usize,
    pasted: Vec<Option<String>>,
    files: Vec<FileTransferResult>,
    alerts: Vec<AlertResult>,
    dialogs: Vec<FileDialogResult>,
}

/// An app with a text field and a few buttons.
struct Notes {
    tree: UiTree,
    field: WidgetId,
    counter: WidgetId,
    paste: WidgetId,
    open: WidgetId,
    ask: WidgetId,
    close: WidgetId,
    label: WidgetId,
    count: usize,
    transfers: Vec<FileTransfer>,
    alerts: Vec<AlertRequest>,
    dialogs: Vec<FileDialogRequest>,
    closed: bool,
    seen: Arc<Mutex<Seen>>,
}

/// Where the buttons are, from top to bottom at the left.
#[derive(Clone, Copy)]
enum At {
    Field,
    Counter,
    Paste,
    Open,
    Ask,
    Close,
}

impl Notes {
    fn new(seen: Arc<Mutex<Seen>>) -> Self {
        let mut tree = UiTree::new();
        let root = tree.insert(None, Container::column().padding(8.0).gap(4.0));
        let field = tree.insert(Some(root), TextField::new("", 280.0));
        let row = tree.insert(Some(root), Container::row().gap(4.0));
        let mut button = |name| tree.insert(Some(row), Button::new(name));
        let [counter, paste, open, ask, close] = ["n", "p", "o", "a", "x"].map(&mut button);
        let label = tree.insert(Some(root), Label::new("0"));
        Self {
            tree,
            field,
            counter,
            paste,
            open,
            ask,
            close,
            label,
            count: 0,
            transfers: Vec::new(),
            alerts: Vec::new(),
            dialogs: Vec::new(),
            closed: false,
            seen,
        }
    }

    fn place(&self, at: At) -> Point {
        let id = match at {
            At::Field => self.field,
            At::Counter => self.counter,
            At::Paste => self.paste,
            At::Open => self.open,
            At::Ask => self.ask,
            At::Close => self.close,
        };
        let Rect {
            x,
            y,
            width,
            height,
        } = self.tree.window_rect(id).expect("laid out");
        Point::new(x + width.min(40.0) / 2.0, y + height / 2.0)
    }
}

impl Screen for Notes {
    fn tree(&self) -> &UiTree {
        &self.tree
    }
    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }
    fn handle(&mut self, message: Message, _text: &mut TextStore) {
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return;
        }
        let sender = message.source;
        if sender == self.counter {
            self.count += 1;
            let count = self.count.to_string();
            self.tree.update(self.label, |label: &mut Label, cx| {
                label.set_text(cx, count)
            });
        } else if sender == self.paste {
            let pasted = self.tree.clipboard().read_text();
            self.seen.lock().unwrap().pasted.push(pasted);
        } else if sender == self.open {
            self.transfers
                .push(FileTransfer::open("Open", "Text", &["txt"]));
            self.transfers
                .push(FileTransfer::save("Save", "a.txt", "Text", &[], *b"saved"));
        } else if sender == self.ask {
            self.alerts.push(AlertRequest {
                level: AlertLevel::Warning,
                title: "Delete?".into(),
                message: String::new(),
                confirm: "Delete".into(),
                cancel: "Cancel".into(),
            });
            self.dialogs.push(FileDialogRequest {
                save: false,
                title: String::new(),
                file_name: String::new(),
                filters: Vec::new(),
            });
        } else if sender == self.close {
            self.closed = true;
        }
    }
    fn take_file_transfers(&mut self) -> Vec<FileTransfer> {
        std::mem::take(&mut self.transfers)
    }
    fn file_transfer_finished(&mut self, result: FileTransferResult, _text: &mut TextStore) {
        self.seen.lock().unwrap().files.push(result);
    }
    fn take_alerts(&mut self) -> Vec<AlertRequest> {
        std::mem::take(&mut self.alerts)
    }
    fn alert_finished(&mut self, result: AlertResult, _text: &mut TextStore) {
        self.seen.lock().unwrap().alerts.push(result);
    }
    fn take_file_dialogs(&mut self) -> Vec<FileDialogRequest> {
        std::mem::take(&mut self.dialogs)
    }
    fn file_dialog_finished(&mut self, result: FileDialogResult, _text: &mut TextStore) {
        self.seen.lock().unwrap().dialogs.push(result);
    }
    fn wants_close(&self) -> bool {
        self.closed
    }
    fn after_input(&mut self) {
        let field: &TextField = self.tree.get(self.field).unwrap();
        let (text, composition) = (field.text().to_owned(), field.composition().to_owned());
        let mut seen = self.seen.lock().unwrap();
        seen.text = text;
        seen.composition = composition;
        seen.clicks = self.count;
        seen.inputs += 1;
    }
}

/// The app running on the "other machine".
struct Served {
    path: PathBuf,
    seen: Arc<Mutex<Seen>>,
    thread: Option<JoinHandle<()>>,
    /// The app as a window here would show it, to compare with.
    here: Notes,
    text: TextStore,
}

fn socket() -> (PathBuf, UnixListener) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("noa-{}-{next}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("a socket in the temporary directory");
    (path, listener)
}

fn serve(lease: Duration) -> Served {
    let (path, listener) = socket();
    let seen = Arc::<Mutex<Seen>>::default();
    let told = seen.clone();
    let thread = std::thread::spawn(move || {
        let screen = Box::new(Notes::new(told));
        let text = TextStore::new(Default::default());
        let options = ServeOptions { lease };
        let served = Headless::software().serve(screen, text, Waker::default(), listener, options);
        served.1.expect("served");
    });
    let mut here = Notes::new(Arc::default());
    let mut text = TextStore::new(Default::default());
    here.prepare(viewport(SIZE, 1.0).logical_size(), &mut text);
    Served {
        path,
        seen,
        thread: Some(thread),
        here,
        text,
    }
}

impl Served {
    fn window(&self) -> Window {
        let path = self.path.clone();
        Window::new(move || UnixStream::connect(&path))
    }

    fn at(&self, at: At) -> Point {
        self.here.place(at)
    }

    fn seen(&self) -> Seen {
        self.seen.lock().unwrap().clone()
    }

    /// The app's picture with `text` typed and the button clicked `count` times.
    fn picture(&mut self, text: &str, count: usize, size: (u32, u32), scale: f32) -> RgbaImage {
        self.here
            .tree
            .update(self.here.label, |label: &mut Label, cx| {
                label.set_text(cx, count.to_string());
            });
        if !text.is_empty() {
            self.here.tree.set_focus(Some(self.here.field));
            self.here
                .tree
                .update(self.here.field, |field: &mut TextField, cx| {
                    field.set_text(cx, text);
                });
        }
        Headless::software()
            .render_screen(&mut self.here, &mut self.text, size, scale)
            .unwrap()
    }

    fn ended(&mut self) {
        let started = Instant::now();
        let thread = self.thread.take().expect("joined once");
        let (told, over) = mpsc::channel();
        std::thread::spawn(move || told.send(thread.join()));
        let joined = over.recv_timeout(PATIENCE).expect("the app ends");
        joined.expect("without a panic");
        assert!(started.elapsed() < PATIENCE);
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn viewport(size: (u32, u32), scale: f32) -> Viewport {
    Viewport {
        width: (size.0 as f32 * scale) as u32,
        height: (size.1 as f32 * scale) as u32,
        scale_factor: scale,
    }
}

/// A window on the viewer.
struct Window {
    screen: RemoteScreen,
    text: TextStore,
    headless: Headless,
    size: (u32, u32),
    scale: f32,
    now: f64,
    /// What a window on macOS would have told the input method.
    ime: Option<ImeContext>,
}

impl Window {
    fn new(connect: impl FnMut() -> std::io::Result<UnixStream> + Send + 'static) -> Self {
        let screen = RemoteScreen::new(connect, RemoteLabels::default(), Waker::default());
        Self {
            screen,
            text: TextStore::new(Default::default()),
            headless: Headless::software(),
            size: SIZE,
            scale: 1.0,
            now: 0.0,
            ime: None,
        }
    }

    fn draw(&mut self) -> RgbaImage {
        self.screen.tree_mut().set_now(self.now);
        self.screen.woken(&mut self.text);
        let before = self.screen.display_list().revision();
        let drawn = self
            .headless
            .render_screen(&mut self.screen, &mut self.text, self.size, self.scale)
            .unwrap();
        // A window asks for it only after a frame that changed something.
        if self.screen.display_list().revision() != before {
            self.ime = self.screen.ime_context(&self.text);
        }
        assert_eq!(self.ime, self.screen.ime_context(&self.text));
        drawn
    }

    /// Draw what arrives until `done`.
    #[track_caller]
    fn until(&mut self, what: &str, mut done: impl FnMut(&RgbaImage, &RemoteScreen) -> bool) {
        let started = Instant::now();
        loop {
            let picture = self.draw();
            if done(&picture, &self.screen) {
                return;
            }
            assert!(started.elapsed() < PATIENCE, "never there: {what}");
            // Short, because the app may have done what is waited for and sent nothing.
            self.screen.wait_for_news(Duration::from_millis(20));
        }
    }

    #[track_caller]
    fn shows(&mut self, expected: &RgbaImage) {
        self.until("the picture", |picture, _| picture == expected);
    }

    fn input(&mut self, event: Event) {
        self.screen.tree_mut().set_now(self.now);
        self.screen.dispatch(event, &mut self.text);
    }

    fn press(&mut self, pos: Point) {
        self.input(Event::PointerMove { pos });
        let button = PointerButton::Primary;
        self.input(Event::PointerDown { pos, button });
    }

    fn release(&mut self, pos: Point) {
        let button = PointerButton::Primary;
        self.input(Event::PointerUp { pos, button });
    }

    fn click(&mut self, pos: Point) {
        self.press(pos);
        self.release(pos);
    }

    /// A key with the platform's shortcut modifier held.
    fn command(&mut self, key: char) {
        let modifiers = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::default()
        };
        self.input(Event::ModifiersChanged(modifiers));
        self.input(Event::KeyDown {
            key: Key::Char(key),
            modifiers,
        });
        self.input(Event::ModifiersChanged(Modifiers::default()));
    }
}

/// What a line does to the bytes of one direction.
#[derive(Clone, Copy)]
enum Line {
    Good,
    /// Ends after this many bytes.
    Cut(u64),
    /// Holds what comes back for changing times up to this.
    Slow(Duration),
}

/// Carry `from` to `to` over `line`, and end both where it ends.
fn carry(mut from: UnixStream, mut to: UnixStream, line: Line, carried: Arc<AtomicU64>) {
    std::thread::spawn(move || {
        let mut left = match line {
            Line::Cut(after) => after,
            _ => u64::MAX,
        };
        // Any sequence that is not even will do.
        let mut irregular = 7_u32;
        let mut buffer = [0; 4096];
        while left > 0 {
            let most = buffer
                .len()
                .min(usize::try_from(left).unwrap_or(usize::MAX));
            let Ok(n @ 1..) = from.read(&mut buffer[..most]) else {
                break;
            };
            if let Line::Slow(most) = line {
                irregular = irregular.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                std::thread::sleep(most.mul_f32((irregular >> 16 & 0xff) as f32 / 255.0));
            }
            if to.write_all(&buffer[..n]).is_err() {
                break;
            }
            left -= n as u64;
            carried.fetch_add(n as u64, Ordering::Relaxed);
        }
        let _ = from.shutdown(std::net::Shutdown::Both);
        let _ = to.shutdown(std::net::Shutdown::Both);
    });
}

/// Connections to `path` over the lines `next` gives for input and for pictures.
fn over(
    path: PathBuf,
    mut next: impl FnMut() -> (Line, Line) + Send + 'static,
    carried: Arc<AtomicU64>,
) -> impl FnMut() -> std::io::Result<UnixStream> + Send + 'static {
    move || {
        let host = UnixStream::connect(&path)?;
        let (near, far) = UnixStream::pair()?;
        let (input, pictures) = next();
        carry(far.try_clone()?, host.try_clone()?, input, carried.clone());
        carry(host, far, pictures, carried.clone());
        Ok(near)
    }
}

#[test]
fn the_viewer_shows_what_a_window_on_the_host_would() {
    let mut app = serve(PATIENCE);
    let mut window = app.window();
    let first = app.picture("", 0, SIZE, 1.0);
    window.shows(&first);

    window.click(app.at(At::Field));
    window.input(Event::Text("noa 端末".into()));
    let typed = app.picture("noa 端末", 0, SIZE, 1.0);
    window.shows(&typed);
    assert_eq!(app.seen().text, "noa 端末");
    assert_eq!(
        window.screen.text_input_area(),
        app.here.tree.text_input_area(),
        "where the input method opens its candidates"
    );
    assert_eq!(
        window.screen.ime_context(&window.text),
        app.here.tree.ime_context(&app.text)
    );
    assert_eq!(window.screen.tree().cursor(), noa_gpui_core::Cursor::Text);

    window.size = (300, 150);
    window.scale = 2.0;
    let resized = app.picture("noa 端末", 0, window.size, 2.0);
    window.shows(&resized);

    let dark = noa_gpui_core::Appearance::Dark;
    window.screen.set_system_appearance(dark);
    app.here.set_system_appearance(dark);
    let darkened = app.picture("noa 端末", 0, window.size, 2.0);
    window.shows(&darkened);
}

#[test]
fn a_resized_window_keeps_the_picture_at_its_scale_until_the_next_arrives() {
    let mut app = serve(PATIENCE);
    let mut window = app.window();
    window.shows(&app.picture("", 0, SIZE, 1.0));
    // The picture of the new size cannot have arrived in the frame that asks for it.
    window.size = (400, 260);
    let larger = window.draw();
    let first = app.picture("", 0, SIZE, 1.0);
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            assert_eq!(larger.pixel(x, y), first.pixel(x, y), "at {x}, {y}");
        }
    }
    assert_eq!(larger.pixel(399, 259), first.pixel(0, 0), "the background");
}

#[test]
fn clicks_count_by_the_time_they_had_on_the_viewer() {
    // Handed over at once, whatever time lay between them.
    for (gap, selected) in [(0.1, true), (2.0, false)] {
        let app = serve(PATIENCE);
        let mut window = app.window();
        window.until("connected", |_, screen| is_connected(screen));
        let field = app.at(At::Field);
        window.click(field);
        window.input(Event::Text("word".into()));
        window.now += 5.0;
        window.click(field);
        window.now += gap;
        window.click(field);
        window.input(Event::Text("x".into()));
        let text = |selected| if selected { "x" } else { "" };
        window.until("the text", |_, _| {
            let seen = app.seen().text;
            seen == text(selected) || (!selected && seen.len() == 5)
        });
        assert_eq!(app.seen().text == "x", selected, "after {gap} s");
    }
}

fn is_connected(screen: &RemoteScreen) -> bool {
    format!("{screen:?}").contains("status: Connected")
}

#[test]
fn irregular_delay_changes_nothing() {
    let app = serve(PATIENCE);
    let most = Duration::from_millis(300);
    let lines = move || (Line::Slow(most), Line::Slow(most));
    let mut window = Window::new(over(app.path.clone(), lines, Arc::default()));
    window.until("connected", |_, screen| is_connected(screen));
    let (field, counter) = (app.at(At::Field), app.at(At::Counter));
    window.click(field);
    window.input(Event::Text("one two".into()));
    window.now = 3.0;
    window.click(field);
    window.now = 3.2;
    window.click(field);
    for (text, cursor) in [
        ("に", (3, 3)),
        ("にほん", (9, 9)),
        ("日本", (0, 6)),
        ("", (0, 0)),
    ] {
        window.now += 0.3;
        window.input(Event::Composition {
            text: text.into(),
            cursor: (!text.is_empty()).then_some(cursor),
        });
    }
    window.input(Event::Text("日本".into()));
    window.now = 8.0;
    window.input(Event::ImeSelect(0..6));
    window.input(Event::Composition {
        text: "にほん".into(),
        cursor: None,
    });
    window.input(Event::Composition {
        text: String::new(),
        cursor: None,
    });
    window.input(Event::Text("二本".into()));
    for _ in 0..3 {
        window.now += 1.0;
        window.click(counter);
    }
    window.until("all input", |_, _| app.seen().text.starts_with("二本"));
    let text = app.seen().text;
    assert!(text == "二本 two" || text == "二本two", "{text:?}");
    window.until("three clicks", |_, _| app.seen().clicks == 3);
}

#[test]
fn copied_text_goes_to_the_viewers_clipboard_and_pasted_text_comes_from_it() {
    let app = serve(PATIENCE);
    let mut window = app.window();
    let mut clipboard = MemoryClipboard::default();
    noa_gpui_core::clipboard::Clipboard::write_text(&mut clipboard, "from here");
    window.screen.tree_mut().set_clipboard(Box::new(clipboard));
    window.until("connected", |_, screen| is_connected(screen));

    window.click(app.at(At::Field));
    window.command('v');
    window.until("the text", |_, _| app.seen().text == "from here");
    window.input(Event::Text("!".into()));
    window.command('a');
    window.command('c');
    let started = Instant::now();
    while window.screen.tree_mut().clipboard().read_text().as_deref() != Some("from here!") {
        assert!(started.elapsed() < PATIENCE, "never copied");
        window.screen.wait_for_news(Duration::from_millis(20));
        window.draw();
    }

    // A press that is long over when the app asks.
    let paste = app.at(At::Paste);
    window.press(paste);
    window.now += 2.5;
    window.release(paste);
    window.until("an answer", |_, _| !app.seen().pasted.is_empty());
    assert_eq!(
        app.seen().pasted,
        [None],
        "nobody pressed anything just now"
    );
    window.click(paste);
    window.until("the next answer", |_, _| app.seen().pasted.len() == 2);
    assert_eq!(app.seen().pasted[1].as_deref(), Some("from here!"));
}

#[test]
fn a_cut_at_any_byte_loses_nothing() {
    // The greeting is 25 bytes long, the viewer's first message 26, the first picture
    // some thousands.
    let afters = [0, 3, 24, 25, 27, 30, 60, 400, 3000];
    let cuts = (afters.iter()).flat_map(|&n| {
        [
            (Line::Good, Line::Cut(n)),
            (Line::Cut(n.min(50)), Line::Good),
        ]
    });
    // Side by side: each connects again after a second.
    let tries: Vec<_> = cuts
        .map(|cut| {
            std::thread::spawn(move || {
                let mut app = serve(PATIENCE);
                let mut window = app.window();
                window.until("connected", |_, screen| is_connected(screen));
                window.click(app.at(At::Field));
                window.input(Event::Text("kept".into()));
                let typed = app.picture("kept", 0, SIZE, 1.0);
                window.shows(&typed);
                drop(window);

                let mut cuts = vec![cut];
                let lines = move || cuts.pop().unwrap_or((Line::Good, Line::Good));
                let lines = over(app.path.clone(), lines, Arc::default());
                let mut window = Window::new(lines);
                window.shows(&typed);
                assert_eq!(app.seen().text, "kept");
            })
        })
        .collect();
    for one in tries {
        one.join().expect("the newest picture is there again");
    }
}

/// A window whose connection the test cuts and lets come back.
struct Cuttable {
    window: Window,
    streams: mpsc::Receiver<UnixStream>,
    allow: mpsc::Sender<()>,
}

impl Cuttable {
    fn new(app: &Served) -> Self {
        let (told, streams) = mpsc::channel();
        let (allow, allowed) = mpsc::channel();
        let path = app.path.clone();
        let window = Window::new(move || {
            // Ends with the test.
            allowed.recv().map_err(std::io::Error::other)?;
            let stream = UnixStream::connect(&path)?;
            let _ = told.send(stream.try_clone()?);
            Ok(stream)
        });
        let mut this = Self {
            window,
            streams,
            allow,
        };
        this.connect();
        this
    }

    fn connect(&mut self) {
        self.allow.send(()).unwrap();
        self.window
            .until("connected", |_, screen| is_connected(screen));
    }

    fn cut(&mut self) {
        let stream = self.streams.recv_timeout(PATIENCE).unwrap();
        stream.shutdown(std::net::Shutdown::Both).unwrap();
        self.window
            .until("the cut", |_, screen| !is_connected(screen));
    }
}

#[test]
fn a_cut_ends_the_press_and_the_composition_and_keeps_the_rest() {
    let app = serve(PATIENCE);
    let mut line = Cuttable::new(&app);
    let counter = app.at(At::Counter);
    line.window.press(counter);
    line.window
        .until("the press", |_, _| app.seen().inputs == 2);
    line.cut();
    line.connect();
    line.window.release(counter);
    line.window.click(app.at(At::Field));
    line.window.input(Event::Text("half a com".into()));
    line.window.input(Event::Composition {
        text: "めんと".into(),
        cursor: None,
    });
    line.window
        .until("the composition", |_, _| app.seen().composition == "めんと");
    assert_eq!(app.seen().clicks, 0, "a release without its press");

    line.cut();
    line.connect();
    // Still in the field, where it was.
    line.window.input(Event::Text("ment".into()));
    line.window
        .until("the rest", |_, _| app.seen().text == "half a comment");
    assert_eq!(app.seen().composition, "");
}

#[test]
fn a_cut_dims_the_picture_and_input_meanwhile_is_dropped() {
    let mut app = serve(PATIENCE);
    let first = app.picture("", 0, SIZE, 1.0);
    let mut line = Cuttable::new(&app);
    line.window.shows(&first);
    line.cut();
    let dimmed = line.window.draw();
    assert_ne!(dimmed, first);
    line.window.click(app.at(At::Field));
    line.window.input(Event::Text("lost".into()));
    line.connect();
    line.window.shows(&first);
    line.window.click(app.at(At::Field));
    line.window.input(Event::Text("new".into()));
    line.window
        .until("the text", |_, _| !app.seen().text.is_empty());
    assert_eq!(app.seen().text, "new");
}

#[test]
fn a_second_viewer_replaces_the_first() {
    let mut app = serve(PATIENCE);
    let picture = app.picture("", 0, SIZE, 1.0);
    let mut first = app.window();
    first.shows(&picture);
    let mut second = app.window();
    second.shows(&picture);
    first.until("told so", |_, screen| {
        format!("{screen:?}").contains("status: Replaced")
    });
    // It does not come back: the second one still gets its answers.
    second.click(app.at(At::Paste));
    second.until("its click", |_, _| !app.seen().pasted.is_empty());
    second.until("its picture", |_, screen| is_connected(screen));
    assert!(!is_connected(&first.screen));
}

#[test]
fn the_app_ends_when_nobody_is_connected_for_the_lease() {
    let lease = Duration::from_millis(50);
    let started = Instant::now();
    serve(lease).ended();
    assert!(started.elapsed() >= lease);

    let mut app = serve(Duration::from_secs(2));
    let mut window = app.window();
    window.until("connected", |_, screen| is_connected(screen));
    drop(window);
    app.ended();
}

#[test]
fn the_window_closes_when_the_app_does() {
    let mut app = serve(PATIENCE);
    let mut window = app.window();
    window.until("connected", |_, screen| is_connected(screen));
    window.click(app.at(At::Close));
    window.until("closed", |_, screen| screen.wants_close());
    app.ended();
}

#[test]
fn files_and_alerts_are_the_viewers() {
    let app = serve(PATIENCE);
    let mut window = app.window();
    window.until("connected", |_, screen| is_connected(screen));
    window.click(app.at(At::Open));
    let mut asked = Vec::new();
    let started = Instant::now();
    while asked.len() < 2 {
        assert!(started.elapsed() < PATIENCE, "never asked");
        window.screen.wait_for_news(Duration::from_millis(20));
        window.draw();
        asked.extend(window.screen.take_file_transfers());
    }
    assert_eq!(asked[0], FileTransfer::open("Open", "Text", &["txt"]));
    assert!(
        matches!(&asked[1], FileTransfer::Save { contents, file_name, .. }
            if contents == b"saved" && file_name == "a.txt")
    );
    let opened = |path: Option<PathBuf>| {
        FileTransferResult::Opened(vec![OpenedFile {
            name: "b.txt".into(),
            path,
            contents: b"opened".to_vec(),
        }])
    };
    let here = Some(PathBuf::from("/viewer/b.txt"));
    let text = &mut window.text;
    window.screen.file_transfer_finished(opened(here), text);
    let cancelled = FileTransferResult::Cancelled;
    (window.screen).file_transfer_finished(cancelled.clone(), text);
    window.until("the ends", |_, _| app.seen().files.len() == 2);
    assert_eq!(
        app.seen().files,
        [opened(None), cancelled],
        "a path of the viewer says nothing on the host"
    );

    window.click(app.at(At::Ask));
    let mut alerts = Vec::new();
    while alerts.is_empty() {
        assert!(started.elapsed() < PATIENCE, "never asked");
        window.screen.wait_for_news(Duration::from_millis(20));
        window.draw();
        alerts = window.screen.take_alerts();
    }
    assert_eq!((alerts.len(), &*alerts[0].title), (1, "Delete?"));
    assert_eq!(app.seen().dialogs, [FileDialogResult::Cancelled]);
    // Unanswered when the viewer goes: the app must not wait for it for ever.
    drop(window);
    let mut window = app.window();
    window.until("cancelled", |_, _| {
        app.seen().alerts == [AlertResult::Cancelled]
    });
}

fn random_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed * 2 + 1;
    (0..len)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(7);
            (state >> 33) as u8
        })
        .collect()
}

/// Messages no side may send, as a peer that got that far might.
fn hostile_messages() -> Vec<Vec<u8>> {
    let mut all: Vec<Vec<u8>> = (0..40).map(|seed| random_bytes(seed, 200)).collect();
    for kind in 0..12 {
        // Announces more than any message may have, or something the kind cannot hold.
        all.push([&[kind][..], &[0xff; 4]].concat());
        all.push([&[kind, 0, 0, 0, 9][..], &random_bytes(u64::from(kind), 9)].concat());
        all.push(vec![kind, 0, 0, 0, 0]);
    }
    all
}

/// Say `bytes` to the other side of `stream` and hear it out until it hangs up.
fn say(mut stream: &UnixStream, bytes: &[u8]) -> Vec<u8> {
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    let _ = stream.write_all(bytes);
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut heard = Vec::new();
    // Hanging up before everything was read resets the connection, after what it said.
    if let Err(e) = stream.read_to_end(&mut heard) {
        assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset);
    }
    heard
}

fn a_view() -> Vec<u8> {
    let view = View {
        viewport: viewport(SIZE, 1.0),
        appearance: noa_gpui_core::Appearance::Light,
        multi_click: (0.5, 4.0),
    };
    FromViewer::View(view).write().unwrap()
}

#[test]
fn the_host_outlives_hostile_viewers() {
    let mut app = serve(PATIENCE);
    for message in hostile_messages() {
        let stream = UnixStream::connect(&app.path).unwrap();
        say(&stream, &message);
        let stream = UnixStream::connect(&app.path).unwrap();
        let greeted = [message::greeting(message::VERSION), message.clone()].concat();
        say(&stream, &greeted);
        let stream = UnixStream::connect(&app.path).unwrap();
        let joined = [
            message::greeting(message::VERSION),
            a_view(),
            message.clone(),
        ];
        say(&stream, &joined.concat());
    }
    // What the kind allows, but nobody asked for or nobody can draw.
    let huge = View {
        viewport: Viewport {
            width: 16_384,
            height: 16_384,
            scale_factor: 1.0,
        },
        appearance: noa_gpui_core::Appearance::Light,
        multi_click: (0.5, 4.0),
    };
    for message in [
        FromViewer::View(huge),
        FromViewer::Taken(7),
        FromViewer::Alert(AlertResult::Confirmed),
        FromViewer::File(FileTransferResult::Cancelled),
    ] {
        let stream = UnixStream::connect(&app.path).unwrap();
        let joined = [
            message::greeting(message::VERSION),
            a_view(),
            message.write().unwrap(),
        ];
        let heard = say(&stream, &joined.concat());
        let mut heard = &heard[..];
        message::read_greeting(&mut heard).unwrap();
        let mut last = None;
        while let Ok(frame) = message::read_frame(&mut heard, |_| usize::MAX) {
            last = frame.read_from_host().ok();
        }
        assert!(
            matches!(last, Some(FromHost::Ended(Ended::Refused(_)))),
            "{message:?} is refused with a reason, not {last:?}"
        );
    }
    assert_eq!(app.seen().files, [], "no answer to a question never asked");
    assert_eq!(app.seen().alerts, []);

    let picture = app.picture("", 0, SIZE, 1.0);
    app.window().shows(&picture);
}

#[test]
fn another_version_is_refused_on_both_sides() {
    let app = serve(PATIENCE);
    let stream = UnixStream::connect(&app.path).unwrap();
    let heard = say(&stream, &message::greeting(message::VERSION + 1));
    let mut heard = &heard[..];
    message::read_greeting(&mut heard).unwrap();
    let why = message::read_frame(&mut heard, |_| usize::MAX).unwrap();
    let Ok(FromHost::Ended(Ended::Refused(why))) = why.read_from_host() else {
        panic!("not refused");
    };
    assert!(why.contains("version 1"), "{why}");

    let mut window = Window::new(|| {
        let (near, mut far) = UnixStream::pair()?;
        far.write_all(&message::greeting(message::VERSION + 1))?;
        // Kept open until the viewer hangs up.
        std::thread::spawn(move || std::io::copy(&mut far, &mut std::io::sink()));
        Ok(near)
    });
    window.until("refused", |_, screen| {
        format!("{screen:?}").contains("Refused(\"this side speaks version 1")
    });
}

#[test]
fn the_viewer_outlives_hostile_hosts() {
    // Side by side: some wait a second before they connect again.
    let tries: Vec<_> = (hostile_messages().chunks(8))
        .map(|messages| {
            let messages = messages.to_vec();
            std::thread::spawn(move || messages.into_iter().for_each(shown_by_a_hostile_host))
        })
        .collect();
    for one in tries {
        one.join().expect("no panic");
    }
}

fn shown_by_a_hostile_host(message: Vec<u8>) {
    let attempts = Arc::new(AtomicUsize::new(0));
    let tried = attempts.clone();
    let bytes = [message::greeting(message::VERSION), message].concat();
    let (told, over) = mpsc::channel();
    let mut window = Window::new(move || {
        if tried.fetch_add(1, Ordering::Relaxed) > 0 {
            let _ = told.send(());
            return Err(std::io::ErrorKind::ConnectionRefused.into());
        }
        let (near, far) = UnixStream::pair()?;
        let bytes = bytes.clone();
        std::thread::spawn(move || say(&far, &bytes));
        Ok(near)
    });
    window.draw();
    // Refused, or taken for a line that was cut and tried again a second later.
    window.until("the end", |_, screen| {
        format!("{screen:?}").contains("Refused") || over.try_recv().is_ok()
    });
    assert!(!is_connected(&window.screen));
}

#[test]
fn at_rest_nothing_is_sent() {
    let app = serve(PATIENCE);
    let carried = Arc::new(AtomicU64::new(0));
    let good = || (Line::Good, Line::Good);
    let mut window = Window::new(over(app.path.clone(), good, carried.clone()));
    window.until("connected", |_, screen| is_connected(screen));
    // An answer to the last thing sent: everything before it has arrived.
    let settled = |window: &mut Window, n: usize| {
        window.click(app.at(At::Paste));
        window.until("its click", |_, _| app.seen().pasted.len() == n);
    };
    settled(&mut window, 1);
    settled(&mut window, 2);
    // The click's own pictures may still come; after them, nothing for a while.
    let started = Instant::now();
    loop {
        let before = carried.load(Ordering::Relaxed);
        window.draw();
        if !window.screen.wait_for_news(Duration::from_millis(300)) {
            window.draw();
            assert_eq!(carried.load(Ordering::Relaxed), before);
            return;
        }
        assert!(started.elapsed() < PATIENCE, "never at rest");
    }
}
