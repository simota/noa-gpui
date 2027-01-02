//! The host: an app's screen without a window, shown to whoever connects.
//!
//! Everything of the screen happens on the thread that called [`Host::run`]. Each
//! connection has a thread that reads and one that writes, so that the screen never waits
//! on a line; the one exception is a paste, which needs the viewer's clipboard to go on
//! ([`RemoteClipboard`]).

use std::io::{self, Write as _};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use noa_gpui_core::clipboard::Clipboard;
use noa_gpui_core::recording::Step;
use noa_gpui_core::{Event, ImeContext};
use noa_gpui_render_wgpu::{RgbaImage, Viewport};
use noa_gpui_scene::{Color, DrawCommand};
use noa_gpui_text::TextStore;

use crate::app::FrameReport;
use crate::files::FileTransferResult;
use crate::frame::{self, Steps};
use crate::headless::Headless;
use crate::screen::{AlertResult, FileDialogResult, Screen};
use crate::stylesheet::StyleSheetWatcher;
use crate::wake::Waker;

use super::ServeError;
use super::mailbox::Mailbox;
use super::message::{
    self, Broken, CONTENT_LIMIT, Ended, Frame, FromHost, FromViewer, Pointing, View,
};

/// Seconds between the frames of an animation.
const FRAME: f64 = 1.0 / 60.0;
/// The most seconds of a pause between two inputs that are played frame by frame.
const LONGEST_CATCH_UP: f64 = 1.0;
/// Seconds between moves or wheel steps that belong together: nothing has to come to rest
/// between them.
const RUN: f64 = 0.05;

/// All that a picture depends on, but for the pixels of images.
#[derive(PartialEq)]
struct Drawn {
    commands: Vec<DrawCommand>,
    texts: u64,
    background: Color,
    viewport: Viewport,
}
/// How long a connection may take to say what it is.
const GREETING_TIME: Duration = Duration::from_secs(10);
/// How many connections may be about to say what they are.
const GREETINGS: usize = 16;
/// How long a paste waits for the viewer's clipboard.
const CLIPBOARD_TIME: Duration = Duration::from_secs(2);
/// How long a connection that ends may take to hear why.
const GOODBYE_TIME: Duration = Duration::from_secs(2);
/// Input waiting for the app, in bytes, before its sender has to wait.
const WAITING_LIMIT: usize = 4 << 20;
/// What may wait for a viewer that does not read before it is given up.
const UNREAD_LIMIT: usize = 4 * CONTENT_LIMIT;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Arrival {
    /// A connection said what it is and how it shows the app.
    Joined(Box<Joined>),
    /// Read by the loop: input belongs to one thread.
    Message(u64, Frame),
    Left(u64, Broken),
    /// No connection can come any more.
    NoListener(io::Error),
}

struct Joined {
    id: u64,
    stream: UnixStream,
    view: View,
    files_awaited: Arc<AtomicUsize>,
}

/// The screen's clipboard is the viewer's.
#[derive(Default)]
struct ClipboardLine {
    state: Mutex<ClipboardState>,
    changed: Condvar,
}

#[derive(Default)]
struct ClipboardState {
    viewer: Option<(u64, Outgoing)>,
    question: u32,
    /// The question is open.
    asking: bool,
    answer: Option<String>,
}

impl ClipboardLine {
    fn is_asking(&self, viewer: u64) -> bool {
        let state = lock(&self.state);
        state.asking && state.viewer.as_ref().is_some_and(|(id, _)| *id == viewer)
    }

    fn answer(&self, viewer: u64, question: u32, text: Option<String>) {
        let mut state = lock(&self.state);
        let current = state.viewer.as_ref().is_some_and(|(id, _)| *id == viewer);
        if current && state.asking && state.question == question {
            state.asking = false;
            state.answer = text;
            self.changed.notify_all();
        }
    }

    /// `viewer` is gone: nothing waits for it any longer.
    fn leave(&self, viewer: u64) {
        let mut state = lock(&self.state);
        if state.viewer.as_ref().is_some_and(|(id, _)| *id == viewer) {
            state.viewer = None;
            state.asking = false;
            self.changed.notify_all();
        }
    }
}

struct RemoteClipboard(Arc<ClipboardLine>);

impl Clipboard for RemoteClipboard {
    fn read_text(&mut self) -> Option<String> {
        let mut state = lock(&self.0.state);
        state.question = state.question.wrapping_add(1);
        let question = FromHost::ReadClipboard(state.question);
        state.viewer.as_ref()?.1.send(&question);
        state.asking = true;
        state.answer = None;
        let (mut state, _) = (self.0.changed)
            .wait_timeout_while(state, CLIPBOARD_TIME, |state| state.asking)
            .unwrap_or_else(PoisonError::into_inner);
        if std::mem::take(&mut state.asking) {
            log::warn!("the viewer's clipboard did not arrive within {CLIPBOARD_TIME:?}");
        }
        state.answer.take()
    }

    fn write_text(&mut self, text: &str) {
        if text.len() > CONTENT_LIMIT {
            log::warn!("not copied: more than {CONTENT_LIMIT} bytes");
            return;
        }
        match &lock(&self.0.state).viewer {
            Some((_, outgoing)) => {
                outgoing.send(&FromHost::WriteClipboard(text.to_owned()));
            }
            None => log::info!("not copied: no viewer is connected"),
        }
    }
}

/// Messages on their way to a viewer, written by a thread of their own.
#[derive(Clone)]
struct Outgoing {
    queue: mpsc::Sender<Vec<u8>>,
    unread: Arc<AtomicUsize>,
    stream: Arc<UnixStream>,
}

impl Outgoing {
    /// Ends the writing side once every sender is gone and everything was written, and
    /// then hangs up; `done` closes at that moment.
    fn start(stream: UnixStream) -> io::Result<(Self, mpsc::Receiver<()>)> {
        let (queue, messages) = mpsc::channel::<Vec<u8>>();
        let (finished, done) = mpsc::channel();
        let stream = Arc::new(stream);
        let unread = Arc::new(AtomicUsize::new(0));
        let writer = (stream.clone(), unread.clone());
        std::thread::Builder::new()
            .name("noa-gpui to viewer".into())
            .spawn(move || {
                let _finished = finished;
                let (stream, unread) = writer;
                for bytes in messages {
                    if (&*stream).write_all(&bytes).is_err() {
                        break;
                    }
                    unread.fetch_sub(bytes.len(), Ordering::Relaxed);
                }
                hang_up(&stream);
            })?;
        let outgoing = Self {
            queue,
            unread,
            stream,
        };
        Ok((outgoing, done))
    }

    /// Returns `false` for a message that is too long for the viewer to take.
    fn send(&self, message: &FromHost) -> bool {
        let bytes = message.write();
        if bytes.len() - 5 > message::host_limit(bytes[0], 0) {
            return false;
        }
        self.send_bytes(bytes);
        true
    }

    fn send_bytes(&self, bytes: Vec<u8>) {
        let len = bytes.len();
        if self.unread.fetch_add(len, Ordering::Relaxed) + len > UNREAD_LIMIT {
            log::warn!("the viewer does not read what it is sent: hanging up");
            hang_up(&self.stream);
        }
        // Fails only once the connection is gone, which its reader reports.
        let _ = self.queue.send(bytes);
    }
}

fn hang_up(stream: &UnixStream) {
    // Fails when the other side hung up before.
    let _ = stream.shutdown(Shutdown::Both);
}

/// The one viewer the app is shown to.
struct Viewer {
    id: u64,
    outgoing: Outgoing,
    done: mpsc::Receiver<()>,
    view: View,
    /// The picture on its way, if one is.
    on_the_way: Option<u32>,
    pictures: u32,
    /// The last picture sent and its scale: what the viewer holds once it has arrived.
    sent: Option<(RgbaImage, f32)>,
    pointing: Option<Pointing>,
    ime: Option<ImeContext>,
    /// How many answers may still arrive: the thread that reads takes no contents that
    /// nobody asked for.
    files_awaited: Arc<AtomicUsize>,
    /// How many files and alerts the screen waits for.
    files: usize,
    alerts: usize,
    /// What the clock of inputs is ahead of its own, from its first input on.
    clock: Option<f64>,
}

/// A connection that was told why it ends, until it has heard it.
struct Leaving {
    done: mpsc::Receiver<()>,
    outgoing: Arc<UnixStream>,
    until: Instant,
}

/// What the screen asked for that no window here can give, each named once in the log.
#[derive(Default)]
struct Missing(Vec<&'static str>);

impl Missing {
    fn log(&mut self, what: &'static str) {
        if !self.0.contains(&what) {
            self.0.push(what);
            log::warn!("not shown on another machine: {what}");
        }
    }
}

/// What [`super::ServeOptions`] and the app's own options come to here.
pub struct Settings {
    pub title: String,
    pub lease: Duration,
    pub stylesheet: Option<StyleSheetWatcher>,
}

pub struct Host {
    screen: Box<dyn Screen>,
    headless: Headless,
    backend: String,
    text: TextStore,
    waker: Waker,
    settings: Settings,
    /// When the tree's clock stood at zero; earlier where the clock skipped ahead
    /// ([`Host::catch_up`]).
    started: Instant,
    /// The time the tree was told last.
    clock: f64,
    mailbox: Arc<Mailbox<Arrival>>,
    clipboard: Arc<ClipboardLine>,
    viewer: Option<Viewer>,
    leaving: Vec<Leaving>,
    /// When the last viewer left, or the app started.
    alone_since: Instant,
    appearance: Option<noa_gpui_core::Appearance>,
    /// The last input on the clock of inputs, which goes on from viewer to viewer, and
    /// on the tree's.
    last_input: (f64, f64),
    /// The last frame on the tree's clock.
    last_frame: f64,
    /// What the last picture was drawn from.
    drawn: Option<Drawn>,
    /// Something changed since the last picture.
    stale: bool,
    missing: Missing,
}

impl Host {
    /// `waker` is the one `screen` was given.
    pub fn new(
        mut screen: Box<dyn Screen>,
        headless: Headless,
        text: TextStore,
        waker: Waker,
        settings: Settings,
    ) -> Self {
        let clipboard = Arc::new(ClipboardLine::default());
        let tree = screen.tree_mut();
        tree.set_clipboard(Box::new(RemoteClipboard(clipboard.clone())));
        let started = Instant::now();
        Self {
            screen,
            backend: headless.backend_name(),
            headless,
            text,
            waker,
            settings,
            started,
            clock: 0.0,
            mailbox: Arc::new(Mailbox::new(WAITING_LIMIT)),
            clipboard,
            viewer: None,
            leaving: Vec::new(),
            alone_since: started,
            appearance: None,
            last_input: (0.0, 0.0),
            last_frame: f64::NEG_INFINITY,
            drawn: None,
            stale: false,
            missing: Missing::default(),
        }
    }

    /// Show the screen to whoever connects to `listener` until it wants to close or its
    /// lease is over. Gives the screen back as it ended.
    pub fn run(mut self, listener: UnixListener) -> (Box<dyn Screen>, Result<(), ServeError>) {
        let accepting = match Accepting::start(listener, &self.mailbox, &self.clipboard) {
            Ok(accepting) => accepting,
            Err(e) => return (self.screen, Err(ServeError::Socket(e))),
        };
        let bell = self.mailbox.clone();
        self.waker.connect_call(move || bell.ring());
        self.apply_stylesheet();
        if self.screen.status_menu().is_some() {
            self.missing.log("the status item");
        }
        #[cfg(target_os = "macos")]
        if !self.screen.app_menus().is_empty() {
            self.missing.log("the system menu bar");
        }
        let ended = self.serve();
        drop(accepting);
        self.mailbox.close();
        if let Some(viewer) = self.viewer.take() {
            self.dismiss(viewer, Some(Ended::Closed));
        }
        for leaving in std::mem::take(&mut self.leaving) {
            let left = leaving.until.saturating_duration_since(Instant::now());
            // Disconnects when everything was written.
            let _ = leaving.done.recv_timeout(left);
            hang_up(&leaving.outgoing);
        }
        (self.screen, ended)
    }

    fn serve(&mut self) -> Result<(), ServeError> {
        loop {
            for arrival in self.mailbox.take(self.deadline()) {
                self.take_in(arrival)?;
            }
            self.leaving.retain(|leaving| {
                let over = leaving.done.try_recv() == Err(mpsc::TryRecvError::Disconnected)
                    || leaving.until <= Instant::now();
                if over {
                    hang_up(&leaving.outgoing);
                }
                !over
            });
            let woken = self.waker.take();
            if woken {
                self.apply_stylesheet();
                self.set_now(self.now());
                self.screen.woken(&mut self.text);
            }
            self.pass_requests_on();
            if self.frame_is_due(woken) {
                self.frame(self.now());
                self.pass_requests_on();
            }
            self.send_picture();
            if self.screen.wants_close() {
                return Ok(());
            }
            if self.viewer.is_none() && self.alone_since.elapsed() >= self.settings.lease {
                log::info!("nobody was connected for {:?}: ending", self.settings.lease);
                return Ok(());
            }
        }
    }

    /// Seconds on the tree's clock, which never runs backwards.
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64().max(self.clock)
    }

    fn set_now(&mut self, now: f64) {
        self.clock = now;
        self.screen.tree_mut().set_now(now);
        let ahead = now - self.started.elapsed().as_secs_f64();
        // Fails for a clock that is not ahead.
        if let Ok(ahead) = Duration::try_from_secs_f64(ahead)
            && let Some(started) = self.started.checked_sub(ahead)
        {
            self.started = started;
        }
    }

    /// When there is something to do although nothing arrives.
    fn deadline(&self) -> Option<Instant> {
        let at = |seconds: f64| {
            let seconds = Duration::try_from_secs_f64(seconds.max(0.0)).ok()?;
            self.started.checked_add(seconds)
        };
        let goodbye = self.leaving.iter().map(|leaving| leaving.until).min();
        let next = if self.viewer.is_some() {
            self.next_frame().and_then(at)
        } else {
            self.alone_since.checked_add(self.settings.lease)
        };
        goodbye.into_iter().chain(next).min()
    }

    /// When the next animation frame or timer is due, on the tree's clock.
    fn next_frame(&self) -> Option<f64> {
        let soonest = self.last_frame + FRAME;
        if self.screen.tree().wants_animation_frame() || self.screen.continuous() {
            return Some(soonest);
        }
        self.screen.tree().next_timer().map(|t| t.max(soonest))
    }

    fn take_in(&mut self, arrival: Arrival) -> Result<(), ServeError> {
        match arrival {
            Arrival::Joined(joined) => self.join(*joined),
            Arrival::Message(id, message) => {
                if self.viewer.as_ref().is_some_and(|viewer| viewer.id == id) {
                    match message.read_from_viewer() {
                        Ok(message) => self.take_message(message),
                        Err(why) => self.refuse_this(why.to_string()),
                    }
                }
            }
            Arrival::Left(id, why) => {
                let Some(viewer) = self.viewer.take_if(|viewer| viewer.id == id) else {
                    return Ok(());
                };
                match why {
                    Broken::Line(e) => {
                        log::info!("the viewer's connection ended: {e}");
                        self.dismiss(viewer, None);
                    }
                    Broken::Peer(reason) => self.refuse(viewer, reason),
                }
            }
            Arrival::NoListener(e) => return Err(ServeError::Socket(e)),
        }
        Ok(())
    }

    fn join(&mut self, joined: Joined) {
        let Joined {
            id,
            stream,
            view,
            files_awaited,
        } = joined;
        let (outgoing, done) = match Outgoing::start(stream) {
            Ok(started) => started,
            Err(e) => {
                log::error!("no thread for a viewer: {e}");
                return;
            }
        };
        if let Some(old) = self.viewer.take() {
            log::info!("a newer viewer takes the place of the one connected");
            self.dismiss(old, Some(Ended::Replaced));
        }
        log::info!("a viewer is connected");
        if !self.settings.title.is_empty() {
            outgoing.send(&FromHost::Title(self.settings.title.clone()));
        }
        lock(&self.clipboard.state).viewer = Some((id, outgoing.clone()));
        self.viewer = Some(Viewer {
            id,
            outgoing,
            done,
            view,
            on_the_way: None,
            pictures: 0,
            sent: None,
            pointing: None,
            ime: None,
            files_awaited,
            files: 0,
            alerts: 0,
            clock: None,
        });
        self.show_as(view);
    }

    /// End with `viewer`, telling it why where it can still hear it. What it was in the
    /// middle of ends too.
    fn dismiss(&mut self, viewer: Viewer, why: Option<Ended>) {
        let Viewer {
            id,
            outgoing,
            done,
            files,
            alerts,
            ..
        } = viewer;
        self.clipboard.leave(id);
        let stream = outgoing.stream.clone();
        match why {
            Some(why) => {
                outgoing.send(&FromHost::Ended(why));
                self.leaving.push(Leaving {
                    done,
                    outgoing: stream,
                    until: Instant::now() + GOODBYE_TIME,
                });
            }
            None => hang_up(&stream),
        }
        // The writer ends with its last sender.
        drop(outgoing);
        self.alone_since = Instant::now();

        self.set_now(self.now());
        let tree = self.screen.tree_mut();
        tree.cancel_input(&mut self.text);
        for message in tree.take_messages() {
            self.screen.handle(message, &mut self.text);
        }
        self.screen.after_input();
        for _ in 0..files {
            let result = FileTransferResult::Cancelled;
            self.screen.file_transfer_finished(result, &mut self.text);
        }
        for _ in 0..alerts {
            let result = AlertResult::Cancelled;
            self.screen.alert_finished(result, &mut self.text);
        }
    }

    fn refuse(&mut self, viewer: Viewer, reason: String) {
        log::warn!("the viewer's connection is ended: {reason}");
        self.dismiss(viewer, Some(Ended::Refused(reason)));
    }

    fn refuse_this(&mut self, reason: String) {
        if let Some(viewer) = self.viewer.take() {
            self.refuse(viewer, reason);
        }
    }

    /// Show the app at the size, scale and appearance of `view`.
    fn show_as(&mut self, view: View) {
        let most = self.headless.largest_side();
        if view.viewport.width.max(view.viewport.height) > most {
            return self.refuse_this(format!("the host draws at most {most} pixels a side"));
        }
        if let Some(viewer) = &mut self.viewer {
            if viewer.view.viewport != view.viewport {
                // Laid out again before the next input, and drawn even if it looks the same.
                self.last_frame = f64::NEG_INFINITY;
            }
            viewer.view = view;
        }
        if self.appearance != Some(view.appearance) {
            self.appearance = Some(view.appearance);
            self.screen.set_system_appearance(view.appearance);
        }
        self.stale = true;
    }

    fn take_message(&mut self, message: FromViewer) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        match message {
            FromViewer::View(view) => self.show_as(view),
            FromViewer::Input(step) => self.input(step),
            FromViewer::Taken(number) => {
                if viewer.on_the_way != Some(number) {
                    self.refuse_this(format!("picture {number} was not on its way"));
                    return;
                }
                viewer.on_the_way = None;
            }
            // Its reader answered the question already.
            FromViewer::Clipboard(..) => {}
            FromViewer::File(result) => {
                viewer.files = viewer.files.saturating_sub(1);
                self.screen.file_transfer_finished(result, &mut self.text);
                self.stale = true;
            }
            FromViewer::Alert(result) => {
                if viewer.alerts == 0 {
                    self.refuse_this("an answer to an alert that was not shown".into());
                    return;
                }
                viewer.alerts -= 1;
                self.screen.alert_finished(result, &mut self.text);
                self.stale = true;
            }
        }
    }

    /// Dispatch one input as a window would: to the layout made from the one before, and
    /// with the time between the two that there was on the viewer.
    fn input(&mut self, step: Step) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        // Another viewer's clock has another origin: its first input comes long after the
        // last one of the viewer before.
        let view = viewer.view;
        let first = viewer.clock.is_none();
        let (before, before_here) = self.last_input;
        let ahead = *viewer.clock.get_or_insert(before + 60.0 - step.at);
        let at = (step.at + ahead).max(before);

        // A run of moves or of wheel steps needs no layout in between.
        let follows = matches!(
            step.event,
            Event::PointerMove { .. } | Event::Wheel { .. } | Event::ModifiersChanged(_)
        );
        let now = if first || (follows && at - before < RUN) {
            self.now()
        } else {
            self.catch_up(before_here + (at - before))
        };
        self.last_input = (at, now);
        if !follows && self.layout_is_old(view.viewport.logical_size()) {
            self.frame(now);
        }
        self.set_now(now);
        let tree = self.screen.tree_mut();
        tree.set_input_time(Some(at));
        tree.set_multi_click(view.multi_click.0, view.multi_click.1);
        self.screen.dispatch(step.event, &mut self.text);
        // Asked for while the button is down; there is no window to move.
        if !self.screen.take_window_drags().is_empty() {
            self.missing
                .log("a window moved or resized by what it draws");
        }
    }

    /// Play the frames that a window would have drawn until `until`, when the next input
    /// came, and return the time for it. Inputs arrive closer together than they were
    /// made, or wait here while a picture is drawn; without this, one would find what the
    /// one before it started still on its way. The clock skips ahead for it, only as long
    /// as something moves.
    fn catch_up(&mut self, until: f64) -> f64 {
        // Of a longer pause only the end matters: what moves comes to rest before.
        let until = until.min(self.now() + LONGEST_CATCH_UP);
        let from = until - LONGEST_CATCH_UP;
        while self.clock < until {
            let tree = self.screen.tree();
            let next = if tree.wants_animation_frame() {
                self.clock + FRAME
            } else {
                match tree.next_timer() {
                    Some(due) if due < until => due.max(self.clock + FRAME),
                    // Nothing to see: whatever time it is will do.
                    _ => return self.now(),
                }
            };
            self.frame(next.max(from).min(until));
        }
        self.clock
    }

    /// Whether something changed since the last frame. What moves wants an update all the
    /// time; it gets one each frame's time.
    fn layout_is_old(&self, size: noa_gpui_scene::Size) -> bool {
        let tree = self.screen.tree();
        tree.needs_update(size) || (self.screen.needs_update(size) && !tree.wants_animation_frame())
    }

    fn frame_is_due(&self, woken: bool) -> bool {
        let Some(viewer) = &self.viewer else {
            return false;
        };
        woken
            || self.layout_is_old(viewer.view.viewport.logical_size())
            || self.last_frame == f64::NEG_INFINITY
            || self.next_frame().is_some_and(|due| due <= self.now())
    }

    /// Bring the screen up to date for the time `now`, as a window does before it draws.
    fn frame(&mut self, now: f64) {
        let Some(viewer) = &self.viewer else {
            return;
        };
        let viewport = viewer.view.viewport;
        self.last_frame = now;
        self.set_now(now);
        let steps = Steps {
            main: true,
            animate: true,
        };
        let mut images = self.headless.images(viewport);
        let screen = self.screen.as_mut();
        let images = frame::begin(screen, &mut images, &mut self.text, || now, steps);
        let changed = screen.prepare(viewport.logical_size(), &mut self.text);
        self.stale |= changed || images || screen.continuous();
        if images {
            // The commands only name them.
            self.drawn = None;
        }
        self.send_pointing(changed);
    }

    /// Tell the viewer what it must answer its own window before the next round trip.
    fn send_pointing(&mut self, changed: bool) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        let pointing = Pointing {
            cursor: self.screen.tree().cursor(),
            text_input_area: self.screen.text_input_area(),
        };
        if viewer.pointing != Some(pointing) {
            viewer.pointing = Some(pointing);
            viewer.outgoing.send(&FromHost::Pointing(pointing));
        }
        if !changed && viewer.ime.is_some() == pointing.text_input_area.is_some() {
            return;
        }
        let ime = (pointing.text_input_area).and_then(|_| self.screen.ime_context(&self.text));
        if viewer.ime != ime {
            viewer.ime.clone_from(&ime);
            if !viewer.outgoing.send(&FromHost::Ime(ime)) {
                // A selection of more than a message takes: the caret is still told.
                viewer.outgoing.send(&FromHost::Ime(None));
            }
        }
    }

    /// Draw the newest state and send what changed, unless a picture is on its way.
    fn send_picture(&mut self) {
        // The pointer's shape follows a move that changed nothing else.
        self.send_pointing(false);
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if !self.stale || viewer.on_the_way.is_some() {
            return;
        }
        self.stale = false;
        let viewport = viewer.view.viewport;
        // Widgets that wait for an animation paint the same again and again.
        let drawn = Drawn {
            commands: self.screen.display_list().commands().to_vec(),
            texts: self.text.layouts().revision(),
            background: self.screen.background(),
            viewport,
        };
        if viewer.sent.is_some() && self.drawn.as_ref() == Some(&drawn) {
            return;
        }
        self.drawn = Some(drawn);
        let drawing = Instant::now();
        let picture = match self
            .headless
            .draw(self.screen.as_ref(), &mut self.text, viewport)
        {
            Ok(picture) => picture,
            Err(e) => {
                log::error!("{e}");
                self.drawn = None;
                return;
            }
        };
        let cpu = drawing.elapsed();
        let scale = viewport.scale_factor;
        let last = (viewer.sent.as_mut()).filter(|(_, sent_at)| *sent_at == scale);
        let number = viewer.pictures.wrapping_add(1);
        let changes = message::write_picture(number, last.map(|(p, _)| p), &picture, scale);
        if let Some(bytes) = changes {
            viewer.pictures = number;
            viewer.on_the_way = Some(number);
            viewer.outgoing.send_bytes(bytes);
            viewer.sent = Some((picture, scale));
        }
        self.screen.frame_presented(&FrameReport {
            backend: &self.backend,
            viewport,
            stats: self.headless.stats(),
            cpu,
        });
    }

    /// Hand what the screen asks of the system to the viewer's, and say which of it
    /// nobody can give.
    fn pass_requests_on(&mut self) {
        for transfer in self.screen.take_file_transfers() {
            let too_long = matches!(&transfer, crate::FileTransfer::Save { contents, .. }
                if contents.len() > CONTENT_LIMIT);
            let result = match &mut self.viewer {
                None => FileTransferResult::Cancelled,
                Some(_) if too_long => {
                    FileTransferResult::Failed(format!("more than {} MiB", CONTENT_LIMIT >> 20))
                }
                Some(viewer) => {
                    // Counted first: the answer may be faster than this thread.
                    viewer.files_awaited.fetch_add(1, Ordering::AcqRel);
                    if viewer.outgoing.send(&FromHost::File(transfer)) {
                        viewer.files += 1;
                        continue;
                    }
                    viewer.files_awaited.fetch_sub(1, Ordering::AcqRel);
                    FileTransferResult::Failed("too much to send".into())
                }
            };
            self.screen.file_transfer_finished(result, &mut self.text);
            self.ask_again();
        }
        for alert in self.screen.take_alerts() {
            if let Some(viewer) = &mut self.viewer
                && viewer.outgoing.send(&FromHost::Alert(alert))
            {
                viewer.alerts += 1;
                continue;
            }
            let result = AlertResult::Cancelled;
            self.screen.alert_finished(result, &mut self.text);
            self.ask_again();
        }
        for _ in self.screen.take_file_dialogs() {
            self.missing.log("an open or save panel for paths");
            let result = FileDialogResult::Cancelled;
            self.screen.file_dialog_finished(result, &mut self.text);
            self.ask_again();
        }
        if !self.screen.take_window_requests().is_empty() {
            self.missing.log("another window");
        }
        if self.screen.take_main_window_visibility().is_some() {
            self.missing.log("hiding and showing the window");
        }
    }

    /// An answer given on the spot may have changed the screen or made it ask for more.
    fn ask_again(&self) {
        self.mailbox.ring();
    }

    fn apply_stylesheet(&mut self) {
        let Some(watcher) = &self.settings.stylesheet else {
            return;
        };
        crate::stylesheet::apply(watcher, self.screen.as_mut());
    }
}

/// The thread that takes connections, until this is dropped.
struct Accepting {
    over: Arc<AtomicBool>,
    listener: UnixListener,
}

impl Accepting {
    fn start(
        listener: UnixListener,
        mailbox: &Arc<Mailbox<Arrival>>,
        clipboard: &Arc<ClipboardLine>,
    ) -> io::Result<Self> {
        listener.set_nonblocking(false)?;
        let over = Arc::new(AtomicBool::new(false));
        let this = Self {
            over: over.clone(),
            listener: listener.try_clone()?,
        };
        let (mailbox, clipboard) = (mailbox.clone(), clipboard.clone());
        std::thread::Builder::new()
            .name("noa-gpui listener".into())
            .spawn(move || accept(&listener, &over, &mailbox, &clipboard))?;
        Ok(this)
    }
}

impl Drop for Accepting {
    /// `accept` does not look at the flag while it waits: wake it.
    fn drop(&mut self) {
        self.over.store(true, Ordering::Release);
        let socket = self.listener.try_clone().map(std::os::fd::OwnedFd::from);
        if let Ok(socket) = socket.map(UnixStream::from) {
            // Enough on Linux.
            let _ = socket.shutdown(Shutdown::Both);
        }
        // macOS wakes for a connection only. Without a path to connect to, the thread
        // ends with the process.
        if let Ok(address) = self.listener.local_addr()
            && let Some(path) = address.as_pathname()
        {
            drop(UnixStream::connect(path));
        }
    }
}

fn accept(
    listener: &UnixListener,
    over: &AtomicBool,
    mailbox: &Arc<Mailbox<Arrival>>,
    clipboard: &Arc<ClipboardLine>,
) {
    let greeting = Arc::new(AtomicUsize::new(0));
    let mut failures = 0;
    for id in 0.. {
        let accepted = listener.accept();
        if over.load(Ordering::Acquire) {
            return;
        }
        let stream = match accepted {
            Ok((stream, _)) => stream,
            // Out of files, or a connection that was gone again: others may work.
            Err(e) if failures < 20 => {
                failures += 1;
                log::warn!("a connection could not be taken: {e}");
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => {
                mailbox.push(Arrival::NoListener(e), 0);
                return;
            }
        };
        failures = 0;
        if greeting.fetch_add(1, Ordering::AcqRel) >= GREETINGS {
            greeting.fetch_sub(1, Ordering::AcqRel);
            log::warn!("a connection was turned away: too many say nothing");
            continue;
        }
        let (mailbox, clipboard) = (mailbox.clone(), clipboard.clone());
        let greeted = greeting.clone();
        let reader = std::thread::Builder::new()
            .name("noa-gpui from viewer".into())
            .spawn(move || {
                let joined = greet(id, &stream);
                greeted.fetch_sub(1, Ordering::AcqRel);
                match joined {
                    Ok(joined) => {
                        let files = joined.files_awaited.clone();
                        if mailbox.push(Arrival::Joined(Box::new(joined)), 0) {
                            read(id, &stream, &files, &mailbox, &clipboard);
                        }
                    }
                    Err(why) => {
                        log::warn!("a connection was not taken: {why}");
                        if let Broken::Peer(reason) = why {
                            let refused = FromHost::Ended(Ended::Refused(reason)).write();
                            let _ = (&stream).write_all(&refused);
                        }
                        hang_up(&stream);
                    }
                }
            });
        if let Err(e) = reader {
            greeting.fetch_sub(1, Ordering::AcqRel);
            log::error!("no thread for a connection: {e}");
        }
    }
}

/// Learn what connected and how it shows the app.
fn greet(id: u64, mut stream: &UnixStream) -> Result<Joined, Broken> {
    stream.set_nonblocking(false).map_err(Broken::Line)?;
    let time = Some(GREETING_TIME);
    stream.set_read_timeout(time).map_err(Broken::Line)?;
    stream.set_write_timeout(time).map_err(Broken::Line)?;
    (stream.write_all(&message::greeting(message::VERSION))).map_err(Broken::Line)?;
    message::read_greeting(&mut stream)?;
    let first = message::read_frame(&mut stream, message::viewer_limit)?;
    let FromViewer::View(view) = first.read_from_viewer()? else {
        return Err(Broken::Peer(
            "the first message does not say how large to draw".into(),
        ));
    };
    stream.set_read_timeout(None).map_err(Broken::Line)?;
    stream.set_write_timeout(None).map_err(Broken::Line)?;
    Ok(Joined {
        id,
        stream: stream.try_clone().map_err(Broken::Line)?,
        view,
        files_awaited: Arc::default(),
    })
}

/// Hand on what the viewer sends until it stops or sends something wrong.
fn read(
    id: u64,
    stream: &UnixStream,
    files: &AtomicUsize,
    mailbox: &Mailbox<Arrival>,
    clipboard: &ClipboardLine,
) {
    let why = loop {
        match read_one(id, stream, files, clipboard) {
            Ok(None) => {}
            Ok(Some(message)) => {
                let bytes = message.payload.len();
                if !mailbox.push(Arrival::Message(id, message), bytes) {
                    return;
                }
            }
            Err(why) => break why,
        }
    };
    // First: the loop may be waiting for this viewer's clipboard.
    clipboard.leave(id);
    mailbox.push(Arrival::Left(id, why), 0);
}

/// The next message, if it is one for the loop.
fn read_one(
    id: u64,
    mut stream: &UnixStream,
    files: &AtomicUsize,
    clipboard: &ClipboardLine,
) -> Result<Option<Frame>, Broken> {
    let wanted = |kind| match kind {
        // An answer that comes after its question was given up is no mistake.
        message::CLIPBOARD_ANSWER => clipboard.is_asking(id),
        _ => true,
    };
    let Some(frame) = message::read_frame_if(&mut stream, message::viewer_limit, wanted)? else {
        return Ok(None);
    };
    if frame.kind == message::CLIPBOARD_ANSWER {
        if let FromViewer::Clipboard(question, text) = frame.read_from_viewer()? {
            clipboard.answer(id, question, text);
        }
        return Ok(None);
    }
    if frame.kind == message::FILE_ANSWER {
        // Only this thread takes from the number.
        if files.load(Ordering::Acquire) == 0 {
            return Err(Broken::Peer("a file that was not asked for".into()));
        }
        files.fetch_sub(1, Ordering::AcqRel);
    }
    Ok(Some(frame))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_window_would_show_is_missed_once_in_the_log() {
        let mut missing = Missing::default();
        missing.log("another window");
        missing.log("another window");
        assert_eq!(missing.0, ["another window"]);
    }
}
