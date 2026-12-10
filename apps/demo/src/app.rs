use noa_gpui_core::{Appearance, Event, Message, UiTree};
use noa_gpui_platform::{App, AppOptions, FrameReport, Screen, Setup, Waker};
use noa_gpui_scene::{Color, DisplayList, Rect, Size};
use noa_gpui_text::TextStore;

use crate::assets::Assets;
use crate::bench::Meter;
use crate::catalog::Catalog;
use crate::header::DemoScene;
use crate::mini_os::MiniOs;
use crate::scene::{Scene, SceneKind};
use crate::ui_demo::UiDemo;

const DEFAULT_ROWS: u32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub scene: SceneKind,
    pub count: Option<u32>,
    /// Render this many frames continuously, report timings, then stop.
    pub bench_frames: Option<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scene: SceneKind::Ui {
                count: DEFAULT_ROWS,
            },
            count: None,
            bench_frames: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    UnknownScene,
    NotANumber,
    UnknownOption,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub key: String,
    pub value: String,
    pub rejection: Rejection,
}

impl Rejected {
    pub fn accepted(&self, more_options: &[&str]) -> String {
        match self.rejection {
            Rejection::UnknownScene => format!("scene can be {}", listed(&Config::SCENES, "or")),
            Rejection::NotANumber => format!("{} is a whole number, such as 300", self.key),
            Rejection::UnknownOption => {
                let options: Vec<&str> = Config::OPTIONS
                    .iter()
                    .chain(more_options)
                    .copied()
                    .collect();
                format!("the options are {}", listed(&options, "and"))
            }
        }
    }
}

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { key, value, .. } = self;
        match self.rejection {
            Rejection::UnknownScene => write!(f, "unknown scene {value:?}"),
            Rejection::NotANumber => write!(f, "{key} expects a number, got {value:?}"),
            Rejection::UnknownOption => write!(f, "unknown option {key:?}"),
        }
    }
}

fn listed(items: &[&str], last: &str) -> String {
    match items {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [first @ .., end] => format!("{} {last} {end}", first.join(", ")),
    }
}

fn key_value(pair: &str) -> (&str, &str) {
    let pair = pair.trim_start_matches('-');
    pair.split_once('=').unwrap_or((pair, ""))
}

impl Config {
    pub const SCENES: [&'static str; 5] = ["ui", "catalog", "minios", "showcase", "stress"];
    pub const OPTIONS: [&'static str; 4] = ["scene", "count", "bench", "backend"];

    /// Parse `key=value` pairs: `scene=ui|catalog|minios|showcase|stress`, `count=N`,
    /// `bench=N`.
    pub fn parse<'a>(pairs: impl IntoIterator<Item = &'a str>) -> Result<Self, Rejected> {
        let mut config = Config::default();
        let mut scene = "ui";
        let mut count = None;
        for pair in pairs {
            let (key, value) = key_value(pair);
            if key.is_empty() && value.is_empty() {
                continue;
            }
            let rejected = |rejection| Rejected {
                key: key.to_owned(),
                value: value.to_owned(),
                rejection,
            };
            let number = || {
                value
                    .parse::<u32>()
                    .map_err(|_| rejected(Rejection::NotANumber))
            };
            match key {
                "scene" if Self::SCENES.contains(&value) => scene = value,
                "scene" => return Err(rejected(Rejection::UnknownScene)),
                "count" => count = Some(number()?),
                "bench" => config.bench_frames = Some(number()?),
                // Consumed by the web loader.
                "backend" => {}
                _ => return Err(rejected(Rejection::UnknownOption)),
            }
        }
        config.count = count;
        config.scene = match scene {
            "catalog" => SceneKind::Catalog,
            "minios" => SceneKind::MiniOs,
            "showcase" => SceneKind::Showcase,
            "stress" => SceneKind::Stress {
                count: count.unwrap_or(1500),
            },
            _ => SceneKind::Ui {
                count: count.unwrap_or(DEFAULT_ROWS),
            },
        };
        Ok(config)
    }
}

pub fn query_for_scene(query: &str, scene: &str) -> String {
    let scene = format!("scene={scene}");
    let mut placed = false;
    let mut pairs: Vec<&str> = Vec::new();
    for pair in query.trim_start_matches('?').split('&') {
        if pair.is_empty() {
            continue;
        }
        if key_value(pair).0 != "scene" {
            pairs.push(pair);
        } else if !std::mem::replace(&mut placed, true) {
            pairs.push(&scene);
        }
    }
    if !placed {
        pairs.push(&scene);
    }
    pairs.join("&")
}

fn options() -> AppOptions {
    AppOptions {
        version: Some(env!("CARGO_PKG_VERSION").into()),
        title: "noa-gpui demo".into(),
        ..AppOptions::new("noa-gpui")
    }
}

fn screen(config: Config, setup: &mut Setup<'_>) -> Shell {
    Shell::new(
        config,
        Assets::load(setup.renderer, setup.device, setup.queue),
        Some(setup.waker.clone()),
    )
}

#[cfg(feature = "native")]
fn screen_with(config: Config, assets: Assets, waker: Option<Waker>) -> Box<dyn Screen> {
    Box::new(Shell::new(config, assets, waker))
}

trait DemoScreen: Screen {
    fn take_demo_switch(&mut self) -> Option<DemoScene> {
        None
    }

    fn keep_appearance(&mut self, appearance: Appearance) {
        let theme = self.tree().theme().clone().with_appearance(appearance);
        self.tree_mut().set_theme(theme);
    }
}

impl DemoScreen for UiDemo {
    fn take_demo_switch(&mut self) -> Option<DemoScene> {
        UiDemo::take_demo_switch(self)
    }
}

impl DemoScreen for Catalog {
    fn take_demo_switch(&mut self) -> Option<DemoScene> {
        Catalog::take_demo_switch(self)
    }

    fn keep_appearance(&mut self, appearance: Appearance) {
        Catalog::keep_appearance(self, appearance);
    }
}

impl DemoScreen for MiniOs {
    fn take_demo_switch(&mut self) -> Option<DemoScene> {
        MiniOs::take_demo_switch(self)
    }

    fn keep_appearance(&mut self, appearance: Appearance) {
        self.set_system_appearance(appearance);
    }
}

impl DemoScreen for Scene {}

fn demo_screen(config: Config, assets: &Assets, waker: Option<Waker>) -> Box<dyn DemoScreen> {
    let meter = Meter::new(config);
    match config.scene {
        SceneKind::Ui { count } => Box::new(UiDemo::new(count, assets).metered(meter)),
        SceneKind::Catalog => Box::new(Catalog::with_waker(assets, waker).metered(meter)),
        SceneKind::MiniOs => Box::new(MiniOs::new().metered(meter)),
        kind => Box::new(Scene::new(kind, assets.clone(), meter)),
    }
}

struct Shell {
    config: Config,
    assets: Assets,
    waker: Option<Waker>,
    demo: Box<dyn DemoScreen>,
    asked_for: Option<DemoScene>,
    open_scene_address: Option<Box<dyn Fn(&'static str)>>,
    system_appearance: Option<Appearance>,
    #[cfg(all(feature = "native", target_os = "macos"))]
    uses_system_menu_bar: bool,
    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    system_menus_changed: bool,
}

impl Shell {
    fn new(config: Config, assets: Assets, waker: Option<Waker>) -> Self {
        Self {
            demo: demo_screen(config, &assets, waker.clone()),
            config,
            assets,
            waker,
            asked_for: None,
            open_scene_address: None,
            system_appearance: None,
            #[cfg(all(feature = "native", target_os = "macos"))]
            uses_system_menu_bar: false,
            #[cfg(all(
                feature = "native",
                any(target_os = "macos", target_os = "windows", target_os = "linux")
            ))]
            system_menus_changed: false,
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn opening_scene_addresses(
        mut self,
        open_scene_address: impl Fn(&'static str) + 'static,
    ) -> Self {
        self.open_scene_address = Some(Box::new(open_scene_address));
        self
    }

    fn note_demo_asked_for(&mut self) {
        let Some(demo) = self.demo.take_demo_switch() else {
            return;
        };
        match &self.open_scene_address {
            Some(open_scene_address) => open_scene_address(demo.parameter()),
            None => self.asked_for = Some(demo),
        }
    }

    fn show_demo_asked_for(&mut self) {
        let Some(demo) = self.asked_for.take() else {
            return;
        };
        self.config.scene = match demo {
            DemoScene::Benchmark => SceneKind::Ui {
                count: self.config.count.unwrap_or(DEFAULT_ROWS),
            },
            DemoScene::Catalog => SceneKind::Catalog,
            DemoScene::MiniOs => SceneKind::MiniOs,
        };
        let mut next = demo_screen(self.config, &self.assets, self.waker.clone());
        let old = self.demo.tree_mut();
        let appearance = old.theme().appearance;
        let tree = next.tree_mut();
        tree.set_now(old.now());
        tree.set_clipboard(old.take_clipboard());
        tree.set_stylesheet(old.stylesheet().clone());
        tree.restore_view_state(old.view_state());
        if let Some(system) = self.system_appearance {
            next.set_system_appearance(system);
        }
        if next.tree().theme().appearance != appearance {
            next.keep_appearance(appearance);
        }
        #[cfg(all(feature = "native", target_os = "macos"))]
        if self.uses_system_menu_bar {
            next.use_system_menu_bar();
        }
        #[cfg(all(
            feature = "native",
            any(target_os = "macos", target_os = "windows", target_os = "linux")
        ))]
        {
            self.system_menus_changed = true;
        }
        self.demo = next;
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn demos_menu(&self) -> Option<noa_gpui_core::widgets::MenuBarMenu> {
        use noa_gpui_core::widgets::{MenuBarMenu, MenuItem};
        let shown = DemoScene::of(self.config.scene)?;
        let items = DemoScene::ALL
            .into_iter()
            .map(|demo| MenuItem::new(demo.name()).checked(demo == shown))
            .collect();
        Some(MenuBarMenu::new("Demos", items))
    }
}

impl Screen for Shell {
    fn tree(&self) -> &UiTree {
        self.demo.tree()
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        self.demo.tree_mut()
    }

    fn handle(&mut self, message: Message, text: &mut TextStore) {
        self.demo.handle(message, text);
    }

    fn set_system_appearance(&mut self, appearance: Appearance) {
        self.system_appearance = Some(appearance);
        self.demo.set_system_appearance(appearance);
    }

    fn before_frame(&mut self, text: &mut TextStore) {
        self.show_demo_asked_for();
        self.demo.before_frame(text);
        self.note_demo_asked_for();
    }

    fn frame_presented(&mut self, report: &FrameReport<'_>) {
        self.demo.frame_presented(report);
    }

    fn continuous(&self) -> bool {
        self.demo.continuous()
    }

    fn background(&self) -> Color {
        self.demo.background()
    }

    #[cfg(feature = "native")]
    fn take_window_requests(&mut self) -> Vec<noa_gpui_platform::WindowRequest> {
        self.demo.take_window_requests()
    }

    #[cfg(feature = "native")]
    fn take_window_drags(&mut self) -> Vec<noa_gpui_platform::WindowDrag> {
        self.demo.take_window_drags()
    }

    #[cfg(feature = "native")]
    fn take_file_dialogs(&mut self) -> Vec<noa_gpui_platform::FileDialogRequest> {
        self.demo.take_file_dialogs()
    }

    #[cfg(feature = "native")]
    fn file_dialog_finished(
        &mut self,
        result: noa_gpui_platform::FileDialogResult,
        text: &mut TextStore,
    ) {
        self.demo.file_dialog_finished(result, text);
    }

    fn take_file_transfers(&mut self) -> Vec<noa_gpui_platform::FileTransfer> {
        self.demo.take_file_transfers()
    }

    fn file_transfer_finished(
        &mut self,
        result: noa_gpui_platform::FileTransferResult,
        text: &mut TextStore,
    ) {
        self.demo.file_transfer_finished(result, text);
    }

    #[cfg(feature = "native")]
    fn take_alerts(&mut self) -> Vec<noa_gpui_platform::AlertRequest> {
        self.demo.take_alerts()
    }

    #[cfg(feature = "native")]
    fn alert_finished(&mut self, result: noa_gpui_platform::AlertResult, text: &mut TextStore) {
        self.demo.alert_finished(result, text);
    }

    #[cfg(feature = "native")]
    fn take_detached(&mut self) -> Option<noa_gpui_platform::Detached> {
        self.demo.take_detached()
    }

    #[cfg(feature = "native")]
    fn adopt(&mut self, detached: noa_gpui_platform::Detached, text: &mut TextStore) {
        self.demo.adopt(detached, text);
    }

    #[cfg(feature = "native")]
    fn close_requested(&mut self) {
        self.demo.close_requested();
    }

    fn woken(&mut self, text: &mut TextStore) {
        self.demo.woken(text);
    }

    fn take_main_window_visibility(&mut self) -> Option<bool> {
        self.demo.take_main_window_visibility()
    }

    fn main_window_visibility_changed(&mut self, visible: bool, text: &mut TextStore) {
        self.demo.main_window_visibility_changed(visible, text);
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn reopened(&mut self, text: &mut TextStore) {
        self.demo.reopened(text);
    }

    fn wants_close(&self) -> bool {
        self.demo.wants_close()
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn app_menus(&self) -> Vec<noa_gpui_core::widgets::MenuBarMenu> {
        let mut menus = self.demo.app_menus();
        menus.extend(self.demos_menu());
        menus
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn app_menu_chosen(&mut self, menu: usize, item: usize, text: &mut TextStore) {
        if menu < self.demo.app_menus().len() {
            self.demo.app_menu_chosen(menu, item, text);
            self.note_demo_asked_for();
        } else if let Some(&demo) = DemoScene::ALL.get(item)
            && DemoScene::of(self.config.scene) != Some(demo)
        {
            self.asked_for = Some(demo);
        }
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn use_system_menu_bar(&mut self) {
        self.uses_system_menu_bar = true;
        self.demo.use_system_menu_bar();
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn take_system_menus_changed(&mut self) -> bool {
        let demo_changed = self.demo.take_system_menus_changed();
        std::mem::take(&mut self.system_menus_changed) || demo_changed
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn status_menu(&self) -> Option<Vec<noa_gpui_core::widgets::MenuItem>> {
        self.demo.status_menu()
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn status_menu_chosen(&mut self, item: usize, text: &mut TextStore) {
        self.demo.status_menu_chosen(item, text);
    }

    fn after_input(&mut self) {
        self.demo.after_input();
        self.note_demo_asked_for();
    }

    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        self.demo.dispatch(event, text);
        self.note_demo_asked_for();
    }

    fn animate(&mut self, now: f64, text: &mut TextStore) {
        self.show_demo_asked_for();
        self.demo.animate(now, text);
        self.note_demo_asked_for();
    }

    fn needs_update(&self, viewport: Size) -> bool {
        self.asked_for.is_some() || self.demo.needs_update(viewport)
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.show_demo_asked_for();
        self.demo.prepare(viewport, text)
    }

    fn display_list(&self) -> &DisplayList {
        self.demo.display_list()
    }

    fn text_input_area(&self) -> Option<Rect> {
        self.demo.text_input_area()
    }

    fn ime_context(&self, text: &TextStore) -> Option<noa_gpui_core::ImeContext> {
        self.demo.ime_context(text)
    }

    fn widget_count(&self) -> usize {
        self.demo.widget_count()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn app(config: Config) -> App {
    // The demo is a development tool: ⇧⌘I shows what is under the pointer.
    App::new(options(), move |setup| Box::new(screen(config, setup))).inspector(true)
}

/// Draws the screen for `config` without a window, at the main window's size and
/// `scale`, and writes it to `path` as a PNG. Uses the GPU, or the CPU when there is no
/// GPU adapter. A `path` ending in `.pdf` writes a one-page PDF instead (vector, at the
/// window's size in points; `scale` is not used).
#[cfg(feature = "native")]
///
/// With `stylesheet`, the screen is styled with the Noa Style sheet in that file first.
/// `size` replaces the main window's size (in points), to see a narrow or short window.
pub fn snapshot(
    config: Config,
    path: &std::path::Path,
    scale: f32,
    stylesheet: Option<&std::path::Path>,
    replay: Option<&std::path::Path>,
    size: Option<(f64, f64)>,
) -> Result<(), String> {
    let sheet = stylesheet.map(load_stylesheet).transpose()?;
    let recording = replay
        .map(|path| {
            let source = std::fs::read_to_string(path)
                .map_err(|e| format!("read {}: {e}", path.display()))?;
            noa_gpui_platform::noa_gpui_core::recording::Recording::parse(&source)
                .map_err(|e| format!("{}: {e}", path.display()))
        })
        .transpose()?;
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return snapshot_pdf(config, path, sheet, recording, size);
    }
    let mut headless = noa_gpui_platform::Headless::new_or_software();
    let mut screen = if headless.is_software() {
        screen_with(
            config,
            Assets::generate(|w, h, rgba| headless.create_image(w, h, rgba)),
            None,
        )
    } else {
        Box::new(screen(config, &mut headless.setup()))
    };
    if let Some(sheet) = sheet {
        screen.tree_mut().set_stylesheet(sheet);
    }
    let mut text = noa_gpui_platform::noa_gpui_text::TextStore::new(Default::default());
    let (width, height) = size.unwrap_or(options().size);
    if let Some(recording) = &recording {
        let size = noa_gpui_platform::noa_gpui_scene::Size::new(width as f32, height as f32);
        noa_gpui_platform::replay(screen.as_mut(), recording, &mut text, size);
        // Let animations the last steps started finish, as a window left for a second.
        noa_gpui_platform::advance(screen.as_mut(), &mut text, size, 1.0);
    }
    let image = headless
        .render_screen(
            screen.as_mut(),
            &mut text,
            (width as u32, height as u32),
            scale,
        )
        .map_err(|e| e.to_string())?;
    image
        .save_png(path)
        .map_err(|e| format!("write {}: {e}", path.display()))
}

#[cfg(feature = "native")]
fn snapshot_pdf(
    config: Config,
    path: &std::path::Path,
    sheet: Option<noa_gpui_platform::noa_gpui_core::StyleSheet>,
    recording: Option<noa_gpui_platform::noa_gpui_core::recording::Recording>,
    size: Option<(f64, f64)>,
) -> Result<(), String> {
    use noa_gpui_platform::noa_gpui_render_wgpu::{PdfDocument, RgbaImage};
    use noa_gpui_platform::noa_gpui_scene::{ImageId, Size};

    let mut pdf = PdfDocument::new();
    let mut next = 0;
    // The images go to the PDF under the ids the screen draws them with.
    let assets = Assets::generate(|width, height, rgba| {
        let id = ImageId(next);
        next += 1;
        let pixels = rgba.to_vec();
        pdf.set_image(
            id,
            RgbaImage {
                width,
                height,
                pixels,
            },
        );
        id
    });
    let mut screen = screen_with(config, assets, None);
    if let Some(sheet) = sheet {
        screen.tree_mut().set_stylesheet(sheet);
    }
    let mut text = noa_gpui_platform::noa_gpui_text::TextStore::new(Default::default());
    let (width, height) = size.unwrap_or(options().size);
    let size = Size::new(width as f32, height as f32);
    if let Some(recording) = &recording {
        noa_gpui_platform::replay(screen.as_mut(), recording, &mut text, size);
        noa_gpui_platform::advance(screen.as_mut(), &mut text, size, 1.0);
    }
    screen.before_frame(&mut text);
    screen.prepare(size, &mut text);
    let background = screen.background();
    pdf.add_page(screen.display_list(), &mut text, size, Some(background));
    pdf.save(path)
        .map_err(|e| format!("write {}: {e}", path.display()))
}

#[cfg(feature = "native")]
pub fn load_stylesheet(
    path: &std::path::Path,
) -> Result<noa_gpui_platform::noa_gpui_core::StyleSheet, String> {
    let source =
        std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    noa_gpui_platform::noa_gpui_core::StyleSheet::parse(&source)
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(target_arch = "wasm32")]
pub fn app_with_gpu(
    config: Config,
    instance: noa_gpui_platform::wgpu::Instance,
    ctx: noa_gpui_platform::GpuContext,
    canvas: web_sys::HtmlCanvasElement,
    open_scene: impl Fn(&'static str) + 'static,
) -> App {
    App::with_gpu(options(), instance, ctx, canvas, move |setup| {
        Box::new(screen(config, setup).opening_scene_addresses(open_scene))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y_audit::{control_named, has_control, press_as_assistive_technology};
    use noa_gpui_core::recording::Recording;
    use noa_gpui_core::{Key, Modifiers, PointerButton, StyleSheet, ViewState};
    use noa_gpui_scene::{ImageId, Point};
    use noa_gpui_text::FontOptions;

    const WIDE: Size = Size::new(1280.0, 800.0);
    const PHONE: Size = Size::new(320.0, 640.0);

    fn shell_at(args: &[&str], size: Size) -> (Shell, TextStore) {
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let config = Config::parse(args.iter().copied()).unwrap();
        let mut shell = Shell::new(config, assets, None);
        shell.prepare(size, &mut text);
        (shell, text)
    }

    fn click_without_the_next_frame(shell: &mut Shell, text: &mut TextStore, name: &str) {
        let r = shell
            .tree()
            .window_rect(control_named(shell.tree(), name))
            .unwrap();
        let pos = Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
        let button = PointerButton::Primary;
        shell.dispatch(Event::PointerMove { pos }, text);
        shell.dispatch(Event::PointerDown { pos, button }, text);
        shell.dispatch(Event::PointerUp { pos, button }, text);
    }

    fn shows(shell: &Shell) -> Option<DemoScene> {
        let tree = shell.tree();
        [
            (DemoScene::Benchmark, "Increment"),
            (DemoScene::Catalog, "Search sections and commands"),
            (DemoScene::MiniOs, "Demos"),
        ]
        .into_iter()
        .find(|(_, control)| has_control(tree, control))
        .map(|(demo, _)| demo)
    }

    #[test]
    fn parses_scenes() {
        let parse = |args: &[&str]| Config::parse(args.iter().copied()).map(|c| c.scene);
        assert_eq!(parse(&[]), Ok(SceneKind::Ui { count: 1000 }));
        assert_eq!(parse(&["--scene=catalog"]), Ok(SceneKind::Catalog));
        assert_eq!(parse(&["--scene=minios"]), Ok(SceneKind::MiniOs));
        assert_eq!(
            parse(&["scene=stress", "count=20"]),
            Ok(SceneKind::Stress { count: 20 })
        );
        assert!(parse(&["scene=nope"]).is_err());
    }

    #[test]
    fn an_option_that_is_not_taken_is_named_with_what_can_be_written_instead() {
        let rejected = |args: &[&str]| Config::parse(args.iter().copied()).unwrap_err();
        let scene = rejected(&["count=5", "--scene=nope"]);
        assert_eq!(
            (scene.key.as_str(), scene.value.as_str()),
            ("scene", "nope")
        );
        assert_eq!(scene.to_string(), "unknown scene \"nope\"");
        assert_eq!(
            scene.accepted(&[]),
            "scene can be ui, catalog, minios, showcase or stress"
        );
        let count = rejected(&["count=many"]);
        assert_eq!(
            (count.key.as_str(), count.value.as_str()),
            ("count", "many")
        );
        assert_eq!(count.to_string(), "count expects a number, got \"many\"");
        assert_eq!(count.accepted(&[]), "count is a whole number, such as 300");
        let option = rejected(&["foo=1"]);
        assert_eq!((option.key.as_str(), option.value.as_str()), ("foo", "1"));
        assert_eq!(option.to_string(), "unknown option \"foo\"");
        assert_eq!(
            option.accepted(&["view-state"]),
            "the options are scene, count, bench, backend and view-state"
        );
        for scene in Config::SCENES {
            assert!(Config::parse([format!("scene={scene}").as_str()]).is_ok());
        }
    }

    #[test]
    fn a_page_address_changes_its_scene_and_keeps_its_other_options() {
        assert_eq!(query_for_scene("", "catalog"), "scene=catalog");
        assert_eq!(query_for_scene("?", "minios"), "scene=minios");
        assert_eq!(
            query_for_scene("?backend=webgl2&view-state=off&count=50", "catalog"),
            "backend=webgl2&view-state=off&count=50&scene=catalog"
        );
        assert_eq!(
            query_for_scene("?scene=ui&count=50&backend=webgpu", "minios"),
            "scene=minios&count=50&backend=webgpu"
        );
        assert_eq!(
            query_for_scene("?scene=ui&bench=10&scene=catalog", "ui"),
            "scene=ui&bench=10"
        );
        for demo in DemoScene::ALL {
            let query = query_for_scene("?scene=stress&count=7", demo.parameter());
            let config = Config::parse(query.split('&')).unwrap();
            assert_eq!(DemoScene::of(config.scene), Some(demo), "{query}");
        }
    }

    #[test]
    fn a_click_in_the_header_shows_the_other_demo_in_place_and_a_click_there_comes_back() {
        let (mut shell, mut text) = shell_at(&[], WIDE);
        assert_eq!(shows(&shell), Some(DemoScene::Benchmark));

        click_without_the_next_frame(&mut shell, &mut text, "UI Catalog demo");
        assert!(shell.needs_update(WIDE), "the window draws again");
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::Catalog));
        assert!(!shell.display_list().is_empty());

        click_without_the_next_frame(&mut shell, &mut text, "Mini OS demo");
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::MiniOs));

        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Demos");
        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Benchmark");
        assert_eq!(shows(&shell), Some(DemoScene::Benchmark));
        assert_eq!(shell.config.scene, SceneKind::Ui { count: 1000 });
    }

    #[test]
    fn a_window_320_points_wide_goes_between_the_demos_from_the_keyboard() {
        let (mut shell, mut text) = shell_at(&["scene=catalog", "count=40"], PHONE);
        let key = |shell: &mut Shell, text: &mut TextStore, key| {
            let modifiers = Modifiers::default();
            shell.dispatch(Event::KeyDown { key, modifiers }, text);
            shell.prepare(PHONE, text);
        };
        for (from, button, down, to) in [
            (DemoScene::Catalog, "Demo: UI Catalog", 1, DemoScene::MiniOs),
            (
                DemoScene::Benchmark,
                "Demo: Benchmark",
                1,
                DemoScene::Catalog,
            ),
        ] {
            assert_eq!(shows(&shell), Some(from));
            let switcher = control_named(shell.tree(), button);
            let r = shell.tree().window_rect(switcher).unwrap();
            assert!(r.x >= 0.0 && r.right() <= PHONE.width, "{button} at {r:?}");
            shell.tree_mut().set_focus(Some(switcher));
            key(&mut shell, &mut text, Key::Enter);
            for _ in 0..down {
                key(&mut shell, &mut text, Key::ArrowDown);
            }
            key(&mut shell, &mut text, Key::Enter);
            assert_eq!(shows(&shell), Some(to), "from {from:?}");
            if to == DemoScene::MiniOs {
                press_as_assistive_technology(&mut shell, &mut text, PHONE, "Demos");
                press_as_assistive_technology(&mut shell, &mut text, PHONE, "Benchmark");
                assert_eq!(shell.config.scene, SceneKind::Ui { count: 40 });
            }
        }
    }

    #[test]
    fn the_next_demo_gets_the_clipboard_style_sheet_view_state_and_appearance_of_the_one_it_replaces()
     {
        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        shell.set_system_appearance(Appearance::Light);
        shell
            .tree_mut()
            .clipboard()
            .write_text("copied in the catalog");
        let sheet = StyleSheet::parse("Label { color: #ff0000; }").unwrap();
        shell.tree_mut().set_stylesheet(sheet);
        shell
            .tree_mut()
            .restore_view_state(ViewState::parse("minios.Notes = kept for the mini OS"));
        let command = Modifiers {
            command: true,
            meta: true,
            command_is_meta: true,
            ..Default::default()
        };
        for event in [
            Event::KeyDown {
                key: Key::Char('k'),
                modifiers: command,
            },
            Event::Text("Appearance: Dark".into()),
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
        ] {
            shell.dispatch(event, &mut text);
            shell.prepare(WIDE, &mut text);
        }
        assert_eq!(shell.tree().theme().appearance, Appearance::Dark);
        noa_gpui_platform::advance(&mut shell, &mut text, WIDE, 1.0);
        assert_eq!(shell.tree().overlays().count(), 0, "the palette has closed");

        for (control, demo) in [
            ("Benchmark demo", DemoScene::Benchmark),
            ("UI Catalog demo", DemoScene::Catalog),
        ] {
            click_without_the_next_frame(&mut shell, &mut text, control);
            shell.prepare(WIDE, &mut text);
            assert_eq!(shows(&shell), Some(demo));
            let tree = shell.tree_mut();
            assert_eq!(
                tree.clipboard().read_text().as_deref(),
                Some("copied in the catalog"),
                "{control}"
            );
            assert!(!tree.stylesheet().is_empty(), "{control}");
            assert_eq!(
                tree.view_state().get("minios.Notes"),
                Some("kept for the mini OS"),
                "{control}"
            );
            assert_eq!(tree.theme().appearance, Appearance::Dark, "{control}");
        }
        shell.set_system_appearance(Appearance::Light);
        assert_eq!(shell.tree().theme().appearance, Appearance::Dark);
    }

    #[test]
    fn the_system_appearance_reaches_a_demo_shown_later() {
        let (mut shell, mut text) = shell_at(&[], WIDE);
        shell.set_system_appearance(Appearance::Dark);
        for demo in ["UI Catalog demo", "Mini OS demo"] {
            click_without_the_next_frame(&mut shell, &mut text, demo);
            shell.prepare(WIDE, &mut text);
            assert_eq!(shell.tree().theme().appearance, Appearance::Dark, "{demo}");
        }
        shell.set_system_appearance(Appearance::Light);
        assert_eq!(shell.tree().theme().appearance, Appearance::Light);
    }

    #[test]
    fn a_recorded_session_that_changes_the_demo_replays_into_the_same_demo() {
        let (mut shell, mut text) = shell_at(&[], WIDE);
        shell.tree_mut().start_recording();
        shell.tree_mut().set_now(1.0);
        click_without_the_next_frame(&mut shell, &mut text, "UI Catalog demo");
        let steps = shell.tree_mut().take_recorded();
        shell.prepare(WIDE, &mut text);
        assert_eq!(steps.len(), 3, "the click's release is recorded too");

        let (mut replayed, mut text) = shell_at(&[], WIDE);
        let recording = Recording {
            steps,
            multi_click: None,
        };
        noa_gpui_platform::replay(&mut replayed, &recording, &mut text, WIDE);
        assert_eq!(shows(&replayed), Some(DemoScene::Catalog));
    }

    #[test]
    fn where_the_address_names_the_demo_a_choice_opens_that_address_and_leaves_the_screen() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let opened = Rc::new(RefCell::new(Vec::new()));
        let (shell, mut text) = shell_at(&["scene=minios"], WIDE);
        let log = opened.clone();
        let mut shell = shell.opening_scene_addresses(move |scene| log.borrow_mut().push(scene));
        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Demos");
        press_as_assistive_technology(&mut shell, &mut text, WIDE, "UI Catalog");
        assert_eq!(*opened.borrow(), ["catalog"]);
        assert_eq!(shows(&shell), Some(DemoScene::MiniOs));
    }

    #[test]
    fn the_scenes_without_widgets_are_not_led_to_and_a_benchmark_ends_as_before() {
        for demo in DemoScene::ALL {
            let (shell, _text) = shell_at(&[&format!("scene={}", demo.parameter())], WIDE);
            for name in ["Showcase", "Stress", "showcase", "stress"] {
                assert!(!has_control(shell.tree(), name), "{demo:?} leads to {name}");
                assert!(!has_control(shell.tree(), &format!("{name} demo")));
            }
        }
        let report = FrameReport {
            backend: "Metal",
            viewport: noa_gpui_platform::noa_gpui_render_wgpu::Viewport {
                width: 1280,
                height: 800,
                scale_factor: 1.0,
            },
            stats: Default::default(),
            cpu: std::time::Duration::from_millis(1),
        };
        for scene in Config::SCENES {
            let (mut shell, mut text) = shell_at(&[&format!("scene={scene}"), "bench=2"], WIDE);
            assert!(shell.continuous(), "{scene}");
            for _ in 0..2 {
                assert!(!shell.wants_close(), "{scene}");
                shell.before_frame(&mut text);
                shell.prepare(WIDE, &mut text);
                shell.frame_presented(&report);
            }
            assert!(shell.wants_close(), "{scene}");
        }
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    #[test]
    fn the_system_menu_bar_lists_the_demos_and_is_rebuilt_for_the_one_shown() {
        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        shell.take_system_menus_changed();
        shell.use_system_menu_bar();
        let menus = shell.app_menus();
        let demos = menus.len() - 1;
        assert_eq!(menus[demos].title, "Demos");
        let checked: Vec<bool> = menus[demos].items.iter().map(|i| i.is_checked()).collect();
        assert_eq!(checked, [false, true, false]);

        shell.app_menu_chosen(demos, 0, &mut text);
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::Benchmark));
        assert!(shell.take_system_menus_changed());
        let menus = shell.app_menus();
        assert_eq!(menus.len(), 1, "the catalog's menus left the menu bar");
        assert!(menus[0].items[0].is_checked());

        shell.app_menu_chosen(0, 1, &mut text);
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::Catalog));
        assert!(
            !has_control(shell.tree(), "File"),
            "the catalog's own menu bar stays hidden"
        );
    }

    #[cfg(feature = "native")]
    #[test]
    fn the_example_stylesheet_parses() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("styles/example.noa.css");
        load_stylesheet(&path).unwrap();
        let missing = load_stylesheet(std::path::Path::new("no/such/file.noa.css"));
        assert!(missing.unwrap_err().contains("no/such/file.noa.css"));
    }
}
