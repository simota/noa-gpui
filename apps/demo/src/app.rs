use noa_gpui_core::{Appearance, Design, Event, Message, Theme, UiTree};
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
pub(crate) fn screen_with(config: Config, assets: Assets, waker: Option<Waker>) -> Box<dyn Screen> {
    Box::new(Shell::new(config, assets, waker))
}

trait DemoScreen: Screen {
    fn take_demo_switch(&mut self) -> Option<DemoScene> {
        None
    }

    #[cfg(feature = "native")]
    fn follows_system_appearance(&self) -> bool {
        true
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

    #[cfg(feature = "native")]
    fn follows_system_appearance(&self) -> bool {
        Catalog::follows_system_appearance(self)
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

#[derive(Debug, Clone, PartialEq)]
struct Look {
    theme: Theme,
    reduce_motion: bool,
}

impl Look {
    fn of(tree: &UiTree) -> Self {
        Self {
            theme: tree.theme().clone(),
            reduce_motion: tree.reduces_motion(),
        }
    }

    fn show_in(self, demo: &mut dyn DemoScreen) {
        if demo.tree().theme().appearance != self.theme.appearance {
            demo.keep_appearance(self.theme.appearance);
        }
        let tree = demo.tree_mut();
        tree.set_theme(self.theme);
        tree.set_reduce_motion(self.reduce_motion);
    }

    fn to_text(&self, system: Appearance) -> String {
        let theme = &self.theme;
        let mut fields = Vec::new();
        if theme.design != Design::default() {
            fields.push(format!("design={}", design_word(theme.design)));
        }
        if theme.accent != Theme::new(theme.design, theme.appearance).accent {
            let [r, g, b, _] = theme.accent.to_rgba8();
            fields.push(format!("accent={r:02x}{g:02x}{b:02x}"));
        }
        if theme.increased_contrast {
            fields.push("contrast=on".to_owned());
        }
        if self.reduce_motion {
            fields.push("motion=reduced".to_owned());
        }
        if theme.appearance != system {
            let appearance = match theme.appearance {
                Appearance::Light => "light",
                Appearance::Dark => "dark",
            };
            fields.push(format!("appearance={appearance}"));
        }
        fields.join(" ")
    }

    fn from_text(text: &str, system: Appearance) -> Self {
        let mut design = Design::default();
        let mut accent = None;
        let mut increased_contrast = false;
        let mut reduce_motion = false;
        let mut appearance = system;
        for field in text.split_whitespace() {
            match field.split_once('=') {
                Some(("design", word)) => {
                    let named = Design::ALL.into_iter().find(|d| design_word(*d) == word);
                    design = named.unwrap_or(design);
                }
                Some(("accent", digits)) => accent = six_hex_digits(digits).or(accent),
                Some(("contrast", "on")) => increased_contrast = true,
                Some(("motion", "reduced")) => reduce_motion = true,
                Some(("appearance", "light")) => appearance = Appearance::Light,
                Some(("appearance", "dark")) => appearance = Appearance::Dark,
                _ => {}
            }
        }
        let theme = Theme::new(design, appearance);
        let accent = accent.unwrap_or(theme.accent);
        Self {
            theme: theme
                .with_accent(accent)
                .with_increased_contrast(increased_contrast),
            reduce_motion,
        }
    }
}

fn design_word(design: Design) -> String {
    design.name().replace(' ', "")
}

fn six_hex_digits(digits: &str) -> Option<Color> {
    let well_formed = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    let rgb = u32::from_str_radix(digits, 16).ok()?;
    well_formed.then(|| Color::hex(rgb))
}

fn demo_screen(config: Config, assets: &Assets, waker: Option<Waker>) -> Box<dyn DemoScreen> {
    let meter = Meter::new(config);
    match config.scene {
        SceneKind::Ui { count } => Box::new(UiDemo::new(count, assets).metered(meter)),
        SceneKind::Catalog => Box::new(Catalog::with_waker(assets, waker).metered(meter)),
        SceneKind::MiniOs => Box::new(MiniOs::new().metered(meter)),
        kind => Box::new(Scene::new(kind, assets.clone(), meter)),
    }
}

#[cfg(feature = "native")]
struct SecondaryScreen {
    inner: Box<dyn Screen>,
    return_to_catalog: std::rc::Rc<std::cell::Cell<bool>>,
    closed_by_os: bool,
    appearance_was_chosen: bool,
}

#[cfg(feature = "native")]
impl Screen for SecondaryScreen {
    fn tree(&self) -> &UiTree {
        self.inner.tree()
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        self.inner.tree_mut()
    }

    fn handle(&mut self, message: Message, text: &mut TextStore) {
        self.inner.handle(message, text);
    }

    fn set_system_appearance(&mut self, appearance: Appearance) {
        if !self.appearance_was_chosen {
            self.inner.set_system_appearance(appearance);
        }
    }

    fn before_frame(&mut self, text: &mut TextStore) {
        self.inner.before_frame(text);
    }

    fn frame_presented(&mut self, report: &FrameReport<'_>) {
        self.inner.frame_presented(report);
    }

    fn continuous(&self) -> bool {
        self.inner.continuous()
    }

    fn background(&self) -> Color {
        self.inner.background()
    }

    fn take_window_drags(&mut self) -> Vec<noa_gpui_platform::WindowDrag> {
        self.inner.take_window_drags()
    }

    fn take_detached(&mut self) -> Option<noa_gpui_platform::Detached> {
        let detached = self.inner.take_detached()?;
        if !self.closed_by_os {
            self.return_to_catalog.set(true);
        }
        Some(detached)
    }

    fn close_requested(&mut self) {
        self.closed_by_os = true;
        self.inner.close_requested();
    }

    fn wants_close(&self) -> bool {
        self.inner.wants_close()
    }

    fn after_input(&mut self) {
        self.inner.after_input();
    }

    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        self.inner.dispatch(event, text);
    }

    fn animate(&mut self, now: f64, text: &mut TextStore) {
        self.inner.animate(now, text);
    }

    fn needs_update(&self, viewport: Size) -> bool {
        self.inner.needs_update(viewport)
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.inner.prepare(viewport, text)
    }

    fn display_list(&self) -> &DisplayList {
        self.inner.display_list()
    }

    fn text_input_area(&self) -> Option<Rect> {
        self.inner.text_input_area()
    }

    fn ime_context(&self, text: &TextStore) -> Option<noa_gpui_core::ImeContext> {
        self.inner.ime_context(text)
    }

    fn widget_count(&self) -> usize {
        self.inner.widget_count()
    }
}

fn find_switcher_widgets(tree: &UiTree) -> Vec<noa_gpui_core::WidgetId> {
    let update = tree.accessibility_update(1.0);
    let tab_node = update.nodes.iter().find_map(|(nid, node)| {
        let label = node.label()?;
        DemoScene::ALL
            .iter()
            .any(|d| label == format!("{} demo", d.name()))
            .then_some(*nid)
    });
    let Some(tab_node) = tab_node else {
        return Vec::new();
    };
    let mut stack: Vec<_> = tree.root().into_iter().collect();
    while let Some(id) = stack.pop() {
        if noa_gpui_core::access_id(id) == tab_node {
            let Some(tabs) = tree.parent(id) else {
                return Vec::new();
            };
            let mut found = vec![tabs];
            if let Some(header) = tree.parent(tabs) {
                let children = tree.children(header);
                if let Some(pos) = children.iter().position(|&c| c == tabs)
                    && let Some(&menu) = children.get(pos + 1)
                    && tree.is_hidden(menu)
                {
                    found.push(menu);
                }
            }
            return found;
        }
        stack.extend(tree.children(id));
    }
    Vec::new()
}

type LookKeeper = Box<dyn Fn(&str)>;

struct Shell {
    config: Config,
    assets: Assets,
    waker: Option<Waker>,
    demo: Box<dyn DemoScreen>,
    asked_for: Option<DemoScene>,
    open_scene_address: Option<Box<dyn Fn(&'static str)>>,
    system_appearance: Option<Appearance>,
    look_until_the_system_appearance_is_known: Option<String>,
    controls_show_the_look: bool,
    kept_look: String,
    keep_look: Option<LookKeeper>,
    bench_switch_widgets: Vec<noa_gpui_core::WidgetId>,
    #[cfg(feature = "native")]
    pending_detached: Vec<noa_gpui_platform::Detached>,
    #[cfg(feature = "native")]
    return_to_catalog: std::rc::Rc<std::cell::Cell<bool>>,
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
        let mut demo = demo_screen(config, &assets, waker.clone());
        let bench_switch_widgets = if config.bench_frames.is_some() {
            let widgets = find_switcher_widgets(demo.tree());
            for &id in &widgets {
                demo.tree_mut().set_enabled(id, false);
            }
            widgets
        } else {
            Vec::new()
        };
        Self {
            demo,
            config,
            assets,
            waker,
            asked_for: None,
            open_scene_address: None,
            system_appearance: None,
            look_until_the_system_appearance_is_known: None,
            controls_show_the_look: true,
            kept_look: String::new(),
            keep_look: None,
            bench_switch_widgets,
            #[cfg(feature = "native")]
            pending_detached: Vec::new(),
            #[cfg(feature = "native")]
            return_to_catalog: std::rc::Rc::new(std::cell::Cell::new(false)),
            #[cfg(all(feature = "native", target_os = "macos"))]
            uses_system_menu_bar: false,
            #[cfg(all(
                feature = "native",
                any(target_os = "macos", target_os = "windows", target_os = "linux")
            ))]
            system_menus_changed: false,
        }
    }

    fn remove_bench_switcher(&mut self, text: &mut TextStore) {
        for id in std::mem::take(&mut self.bench_switch_widgets) {
            self.demo.tree_mut().remove(id, text);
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

    #[cfg(any(test, target_arch = "wasm32"))]
    fn with_look(mut self, text: Option<&str>) -> Self {
        let text = text.unwrap_or_default();
        self.show_look(Look::from_text(text, Appearance::default()));
        self.look_until_the_system_appearance_is_known = Some(text.to_owned());
        self.kept_look = text.to_owned();
        self
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn keeping_looks(mut self, keep_look: impl Fn(&str) + 'static) -> Self {
        self.keep_look = Some(Box::new(keep_look));
        self
    }

    fn show_look(&mut self, look: Look) {
        look.show_in(self.demo.as_mut());
        self.controls_show_the_look = false;
    }

    fn note_choices(&mut self) {
        self.note_demo_asked_for();
        if self.keep_look.is_some() && self.look_text() != self.kept_look {
            self.keep_shown_look();
        }
    }

    fn look_text(&self) -> String {
        Look::of(self.demo.tree()).to_text(self.system_appearance.unwrap_or_default())
    }

    fn keep_shown_look(&mut self) {
        self.kept_look = self.look_text();
        if let Some(keep_look) = &self.keep_look {
            keep_look(&self.kept_look);
        }
    }

    fn note_demo_asked_for(&mut self) {
        let Some(demo) = self.demo.take_demo_switch() else {
            return;
        };
        if self.config.bench_frames.is_some() {
            return;
        }
        if self.open_scene_address.is_some() {
            self.keep_shown_look();
        }
        match &self.open_scene_address {
            Some(open_scene_address) => open_scene_address(demo.parameter()),
            None => self.asked_for = Some(demo),
        }
    }

    fn show_demo_asked_for(&mut self, text: &mut TextStore) {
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
        let look = Look::of(old);
        let tree = next.tree_mut();
        tree.set_now(old.now());
        let (interval, distance) = old.multi_click();
        tree.set_multi_click(interval, distance);
        tree.set_clipboard(old.take_clipboard());
        tree.set_stylesheet(old.stylesheet().clone());
        tree.restore_view_state(old.view_state());
        let roots: Vec<_> = old.root().into_iter().chain(old.overlays()).collect();
        for id in roots {
            old.remove(id, text);
        }
        if let Some(system) = self.system_appearance {
            next.set_system_appearance(system);
        }
        #[cfg(feature = "native")]
        if self.config.scene == SceneKind::Catalog {
            for detached in std::mem::take(&mut self.pending_detached) {
                next.adopt(detached, text);
            }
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
        self.show_look(look);
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn demos_menu(&self) -> Option<noa_gpui_core::widgets::MenuBarMenu> {
        use noa_gpui_core::widgets::{MenuBarMenu, MenuItem};
        if self.config.bench_frames.is_some() {
            return None;
        }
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
        if self.system_appearance.replace(appearance) == Some(appearance) {
            return;
        }
        self.demo.set_system_appearance(appearance);
        self.controls_show_the_look = false;
        if let Some(text) = self.look_until_the_system_appearance_is_known.take() {
            self.show_look(Look::from_text(&text, appearance));
        }
    }

    fn before_frame(&mut self, text: &mut TextStore) {
        self.remove_bench_switcher(text);
        self.show_demo_asked_for(text);
        self.demo.before_frame(text);
        self.note_choices();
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
        let appearance_was_chosen = !self.demo.follows_system_appearance();
        self.demo
            .take_window_requests()
            .into_iter()
            .map(|mut request| {
                request.screen = Box::new(SecondaryScreen {
                    inner: request.screen,
                    return_to_catalog: self.return_to_catalog.clone(),
                    closed_by_os: false,
                    appearance_was_chosen,
                });
                request
            })
            .collect()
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
        let return_requested = self.return_to_catalog.replace(false);
        if self.config.scene == SceneKind::Catalog {
            self.demo.adopt(detached, text);
        } else {
            self.pending_detached.push(detached);
            if return_requested && self.config.bench_frames.is_none() {
                self.asked_for = Some(DemoScene::Catalog);
            }
        }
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
            self.note_choices();
        } else if self.config.bench_frames.is_none()
            && let Some(&demo) = DemoScene::ALL.get(item)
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
        self.note_choices();
    }

    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        self.demo.dispatch(event, text);
        self.note_choices();
    }

    fn animate(&mut self, now: f64, text: &mut TextStore) {
        self.show_demo_asked_for(text);
        self.demo.animate(now, text);
        self.note_choices();
    }

    fn needs_update(&self, viewport: Size) -> bool {
        self.asked_for.is_some() || self.demo.needs_update(viewport)
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.remove_bench_switcher(text);
        self.show_demo_asked_for(text);
        let changed = self.demo.prepare(viewport, text);
        if std::mem::replace(&mut self.controls_show_the_look, true) {
            return changed;
        }
        self.demo.after_input();
        self.demo.prepare(viewport, text) || changed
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

/// A window that shows the demo another process serves on the socket at `path`.
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
pub fn viewer(path: std::path::PathBuf) -> App {
    use noa_gpui_platform::{RemoteLabels, RemoteScreen};
    App::new(options(), move |setup| {
        let connect = move || std::os::unix::net::UnixStream::connect(&path);
        let waker = setup.waker.clone();
        Box::new(RemoteScreen::new(connect, RemoteLabels::default(), waker))
    })
}

/// Run `app` without a window for the viewers that connect to a new socket at `path`, until
/// none was there for ten minutes.
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
pub fn serve(app: App, path: &std::path::Path) -> Result<(), String> {
    let listener = std::os::unix::net::UnixListener::bind(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let options = noa_gpui_platform::ServeOptions {
        lease: std::time::Duration::from_secs(600),
    };
    let served = app.serve(listener, options).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(path);
    served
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
    look: Option<&str>,
    keep_look: impl Fn(&str) + 'static,
) -> App {
    let look = look.map(str::to_owned);
    App::with_gpu(options(), instance, ctx, canvas, move |setup| {
        Box::new(
            screen(config, setup)
                .opening_scene_addresses(open_scene)
                .with_look(look.as_deref())
                .keeping_looks(keep_look),
        )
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

    fn choose_in_the_palette(shell: &mut Shell, text: &mut TextStore, command: &str) {
        let modifiers = Modifiers {
            command: true,
            meta: true,
            command_is_meta: true,
            ..Default::default()
        };
        for event in [
            Event::KeyDown {
                key: Key::Char('k'),
                modifiers,
            },
            Event::Text(command.into()),
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
        ] {
            shell.dispatch(event, text);
            shell.prepare(WIDE, text);
        }
        noa_gpui_platform::advance(shell, text, WIDE, 1.0);
    }

    const GREEN: Color = Color::hex(0x2f9e5b);

    fn metro_green_dark_with_more_contrast_and_less_motion() -> Look {
        Look {
            theme: Theme::new(Design::Metro, Appearance::Dark)
                .with_accent(GREEN)
                .with_increased_contrast(true),
            reduce_motion: true,
        }
    }

    fn choose_metro_green_dark_with_more_contrast_and_less_motion(
        shell: &mut Shell,
        text: &mut TextStore,
    ) {
        for control in ["Metro", "Green", "Increase contrast", "Reduce motion"] {
            press_as_assistive_technology(shell, text, WIDE, control);
        }
        choose_in_the_palette(shell, text, "Appearance: Dark");
    }

    #[test]
    fn a_design_accent_contrast_and_motion_chosen_in_one_demo_hold_in_the_others() {
        use noa_gpui_core::widgets::Button;
        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        shell.set_system_appearance(Appearance::Light);
        choose_metro_green_dark_with_more_contrast_and_less_motion(&mut shell, &mut text);
        let chosen = metro_green_dark_with_more_contrast_and_less_motion();
        assert_eq!(Look::of(shell.tree()), chosen);

        for (steps, demo) in [
            (&["Mini OS demo"][..], DemoScene::MiniOs),
            (&["Demos", "Benchmark"], DemoScene::Benchmark),
            (&["UI Catalog demo"], DemoScene::Catalog),
        ] {
            for step in steps {
                press_as_assistive_technology(&mut shell, &mut text, WIDE, step);
            }
            assert_eq!(shows(&shell), Some(demo));
            assert_eq!(Look::of(shell.tree()), chosen, "{demo:?}");
        }
        let is_chosen = |design| {
            let button = control_named(shell.tree(), design);
            shell.tree().get::<Button>(button).unwrap().is_selected()
        };
        assert!(is_chosen("Metro") && !is_chosen("Big Sur"));
        shell.set_system_appearance(Appearance::Dark);
        shell.set_system_appearance(Appearance::Light);
        assert_eq!(Look::of(shell.tree()), chosen);
    }

    fn section_highlighted_in_the_catalog(shell: &Shell) -> Option<usize> {
        use noa_gpui_core::widgets::AnchorNav;
        let mut stack: Vec<_> = shell.tree().root().into_iter().collect();
        while let Some(id) = stack.pop() {
            let nav = shell.tree().get::<AnchorNav>(id);
            if let Some(nav) = nav.filter(|nav| nav.target(50).is_some()) {
                return nav.active();
            }
            stack.extend(shell.tree().children(id));
        }
        None
    }

    #[test]
    fn the_catalog_shown_again_in_a_look_highlights_the_section_it_was_left_at() {
        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        shell.set_system_appearance(Appearance::Light);
        choose_in_the_palette(&mut shell, &mut text, "Theme");
        let left_at = section_highlighted_in_the_catalog(&shell);
        assert!(left_at.is_some_and(|section| section > 0));
        for demo in ["Benchmark demo", "UI Catalog demo"] {
            press_as_assistive_technology(&mut shell, &mut text, WIDE, demo);
        }
        assert_eq!(section_highlighted_in_the_catalog(&shell), left_at);

        let config = Config::parse(["scene=catalog"]).unwrap();
        let mut page =
            Shell::new(config, shell.assets.clone(), None).with_look(Some("design=Metro"));
        let left = shell.tree().view_state();
        page.tree_mut().restore_view_state(left);
        page.set_system_appearance(Appearance::Dark);
        page.prepare(WIDE, &mut text);
        page.dispatch(
            Event::PointerMove {
                pos: Point::new(700.0, 5.0),
            },
            &mut text,
        );
        assert_eq!(section_highlighted_in_the_catalog(&page), left_at);
    }

    #[test]
    fn a_look_survives_its_text_form() {
        let appearances = [Appearance::Light, Appearance::Dark];
        for design in Design::ALL {
            for appearance in appearances {
                let own = Theme::new(design, appearance);
                for accent in [own.accent, GREEN] {
                    for (contrast, reduce_motion) in
                        [(false, false), (false, true), (true, false), (true, true)]
                    {
                        let look = Look {
                            theme: own
                                .clone()
                                .with_accent(accent)
                                .with_increased_contrast(contrast),
                            reduce_motion,
                        };
                        for system in appearances {
                            let text = look.to_text(system);
                            assert_eq!(Look::from_text(&text, system), look, "{text:?}");
                        }
                    }
                }
            }
        }
        for system in appearances {
            let untouched = Look {
                theme: Theme::for_appearance(system),
                reduce_motion: false,
            };
            assert_eq!(untouched.to_text(system), "");
        }
        assert_eq!(
            metro_green_dark_with_more_contrast_and_less_motion().to_text(Appearance::Light),
            "design=Metro accent=2f9e5b contrast=on motion=reduced appearance=dark"
        );
        let words = Design::ALL.map(design_word).join(" ");
        assert_eq!(
            words,
            "Flat+Vibrancy BigSur LiquidGlass Aero Metro Fluent2 Noa"
        );
    }

    #[test]
    fn a_damaged_look_text_keeps_what_it_can_read() {
        for (damaged, read) in [
            ("design=Metr accent=2f9e5b", "accent=2f9e5b"),
            ("design=Metro accent=2f9e5", "design=Metro"),
            ("design=Metro accent=+2f9e5", "design=Metro"),
            ("design=Metro accent=2f9e5b00", "design=Metro"),
            ("accent=緑緑 contrast=on", "contrast=on"),
            ("contrast=yes motion=reduced", "motion=reduced"),
            ("motion appearance=dark", "appearance=dark"),
            ("appearance=dusk  size=9 =  contrast=on", "contrast=on"),
            ("design=Aero design=Metr", "design=Aero"),
            ("\u{0}", ""),
        ] {
            let look = Look::from_text(damaged, Appearance::Light);
            assert_eq!(look.to_text(Appearance::Light), read, "{damaged:?}");
        }
    }

    #[test]
    fn a_page_opens_in_the_look_it_is_given_whatever_the_system_shows() {
        let chosen = metro_green_dark_with_more_contrast_and_less_motion();
        let given = chosen.to_text(Appearance::Light);
        for demo in DemoScene::ALL {
            let scene = format!("scene={}", demo.parameter());
            let (shell, _text) = shell_at(&[&scene], WIDE);
            let mut shell = shell.with_look(Some(&given));
            assert_eq!(Look::of(shell.tree()), chosen, "{demo:?}");
            shell.set_system_appearance(Appearance::Light);
            assert_eq!(Look::of(shell.tree()), chosen, "{demo:?}");
            shell.set_system_appearance(Appearance::Light);
            assert_eq!(
                Look::of(shell.tree()),
                chosen,
                "{demo:?} restored by the browser hears of the same system appearance again"
            );

            let (shell, _text) = shell_at(&[&scene], WIDE);
            let mut shell = shell.with_look(None);
            shell.set_system_appearance(Appearance::Dark);
            assert_eq!(
                Look::of(shell.tree()),
                Look::from_text("", Appearance::Dark)
            );
            shell.set_system_appearance(Appearance::Light);
            assert_eq!(
                Look::of(shell.tree()),
                Look::from_text("", Appearance::Light),
                "{demo:?} still follows the system"
            );
        }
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
    fn where_the_address_names_the_demo_the_look_is_kept_before_leaving() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let log = Rc::new(RefCell::new(Vec::new()));
        let (shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        let (kept, opened) = (log.clone(), log.clone());
        let mut shell = shell
            .opening_scene_addresses(move |scene| {
                opened.borrow_mut().push(format!("open {scene}"));
            })
            .with_look(Some("accent=2f9e5b"))
            .keeping_looks(move |look| kept.borrow_mut().push(format!("keep {look}")));
        shell.set_system_appearance(Appearance::Light);
        let pos = Point::new(5.0, 5.0);
        shell.dispatch(Event::PointerMove { pos }, &mut text);
        assert!(log.borrow().is_empty(), "the look given is not kept again");

        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Metro");
        assert_eq!(log.take(), ["keep design=Metro accent=2f9e5b"]);

        shell.tree_mut().set_reduce_motion(true);
        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Mini OS demo");
        assert_eq!(
            log.take(),
            [
                "keep design=Metro accent=2f9e5b motion=reduced",
                "open minios"
            ]
        );
        assert_eq!(shows(&shell), Some(DemoScene::Catalog));
    }

    #[test]
    fn a_look_the_storage_refused_is_offered_again_before_another_address_opens() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;
        let log = Rc::new(RefCell::new(Vec::new()));
        let storage_works = Rc::new(Cell::new(false));
        let (shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        let (offered, opened) = (log.clone(), log.clone());
        let works = storage_works.clone();
        let mut shell = shell
            .opening_scene_addresses(move |scene| {
                opened.borrow_mut().push(format!("open {scene}"));
            })
            .with_look(None)
            .keeping_looks(move |look| {
                let outcome = if works.get() { "saved" } else { "refused" };
                offered.borrow_mut().push(format!("{outcome} {look}"));
            });
        shell.set_system_appearance(Appearance::Light);

        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Metro");
        storage_works.set(true);
        let pos = Point::new(5.0, 5.0);
        shell.dispatch(Event::PointerMove { pos }, &mut text);
        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Mini OS demo");
        assert_eq!(
            log.take(),
            ["refused design=Metro", "saved design=Metro", "open minios"]
        );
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

    #[test]
    fn switching_demos_frees_the_replaced_demos_text_layouts() {
        let (mut shell, mut text) = shell_at(&[], WIDE);
        let benchmark_layouts = text.layouts().len();
        assert!(benchmark_layouts > 0);

        click_without_the_next_frame(&mut shell, &mut text, "UI Catalog demo");
        shell.prepare(WIDE, &mut text);
        let catalog_layouts = text.layouts().len();

        click_without_the_next_frame(&mut shell, &mut text, "Mini OS demo");
        shell.prepare(WIDE, &mut text);
        let minios_layouts = text.layouts().len();

        for _ in 0..4 {
            press_as_assistive_technology(&mut shell, &mut text, WIDE, "Demos");
            press_as_assistive_technology(&mut shell, &mut text, WIDE, "Benchmark");
            assert_eq!(text.layouts().len(), benchmark_layouts);

            click_without_the_next_frame(&mut shell, &mut text, "UI Catalog demo");
            shell.prepare(WIDE, &mut text);
            assert_eq!(text.layouts().len(), catalog_layouts);

            click_without_the_next_frame(&mut shell, &mut text, "Mini OS demo");
            shell.prepare(WIDE, &mut text);
            assert_eq!(text.layouts().len(), minios_layouts);
        }
    }

    #[cfg(feature = "native")]
    #[test]
    fn catalog_os_windows_stay_working_and_detached_windows_survive_demo_switches() {
        use noa_gpui_core::widgets::{InnerWindow, Switch, TextArea, TextField};

        fn open_via_palette(shell: &mut Shell, text: &mut TextStore, query: &str) {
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
                Event::Text(query.into()),
                Event::KeyDown {
                    key: Key::Enter,
                    modifiers: Modifiers::default(),
                },
            ] {
                shell.dispatch(event, text);
                shell.prepare(WIDE, text);
            }
            noa_gpui_platform::advance(shell, text, WIDE, 1.0);
        }

        fn tear_off_inner_window(
            shell: &mut Shell,
            text: &mut TextStore,
            title: &str,
        ) -> noa_gpui_platform::WindowRequest {
            open_via_palette(shell, text, "Inner windows");
            let mut stack = shell.tree().root().into_iter().collect::<Vec<_>>();
            let mut win = None;
            while let Some(id) = stack.pop() {
                if shell
                    .tree()
                    .get::<InnerWindow>(id)
                    .is_some_and(|w| w.title() == title)
                {
                    win = Some(id);
                    break;
                }
                stack.extend(shell.tree().children(id));
            }
            let win = win.expect("inner window present");
            let r = shell.tree().window_rect(win).unwrap();
            let from = Point::new(r.x + 80.0, r.y + 12.0);
            let outside = Point::new(r.x - 400.0, r.y + 12.0);
            let button = PointerButton::Primary;
            shell.dispatch(Event::PointerMove { pos: from }, text);
            shell.dispatch(Event::PointerDown { pos: from, button }, text);
            shell.dispatch(Event::PointerMove { pos: outside }, text);
            shell.dispatch(
                Event::PointerUp {
                    pos: outside,
                    button,
                },
                text,
            );
            shell.prepare(WIDE, text);
            shell
                .take_window_requests()
                .pop()
                .expect("torn-off window requested")
        }

        fn has_text_field_with(tree: &UiTree, needle: &str) -> bool {
            let mut stack = tree.root().into_iter().collect::<Vec<_>>();
            while let Some(id) = stack.pop() {
                if tree
                    .get::<TextField>(id)
                    .is_some_and(|f| f.text().contains(needle))
                {
                    return true;
                }
                stack.extend(tree.children(id));
            }
            false
        }

        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);

        // 1. Open a Note window, write in it, switch demos: note stays usable and intact.
        open_via_palette(&mut shell, &mut text, "New Note Window");
        let mut note = shell
            .take_window_requests()
            .pop()
            .expect("note window requested");
        assert!(!note.floating);
        let note_size = Size::new(note.size.0 as f32, note.size.1 as f32);
        note.screen.prepare(note_size, &mut text);
        note.screen
            .dispatch(Event::Text("my note".into()), &mut text);

        // 2. Open the floating Inspector panel.
        open_via_palette(&mut shell, &mut text, "Panel");
        press_as_assistive_technology(&mut shell, &mut text, WIDE, "Inspector Window");
        let mut panel = shell
            .take_window_requests()
            .pop()
            .expect("floating panel requested");
        assert!(panel.floating);
        let panel_size = Size::new(panel.size.0 as f32, panel.size.1 as f32);
        panel.screen.prepare(panel_size, &mut text);

        // 3. Tear off Window 2 and edit its TextField.
        let mut torn = tear_off_inner_window(&mut shell, &mut text, "Window 2");
        let torn_size = Size::new(torn.size.0 as f32, torn.size.1 as f32);
        torn.screen.prepare(torn_size, &mut text);
        let field = control_named(torn.screen.tree(), "Sample text");
        torn.screen.tree_mut().set_focus(Some(field));
        torn.screen
            .dispatch(Event::Text("keep my edit".into()), &mut text);

        // Switch the main window to Mini OS.
        click_without_the_next_frame(&mut shell, &mut text, "Mini OS demo");
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::MiniOs));

        // Note window kept its text and its Close window button still works.
        let area = control_named(note.screen.tree(), "Note 1");
        assert_eq!(
            note.screen.tree().get::<TextArea>(area).unwrap().text(),
            "my note"
        );
        press_as_assistive_technology(note.screen.as_mut(), &mut text, note_size, "Close window");
        assert!(note.screen.wants_close());

        // Floating panel controls still work.
        let snap = control_named(panel.screen.tree(), "Snap to grid");
        let before = panel.screen.tree().get::<Switch>(snap).unwrap().is_on();
        press_as_assistive_technology(panel.screen.as_mut(), &mut text, panel_size, "Snap to grid");
        assert_ne!(
            panel.screen.tree().get::<Switch>(snap).unwrap().is_on(),
            before
        );

        // Clicking "Return to Desktop" on the torn window returns to Catalog and adopts it.
        press_as_assistive_technology(
            torn.screen.as_mut(),
            &mut text,
            torn_size,
            "Return to Desktop",
        );
        assert!(torn.screen.wants_close());
        let detached = torn
            .screen
            .take_detached()
            .expect("detached content returned");
        shell.adopt(detached, &mut text);
        assert!(shell.needs_update(WIDE));
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::Catalog));
        assert!(
            has_text_field_with(shell.tree(), "keep my edit"),
            "returned inner window kept user edits"
        );

        // Closing a torn window via the OS close button while on Benchmark preserves it
        // without yanking the user out of Benchmark, and restores it on return to Catalog.
        let mut torn_on_close = tear_off_inner_window(&mut shell, &mut text, "Window 1");
        let torn_close_size = Size::new(torn_on_close.size.0 as f32, torn_on_close.size.1 as f32);
        torn_on_close.screen.prepare(torn_close_size, &mut text);
        let field = control_named(torn_on_close.screen.tree(), "Sample text");
        torn_on_close.screen.tree_mut().set_focus(Some(field));
        torn_on_close
            .screen
            .dispatch(Event::Text("saved on close".into()), &mut text);

        click_without_the_next_frame(&mut shell, &mut text, "Benchmark demo");
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::Benchmark));

        torn_on_close.screen.close_requested();
        let detached = torn_on_close
            .screen
            .take_detached()
            .expect("closing torn window returns its content");
        shell.adopt(detached, &mut text);
        shell.prepare(WIDE, &mut text);
        assert_eq!(
            shows(&shell),
            Some(DemoScene::Benchmark),
            "OS close does not yank the user out of Benchmark"
        );

        click_without_the_next_frame(&mut shell, &mut text, "UI Catalog demo");
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::Catalog));
        assert!(
            has_text_field_with(shell.tree(), "saved on close"),
            "detached window preserved across Benchmark and adopted back into Catalog"
        );
    }

    #[test]
    fn a_benchmark_does_not_offer_or_allow_switching_demos_and_finishes_on_time() {
        use std::cell::RefCell;
        use std::rc::Rc;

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

        // Benchmark scene: switcher controls are not offered while benchmarking.
        let (mut shell, mut text) = shell_at(&["scene=ui", "bench=5"], WIDE);
        for name in [
            "Benchmark demo",
            "UI Catalog demo",
            "Mini OS demo",
            "Demo: Benchmark",
        ] {
            assert!(
                !has_control(shell.tree(), name),
                "bench should not offer {name}"
            );
        }
        #[cfg(all(feature = "native", target_os = "macos"))]
        assert!(
            !shell.app_menus().iter().any(|m| m.title == "Demos"),
            "system menu bar should not offer Demos during bench"
        );
        for _ in 0..5 {
            assert!(!shell.wants_close());
            shell.before_frame(&mut text);
            shell.prepare(WIDE, &mut text);
            shell.frame_presented(&report);
        }
        assert!(shell.wants_close());

        // Mini OS scene: Demos menu is not offered while benchmarking.
        let (mut shell, mut text) = shell_at(&["scene=minios", "bench=5"], WIDE);
        assert!(
            !has_control(shell.tree(), "Demos"),
            "Mini OS bench should not offer Demos menu"
        );
        for _ in 0..5 {
            assert!(!shell.wants_close());
            shell.before_frame(&mut text);
            shell.prepare(WIDE, &mut text);
            shell.frame_presented(&report);
        }
        assert!(shell.wants_close());

        // Catalog scene: neither in-place switch nor Web address navigation interrupts a bench.
        let opened = Rc::new(RefCell::new(Vec::new()));
        let log = opened.clone();
        let (shell, mut text) = shell_at(&["scene=catalog", "bench=5"], WIDE);
        let mut shell = shell.opening_scene_addresses(move |scene| log.borrow_mut().push(scene));
        assert!(!has_control(shell.tree(), "Mini OS demo"));
        for _ in 0..3 {
            shell.before_frame(&mut text);
            shell.prepare(WIDE, &mut text);
            shell.frame_presented(&report);
        }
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
            Event::Text("Open Mini OS".into()),
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
        ] {
            shell.dispatch(event, &mut text);
            shell.prepare(WIDE, &mut text);
        }
        assert!(
            opened.borrow().is_empty(),
            "Web navigation is ignored while benchmarking"
        );
        // Same check for desktop in-place switching (no open_scene_address).
        let (mut shell, mut text) = shell_at(&["scene=catalog", "bench=5"], WIDE);
        for _ in 0..3 {
            shell.before_frame(&mut text);
            shell.prepare(WIDE, &mut text);
            shell.frame_presented(&report);
        }
        for event in [
            Event::KeyDown {
                key: Key::Char('k'),
                modifiers: command,
            },
            Event::Text("Open Mini OS".into()),
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
        ] {
            shell.dispatch(event, &mut text);
            shell.prepare(WIDE, &mut text);
        }
        assert_eq!(shows(&shell), Some(DemoScene::Catalog));
        for _ in 0..2 {
            assert!(!shell.wants_close());
            shell.before_frame(&mut text);
            shell.prepare(WIDE, &mut text);
            shell.frame_presented(&report);
        }
        assert!(
            shell.wants_close(),
            "the 5-frame benchmark finished without restarting"
        );
    }

    #[cfg(feature = "native")]
    #[test]
    fn a_window_opened_in_a_chosen_appearance_keeps_it_from_the_system() {
        use Appearance::{Dark, Light};
        for (chosen, follows) in [("Appearance: Dark", false), ("Appearance: System", true)] {
            let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
            shell.set_system_appearance(Light);
            choose_in_the_palette(&mut shell, &mut text, chosen);
            choose_in_the_palette(&mut shell, &mut text, "New Note Window");
            let mut note = shell.take_window_requests().pop().unwrap();
            let shown = shell.tree().theme().appearance;
            note.screen.set_system_appearance(Light);
            assert_eq!(note.screen.tree().theme().appearance, shown, "{chosen}");
            note.screen.set_system_appearance(Dark);
            assert_eq!(note.screen.tree().theme().appearance, Dark, "{chosen}");
            note.screen.set_system_appearance(Light);
            let after = if follows { Light } else { Dark };
            assert_eq!(note.screen.tree().theme().appearance, after, "{chosen}");
        }
    }

    #[cfg(feature = "native")]
    #[test]
    fn a_window_keeps_an_appearance_chosen_while_the_system_had_the_same() {
        use Appearance::{Dark, Light};
        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        shell.set_system_appearance(Dark);
        choose_in_the_palette(&mut shell, &mut text, "Appearance: Light");
        shell.set_system_appearance(Light);
        choose_in_the_palette(&mut shell, &mut text, "New Note Window");
        let mut note = shell.take_window_requests().pop().unwrap();
        shell.set_system_appearance(Dark);
        note.screen.set_system_appearance(Dark);
        assert_eq!(shell.tree().theme().appearance, Light);
        assert_eq!(note.screen.tree().theme().appearance, Light);
    }

    #[test]
    fn what_a_demo_colors_itself_follows_the_system_appearance_in_the_next_frame() {
        use noa_gpui_core::widgets::LogView;
        fn log(tree: &UiTree) -> &LogView {
            let mut stack: Vec<_> = tree.root().into_iter().collect();
            while let Some(id) = stack.pop() {
                if let Some(log) = tree.get::<LogView>(id) {
                    return log;
                }
                stack.extend(tree.children(id));
            }
            panic!("the catalog shows a log");
        }
        let warning = |shell: &Shell| format!("{:?}", log(shell.tree()).line(3).unwrap());
        let (mut shell, mut text) = shell_at(&["scene=catalog"], WIDE);
        shell.set_system_appearance(Appearance::Light);
        shell.prepare(WIDE, &mut text);
        let light = warning(&shell);
        shell.set_system_appearance(Appearance::Dark);
        shell.prepare(WIDE, &mut text);
        assert_ne!(warning(&shell), light);
    }

    #[test]
    fn the_next_demo_counts_clicks_as_the_one_it_replaces() {
        let (mut shell, mut text) = shell_at(&[], WIDE);
        shell.tree_mut().set_multi_click(1.25, 9.0);
        click_without_the_next_frame(&mut shell, &mut text, "Mini OS demo");
        shell.prepare(WIDE, &mut text);
        assert_eq!(shows(&shell), Some(DemoScene::MiniOs));
        assert_eq!(shell.tree().multi_click(), (1.25, 9.0));
    }
}
