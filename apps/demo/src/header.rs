use noa_gpui_core::style::{
    AlignItems, FlexDirection, Rect as LayoutRect, Size as LayoutSize, auto, length, percent,
};
use noa_gpui_core::widgets::{Container, Label, MenuItem, Truncation};
use noa_gpui_core::{
    Cursor, Event, EventCx, Key, MeasureCx, MeasureInput, PaintCx, Placement, PointerButton, Role,
    Style, StylePatch, UiTree, Widget, WidgetId, accesskit,
};
use noa_gpui_scene::{Border, Color, Direction, Point, Rect, Size, TextLayoutId};
use noa_gpui_text::{TextStore, TextStyle};

use crate::bench::RUN_SHORTCUT;

// Fixed colors: the header is dark in either appearance.
pub const HEADER_BG: Color = Color::hex(0x1e2230);
pub const ON_HEADER: Color = Color::hex(0xd5dbea);
pub const ON_HEADER_MUTED: Color = Color::hex(0xb8c0d8);
pub const HEADER_FOCUS: Color = Color::hex(0x9db8ff);
pub const HEADER_HEIGHT: f32 = 44.0;
pub const HEADER_BUTTON: f32 = 32.0;
pub const HEADER_PAD: f32 = 10.0;
const HEADER_LEFT: f32 = 16.0;
const HEADER_RIGHT: f32 = 16.0;
const HEADER_GAP: f32 = 12.0;
const COMPACT_HEADER_GAP: f32 = 8.0;
const TOOLS_GAP: f32 = 8.0;
const CHOSEN_FILL: Color = Color::hex(0xe8ebf4);
const HOVERED_FILL: Color = Color::hex(0x2f3547);
const PRESSED_FILL: Color = Color::hex(0x3a4157);
const CHEVRON: f32 = 8.0;

pub fn insert_bar_above_divider(tree: &mut UiTree, root: WidgetId, left: f32) -> WidgetId {
    let bar = tree.insert(
        Some(root),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: LayoutSize {
                width: length(HEADER_GAP),
                height: length(0.0),
            },
            padding: LayoutRect {
                left: length(left),
                right: length(HEADER_RIGHT),
                top: length(0.0),
                bottom: length(0.0),
            },
            size: LayoutSize {
                width: percent(1.0),
                height: length(HEADER_HEIGHT),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .background(HEADER_BG),
    );
    tree.insert(
        Some(root),
        Container::new(Style {
            size: LayoutSize {
                width: percent(1.0),
                height: length(1.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .background(Role::Separator),
    );
    bar
}

pub fn brand_title() -> Label {
    Label::new("noa-gpui")
        .font_size(17.0)
        .weight(700)
        .color(Color::WHITE)
}

pub fn renderer_status() -> Label {
    Label::new("").font_size(12.0).color(ON_HEADER_MUTED)
}

pub fn status_spacer() -> Container {
    Container::new(Style {
        flex_grow: 1.0,
        ..Default::default()
    })
}

pub struct Header {
    pub bar: WidgetId,
    pub tools: WidgetId,
    pub status: WidgetId,
    switcher: Switcher,
}

impl Header {
    pub fn insert(tree: &mut UiTree, root: WidgetId, current: DemoScene) -> Self {
        let bar = insert_bar_above_divider(tree, root, HEADER_LEFT);
        tree.insert(Some(bar), brand_title());
        let switcher = Switcher::insert(tree, bar, current);
        let tools = tree.insert(
            Some(bar),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                gap: LayoutSize {
                    width: length(TOOLS_GAP),
                    height: length(0.0),
                },
                min_size: LayoutSize {
                    width: length(0.0),
                    height: auto(),
                },
                ..Default::default()
            }),
        );
        tree.insert(Some(bar), status_spacer());
        let status = tree.insert(Some(bar), renderer_status().truncation(Truncation::Tail));
        Self {
            bar,
            tools,
            status,
            switcher,
        }
    }

    pub fn set_compact(&self, tree: &mut UiTree, compact: bool) {
        self.switcher.set_compact(tree, compact);
        let mut gaps = StylePatch::EMPTY;
        gaps.column_gap = compact.then_some(COMPACT_HEADER_GAP);
        tree.set_inline_style(self.bar, gaps);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoScene {
    Benchmark,
    Catalog,
    MiniOs,
}

impl DemoScene {
    pub const ALL: [Self; 3] = [Self::Benchmark, Self::Catalog, Self::MiniOs];

    pub fn name(self) -> &'static str {
        match self {
            Self::Benchmark => "Benchmark",
            Self::Catalog => "UI Catalog",
            Self::MiniOs => "Mini OS",
        }
    }

    pub fn command(self) -> String {
        format!("Open {}", self.name())
    }

    pub fn from_command(command: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.command() == command)
    }

    pub fn parameter(self) -> &'static str {
        match self {
            Self::Benchmark => "ui",
            Self::Catalog => "catalog",
            Self::MiniOs => "minios",
        }
    }

    #[cfg(any(test, all(feature = "native", target_os = "macos")))]
    pub fn of(kind: crate::scene::SceneKind) -> Option<Self> {
        use crate::scene::SceneKind;
        match kind {
            SceneKind::Ui { .. } => Some(Self::Benchmark),
            SceneKind::Catalog => Some(Self::Catalog),
            SceneKind::MiniOs => Some(Self::MiniOs),
            SceneKind::Showcase | SceneKind::Stress { .. } => None,
        }
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|d| *d == self)
            .expect("listed in ALL")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemoChosen(pub DemoScene);

pub struct Switcher {
    tabs: WidgetId,
    menu: WidgetId,
}

impl Switcher {
    pub fn insert(tree: &mut UiTree, header: WidgetId, current: DemoScene) -> Self {
        let tabs = tree.insert(
            Some(header),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                gap: LayoutSize {
                    width: length(2.0),
                    height: length(0.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            }),
        );
        for demo in DemoScene::ALL {
            tree.insert(Some(tabs), SwitchButton::new(Part::Tab(demo), current));
        }
        let menu = tree.insert(Some(header), SwitchButton::new(Part::Menu, current));
        tree.set_hidden(menu, true);
        Self { tabs, menu }
    }

    pub fn set_compact(&self, tree: &mut UiTree, no_room_for_a_button_each: bool) {
        tree.set_hidden(self.tabs, no_room_for_a_button_each);
        tree.set_hidden(self.menu, !no_room_for_a_button_each);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Tab(DemoScene),
    Menu,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SwitchColors {
    fill: Color,
    text: Color,
}

struct SwitchButton {
    part: Part,
    current: DemoScene,
    pressed: bool,
    open: bool,
    label: Option<(TextLayoutId, Size)>,
}

impl SwitchButton {
    fn new(part: Part, current: DemoScene) -> Self {
        Self {
            part,
            current,
            pressed: false,
            open: false,
            label: None,
        }
    }

    fn shows_current(&self) -> bool {
        self.part == Part::Menu || self.part == Part::Tab(self.current)
    }

    fn colors(&self, hovered: bool) -> SwitchColors {
        let (fill, text) = if self.shows_current() {
            (CHOSEN_FILL, HEADER_BG)
        } else if self.pressed {
            (PRESSED_FILL, Color::WHITE)
        } else if hovered {
            (HOVERED_FILL, ON_HEADER)
        } else {
            (Color::TRANSPARENT, ON_HEADER)
        };
        SwitchColors { fill, text }
    }

    fn name(&self) -> &'static str {
        match self.part {
            Part::Tab(demo) => demo.name(),
            Part::Menu => self.current.name(),
        }
    }

    fn activate(&mut self, cx: &mut EventCx) {
        match self.part {
            Part::Tab(demo) => self.choose(cx, demo),
            Part::Menu => {
                self.open = true;
                let items = DemoScene::ALL
                    .iter()
                    .map(|d| MenuItem::new(d.name()))
                    .collect();
                let anchor = cx.window_rect();
                cx.open_menu(
                    items,
                    Placement::Below(anchor),
                    anchor.width,
                    Some(self.current.index()),
                );
            }
        }
        cx.request_paint();
        cx.set_handled();
    }

    fn choose(&self, cx: &mut EventCx, demo: DemoScene) {
        if demo != self.current {
            cx.emit(DemoChosen(demo));
        }
    }
}

impl Widget for SwitchButton {
    fn style(&self) -> Style {
        Style {
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn measures(&self) -> bool {
        true
    }

    fn measure(&mut self, cx: &mut MeasureCx, _input: MeasureInput) -> Size {
        if let Some((old, _)) = self.label.take() {
            cx.text.remove(old);
        }
        let weight = if self.shows_current() { 600 } else { 400 };
        let id = cx
            .text
            .create(self.name(), TextStyle::new(14.0).weight(weight), None);
        let size = cx.text.size(id);
        self.label = Some((id, size));
        let chevron = if self.part == Part::Menu {
            6.0 + CHEVRON
        } else {
            0.0
        };
        Size::new(size.width + 2.0 * HEADER_PAD + chevron, HEADER_BUTTON)
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let SwitchColors { fill, text } = self.colors(cx.is_hovered());
        cx.rounded_rect(bounds, 8.0, fill, Border::default());
        if let Some((id, size)) = self.label {
            cx.text(
                Rect::new(
                    HEADER_PAD,
                    (bounds.height - size.height) / 2.0,
                    size.width,
                    size.height,
                ),
                id,
                text,
            );
        }
        if self.part == Part::Menu {
            cx.chevron(
                Rect::new(
                    bounds.width - HEADER_PAD - CHEVRON,
                    bounds.height / 2.0 - 2.0,
                    CHEVRON,
                    4.5,
                ),
                Direction::Down,
                1.6,
                text,
            );
        }
        if cx.is_focused() {
            cx.rounded_rect(
                Rect::new(-3.0, -3.0, bounds.width + 6.0, bounds.height + 6.0),
                11.0,
                Color::TRANSPARENT,
                Border {
                    width: 2.0,
                    color: HEADER_FOCUS,
                },
            );
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        match event {
            Event::CaptureLost => {
                if std::mem::take(&mut self.pressed) {
                    cx.request_paint();
                }
            }
            Event::HoverChanged(_) => cx.request_paint(),
            Event::PointerDown {
                button: PointerButton::Primary,
                ..
            } => match self.part {
                Part::Menu => self.activate(cx),
                Part::Tab(_) => {
                    self.pressed = true;
                    cx.capture_pointer();
                    cx.request_paint();
                    cx.set_handled();
                }
            },
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed => {
                self.pressed = false;
                cx.release_pointer();
                if cx.contains(*pos) {
                    self.activate(cx);
                } else {
                    cx.request_paint();
                    cx.set_handled();
                }
            }
            Event::KeyDown { key, modifiers }
                if self.current == DemoScene::Benchmark
                    && RUN_SHORTCUT.matches(*key, *modifiers) => {}
            Event::KeyDown {
                key: Key::Space | Key::Enter,
                ..
            }
            | Event::Activate => self.activate(cx),
            Event::KeyDown {
                key: Key::ArrowDown,
                ..
            } if self.part == Part::Menu => self.activate(cx),
            Event::MenuClosed { chosen } => {
                self.open = false;
                cx.request_paint();
                if let Some(demo) = chosen.and_then(|i| DemoScene::ALL.get(i)) {
                    self.choose(cx, *demo);
                }
            }
            _ => {}
        }
    }

    fn cursor(&self, _local: Point, _size: Size) -> Option<Cursor> {
        Some(Cursor::Pointer)
    }

    fn tooltip(&self, _local: Point) -> Option<String> {
        Some(match self.part {
            Part::Menu => "Go to another demo".to_owned(),
            Part::Tab(demo) if demo == self.current => format!("{} is the demo shown", demo.name()),
            Part::Tab(demo) => format!("Go to the {} demo", demo.name()),
        })
    }

    fn focusable(&self) -> bool {
        true
    }

    fn accessibility_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Button)
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        match self.part {
            Part::Tab(demo) => {
                node.set_label(format!("{} demo", demo.name()));
                node.set_toggled(if demo == self.current {
                    accesskit::Toggled::True
                } else {
                    accesskit::Toggled::False
                });
            }
            Part::Menu => {
                node.set_label(format!("Demo: {}", self.current.name()));
                node.set_has_popup(accesskit::HasPopup::Menu);
                node.set_expanded(self.open);
            }
        }
        node.add_action(accesskit::Action::Click);
    }

    fn removed(&mut self, text: &mut TextStore) {
        if let Some((id, _)) = self.label.take() {
            text.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noa_gpui_core::Modifiers;
    use noa_gpui_core::theme::{MARK_CONTRAST, TEXT_CONTRAST, contrast, over};
    use noa_gpui_text::FontOptions;

    fn laid_out(current: DemoScene, width: f32, compact: bool) -> (UiTree, Header, TextStore) {
        let mut tree = UiTree::new();
        let as_wide_as_the_window = Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: percent(1.0),
                height: percent(1.0),
            },
            ..Default::default()
        };
        let root = tree.insert(None, Container::new(as_wide_as_the_window));
        let header = Header::insert(&mut tree, root, current);
        header.set_compact(&mut tree, compact);
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        tree.prepare(Size::new(width, 640.0), &mut text);
        (tree, header, text)
    }

    #[test]
    fn the_chosen_demo_is_a_filled_selection_that_reads() {
        let button = |part, pressed| SwitchButton {
            pressed,
            ..SwitchButton::new(part, DemoScene::Benchmark)
        };
        let chosen = Part::Tab(DemoScene::Benchmark);
        let other = Part::Tab(DemoScene::Catalog);
        let ink = Color::hex(0xd5dbea);
        for (state, part, pressed, hovered, fill, text) in [
            (
                "chosen",
                chosen,
                false,
                false,
                Color::hex(0xe8ebf4),
                HEADER_BG,
            ),
            (
                "menu",
                Part::Menu,
                false,
                false,
                Color::hex(0xe8ebf4),
                HEADER_BG,
            ),
            ("other", other, false, false, Color::TRANSPARENT, ink),
            ("hovered", other, false, true, Color::hex(0x2f3547), ink),
            (
                "pressed",
                other,
                true,
                true,
                Color::hex(0x3a4157),
                Color::WHITE,
            ),
        ] {
            let colors = button(part, pressed).colors(hovered);
            assert_eq!(colors, SwitchColors { fill, text }, "{state}");
            let ground = over(colors.fill, HEADER_BG);
            let reads = contrast(colors.text, ground);
            assert!(reads >= TEXT_CONTRAST, "{state}: {reads:.2}");
        }
        let stands_out = contrast(button(chosen, false).colors(false).fill, HEADER_BG);
        assert!(stands_out >= MARK_CONTRAST, "{stands_out:.2}");
    }

    #[test]
    fn the_brand_and_the_demo_buttons_are_at_the_same_place_in_every_demo() {
        let places = DemoScene::ALL.map(|demo| {
            let (tree, header, _text) = laid_out(demo, 1280.0, false);
            let [brand, tabs, menu, tools, _spacer, status] = tree.children(header.bar) else {
                panic!("brand, demo buttons, demo menu, tools, spacer and status");
            };
            assert_eq!((*tools, *status), (header.tools, header.status));
            assert!(tree.is_hidden(*menu));
            let bar = tree.window_rect(header.bar).unwrap();
            assert_eq!((bar.y, bar.height), (0.0, HEADER_HEIGHT));
            let brand = tree.window_rect(*brand).unwrap();
            assert_eq!(brand.x, HEADER_LEFT);
            (brand, tree.window_rect(*tabs).unwrap().x)
        });
        assert_eq!(places[0], places[1]);
        assert_eq!(places[0], places[2]);
    }

    #[test]
    fn a_long_renderer_name_ends_in_an_ellipsis_inside_the_bar() {
        let name = "WebGL2 (ANGLE Metal Renderer: Apple M3 Max) · 5 widgets";
        for width in [600.0, 680.0, 760.0] {
            for demo in DemoScene::ALL {
                let (mut tree, header, mut text) = laid_out(demo, width, false);
                let [brand, tabs, ..] = *tree.children(header.bar) else {
                    panic!("brand and demo buttons");
                };
                let mut unshrunk = vec![brand, tabs];
                unshrunk.extend(tree.children(tabs));
                let places = |tree: &UiTree| -> Vec<Rect> {
                    (unshrunk.iter())
                        .map(|&id| tree.window_rect(id).unwrap())
                        .collect()
                };
                let without_a_status = places(&tree);
                tree.update::<Label, _>(header.status, |l, cx| l.set_text(cx, name));
                tree.prepare(Size::new(width, 640.0), &mut text);
                assert_eq!(places(&tree), without_a_status, "{demo:?} at {width}");

                let status = tree.window_rect(header.status).unwrap();
                let buttons = tree.window_rect(tabs).unwrap();
                assert!(
                    buttons.right() + HEADER_GAP <= status.x
                        && status.right() <= width - HEADER_RIGHT,
                    "{demo:?} at {width}: {buttons:?} {status:?}"
                );
                let shown = tree.get::<Label>(header.status).unwrap().shown_text();
                let start = shown.strip_suffix('…').expect(shown);
                assert!(
                    start.starts_with("WebGL2") && name.starts_with(start),
                    "{demo:?} at {width}: {shown}"
                );
            }
        }
    }

    #[test]
    fn return_with_or_without_command_works_the_switcher_outside_the_benchmark() {
        let command = Modifiers {
            command: true,
            ..Default::default()
        };
        for current in [DemoScene::Catalog, DemoScene::MiniOs] {
            for modifiers in [Modifiers::default(), command] {
                let case = format!("{current:?}, {modifiers:?}");
                let key = Key::Enter;

                let (mut tree, header, mut text) = laid_out(current, 1280.0, false);
                let benchmark = tree.children(header.switcher.tabs)[0];
                tree.set_focus(Some(benchmark));
                tree.dispatch(Event::KeyDown { key, modifiers }, &mut text);
                let chosen: Vec<DemoChosen> = (tree.take_messages().iter())
                    .filter_map(|message| message.downcast_ref().copied())
                    .collect();
                assert_eq!(chosen, [DemoChosen(DemoScene::Benchmark)], "{case}");

                let (mut tree, header, mut text) = laid_out(current, 320.0, true);
                tree.set_focus(Some(header.switcher.menu));
                tree.dispatch(Event::KeyDown { key, modifiers }, &mut text);
                assert_eq!(tree.overlays().count(), 1, "{case}");
            }
        }
    }

    #[test]
    fn the_compact_header_has_room_for_two_tools_at_320_points() {
        for demo in DemoScene::ALL {
            let (mut tree, header, mut text) = laid_out(demo, 320.0, true);
            tree.set_hidden(header.status, true);
            for width in [HEADER_BUTTON, HEADER_BUTTON + 4.0] {
                let tool = Container::row().width(width).height(HEADER_BUTTON);
                tree.insert(Some(header.tools), tool);
            }
            tree.prepare(Size::new(320.0, 640.0), &mut text);
            let menu = tree.window_rect(header.switcher.menu).unwrap();
            let tools: Vec<Rect> = (tree.children(header.tools).iter())
                .map(|&tool| tree.window_rect(tool).unwrap())
                .collect();
            assert!(menu.right() <= tools[0].x, "{demo:?}: {menu:?} {tools:?}");
            assert_eq!(tools[1].x - tools[0].right(), TOOLS_GAP, "{demo:?}");
            assert_eq!(tools[1].width, HEADER_BUTTON + 4.0, "{demo:?}");
            assert!(tools[1].right() <= 304.0, "{demo:?}: {tools:?}");
        }
    }
}
