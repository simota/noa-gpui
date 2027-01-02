//! Measures an app shown on another machine: both sides in this process, over a line with
//! a set round trip and rate. Run it through `scripts/measure-remote.sh`.
//!
//! ```text
//! remote_bench [typing] [click] [scroll] [rest] [--rtt=MS] [--mbps=N] [--tries=N]
//!              [--wheel=POINTS]
//! ```
//!
//! `--wheel` is how far each of the 60 wheel events a second scrolls.
//!
//! The times are from the input on the viewer to the picture that answers it: once as it
//! has arrived and is decoded, and once as the viewer has drawn it. Both sides draw
//! without a window, reading the picture back, which for the viewer takes longer than
//! showing it but leaves out the wait for the display. Without a GPU, drawing in software
//! takes most of the time: "without" is the time less what drawing took.

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn main() {
    bench::main();
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn main() {
    eprintln!("remote displays need unix sockets");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod bench {
    use std::io::{Read as _, Write as _};
    use std::net::Shutdown;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    use noa_gpui_platform::noa_gpui_core::style::AlignItems;
    use noa_gpui_platform::noa_gpui_core::widgets::{
        Button, ButtonClicked, Container, Label, TableColumn, TableView, TextField,
    };
    use noa_gpui_platform::noa_gpui_core::{Event, Message, PointerButton, Role, UiTree, WidgetId};
    use noa_gpui_platform::noa_gpui_scene::Point;
    use noa_gpui_platform::noa_gpui_text::TextStore;
    use noa_gpui_platform::{
        FrameReport, Headless, RemoteLabels, RemoteScreen, Screen, ServeOptions, Waker,
    };

    const SIZE: (u32, u32) = (1280, 860);
    const SCALE: f32 = 2.0;
    const PATIENCE: Duration = Duration::from_secs(20);
    /// How long a host outlives its viewer.
    const LEASE: Duration = Duration::from_secs(1);

    struct Options {
        what: Vec<String>,
        rtt: Duration,
        mbps: f64,
        tries: usize,
        wheel: f32,
    }

    pub fn main() {
        let mut options = Options {
            what: Vec::new(),
            rtt: Duration::from_millis(30),
            mbps: 20.0,
            tries: 200,
            wheel: 24.0,
        };
        for arg in std::env::args().skip(1) {
            let number = |value: &str| -> f64 { value.parse().expect("a number") };
            match arg.split_once('=') {
                Some(("--rtt", ms)) => options.rtt = Duration::from_secs_f64(number(ms) / 1e3),
                Some(("--mbps", rate)) => options.mbps = number(rate),
                Some(("--tries", tries)) => options.tries = number(tries) as usize,
                Some(("--wheel", points)) => options.wheel = number(points) as f32,
                _ => options.what.push(arg),
            }
        }
        for what in &options.what {
            match &**what {
                "typing" => typing(&options),
                "click" => click(&options),
                "scroll" => scroll(&options),
                "rest" => rest(&options),
                other => panic!("nothing called {other}"),
            }
        }
    }

    /// A text field, a button and a quarter of the window that the button fills; or a
    /// table as large as the window.
    struct Sheet {
        tree: UiTree,
        panel: WidgetId,
        shown: bool,
        /// Nanoseconds that drawing took so far.
        drawing: Arc<AtomicU64>,
    }

    const FIELD: Point = Point::new(100.0, 24.0);
    const BUTTON: Point = Point::new(460.0, 24.0);
    const LIST: Point = Point::new(600.0, 400.0);

    impl Sheet {
        fn new(table: bool, drawing: Arc<AtomicU64>) -> Self {
            let mut tree = UiTree::new();
            let root = Container::column()
                .padding(8.0)
                .gap(8.0)
                .width(SIZE.0 as f32)
                .align_items(AlignItems::STRETCH);
            let root = tree.insert(None, root);
            if table {
                let columns = ["Name", "Path", "Author", "Changed", "Message"];
                let columns = columns.map(|name| TableColumn::new(name, 245.0)).to_vec();
                let rows: Vec<Vec<String>> = (0..10_000_u32)
                    .map(|n| {
                        let hash = n.wrapping_mul(2_654_435_761);
                        vec![
                            format!("file_{n:05}.rs"),
                            format!("crates/ui-{}/src/{hash:x}", n % 7),
                            format!("author {}", hash % 90),
                            format!("2026-{:02}-{:02}", hash % 12 + 1, hash % 28 + 1),
                            format!("change {hash} of the widgets"),
                        ]
                    })
                    .collect();
                let table = TableView::new(columns, rows).height(840.0);
                let panel = tree.insert(Some(root), table);
                return Self {
                    tree,
                    panel,
                    shown: true,
                    drawing,
                };
            }
            let row = tree.insert(Some(root), Container::row().gap(8.0));
            tree.insert(Some(row), TextField::new("", 420.0));
            tree.insert(Some(row), Button::new("Show"));
            let panel = tree.insert(
                Some(root),
                Container::column()
                    .padding(8.0)
                    .gap(4.0)
                    .width(640.0)
                    .height(430.0)
                    .background(Role::Surface)
                    .border(1.0, Role::Separator),
            );
            for line in 0..19 {
                let text = format!(
                    "{line:>3}  let shown = tree.insert(Some(root), Label::new(\"{}\"));",
                    line * 7919
                );
                tree.insert(Some(panel), Label::new(text));
            }
            tree.set_hidden(panel, true);
            Self {
                tree,
                panel,
                shown: false,
                drawing,
            }
        }
    }

    impl Screen for Sheet {
        fn tree(&self) -> &UiTree {
            &self.tree
        }
        fn tree_mut(&mut self) -> &mut UiTree {
            &mut self.tree
        }
        fn handle(&mut self, message: Message, _text: &mut TextStore) {
            if message.downcast_ref::<ButtonClicked>().is_some() {
                self.shown = !self.shown;
                self.tree.set_hidden(self.panel, !self.shown);
            }
        }
        fn frame_presented(&mut self, report: &FrameReport) {
            let took = report.cpu.as_nanos() as u64;
            self.drawing.fetch_add(took, Ordering::Relaxed);
        }
    }

    /// One direction of the line: each byte leaves after those before it, at the rate, and
    /// arrives half a round trip later.
    fn carry(
        mut from: UnixStream,
        mut to: UnixStream,
        delay: Duration,
        mbps: f64,
        carried: Arc<AtomicU64>,
    ) {
        let (sent, arriving) = mpsc::channel::<(Instant, Vec<u8>)>();
        let out = to.try_clone().expect("a stream");
        std::thread::spawn(move || {
            let mut free = Instant::now();
            let mut buffer = [0; 1400];
            while let Ok(n @ 1..) = from.read(&mut buffer) {
                let took = Duration::from_secs_f64(n as f64 * 8.0 / (mbps * 1e6));
                free = free.max(Instant::now()) + took;
                carried.fetch_add(n as u64, Ordering::Relaxed);
                if sent.send((free + delay, buffer[..n].to_vec())).is_err() {
                    break;
                }
            }
            drop(sent);
            let _ = from.shutdown(Shutdown::Both);
        });
        std::thread::spawn(move || {
            for (at, bytes) in arriving {
                std::thread::sleep(at.saturating_duration_since(Instant::now()));
                if to.write_all(&bytes).is_err() {
                    break;
                }
            }
            let _ = out.shutdown(Shutdown::Both);
        });
    }

    struct Viewer {
        screen: RemoteScreen,
        headless: Headless,
        text: TextStore,
        started: Instant,
        /// Bytes from the host.
        carried: Arc<AtomicU64>,
        /// Nanoseconds of drawing: on the host, and here.
        host_drawing: Arc<AtomicU64>,
        drawing: Duration,
        /// How many pictures had arrived when this was drawn last.
        drawn: u64,
        rtt: Duration,
        host: std::thread::JoinHandle<()>,
    }

    impl Viewer {
        /// The viewer of a new host, once it shows the app.
        fn new(options: &Options, table: bool, lease: Duration) -> Self {
            let (path, listener) = socket();
            let host_drawing = Arc::<AtomicU64>::default();
            let drawing = host_drawing.clone();
            let host = std::thread::spawn(move || {
                let options = ServeOptions { lease };
                let text = TextStore::new(Default::default());
                let screen = Box::new(Sheet::new(table, drawing));
                let headless = Headless::new_or_software();
                let _ = headless.serve(screen, text, Waker::default(), listener, options);
            });
            let carried = Arc::<AtomicU64>::default();
            let counted = carried.clone();
            let (delay, mbps) = (options.rtt / 2, options.mbps);
            let connect = move || {
                let host = UnixStream::connect(&path)?;
                let (near, far) = UnixStream::pair()?;
                let uncounted = Arc::default();
                carry(far.try_clone()?, host.try_clone()?, delay, mbps, uncounted);
                carry(host, far, delay, mbps, counted.clone());
                Ok(near)
            };
            let screen = RemoteScreen::new(connect, RemoteLabels::default(), Waker::default());
            let mut viewer = Self {
                screen,
                headless: Headless::new_or_software(),
                text: TextStore::new(Default::default()),
                started: Instant::now(),
                carried,
                host_drawing,
                drawing: Duration::ZERO,
                drawn: 0,
                rtt: options.rtt,
                host,
            };
            viewer.draw();
            viewer.picture();
            viewer.settle();
            viewer
        }

        /// Close the window and wait for the host's end: it may still be drawing.
        fn close(self) {
            drop(self.screen);
            self.host.join().expect("the host ends");
        }

        fn host_drawing(&self) -> Duration {
            Duration::from_nanos(self.host_drawing.load(Ordering::Relaxed))
        }

        fn draw(&mut self) {
            self.set_now();
            self.drawn = self.screen.pictures();
            self.screen.woken(&mut self.text);
            let started = Instant::now();
            self.headless
                .render_screen(&mut self.screen, &mut self.text, SIZE, SCALE)
                .expect("drawn");
            self.drawing += started.elapsed();
        }

        fn set_now(&mut self) {
            let now = self.started.elapsed().as_secs_f64();
            self.screen.tree_mut().set_now(now);
        }

        fn input(&mut self, event: Event) {
            self.set_now();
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

        /// Wait until then for a picture that is not drawn yet, and draw it. Returns when
        /// it arrived.
        fn picture_by(&mut self, then: Instant) -> Option<Instant> {
            while self.screen.pictures() == self.drawn {
                let left = then.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return None;
                }
                self.screen.wait_for_news(left);
            }
            let arrived = Instant::now();
            self.draw();
            Some(arrived)
        }

        fn picture(&mut self) -> Instant {
            let picture = self.picture_by(Instant::now() + PATIENCE);
            picture.expect("a picture")
        }

        /// Draw what comes until nothing did for longer than an answer takes.
        fn settle(&mut self) {
            let quiet = self.rtt + Duration::from_millis(40);
            while self.picture_by(Instant::now() + quiet).is_some() {}
        }
    }

    fn socket() -> (std::path::PathBuf, UnixListener) {
        let path = std::env::temp_dir().join(format!("noa-bench-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("a socket in the temporary directory");
        (path, listener)
    }

    /// The value under which 95 of 100 lie, and the middle one.
    fn p95_p50(mut times: Vec<Duration>) -> (f64, f64) {
        times.sort();
        let at = |part: f64| times[((times.len() - 1) as f64 * part).round() as usize];
        (at(0.95).as_secs_f64() * 1e3, at(0.5).as_secs_f64() * 1e3)
    }

    /// Time `input` `tries` times and print a row.
    fn answers(
        name: &str,
        limit: Duration,
        options: &Options,
        viewer: &mut Viewer,
        prepare: impl Fn(&mut Viewer),
        mut input: impl FnMut(&mut Viewer),
    ) {
        let (mut arrived, mut without, mut drawn) = (Vec::new(), Vec::new(), Vec::new());
        let bytes = viewer.carried.load(Ordering::Relaxed);
        for _ in 0..options.tries {
            prepare(viewer);
            let drawing = viewer.host_drawing();
            let started = Instant::now();
            input(viewer);
            let took = viewer.picture() - started;
            arrived.push(took);
            without.push(took.saturating_sub(viewer.host_drawing() - drawing));
            drawn.push(started.elapsed());
            viewer.settle();
        }
        let bytes = viewer.carried.load(Ordering::Relaxed) - bytes;
        println!("{name}, {} tries:", options.tries);
        for (what, times) in [
            ("arrived", arrived),
            ("arrived, without drawing", without),
            ("drawn", drawn),
        ] {
            let (p95, p50) = p95_p50(times);
            println!("  {what:<26} p50 {p50:>6.1} ms   p95 {p95:>6.1} ms");
        }
        println!(
            "  at most                                   {:>6.1} ms   {:.1} KB each\n",
            (options.rtt + limit).as_secs_f64() * 1e3,
            bytes as f64 / options.tries as f64 / 1e3,
        );
    }

    fn typing(options: &Options) {
        let mut viewer = Viewer::new(options, false, LEASE);
        viewer.press(FIELD);
        viewer.release(FIELD);
        viewer.picture();
        viewer.settle();
        let limit = Duration::from_millis(30);
        let mut typed = 0;
        let prepare = |_: &mut Viewer| {};
        let input = |viewer: &mut Viewer| {
            typed += 1;
            let letter = char::from(b'a' + (typed % 26) as u8);
            viewer.input(Event::Text(letter.into()));
        };
        let name = "a key in a text field";
        answers(name, limit, options, &mut viewer, prepare, input);
        viewer.close();
    }

    fn click(options: &Options) {
        let mut viewer = Viewer::new(options, false, LEASE);
        let limit = Duration::from_millis(100);
        let prepare = |viewer: &mut Viewer| {
            viewer.press(BUTTON);
            viewer.picture();
            viewer.settle();
        };
        let input = |viewer: &mut Viewer| viewer.release(BUTTON);
        let name = "a click, 1/4 window";
        answers(name, limit, options, &mut viewer, prepare, input);
        viewer.close();
    }

    fn scroll(options: &Options) {
        let mut viewer = Viewer::new(options, true, LEASE);
        viewer.input(Event::PointerMove { pos: LIST });
        viewer.settle();
        let seconds = 8.0;
        let frame = Duration::from_secs(1) / 60;
        let (first, mut next) = (viewer.screen.pictures(), Instant::now());
        let (host_drawing, drawing) = (viewer.host_drawing(), viewer.drawing);
        let bytes = viewer.carried.load(Ordering::Relaxed);
        let started = Instant::now();
        let mut last_event = started;
        while started.elapsed().as_secs_f64() < seconds {
            // As a trackpad sends it.
            viewer.input(Event::Wheel {
                pos: LIST,
                delta: Point::new(0.0, -options.wheel),
                glide: false,
            });
            last_event = Instant::now();
            next += frame;
            while viewer.picture_by(next).is_some() {}
        }
        let shown = viewer.screen.pictures() - first;
        let each = |all: Duration| all.as_secs_f64() * 1e3 / shown as f64;
        let host_drawing = each(viewer.host_drawing() - host_drawing);
        let drawing = each(viewer.drawing - drawing);
        let bytes = viewer.carried.load(Ordering::Relaxed) - bytes;
        let mut still = last_event;
        let quiet = Duration::from_millis(400);
        while viewer.picture_by(Instant::now() + quiet).is_some() {
            still = Instant::now();
        }
        let took = seconds * 1e3 / shown as f64;
        let still = (still - last_event).as_secs_f64() * 1e3;
        println!(
            "scrolling a table, {seconds} s:\n  \
             {:.1} pictures/s (at least 15), still after {still:.1} ms (at most {:.1}), \
             {:.1} KB a picture\n  \
             {took:.1} ms a picture, of which the host drew {host_drawing:.1}: {:.1} pictures/s \
             without; meanwhile the viewer drew {drawing:.1}\n",
            1e3 / took,
            (options.rtt + Duration::from_millis(150)).as_secs_f64() * 1e3,
            bytes as f64 / shown as f64 / 1e3,
            1e3 / (took - host_drawing),
        );
        viewer.close();
    }

    /// Processor time of all threads of this process.
    fn processor_time() -> Duration {
        if let Ok(tasks) = std::fs::read_dir("/proc/self/task") {
            let nanos = tasks.flatten().map(|task| {
                let stat = std::fs::read_to_string(task.path().join("schedstat"));
                let stat = stat.unwrap_or_default();
                let ran = stat.split(' ').next().and_then(|n| n.parse::<u64>().ok());
                ran.unwrap_or(0)
            });
            return Duration::from_nanos(nanos.sum());
        }
        // macOS: minutes:seconds.hundredths.
        let id = std::process::id().to_string();
        let ps = std::process::Command::new("ps")
            .args(["-o", "cputime=", "-p", &id])
            .output()
            .expect("ps");
        let time = String::from_utf8_lossy(&ps.stdout);
        let seconds = (time.trim().split(':'))
            .fold(0.0, |all, part| all * 60.0 + part.parse().unwrap_or(0.0));
        Duration::from_secs_f64(seconds)
    }

    fn rest(options: &Options) {
        let seconds = 30;
        let measure = |name: &str, carried: &AtomicU64| {
            let (time, bytes) = (processor_time(), carried.load(Ordering::Relaxed));
            std::thread::sleep(Duration::from_secs(seconds));
            let (used, sent) = (
                processor_time() - time,
                carried.load(Ordering::Relaxed) - bytes,
            );
            println!(
                "at rest, {name:<13} {:>6.2} ms of processor time in {seconds} s (at most 10)   \
                 {sent} bytes sent",
                used.as_secs_f64() * 1e3,
            );
        };
        let lease = Duration::from_secs(seconds + 2);
        let mut viewer = Viewer::new(options, false, lease);
        viewer.settle();
        measure("connected", &viewer.carried);
        let Viewer {
            screen,
            headless,
            host,
            carried,
            ..
        } = viewer;
        drop((screen, headless));
        std::thread::sleep(Duration::from_secs(1));
        measure("not connected", &carried);
        host.join().expect("the host ends");
    }
}
