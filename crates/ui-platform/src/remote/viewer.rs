//! The viewer: a screen that shows what a host draws and hands it the input.
//!
//! One thread connects, reads and connects again; another writes, one for each
//! connection. The screen itself only takes and leaves things in [`State`], so that
//! nothing on the main thread waits for the line.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Write as _};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use noa_gpui_core::recording::Step;
use noa_gpui_core::style::{AlignItems, JustifyContent, Size as LayoutSize, percent};
use noa_gpui_core::widgets::{Container, Label};
use noa_gpui_core::{
    Appearance, Cursor, Event, ImeContext, Message, Modifiers, PaintCx, Role, Style, UiTree,
    UpdateCx, Widget, WidgetId, accesskit,
};
use noa_gpui_render_wgpu::{ImageRect, RgbaImage, Viewport};
use noa_gpui_scene::{ImageId, Point, Rect, Size};
use noa_gpui_text::{TextAlign, TextStore};

use crate::files::{FileTransfer, FileTransferResult};
use crate::images::Images;
use crate::screen::{AlertRequest, AlertResult, Screen};
use crate::wake::Waker;

use super::message::{
    self, Broken, CONTENT_LIMIT, Ended, FromHost, FromViewer, Painted, Pointing, View,
};

/// How long the other side may take to say what it is.
const GREETING_TIME: Duration = Duration::from_secs(10);
/// The waits between attempts to connect, after one at once.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// Seconds after a key or a press in which the host may have the clipboard.
const CLIPBOARD_TIME: f64 = 2.0;
/// Requests of the host waiting for the main thread, in bytes, before the line waits.
const WAITING_LIMIT: usize = 4 << 20;
/// What may wait for a host that does not read before the connection is given up.
const UNREAD_LIMIT: usize = 4 * CONTENT_LIMIT;
/// Sizes asked for and not drawn yet, of which the newest are kept.
const ASKED_LIMIT: usize = 1024;
/// The most characters shown of a reason the host gives.
const REASON_LIMIT: usize = 300;

/// The texts a [`RemoteScreen`] shows when it is not connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLabels {
    /// Before the first picture.
    pub connecting: String,
    /// Over the last picture while the connection is gone.
    pub cut_off: String,
    /// Another viewer took the app over.
    pub replaced: String,
    /// The two sides cannot talk to each other; the reason (English) is shown below.
    pub refused: String,
}

impl Default for RemoteLabels {
    /// English.
    fn default() -> Self {
        Self {
            connecting: "Connecting\u{2026}".into(),
            cut_off: "Connection lost. Reconnecting\u{2026}".into(),
            replaced: "The app is shown in another window now.".into(),
            refused: "The app cannot be shown.".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    Connecting,
    /// The newest picture is the host's.
    Connected,
    CutOff,
    Replaced,
    Refused(String),
    Closed,
}

/// Pixels on their way to the image on show.
enum Patch {
    Whole(RgbaImage, f32),
    Part(ImageRect, Vec<u8>),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    View(Viewport),
    Move,
    Other,
}

/// What the main thread and the two others share.
struct State {
    /// The screen is gone.
    over: bool,
    status: Status,
    /// Counts up with each thing that changed for the main thread.
    news: u64,
    pictures: u64,
    /// How the app is shown here, once known.
    view: Option<View>,
    modifiers: Modifiers,
    /// The number of the connection open now.
    session: Option<u32>,
    stream: Option<Arc<UnixStream>>,
    /// Messages for the host.
    out: VecDeque<(Kind, Vec<u8>)>,
    out_bytes: usize,
    /// Views the host was told and has not drawn yet: no other picture is taken.
    asked: VecDeque<Viewport>,
    patches: Vec<Patch>,
    /// The picture to acknowledge once the patches are taken: a window that does not
    /// draw stops the host one picture later.
    owed: Option<u32>,
    pointing: Pointing,
    ime: Option<ImeContext>,
    requests: VecDeque<(u32, FromHost)>,
    request_bytes: usize,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    waker: Waker,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        (self.changed.wait(state)).unwrap_or_else(PoisonError::into_inner)
    }

    /// Wake the main thread for what was left in `state`.
    fn tell(&self, mut state: MutexGuard<'_, State>) {
        state.news += 1;
        drop(state);
        self.changed.notify_all();
        self.waker.wake();
    }

    fn send(&self, state: &mut State, kind: Kind, bytes: Vec<u8>) {
        if state.session.is_none() {
            return;
        }
        match kind {
            // Only the newest size matters, and only the newest of moves in a row.
            Kind::View(_) => state.out.retain(|(kind, old)| {
                let stays = !matches!(kind, Kind::View(_));
                if !stays {
                    state.out_bytes -= old.len();
                }
                stays
            }),
            Kind::Move => {
                if let Some((Kind::Move, old)) = state.out.back() {
                    state.out_bytes -= old.len();
                    state.out.pop_back();
                }
            }
            Kind::Other => {}
        }
        state.out_bytes += bytes.len();
        state.out.push_back((kind, bytes));
        if state.out_bytes > UNREAD_LIMIT
            && let Some(stream) = &state.stream
        {
            log::warn!("the host does not read what it is sent: hanging up");
            hang_up(stream);
        }
        self.changed.notify_all();
    }

    fn send_message(&self, state: &mut State, message: &FromViewer) {
        if let Some(bytes) = message.write() {
            self.send(state, Kind::Other, bytes);
        }
    }
}

fn hang_up(stream: &UnixStream) {
    // Fails when the other side hung up before.
    let _ = stream.shutdown(Shutdown::Both);
}

/// A screen that shows an app running on another machine with [`crate::App::serve`] and
/// operates it: give it to an ordinary [`crate::App`].
///
/// The host draws at this window's size and scale, and the picture is shown pixel for
/// pixel. Keys, text, input method and pointer go to the host; the pointer's shape and the
/// place of the input method's candidates come from it. Copying, pasting, files and alerts
/// use this machine, and the host reads the clipboard only within 2 seconds after a key or
/// a press here. When the connection is lost the last picture stays, dimmed, and the
/// screen connects again until it is dropped; input meanwhile is discarded. It
/// [wants to close](Screen::wants_close) when the app on the host ends.
///
/// Assistive technology finds a picture here, not the app's widgets.
pub struct RemoteScreen {
    tree: UiTree,
    stage: WidgetId,
    plate: WidgetId,
    label: WidgetId,
    labels: RemoteLabels,
    shared: Arc<Shared>,
    appearance: Appearance,
    /// What the host was told, or will be when a connection is there.
    view: Option<View>,
    status: Status,
    image: Option<ImageId>,
    pointing: Pointing,
    ime: Option<ImeContext>,
    /// When a key or a button was last pressed, on the tree's clock.
    pressed: Option<f64>,
    title: Option<String>,
    transfers: Vec<FileTransfer>,
    alerts: Vec<AlertRequest>,
    /// The connections that wait for the end of a transfer or alert, in order.
    transfers_of: VecDeque<u32>,
    alerts_of: VecDeque<u32>,
    seen: std::cell::Cell<u64>,
}

impl fmt::Debug for RemoteScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteScreen")
            .field("status", &self.status)
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl RemoteScreen {
    /// `connect` opens a connection to the socket [`crate::App::serve`] listens on, by
    /// whatever carries it here. It is called on a thread of its own, where it may take
    /// its time, once the size of the window is known and again after each connection that
    /// is lost. `waker` is [`crate::Setup::waker`].
    pub fn new(
        connect: impl FnMut() -> io::Result<UnixStream> + Send + 'static,
        labels: RemoteLabels,
        waker: Waker,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                over: false,
                status: Status::Connecting,
                news: 0,
                pictures: 0,
                view: None,
                modifiers: Modifiers::default(),
                session: None,
                stream: None,
                out: VecDeque::new(),
                out_bytes: 0,
                asked: VecDeque::new(),
                patches: Vec::new(),
                owed: None,
                pointing: Pointing::default(),
                ime: None,
                requests: VecDeque::new(),
                request_bytes: 0,
            }),
            changed: Condvar::new(),
            waker,
        });
        let mut status = Status::Connecting;
        let line = shared.clone();
        let started = std::thread::Builder::new()
            .name("noa-gpui from host".into())
            .spawn(move || stay_connected(connect, &line));
        if let Err(e) = started {
            status = Status::Refused(format!("no thread for the connection: {e}"));
            shared.lock().status = status.clone();
        }

        let mut tree = UiTree::new();
        let stage = tree.insert(None, Stage::default());
        let plate = tree.insert(
            Some(stage),
            Container::column()
                .padding(16.0)
                .background(Role::Surface)
                .border(1.0, Role::Separator)
                .radius(10.0),
        );
        let label = tree.insert(
            Some(plate),
            Label::new("").align(TextAlign::Center).wrap(true),
        );
        let mut this = Self {
            tree,
            stage,
            plate,
            label,
            labels,
            shared,
            appearance: Appearance::Light,
            view: None,
            status,
            image: None,
            pointing: Pointing::default(),
            ime: None,
            pressed: None,
            title: None,
            transfers: Vec::new(),
            alerts: Vec::new(),
            transfers_of: VecDeque::new(),
            alerts_of: VecDeque::new(),
            seen: std::cell::Cell::new(0),
        };
        this.show_status();
        this
    }

    /// For tests: wait until something arrived that was not there the last time, at most
    /// for `timeout`. Returns whether it did.
    #[doc(hidden)]
    pub fn wait_for_news(&self, timeout: Duration) -> bool {
        let state = self.shared.lock();
        let (state, _) = (self.shared.changed)
            .wait_timeout_while(state, timeout, |state| state.news == self.seen.get())
            .unwrap_or_else(PoisonError::into_inner);
        self.seen.replace(state.news) != state.news
    }

    /// For measuring: how many pictures arrived so far.
    #[doc(hidden)]
    pub fn pictures(&self) -> u64 {
        self.shared.lock().pictures
    }

    /// Tell the host how the app is shown, if that changed.
    fn tell_view(&mut self, viewport: Viewport) {
        let view = View {
            viewport,
            appearance: self.appearance,
            multi_click: self.tree.multi_click(),
        };
        if self.view == Some(view) {
            return;
        }
        self.view = Some(view);
        if !message::drawable(viewport) {
            // A minimized window: the host keeps the size it had.
            return;
        }
        let mut state = self.shared.lock();
        state.view = Some(view);
        if let Some(bytes) = FromViewer::View(view).write() {
            self.shared.send(&mut state, Kind::View(viewport), bytes);
        }
        self.shared.changed.notify_all();
    }

    /// Take over what arrived besides pixels.
    fn take_news(&mut self) {
        let ime_changed;
        let requests = {
            let mut state = self.shared.lock();
            self.pointing = state.pointing;
            ime_changed = self.ime != state.ime;
            self.ime.clone_from(&state.ime);
            if self.status != state.status {
                self.status = state.status.clone();
            }
            state.request_bytes = 0;
            std::mem::take(&mut state.requests)
        };
        self.shared.changed.notify_all();
        let cursor = self.pointing.cursor;
        self.tree.update(self.stage, |stage: &mut Stage, cx| {
            stage.cursor = cursor;
            // A window tells the input method only after a frame that changed something.
            if ime_changed {
                cx.request_paint();
            }
        });
        self.show_status();
        for (session, request) in requests {
            self.answer(session, request);
        }
    }

    fn answer(&mut self, session: u32, request: FromHost) {
        match request {
            FromHost::WriteClipboard(text) => self.tree.clipboard().write_text(&text),
            FromHost::ReadClipboard(question) => {
                let now = self.tree.now();
                let fresh = self.pressed.is_some_and(|at| now - at <= CLIPBOARD_TIME);
                let text = if fresh {
                    self.tree.clipboard().read_text()
                } else {
                    log::warn!("the host asked for the clipboard without a key or press");
                    None
                };
                let text = text.filter(|text| text.len() <= CONTENT_LIMIT);
                self.reply(session, &FromViewer::Clipboard(question, text));
            }
            FromHost::File(transfer) => {
                self.transfers.push(transfer);
                self.transfers_of.push_back(session);
            }
            FromHost::Alert(alert) => {
                self.alerts.push(alert);
                self.alerts_of.push_back(session);
            }
            FromHost::Title(title) => self.title = Some(title),
            _ => {}
        }
    }

    /// Send `message` unless its connection is gone.
    fn reply(&self, session: u32, message: &FromViewer) {
        let mut state = self.shared.lock();
        if state.session == Some(session) {
            self.shared.send_message(&mut state, message);
        }
    }

    fn show_status(&mut self) {
        let text = match &self.status {
            Status::Connected | Status::Closed => None,
            Status::Connecting => Some(self.labels.connecting.clone()),
            Status::CutOff => Some(self.labels.cut_off.clone()),
            Status::Replaced => Some(self.labels.replaced.clone()),
            Status::Refused(reason) => {
                let reason: String = reason.chars().take(REASON_LIMIT).collect();
                Some(format!("{}\n{reason}", self.labels.refused))
            }
        };
        let dimmed = text.is_some();
        self.tree.update(self.stage, |stage: &mut Stage, cx| {
            if std::mem::replace(&mut stage.dimmed, dimmed) != dimmed {
                cx.request_paint();
            }
        });
        self.tree.set_hidden(self.plate, !dimmed);
        if let Some(text) = text {
            self.tree
                .update(self.label, |label: &mut Label, cx| label.set_text(cx, text));
        }
    }
}

impl Drop for RemoteScreen {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.over = true;
        if let Some(stream) = &state.stream {
            hang_up(stream);
        }
        drop(state);
        self.shared.changed.notify_all();
    }
}

impl Screen for RemoteScreen {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }

    fn handle(&mut self, _message: Message, _text: &mut TextStore) {}

    fn set_system_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
        let theme = self.tree.theme().clone().with_appearance(appearance);
        self.tree.set_theme(theme);
        if let Some(view) = self.view {
            self.tell_view(view.viewport);
        }
    }

    fn update_images(&mut self, images: &mut Images<'_>) {
        self.tell_view(images.viewport());
        let patches = {
            let mut state = self.shared.lock();
            if let (Some(number), Some(_)) = (state.owed.take(), state.session) {
                (self.shared).send_message(&mut state, &FromViewer::Taken(number));
            }
            std::mem::take(&mut state.patches)
        };
        for patch in patches {
            match patch {
                Patch::Whole(picture, scale) => {
                    let (width, height) = (picture.width, picture.height);
                    let id = match self.image {
                        Some(id) => {
                            images.replace(id, width, height, &picture.pixels);
                            id
                        }
                        None => images.create(width, height, &picture.pixels),
                    };
                    self.image = Some(id);
                    let size = Size::new(width as f32 / scale, height as f32 / scale);
                    self.tree.update(self.stage, |stage: &mut Stage, cx| {
                        stage.show(cx, id, size);
                    });
                }
                Patch::Part(part, pixels) => {
                    if let Some(id) = self.image {
                        images.update(id, part, &pixels);
                    }
                }
            }
        }
        // With the pixels, so that the label goes with the frame that replaces it.
        self.take_news();
    }

    fn woken(&mut self, _text: &mut TextStore) {
        self.take_news();
    }

    fn take_window_title(&mut self) -> Option<String> {
        self.title.take()
    }

    fn wants_close(&self) -> bool {
        self.status == Status::Closed
    }

    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        let now = self.tree.now();
        // The host says how the pointer looks where it is over the picture.
        if matches!(event, Event::PointerMove { .. } | Event::PointerLeave) {
            self.tree.dispatch(event.clone(), text);
        }
        if let Some(view) = self.view {
            self.tell_view(view.viewport);
        }
        let mut state = self.shared.lock();
        if let Event::ModifiersChanged(modifiers) = event {
            state.modifiers = modifiers;
        }
        if state.status != Status::Connected {
            return;
        }
        let kind = match &event {
            Event::PointerMove { .. } => Kind::Move,
            Event::KeyDown { .. } | Event::PointerDown { .. } => {
                self.pressed = Some(now);
                Kind::Other
            }
            _ => Kind::Other,
        };
        let input = Step::new(now, &event).and_then(|step| FromViewer::Input(step).write());
        if let Some(bytes) = input {
            self.shared.send(&mut state, kind, bytes);
        }
    }

    fn text_input_area(&self) -> Option<Rect> {
        self.pointing.text_input_area
    }

    fn ime_context(&self, _text: &TextStore) -> Option<ImeContext> {
        self.ime.clone()
    }

    fn take_file_transfers(&mut self) -> Vec<FileTransfer> {
        std::mem::take(&mut self.transfers)
    }

    fn file_transfer_finished(&mut self, result: FileTransferResult, _text: &mut TextStore) {
        let Some(session) = self.transfers_of.pop_front() else {
            return;
        };
        let bytes = match &result {
            FileTransferResult::Opened(files) => files.iter().map(|f| f.contents.len()).sum(),
            _ => 0,
        };
        let result = if bytes > CONTENT_LIMIT {
            FileTransferResult::Failed(format!("more than {} MiB", CONTENT_LIMIT >> 20))
        } else {
            result
        };
        self.reply(session, &FromViewer::File(result));
    }

    fn take_alerts(&mut self) -> Vec<AlertRequest> {
        std::mem::take(&mut self.alerts)
    }

    fn alert_finished(&mut self, result: AlertResult, _text: &mut TextStore) {
        if let Some(session) = self.alerts_of.pop_front() {
            self.reply(session, &FromViewer::Alert(result));
        }
    }
}

/// The host's picture at its own scale in the top left corner, and on it, in the middle,
/// what is wrong with the connection.
#[derive(Default)]
struct Stage {
    picture: Option<(ImageId, Size)>,
    dimmed: bool,
    cursor: Cursor,
}

impl Stage {
    fn show(&mut self, cx: &mut UpdateCx, image: ImageId, size: Size) {
        if self.picture != Some((image, size)) {
            self.picture = Some((image, size));
            cx.request_paint();
        }
    }
}

impl Widget for Stage {
    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: percent(1.0),
                height: percent(1.0),
            },
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            ..Default::default()
        }
    }

    fn clips_children(&self) -> bool {
        true
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let Some((image, size)) = self.picture else {
            return;
        };
        let bounds = cx.bounds();
        cx.push_clip(bounds);
        cx.image(Rect::new(0.0, 0.0, size.width, size.height), image);
        cx.pop_clip();
        if self.dimmed {
            let shade = cx.color(Role::Background);
            cx.fill_rect(bounds, shade.with_alpha(0.6));
        }
    }

    fn cursor(&self, _local: Point, _size: Size) -> Option<Cursor> {
        (!self.dimmed).then_some(self.cursor)
    }

    fn accessibility_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Image)
    }
}

// ---- the line ----------------------------------------------------------------------

/// Connect, and connect again when the connection is lost, until the screen is gone or
/// the host says it is over.
fn stay_connected(mut connect: impl FnMut() -> io::Result<UnixStream>, shared: &Arc<Shared>) {
    let mut wait = Duration::ZERO;
    for number in 0.. {
        let mut state = shared.lock();
        let until = Instant::now() + wait;
        loop {
            if state.over {
                return;
            }
            let left = until.saturating_duration_since(Instant::now());
            if !left.is_zero() {
                state = (shared.changed.wait_timeout(state, left))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            } else if state.view.is_none() {
                state = shared.wait(state);
            } else {
                break;
            }
        }
        drop(state);

        let mut shown = false;
        let why = match connect() {
            Ok(stream) => attend(number, stream, shared, &mut shown),
            Err(e) => Over::Lost(Broken::Line(e)),
        };
        let mut state = shared.lock();
        state.session = None;
        state.stream = None;
        state.out.clear();
        state.out_bytes = 0;
        state.asked.clear();
        state.owed = None;
        state.pointing = Pointing::default();
        state.ime = None;
        let (status, again) = match why {
            Over::Said(Ended::Closed) => (Status::Closed, false),
            Over::Said(Ended::Replaced) => (Status::Replaced, false),
            Over::Said(Ended::Refused(reason)) | Over::Lost(Broken::Peer(reason)) => {
                log::warn!("the connection is over: {reason}");
                (Status::Refused(reason), false)
            }
            Over::Lost(Broken::Line(e)) => {
                log::info!("no connection to the host: {e}");
                let before = state.status.clone();
                let connected = before == Status::Connected;
                (if connected { Status::CutOff } else { before }, true)
            }
        };
        state.status = status;
        shared.tell(state);
        if !again {
            return;
        }
        wait = if shown {
            Duration::ZERO
        } else if wait.is_zero() {
            FIRST_WAIT
        } else {
            (wait * 2).min(LONGEST_WAIT)
        };
    }
}

enum Over {
    Said(Ended),
    Lost(Broken),
}

/// Show what the host at the other end of `stream` sends until that ends. `shown` is set
/// once a picture arrived.
fn attend(number: u32, stream: UnixStream, shared: &Arc<Shared>, shown: &mut bool) -> Over {
    let stream = Arc::new(stream);
    let ended = match open(number, &stream, shared) {
        Ok(()) => receive(number, &stream, shared, shown),
        Err(why) => Over::Lost(why),
    };
    // The writer ends with it.
    hang_up(&stream);
    ended
}

fn open(number: u32, stream: &Arc<UnixStream>, shared: &Arc<Shared>) -> Result<(), Broken> {
    {
        // From here on dropping the screen hangs up.
        let mut state = shared.lock();
        if state.over {
            return Err(Broken::Line(io::ErrorKind::ConnectionAborted.into()));
        }
        state.stream = Some(stream.clone());
    }
    let time = Some(GREETING_TIME);
    let mut line: &UnixStream = stream;
    line.set_nonblocking(false).map_err(Broken::Line)?;
    line.set_read_timeout(time).map_err(Broken::Line)?;
    line.set_write_timeout(time).map_err(Broken::Line)?;
    (line.write_all(&message::greeting(message::VERSION))).map_err(Broken::Line)?;
    message::read_greeting(&mut line)?;
    line.set_read_timeout(None).map_err(Broken::Line)?;
    line.set_write_timeout(None).map_err(Broken::Line)?;

    let (writer, line) = (shared.clone(), stream.clone());
    {
        let mut state = shared.lock();
        state.session = Some(number);
        if let Some(view) = state.view
            && let Some(bytes) = FromViewer::View(view).write()
        {
            shared.send(&mut state, Kind::View(view.viewport), bytes);
        }
        let modifiers = state.modifiers;
        if modifiers != Modifiers::default() {
            let held = Step {
                at: 0.0,
                event: Event::ModifiersChanged(modifiers),
            };
            shared.send_message(&mut state, &FromViewer::Input(held));
        }
    }
    std::thread::Builder::new()
        .name("noa-gpui to host".into())
        .spawn(move || write(number, &line, &writer))
        .map_err(Broken::Line)?;
    Ok(())
}

/// Write what is left for the host until connection `number` is over.
fn write(number: u32, mut stream: &UnixStream, shared: &Shared) {
    loop {
        let mut state = shared.lock();
        let bytes = loop {
            if state.over || state.session != Some(number) {
                return;
            }
            if let Some((kind, bytes)) = state.out.pop_front() {
                state.out_bytes -= bytes.len();
                if let Kind::View(viewport) = kind {
                    if state.asked.len() == ASKED_LIMIT {
                        state.asked.pop_front();
                    }
                    state.asked.push_back(viewport);
                }
                break bytes;
            }
            state = shared.wait(state);
        };
        drop(state);
        if stream.write_all(&bytes).is_err() {
            // The thread that reads finds out too, and why.
            return hang_up(stream);
        }
    }
}

fn receive(number: u32, mut stream: &UnixStream, shared: &Shared, shown: &mut bool) -> Over {
    let mut picture = RgbaImage {
        width: 0,
        height: 0,
        pixels: Vec::new(),
    };
    loop {
        let limit = |kind| {
            let pixels = |v: &Viewport| u64::from(v.width) * u64::from(v.height);
            let asked = shared.lock().asked.iter().map(pixels).max().unwrap_or(0);
            let held = u64::from(picture.width) * u64::from(picture.height);
            message::host_limit(kind, asked.max(held))
        };
        let message = message::read_frame(&mut stream, limit).and_then(|frame| {
            let bytes = frame.payload.len();
            Ok((frame.read_from_host()?, bytes))
        });
        let (message, bytes) = match message {
            Ok(message) => message,
            Err(why) => return Over::Lost(why),
        };
        match message {
            FromHost::Picture(payload) => {
                // Said before the work of reading it, which the next picture need not wait
                // for.
                match message::picture_number(&payload) {
                    Ok(number) => take(number, shared),
                    Err(why) => return Over::Lost(why),
                }
                let allowed = |view: Viewport| shared.lock().asked.contains(&view);
                match message::read_picture(&payload, &mut picture, allowed) {
                    Ok(painted) => show(&painted, &picture, shared),
                    Err(why) => return Over::Lost(why),
                }
                *shown = true;
            }
            FromHost::Pointing(pointing) => {
                let mut state = shared.lock();
                state.pointing = pointing;
                shared.tell(state);
            }
            FromHost::Ime(ime) => {
                let mut state = shared.lock();
                state.ime = ime;
                shared.tell(state);
            }
            FromHost::Ended(why) => return Over::Said(why),
            request => {
                let mut state = shared.lock();
                while state.request_bytes > WAITING_LIMIT && !state.over {
                    state = shared.wait(state);
                }
                state.request_bytes += bytes.max(64);
                state.requests.push_back((number, request));
                shared.tell(state);
            }
        }
    }
}

/// Ask for the picture after `number`, now or once what is waiting has been drawn.
fn take(number: u32, shared: &Shared) {
    let mut state = shared.lock();
    if state.patches.is_empty() {
        shared.send_message(&mut state, &FromViewer::Taken(number));
    } else {
        state.owed = Some(number);
    }
}

/// Leave what `painted` changed in `picture` for the main thread.
fn show(painted: &Painted, picture: &RgbaImage, shared: &Shared) {
    let patches: Vec<Patch> = match &painted.parts {
        None => vec![Patch::Whole(picture.clone(), painted.scale)],
        Some(parts) => (parts.iter())
            .map(|&part| Patch::Part(part, pixels_of(picture, part)))
            .collect(),
    };
    let mut state = shared.lock();
    if painted.parts.is_none() {
        state.patches.clear();
        let view = Viewport {
            width: picture.width,
            height: picture.height,
            scale_factor: painted.scale,
        };
        // Earlier sizes are not drawn any more.
        while state.asked.front().is_some_and(|asked| *asked != view) {
            state.asked.pop_front();
        }
    }
    state.patches.extend(patches);
    state.status = Status::Connected;
    state.pictures += 1;
    shared.tell(state);
}

fn pixels_of(picture: &RgbaImage, part: ImageRect) -> Vec<u8> {
    let row = part.width as usize * 4;
    let mut pixels = Vec::with_capacity(row * part.height as usize);
    for y in part.y..part.y + part.height {
        let start = (y as usize * picture.width as usize + part.x as usize) * 4;
        pixels.extend_from_slice(&picture.pixels[start..start + row]);
    }
    pixels
}
