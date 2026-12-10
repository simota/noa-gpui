use noa_gpui_core::style::{
    AlignItems, FlexDirection, Rect as LayoutRect, Size as LayoutSize, length, percent,
};
use noa_gpui_core::widgets::{Container, Label, MenuItem};
use noa_gpui_core::{
    Cursor, Event, EventCx, Key, MeasureCx, MeasureInput, PaintCx, Placement, PointerButton, Role,
    Style, UiTree, Widget, WidgetId, accesskit,
};
use noa_gpui_scene::{Border, Color, Direction, Point, Rect, Size, TextLayoutId};
use noa_gpui_text::{TextStore, TextStyle};

// Fixed colors: the header is dark in either appearance.
pub const HEADER_BG: Color = Color::hex(0x1e2230);
pub const ON_HEADER: Color = Color::hex(0xd5dbea);
pub const ON_HEADER_MUTED: Color = Color::hex(0xb8c0d8);
pub const HEADER_FOCUS: Color = Color::hex(0x9db8ff);
pub const HEADER_HEIGHT: f32 = 44.0;
pub const HEADER_BUTTON: f32 = 32.0;
pub const HEADER_PAD: f32 = 10.0;
const CHEVRON: f32 = 8.0;

pub fn insert_bar_above_divider(tree: &mut UiTree, root: WidgetId, left: f32) -> WidgetId {
    let bar = tree.insert(
        Some(root),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: LayoutSize {
                width: length(12.0),
                height: length(0.0),
            },
            padding: LayoutRect {
                left: length(left),
                right: length(16.0),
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
        let white = Color::WHITE;
        let current = self.shows_current();
        let fill = if self.pressed || self.open {
            0.22
        } else if cx.is_hovered() {
            0.15
        } else if current {
            0.09
        } else {
            0.0
        };
        let box_marking_the_shown_demo = Border {
            width: if current { 1.0 } else { 0.0 },
            color: white.with_alpha(if self.part == Part::Menu { 0.18 } else { 0.45 }),
        };
        cx.rounded_rect(
            bounds,
            8.0,
            white.with_alpha(fill),
            box_marking_the_shown_demo,
        );
        if let Some((id, size)) = self.label {
            cx.text(
                Rect::new(
                    HEADER_PAD,
                    (bounds.height - size.height) / 2.0,
                    size.width,
                    size.height,
                ),
                id,
                if current { white } else { ON_HEADER },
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
                ON_HEADER,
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
