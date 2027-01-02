//! The demos shown on another machine: what the viewer holds is what a window on the host
//! would show, and a session ends the same whether its input came through the viewer or
//! not.

use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

use noa_gpui_core::recording::{Recording, Step};
use noa_gpui_core::widgets::{TableView, TextArea, TextField};
use noa_gpui_core::{Event, Key, Message, Modifiers, PointerButton, UiTree, Widget, WidgetId};
use noa_gpui_platform::{
    Headless, RemoteLabels, RemoteScreen, RgbaImage, Screen, ServeOptions, Waker, advance,
};
use noa_gpui_scene::{DisplayList, Point, Rect, Size};
use noa_gpui_text::TextStore;

use crate::app::{Config, screen_with};
use crate::assets::Assets;

const PATIENCE: Duration = Duration::from_secs(30);
/// Seconds between two steps of a session.
const GAP: f64 = 0.4;

fn demo(scene: &str, headless: &mut Headless, waker: Option<Waker>) -> Box<dyn Screen> {
    let scene = format!("scene={scene}");
    let config = Config::parse([&*scene, "count=200"]).expect("a demo");
    let assets = Assets::generate(|w, h, rgba| headless.create_image(w, h, rgba));
    screen_with(config, assets, waker)
}

/// A demo without the frame times it shows, which are never the same twice.
struct Untimed(Box<dyn Screen>);

impl Screen for Untimed {
    fn tree(&self) -> &UiTree {
        self.0.tree()
    }
    fn tree_mut(&mut self) -> &mut UiTree {
        self.0.tree_mut()
    }
    fn handle(&mut self, message: Message, text: &mut TextStore) {
        self.0.handle(message, text);
    }
    fn set_system_appearance(&mut self, appearance: noa_gpui_core::Appearance) {
        self.0.set_system_appearance(appearance);
    }
    fn before_frame(&mut self, text: &mut TextStore) {
        self.0.before_frame(text);
    }
    fn background(&self) -> noa_gpui_scene::Color {
        self.0.background()
    }
    fn woken(&mut self, text: &mut TextStore) {
        self.0.woken(text);
    }
    fn after_input(&mut self) {
        self.0.after_input();
    }
    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        self.0.dispatch(event, text);
    }
    fn animate(&mut self, now: f64, text: &mut TextStore) {
        self.0.animate(now, text);
    }
    fn needs_update(&self, viewport: Size) -> bool {
        self.0.needs_update(viewport)
    }
    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.0.prepare(viewport, text)
    }
    fn display_list(&self) -> &DisplayList {
        self.0.display_list()
    }
    fn text_input_area(&self) -> Option<Rect> {
        self.0.text_input_area()
    }
    fn ime_context(&self, text: &TextStore) -> Option<noa_gpui_core::ImeContext> {
        self.0.ime_context(text)
    }
}

/// The demo in a window here, whose input is written down.
struct Here {
    screen: Box<dyn Screen>,
    headless: Headless,
    text: TextStore,
    size: (u32, u32),
    steps: Vec<Step>,
}

impl Here {
    fn new(scene: &str, size: (u32, u32)) -> Self {
        let mut headless = Headless::software();
        let screen = demo(scene, &mut headless, None);
        let mut this = Self {
            screen,
            headless,
            text: TextStore::new(Default::default()),
            size,
            steps: Vec::new(),
        };
        this.draw(1.0);
        this
    }

    fn draw(&mut self, scale: f32) -> RgbaImage {
        (self.headless)
            .render_screen(self.screen.as_mut(), &mut self.text, self.size, scale)
            .unwrap()
    }

    fn pass(&mut self, seconds: f64) {
        let size = Size::new(self.size.0 as f32, self.size.1 as f32);
        advance(self.screen.as_mut(), &mut self.text, size, seconds);
    }

    /// `event`, `gap` seconds after the one before.
    fn after(&mut self, gap: f64, event: Event) {
        let at = self.screen.tree().now() + gap;
        self.pass(gap);
        self.steps.push(Step {
            at,
            event: event.clone(),
        });
        self.screen.dispatch(event, &mut self.text);
        let size = Size::new(self.size.0 as f32, self.size.1 as f32);
        self.screen.prepare(size, &mut self.text);
    }

    fn input(&mut self, event: Event) {
        self.after(GAP, event);
    }

    fn click(&mut self, pos: Point) {
        self.input(Event::PointerMove { pos });
        self.press(0.05, pos);
    }

    fn double_click(&mut self, pos: Point) {
        self.click(pos);
        self.press(0.1, pos);
    }

    fn press(&mut self, gap: f64, pos: Point) {
        let button = PointerButton::Primary;
        self.after(gap, Event::PointerDown { pos, button });
        self.after(0.05, Event::PointerUp { pos, button });
    }

    fn drag(&mut self, from: Point, to: Point) {
        let button = PointerButton::Primary;
        self.input(Event::PointerMove { pos: from });
        self.input(Event::PointerDown { pos: from, button });
        for part in [0.25, 0.5, 0.75, 1.0] {
            let pos = Point::new(
                from.x + (to.x - from.x) * part,
                from.y + (to.y - from.y) * part,
            );
            self.after(0.03, Event::PointerMove { pos });
        }
        self.after(0.05, Event::PointerUp { pos: to, button });
    }

    fn wheel(&mut self, pos: Point, by: f32) {
        self.input(Event::PointerMove { pos });
        for _ in 0..4 {
            let delta = Point::new(0.0, by);
            let glide = false;
            self.after(0.02, Event::Wheel { pos, delta, glide });
        }
    }

    fn key(&mut self, key: Key) {
        let modifiers = Modifiers::default();
        self.input(Event::KeyDown { key, modifiers });
    }

    fn command(&mut self, key: char) {
        let modifiers = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::default()
        };
        self.input(Event::ModifiersChanged(modifiers));
        let key = Key::Char(key);
        self.input(Event::KeyDown { key, modifiers });
        self.input(Event::ModifiersChanged(Modifiers::default()));
    }

    /// Type Japanese with an input method, then convert the last word again.
    fn japanese(&mut self) {
        for (text, cursor) in [("に", (3, 3)), ("にほんご", (12, 12)), ("日本語", (0, 9))] {
            self.input(Event::Composition {
                text: text.into(),
                cursor: Some(cursor),
            });
        }
        self.commit("日本語");
        let context = self.screen.ime_context(&self.text).expect("a text field");
        let end = context.base + context.selection.end;
        self.input(Event::ImeSelect(end - 3..end));
        self.input(Event::Composition {
            text: "ご".into(),
            cursor: None,
        });
        self.commit("後");
    }

    fn commit(&mut self, text: &str) {
        self.input(Event::Composition {
            text: String::new(),
            cursor: None,
        });
        self.after(0.0, Event::Text(text.into()));
    }

    /// The middle of the first widget of kind `W` on show.
    fn place<W: Widget>(&self) -> Point {
        let tree = self.screen.tree();
        let mut waiting: Vec<WidgetId> = tree.root().into_iter().collect();
        while let Some(id) = waiting.pop() {
            if let Some(rect) = tree.visible_rect(id)
                && tree.get::<W>(id).is_some()
                && rect.height > 10.0
            {
                return Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            }
            waiting.extend(tree.children(id).iter().rev());
        }
        panic!("no {} on show", std::any::type_name::<W>());
    }
}

/// Carry `from` to `to` in pieces of `piece` bytes, each held back for another time of up
/// to 300 ms.
fn delay(mut from: UnixStream, mut to: UnixStream, piece: usize) {
    std::thread::spawn(move || {
        let mut random = 5_u32;
        let mut buffer = vec![0; piece];
        while let Ok(n @ 1..) = from.read(&mut buffer) {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            std::thread::sleep(Duration::from_millis(u64::from(random >> 16) % 300));
            if to.write_all(&buffer[..n]).is_err() {
                break;
            }
        }
        let _ = from.shutdown(std::net::Shutdown::Both);
        let _ = to.shutdown(std::net::Shutdown::Both);
    });
}

/// Play the session of `here` through a viewer of the same demo on a host, then resize
/// the window.
fn same_through_the_viewer(
    scene: &'static str,
    size: (u32, u32),
    scale: f32,
    session: impl FnOnce(&mut Here),
) {
    let path = std::env::temp_dir().join(format!(
        "noa-demo-{scene}-{scale}-{}.sock",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("a socket in the temporary directory");
    std::thread::spawn(move || {
        let mut headless = Headless::software();
        let waker = Waker::default();
        let screen = Untimed(demo(scene, &mut headless, Some(waker.clone())));
        let text = TextStore::new(Default::default());
        // Ends soon after the viewer is gone.
        let lease = Duration::from_secs(5);
        let options = ServeOptions { lease };
        let _ = headless.serve(Box::new(screen), text, waker, listener, options);
    });
    let socket = path.clone();
    let connect = move || {
        let host = UnixStream::connect(&socket)?;
        if scale != 1.0 {
            // A line without delay: everything arrives at once.
            return Ok(host);
        }
        let (near, far) = UnixStream::pair()?;
        // A few inputs, and a picture or two.
        delay(far.try_clone()?, host.try_clone()?, 500);
        delay(host, far, 1 << 20);
        Ok(near)
    };
    let mut viewer = RemoteScreen::new(connect, RemoteLabels::default(), Waker::default());
    let mut headless = Headless::software();
    let mut text = TextStore::new(Default::default());
    let mut shows = |viewer: &mut RemoteScreen, size, scale, expected: &RgbaImage, when: &str| {
        let started = Instant::now();
        loop {
            viewer.woken(&mut text);
            let picture = headless
                .render_screen(viewer, &mut text, size, scale)
                .unwrap();
            if picture == *expected {
                return;
            }
            if started.elapsed() > PATIENCE {
                let dir = std::env::temp_dir();
                let (got, want) = (
                    dir.join(format!("{scene}-got.png")),
                    dir.join(format!("{scene}-want.png")),
                );
                picture.save_png(&got).unwrap();
                expected.save_png(&want).unwrap();
                panic!(
                    "{scene} {when}: see {} and {}",
                    got.display(),
                    want.display()
                );
            }
            viewer.wait_for_news(Duration::from_millis(100));
        }
    };

    let mut here = Here::new(scene, size);
    let first = here.draw(scale);
    shows(&mut viewer, size, scale, &first, "at first");

    session(&mut here);
    let recording = Recording {
        steps: std::mem::take(&mut here.steps),
        multi_click: None,
    };
    // As the file of a recorded session has it.
    let recording = Recording::parse(&recording.to_text()).unwrap();
    for step in &recording.steps {
        viewer.tree_mut().set_now(step.at);
        viewer.dispatch(step.event.clone(), &mut TextStore::new(Default::default()));
    }
    // What the last steps started comes to its end.
    here.pass(3.0);
    let last = here.draw(scale);
    assert!(last != first, "the session changed something");
    shows(&mut viewer, size, scale, &last, "after the session");

    here.size = (size.0 - 90, size.1 - 60);
    here.draw(scale);
    here.pass(1.0);
    let resized = here.draw(scale);
    shows(&mut viewer, here.size, scale, &resized, "after a resize");
    let _ = std::fs::remove_file(&path);
}

fn ui(here: &mut Here) {
    let list = Point::new(560.0, 300.0);
    // Beyond the top, from where it springs back, and down.
    here.wheel(list, 30.0);
    here.wheel(list, -90.0);
    // "Change visible values".
    here.click(Point::new(100.0, 419.0));
    let field = here.place::<TextField>();
    here.click(field);
    here.input(Event::Text("row one".into()));
    here.double_click(Point::new(field.x - 90.0, field.y));
    here.japanese();
    here.key(Key::ArrowLeft);
    here.key(Key::Backspace);
}

fn catalog(here: &mut Here) {
    here.command('k');
    here.input(Event::Text("table view".into()));
    here.key(Key::Enter);
    here.pass(1.0);
    let table = here.place::<TableView>();
    here.click(table);
    here.wheel(table, -60.0);
    here.click(Point::new(table.x, table.y + 24.0));
    here.key(Key::ArrowDown);
    here.command('k');
    here.input(Event::Text("text".into()));
    here.japanese();
    here.key(Key::Escape);
}

fn mini_os(here: &mut Here) {
    // The notice's close button, over the note.
    here.click(Point::new(764.0, 409.0));
    here.drag(Point::new(480.0, 159.0), Point::new(430.0, 190.0));
    let note = here.place::<TextArea>();
    here.click(note);
    here.command('a');
    here.input(Event::Text("new ".into()));
    here.japanese();
    here.wheel(note, -30.0);
    here.double_click(Point::new(200.0, 221.0));
}

#[test]
fn the_ui_demo_is_the_same_through_a_viewer() {
    same_through_the_viewer("ui", (800, 900), 1.0, ui);
}

#[test]
fn the_ui_demo_is_the_same_through_a_viewer_at_scale_2() {
    same_through_the_viewer("ui", (800, 900), 2.0, ui);
}

#[test]
fn the_catalog_is_the_same_through_a_viewer() {
    same_through_the_viewer("catalog", (800, 560), 1.0, catalog);
}

#[test]
fn the_catalog_is_the_same_through_a_viewer_at_scale_2() {
    same_through_the_viewer("catalog", (800, 560), 2.0, catalog);
}

#[test]
fn the_mini_os_is_the_same_through_a_viewer() {
    same_through_the_viewer("minios", (800, 560), 1.0, mini_os);
}

#[test]
fn the_mini_os_is_the_same_through_a_viewer_at_scale_2() {
    same_through_the_viewer("minios", (800, 560), 2.0, mini_os);
}
