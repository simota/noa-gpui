use noa_gpui_core::animation::{Easing, Transition};
use noa_gpui_core::style::{
    AlignItems, FlexDirection, Rect as LayoutRect, Size as LayoutSize, auto, length, percent,
};
use noa_gpui_core::widgets::{
    Button, ButtonClicked, CheckState, Checkbox, CheckboxChanged, Container, FileDialogRequested,
    FileDropZone, FilesDropped, Label, MenuBar, Pressable, SegmentMode, SegmentedControl,
    SelectionChanged, TextArea, TextField,
};
use noa_gpui_core::{
    Appearance, Cursor, Design, DragData, Event, MeasureCx, MeasureInput, Message,
    OverlayDismissed, OverlayOptions, Placement, Role, Shortcut, ShortcutPressed, Style, Theme,
    UiTree, WidgetId,
};
use noa_gpui_core::{EventCx, PaintCx, UpdateCx, Widget};
use noa_gpui_scene::{Border, BoxShadow, Color, Point, Rect, Size, TextLayoutId};
use noa_gpui_text::{TextStore, TextStyle};

use super::kit::{
    DIVIDER, Kit, NavItem, NavSelected, fluid_width, gap, overlay_panel, result_label, row_style,
    set_result, swatch, window_rect,
};
#[cfg(feature = "native")]
use super::note_window::next_note;
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 9] = [
    SectionSpec {
        title: "Theme",
        lead: "Widgets take colors by role (Role::Text, Role::Accent, …) or as fixed colors, and \
               round corners through Theme::corner. UiTree::set_theme switches the design, light \
               / dark and the accent, and repaints everything.",
        guide: &[
            (
                "Design",
                "Flat + Vibrancy, Big Sur, Liquid Glass, Aero, Metro, Fluent 2 or Noa.",
            ),
            ("System", "Follows the OS appearance."),
            ("Increase contrast", "Draws control borders at 3:1 or more."),
            ("Reduce motion", "Makes transitions jump to their end."),
        ],
        build: theme,
    },
    SectionSpec {
        title: "Disabled state",
        lead: "UiTree::set_enabled(id, false) disables a whole subtree: it draws dimmed, ignores \
               the pointer, and drops out of Tab order. A focused widget loses focus when it is \
               disabled.",
        guide: &[],
        build: disabled,
    },
    SectionSpec {
        title: "Overlay",
        lead: "UiTree::open_overlay adds a separate root drawn above the main tree and hit-tested \
               first. It sizes to its content and is placed next to an anchor, flipping to stay \
               in the window.",
        guide: &[
            ("An outside click or [Escape]", "Closes menus and popovers."),
            ("Modal overlays", "Block everything below."),
        ],
        build: overlay,
    },
    SectionSpec {
        title: "Shadows",
        lead: "PaintCx::box_shadow draws a box's soft shadow as CSS and gpui describe one: color, \
               offset, blur radius and spread. The quad shader blurs the rounded rectangle with \
               a Gaussian in closed form, so it costs one quad.",
        guide: &[],
        build: shadows,
    },
    SectionSpec {
        title: "Animation",
        lead: "A widget asks for frames with request_animation_frame and gets \
               Event::AnimationFrame until it stops asking; with nothing animating the app draws \
               nothing. Transition interpolates values with easing.",
        guide: &[],
        build: animation,
    },
    SectionSpec {
        title: "Keyboard",
        lead: "Focus groups (radio buttons, segments, toolbars) and shortcuts registered on the \
               tree.",
        guide: &[
            (
                "[Left] [Right] [Up] [Down]",
                "Move focus inside a focus group.",
            ),
            ("[Tab]", "Treats a focus group as a single stop."),
            (
                "Shortcuts registered on the tree",
                "Fire when the focused widget does not handle the key.",
            ),
        ],
        build: keyboard,
    },
    SectionSpec {
        title: "Text editing",
        lead: "TextEditor is the editing model behind TextField and TextArea: grapheme-safe \
               selection, word and line movement, undo / redo with typing grouped into steps, \
               and the clipboard (the OS clipboard on desktop, an in-app one on the Web).",
        guide: &[],
        build: text_editing,
    },
    SectionSpec {
        title: "Drag and drop",
        lead: "A widget starts a drag with start_drag; widgets under the pointer get DragOver and \
               accept with accept_drop; the target gets Drop and the source DragEnd. Files \
               dragged in from the OS arrive the same way.",
        guide: &[],
        build: drag_and_drop,
    },
    SectionSpec {
        title: "Windows",
        lead: "A screen asks the app for more windows. Each window keeps its own focus, IME and \
               theme; the GPU device and the fonts are shared.",
        guide: &[],
        build: windows,
    },
];

const ACCENTS: [(&str, Color); 5] = [
    ("Blue", noa_gpui_core::theme::DEFAULT_ACCENT),
    ("Purple", Color::hex(0x8e5bd8)),
    ("Pink", Color::hex(0xd6455d)),
    ("Orange", Color::hex(0xe8812d)),
    ("Green", Color::hex(0x2f9e5b)),
];

struct ThemeDemo {
    designs: [WidgetId; Design::ALL.len()],
    appearance: WidgetId,
    accents: Vec<(WidgetId, Color)>,
    contrast: WidgetId,
    motion: WidgetId,
    follow_system: bool,
    shown: Option<ShownLook>,
}

#[derive(Debug, Clone, PartialEq)]
struct ShownLook {
    theme: Theme,
    reduce_motion: bool,
    follow_system: bool,
}

fn view_menu_follows_system(tree: &UiTree) -> Option<bool> {
    let children = tree.children(tree.root()?);
    let app_menus = children.iter().find_map(|&id| tree.get::<MenuBar>(id))?;
    let view = app_menus.menus().iter().find(|menu| menu.title == "View")?;
    let mut items = view.items.iter();
    let appearance = items.find(|item| item.label() == "Appearance")?;
    let mut choices = appearance.submenu_items().iter();
    let system = choices.find(|choice| choice.label() == "System")?;
    Some(system.is_checked())
}

impl ThemeDemo {
    fn look(&self, tree: &UiTree) -> ShownLook {
        ShownLook {
            theme: tree.theme().clone(),
            reduce_motion: tree.reduces_motion(),
            follow_system: self.follow_system,
        }
    }

    fn sync(&mut self, tree: &mut UiTree) {
        let look = self.look(tree);
        self.shown = Some(look.clone());
        let ShownLook {
            theme,
            reduce_motion,
            ..
        } = look;
        for (i, &id) in self.designs.iter().enumerate() {
            let selected = Design::ALL[i] == theme.design;
            tree.update::<Button, _>(id, |b, cx| b.set_selected(cx, selected));
        }
        let target = if self.follow_system {
            2
        } else {
            match theme.appearance {
                Appearance::Light => 0,
                Appearance::Dark => 1,
            }
        };
        let needs_appearance = tree
            .get::<SegmentedControl>(self.appearance)
            .is_some_and(|s| s.selected().get(target) != Some(&true));
        if needs_appearance {
            tree.update::<SegmentedControl, _>(self.appearance, |s, cx| {
                s.set_selected(cx, &[target])
            });
        }
        for &(id, color) in &self.accents {
            let selected = theme.accent == color;
            tree.update::<Pressable, _>(id, |p, cx| p.set_selected(cx, selected));
        }
        for (checkbox, on) in [
            (self.contrast, theme.increased_contrast),
            (self.motion, reduce_motion),
        ] {
            let wanted = if on { CheckState::On } else { CheckState::Off };
            let shows_another = tree
                .get::<Checkbox>(checkbox)
                .is_some_and(|c| c.state() != wanted);
            if shows_another {
                tree.update::<Checkbox, _>(checkbox, |c, cx| c.set_state(cx, wanted));
            }
        }
    }
}

impl Demo for ThemeDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(CheckboxChanged(state)) = message.downcast_ref::<CheckboxChanged>() {
            let on = *state == CheckState::On;
            if message.source == self.contrast {
                let theme = cx.tree.theme().clone().with_increased_contrast(on);
                cx.tree.set_theme(theme);
            } else if message.source == self.motion {
                cx.tree.set_reduce_motion(on);
            } else {
                return false;
            }
            self.sync(cx.tree);
            return true;
        }
        if message.source == self.appearance
            && let Some(&SelectionChanged(index)) = message.downcast_ref()
        {
            let current = cx.tree.theme().clone();
            let theme = match index {
                0 => {
                    *cx.follow_system = false;
                    self.follow_system = false;
                    current.with_appearance(Appearance::Light)
                }
                1 => {
                    *cx.follow_system = false;
                    self.follow_system = false;
                    current.with_appearance(Appearance::Dark)
                }
                _ => {
                    *cx.follow_system = true;
                    self.follow_system = true;
                    current.with_appearance(cx.system_appearance)
                }
            };
            cx.tree.set_theme(theme);
            self.sync(cx.tree);
            return true;
        }
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        let source = message.source;
        let current = cx.tree.theme().clone();
        let theme = if let Some(i) = self.designs.iter().position(|&b| b == source) {
            current.with_design(Design::ALL[i])
        } else if let Some(&(_, accent)) = self.accents.iter().find(|(id, _)| *id == source) {
            current.with_accent(accent)
        } else {
            return false;
        };
        cx.tree.set_theme(theme);
        self.sync(cx.tree);
        true
    }

    fn app_menu_chosen(&mut self, cx: &mut DemoCx, _path: &str) {
        self.follow_system = *cx.follow_system;
        self.sync(cx.tree);
    }

    fn after_input(&mut self, tree: &mut UiTree) {
        if let Some(follows) = view_menu_follows_system(tree) {
            self.follow_system = follows;
        }
        if self.shown != Some(self.look(tree)) {
            self.sync(tree);
        }
    }
}

fn theme(kit: &mut Kit) -> Box<dyn Demo> {
    let initial = kit.tree.theme().clone();
    let design = kit.card(
        "`Theme::default()\n\
         .with_design(Design::Metro)` Also FlatVibrancy, BigSur, LiquidGlass, Aero, Fluent2 \
         and Noa.",
    );
    let row = kit
        .tree
        .insert(Some(design), Container::new(row_style(8.0)));
    let designs = Design::ALL.map(|d| {
        kit.tree.insert(
            Some(row),
            Button::new(d.name()).selected(d == initial.design),
        )
    });

    let appearance_card = kit.card("Appearance: Light / Dark / System");
    let appearance = kit.tree.insert(
        Some(appearance_card),
        SegmentedControl::new(["Light", "Dark", "System"], SegmentMode::SelectOne)
            .with_selected(&[2]),
    );
    kit.tree.set_accessible_label(appearance, "Appearance");

    let accent = kit.card(
        "`Theme::default()\n\
         .with_accent(Color::hex(0x2f9e5b))` This accent is Green. Purple is #8E5BD8, Pink \
         #D6455D and Orange #E8812D. Blue is the default.",
    );
    let row = kit
        .tree
        .insert(Some(accent), Container::new(row_style(8.0)));
    let accents = ACCENTS
        .iter()
        .map(|&(name, color)| {
            let chip = kit.tree.insert(
                Some(row),
                Pressable::new(Style {
                    gap: gap(6.0, 0.0),
                    padding: LayoutRect {
                        left: length(8.0),
                        right: length(10.0),
                        top: length(5.0),
                        bottom: length(5.0),
                    },
                    align_items: AlignItems::CENTER,
                    ..Default::default()
                })
                .label(name)
                .selected(initial.accent == color),
            );
            kit.tree.insert(
                Some(chip),
                swatch(12.0, 12.0)
                    .background(color)
                    .border(1.0, DIVIDER)
                    .radius(6.0),
            );
            kit.tree
                .insert(Some(chip), Label::new(name).font_size(14.0).weight(500));
            (chip, color)
        })
        .collect();

    let settings = kit.card(
        "`Theme::default()\n\
         .with_increased_contrast(true)` · `tree.set_reduce_motion(true)` Both are for \
         accessibility.",
    );
    let column = kit.tree.insert(
        Some(settings),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            ..Default::default()
        }),
    );
    let contrast = kit.tree.insert(
        Some(column),
        Checkbox::new("Increase contrast").checked(initial.increased_contrast),
    );
    let motion = kit
        .tree
        .insert(Some(column), Checkbox::new("Reduce motion"));

    let roles = kit
        .card("`tree.theme().color(Role::Accent)` Each role has its color in the current theme.");
    let list = kit.tree.insert(
        Some(roles),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 6.0),
            ..Default::default()
        }),
    );
    for (role, name) in [
        (Role::Background, "Background"),
        (Role::Surface, "Surface"),
        (Role::SurfaceAlt, "SurfaceAlt"),
        (Role::Text, "Text"),
        (Role::Muted, "Muted"),
        (Role::Accent, "Accent"),
        (Role::Outline, "Outline"),
        (Role::Separator, "Separator"),
        (Role::FocusRing, "FocusRing"),
        (Role::Selection, "Selection"),
    ] {
        let row = kit.tree.insert(Some(list), Container::new(row_style(10.0)));
        kit.tree.insert(
            Some(row),
            swatch(28.0, 20.0)
                .background(role)
                .border(1.0, DIVIDER)
                .radius(4.0),
        );
        kit.tree.insert(Some(row), Label::new(name).font_size(13.0));
    }
    Box::new(ThemeDemo {
        designs,
        appearance,
        accents,
        contrast,
        motion,
        follow_system: true,
        shown: None,
    })
}

struct DisabledDemo {
    toggle: WidgetId,
    group: WidgetId,
    save: WidgetId,
    status: WidgetId,
    enabled: bool,
}

impl Demo for DisabledDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        if message.source == self.save {
            set_result(cx.tree, self.status, "Status", "enabled · saved address");
            return true;
        }
        if message.source != self.toggle {
            return false;
        }
        self.enabled = !self.enabled;
        cx.tree.set_enabled(self.group, self.enabled);
        let (label, status) = if self.enabled {
            ("Disable the group", "enabled")
        } else {
            ("Enable the group", "disabled")
        };
        cx.tree
            .update::<Button, _>(self.toggle, |b, cx| b.set_label(cx, label));
        set_result(cx.tree, self.status, "Status", status);
        true
    }
}

fn disabled(kit: &mut Kit) -> Box<dyn Demo> {
    let content = kit.card("`tree.set_enabled(group, false)`");
    let toggle = kit
        .tree
        .insert(Some(content), Button::new("Disable the group"));
    let group = kit.tree.insert(
        Some(content),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            padding: LayoutRect::length(12.0),
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            ..Default::default()
        })
        .background(Role::SurfaceAlt)
        .radius(8.0),
    );
    kit.tree
        .insert(Some(group), Label::new("Shipping address").weight(600));
    let street = kit
        .tree
        .insert(Some(group), TextField::new("Street", 240.0));
    fluid_width(kit.tree, 240.0, street);
    kit.tree.set_accessible_label(street, "Street");
    let save = kit.tree.insert(Some(group), Button::new("Save address"));
    let status = result_label(kit.tree, content, "Status", "enabled");
    Box::new(DisabledDemo {
        toggle,
        group,
        save,
        status,
        enabled: true,
    })
}

struct OverlayDemo {
    menu_button: WidgetId,
    popover_button: WidgetId,
    alert_button: WidgetId,
    choice: WidgetId,
    popover_status: WidgetId,
    alert_status: WidgetId,
    menu: Option<(WidgetId, Vec<WidgetId>)>,
    popover: Option<WidgetId>,
    alert: Option<(WidgetId, WidgetId)>,
}

const MENU_ITEMS: [&str; 4] = ["Cut", "Copy", "Paste", "Select All"];

impl Demo for OverlayDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        let source = message.source;
        if message.downcast_ref::<OverlayDismissed>().is_some() {
            if self.menu.as_ref().is_some_and(|(m, _)| *m == source) {
                self.menu = None;
            } else if self.popover == Some(source) {
                self.popover = None;
                set_result(cx.tree, self.popover_status, "Last event", "closed");
            } else {
                return false;
            }
            return true;
        }
        if message.downcast_ref::<NavSelected>().is_some() {
            let Some((menu, items)) = &self.menu else {
                return false;
            };
            let Some(index) = items.iter().position(|&i| i == source) else {
                return false;
            };
            cx.tree.close_overlay(*menu, cx.text);
            self.menu = None;
            set_result(cx.tree, self.choice, "Last event", MENU_ITEMS[index]);
            return true;
        }
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        if source == self.menu_button && self.menu.is_none() {
            let anchor = window_rect(cx.tree, source);
            let menu = cx.tree.open_overlay(
                overlay_panel(6.0),
                Placement::Below(anchor),
                OverlayOptions::MENU,
            );
            let items = MENU_ITEMS
                .iter()
                .map(|name| cx.tree.insert(Some(menu), NavItem::new(name)))
                .collect();
            self.menu = Some((menu, items));
        } else if source == self.popover_button && self.popover.is_none() {
            let anchor = window_rect(cx.tree, source);
            let popover = cx.tree.open_overlay(
                overlay_panel(14.0),
                Placement::Below(anchor),
                OverlayOptions::POPOVER,
            );
            cx.tree
                .insert(Some(popover), Label::new("Rename layer").weight(600));
            let name = cx
                .tree
                .insert(Some(popover), TextField::new("Layer name", 220.0));
            cx.tree.set_accessible_label(name, "Layer name");
            cx.tree.insert(
                Some(popover),
                Label::new("Click outside or press Escape to close.")
                    .font_size(12.0)
                    .color(Role::Muted)
                    .wrap(true),
            );
            self.popover = Some(popover);
            set_result(cx.tree, self.popover_status, "Last event", "opened");
        } else if source == self.alert_button && self.alert.is_none() {
            let alert = cx.tree.open_overlay(
                overlay_panel(20.0),
                Placement::Center,
                OverlayOptions::MODAL,
            );
            cx.tree.insert(
                Some(alert),
                Label::new("Delete “Untitled”?").font_size(17.0).weight(700),
            );
            cx.tree.insert(
                Some(alert),
                Label::new("Everything below is blocked until you choose.")
                    .color(Role::Muted)
                    .wrap(true),
            );
            let ok = cx.tree.insert(Some(alert), Button::new("OK"));
            cx.tree.set_focus(Some(ok));
            self.alert = Some((alert, ok));
            set_result(cx.tree, self.alert_status, "Last event", "opened");
        } else if let Some((alert, ok)) = self.alert
            && source == ok
        {
            cx.tree.close_overlay(alert, cx.text);
            self.alert = None;
            set_result(cx.tree, self.alert_status, "Last event", "OK");
        } else {
            return false;
        }
        true
    }
}

fn overlay(kit: &mut Kit) -> Box<dyn Demo> {
    let menu = kit.card(
        "`tree.open_overlay(menu,\n\
         Placement::Below(anchor),\n\
         OverlayOptions::MENU)`",
    );
    let menu_button = kit.tree.insert(Some(menu), Button::new("Edit menu"));
    let choice = result_label(kit.tree, menu, "Last event", "—");
    let popover = kit.card(
        "`tree.open_overlay(popover,\n\
         Placement::Below(anchor),\n\
         OverlayOptions::POPOVER)` Outside clicks pass through.",
    );
    let popover_button = kit.tree.insert(Some(popover), Button::new("Rename…"));
    let popover_status = result_label(kit.tree, popover, "Last event", "—");
    let alert = kit.card(
        "`tree.open_overlay(alert,\n\
         Placement::Center,\n\
         OverlayOptions::MODAL)`",
    );
    let alert_button = kit.tree.insert(Some(alert), Button::new("Delete…"));
    let alert_status = result_label(kit.tree, alert, "Last event", "—");
    Box::new(OverlayDemo {
        menu_button,
        popover_button,
        alert_button,
        choice,
        popover_status,
        alert_status,
        menu: None,
        popover: None,
        alert: None,
    })
}

struct Meter {
    value: Transition,
    shown: f32,
    sweeping: bool,
    phase: f32,
}

impl Meter {
    fn new() -> Self {
        Self {
            value: Transition::new(0.2),
            shown: 0.2,
            sweeping: false,
            phase: 0.0,
        }
    }

    fn set_target(&mut self, cx: &mut UpdateCx, target: f32) {
        self.value
            .animate_to(target, cx.now(), cx.motion(0.6), Easing::EaseInOut);
        cx.request_animation_frame();
    }

    fn set_sweeping(&mut self, cx: &mut UpdateCx, sweeping: bool) {
        self.sweeping = sweeping;
        cx.request_animation_frame();
        cx.request_paint();
    }
}

impl Widget for Meter {
    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: percent(1.0),
                height: length(10.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let radius = bounds.height / 2.0;
        let track = cx.color(Role::SurfaceAlt);
        cx.rounded_rect(bounds, radius, track, Border::default());
        let fill = cx.color(Role::Accent);
        let width = (bounds.width * self.shown).max(bounds.height);
        cx.rounded_rect(
            Rect::new(0.0, 0.0, width, bounds.height),
            radius,
            fill,
            Border::default(),
        );
        if self.sweeping {
            let band = bounds.width * 0.25;
            let x = (bounds.width + band) * self.phase - band;
            let left = x.max(0.0);
            let right = (x + band).min(bounds.width);
            if right > left {
                cx.rounded_rect(
                    Rect::new(left, 0.0, right - left, bounds.height),
                    radius,
                    Color::WHITE.with_alpha(0.45),
                    Border::default(),
                );
            }
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        if let Event::AnimationFrame { now } = event {
            self.shown = self.value.value(*now);
            self.phase = (*now * 0.8).fract() as f32;
            cx.request_paint();
            if self.sweeping || !self.value.is_done(*now) {
                cx.request_animation_frame();
            }
        }
    }
}

struct AnimationDemo {
    meter: WidgetId,
    targets: Vec<(WidgetId, f32)>,
    sweep: WidgetId,
    status: WidgetId,
    target_pct: u32,
    sweeping: bool,
}

impl AnimationDemo {
    fn update_status(&self, tree: &mut UiTree) {
        let text = if self.sweeping {
            format!("{}% · sweeping", self.target_pct)
        } else {
            format!("{}%", self.target_pct)
        };
        set_result(tree, self.status, "Target", text);
    }
}

impl Demo for AnimationDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        let source = message.source;
        if let Some(&(_, target)) = self.targets.iter().find(|(id, _)| *id == source) {
            self.target_pct = (target * 100.0).round() as u32;
            cx.tree
                .update::<Meter, _>(self.meter, |m, cx| m.set_target(cx, target));
            self.update_status(cx.tree);
        } else if source == self.sweep {
            self.sweeping = !self.sweeping;
            let sweeping = self.sweeping;
            cx.tree
                .update::<Meter, _>(self.meter, |m, cx| m.set_sweeping(cx, sweeping));
            let label = if sweeping { "Stop sweep" } else { "Sweep" };
            cx.tree
                .update::<Button, _>(self.sweep, |b, cx| b.set_label(cx, label));
            self.update_status(cx.tree);
        } else {
            return false;
        }
        true
    }
}

fn animation(kit: &mut Kit) -> Box<dyn Demo> {
    let content = kit.card(
        "`Transition::new(0.2)` · `value.animate_to(\n\
         1.0, now, 0.6, Easing::EaseInOut)` It takes 0.6 s. Frames are drawn only while \
         something moves.",
    );
    let meter = kit.tree.insert(Some(content), Meter::new());
    let row = kit
        .tree
        .insert(Some(content), Container::new(row_style(8.0)));
    let targets = [("0 %", 0.0), ("40 %", 0.4), ("100 %", 1.0)]
        .into_iter()
        .map(|(name, target)| (kit.tree.insert(Some(row), Button::new(name)), target))
        .collect();
    let sweep = kit.tree.insert(Some(row), Button::new("Sweep"));
    let status = result_label(kit.tree, content, "Target", "20%");
    let hover = kit.card("`Event::HoverChanged(true)` Button hover fades in 120 ms.");
    kit.tree.insert(Some(hover), Button::new("Hover over me"));
    Box::new(AnimationDemo {
        meter,
        targets,
        sweep,
        status,
        target_pct: 20,
        sweeping: false,
    })
}

struct KeyboardDemo {
    group_buttons: [(WidgetId, &'static str); 4],
    group_status: WidgetId,
    counter: WidgetId,
    presses: u32,
}

impl Demo for KeyboardDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_some()
            && let Some(&(_, name)) = self
                .group_buttons
                .iter()
                .find(|&&(id, _)| id == message.source)
        {
            set_result(cx.tree, self.group_status, "Last event", name);
            return true;
        }
        if message.source != self.counter || message.downcast_ref::<ShortcutPressed>().is_none() {
            return false;
        }
        self.presses += 1;
        let text = format!("Shortcut pressed {} time(s)", self.presses);
        cx.tree
            .update::<Label, _>(self.counter, |l, cx| l.set_text(cx, text));
        true
    }
}

fn keyboard(kit: &mut Kit) -> Box<dyn Demo> {
    let group = kit.card(
        "`Container::new(style).focus_group(true)` Tab stops once, ← → ↑ ↓ move inside, Tab \
         returns to the last item.",
    );
    let row = kit.tree.insert(
        Some(group),
        Container::new(row_style(6.0)).focus_group(true),
    );
    let left = kit.tree.insert(Some(row), Button::new("Left"));
    let center = kit.tree.insert(Some(row), Button::new("Center"));
    let right = kit.tree.insert(Some(row), Button::new("Right"));
    let justify = kit.tree.insert(Some(row), Button::new("Justify"));
    kit.tree.insert(
        Some(group),
        Label::new("Click a button, then use the arrow keys.")
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    );
    let group_status = result_label(kit.tree, group, "Last event", "—");

    let shortcut = kit.card(
        "`tree.add_shortcut(\n\
         Shortcut::command('j'), id)` Cmd+J on Apple platforms, Ctrl+J elsewhere.",
    );
    let counter = kit.tree.insert(
        Some(shortcut),
        Label::new("Press Cmd+J / Ctrl+J").weight(600).wrap(true),
    );
    kit.tree.add_shortcut(Shortcut::command('j'), counter);
    Box::new(KeyboardDemo {
        group_buttons: [
            (left, "Left"),
            (center, "Center"),
            (right, "Right"),
            (justify, "Justify"),
        ],
        group_status,
        counter,
        presses: 0,
    })
}

fn text_editing(kit: &mut Kit) -> Box<dyn Demo> {
    let field = kit.card(
        "Shift+arrows, drag, double / triple click select; Cmd/Ctrl+C X V copy, cut, paste; \
         Cmd/Ctrl+Z undo, Shift+Cmd+Z redo",
    );
    let input = kit.tree.insert(Some(field), TextField::new("", 240.0));
    fluid_width(kit.tree, 264.0, input);
    kit.tree.set_accessible_label(input, "Sample text");
    kit.tree.update::<TextField, _>(input, |f, cx| {
        f.set_text(
            cx,
            "A long line scrolls sideways to keep the caret in view while you type",
        )
    });
    let area = kit.card(
        "`TextArea::new(\"Notes\").min_lines(4)` Enter starts a new line, ↑ ↓ move between \
         lines. The field wraps and grows.",
    );
    let notes = kit
        .tree
        .insert(Some(area), TextArea::new("Notes").min_lines(4));
    fluid_width(kit.tree, 264.0, notes);
    kit.tree.set_accessible_label(notes, "Notes");
    kit.tree.update::<TextArea, _>(notes, |a, cx| {
        a.set_text(
            cx,
            "Shopping list\n- coffee beans\n- oat milk\n\nLong lines wrap at the edge of the \
             box, and the box grows as you add lines.",
        )
    });
    Box::new(())
}

/// Emitted by a [`DragRow`] when another row is dropped on it.
struct RowDropped {
    dragged: WidgetId,
    /// Dropped on the upper half: insert before this row.
    before: bool,
}

struct DragRow {
    label: String,
    layout: Option<TextLayoutId>,
    text_size: Size,
    pressed_at: Option<Point>,
    dragging: bool,
    /// Where a row hovering over this one would go: `Some(true)` above, `Some(false)` below.
    drop_hint: Option<bool>,
}

impl DragRow {
    fn new(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            layout: None,
            text_size: Size::default(),
            pressed_at: None,
            dragging: false,
            drop_hint: None,
        }
    }
}

impl Widget for DragRow {
    /// The tree shows the closed hand while the row is dragged.
    fn cursor(&self, _local: Point, _size: Size) -> Option<Cursor> {
        Some(Cursor::Grab)
    }

    fn style(&self) -> Style {
        Style {
            padding: LayoutRect {
                left: length(30.0),
                right: length(12.0),
                top: length(8.0),
                bottom: length(8.0),
            },
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn measures(&self) -> bool {
        true
    }

    fn measure(&mut self, cx: &mut MeasureCx, _input: MeasureInput) -> Size {
        if self.layout.is_none() {
            let id = cx.text.create(&self.label, TextStyle::new(14.0), None);
            self.text_size = cx.text.size(id);
            self.layout = Some(id);
        }
        self.text_size
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let fill = cx.color(if cx.is_hovered() {
            Role::SurfaceAlt
        } else {
            Role::Surface
        });
        let border = Border {
            width: 1.0,
            color: cx.color(Role::Separator),
        };
        cx.rounded_rect(bounds, 6.0, fill, border);
        let grip = cx.color(Role::Muted);
        for i in 0..3 {
            let y = bounds.height / 2.0 - 5.0 + i as f32 * 4.0;
            cx.fill_rect(Rect::new(10.0, y, 12.0, 1.5), grip);
        }
        if let Some(layout) = self.layout {
            let color = cx.color(Role::Text);
            let y = (bounds.height - self.text_size.height) / 2.0;
            let rect = Rect::new(30.0, y, self.text_size.width, self.text_size.height);
            cx.text(rect, layout, color);
        }
        if self.dragging {
            let veil = cx.theme().background.with_alpha(0.6);
            cx.rounded_rect(bounds, 6.0, veil, Border::default());
        }
        if let Some(above) = self.drop_hint {
            let y = if above { -3.0 } else { bounds.height + 1.0 };
            let accent = cx.color(Role::Accent);
            cx.rounded_rect(
                Rect::new(0.0, y, bounds.width, 2.0),
                1.0,
                accent,
                Border::default(),
            );
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        match event {
            Event::PointerDown { pos, .. } => {
                self.pressed_at = Some(*pos);
                cx.capture_pointer();
                cx.set_handled();
            }
            Event::PointerMove { pos } => {
                if let Some(start) = self.pressed_at
                    && ((pos.x - start.x).abs() > 4.0 || (pos.y - start.y).abs() > 4.0)
                {
                    self.pressed_at = None;
                    self.dragging = true;
                    cx.start_drag(DragData::Widget(cx.id()));
                    cx.request_paint();
                }
            }
            Event::PointerUp { .. } => {
                self.pressed_at = None;
                cx.release_pointer();
            }
            Event::CaptureLost => self.pressed_at = None,
            Event::DragOver {
                pos,
                data: DragData::Widget(dragged),
            } if *dragged != cx.id() => {
                let above = cx.local(*pos).y < cx.size().height / 2.0;
                if self.drop_hint != Some(above) {
                    self.drop_hint = Some(above);
                    cx.request_paint();
                }
                cx.accept_drop();
            }
            Event::DragLeave => {
                self.drop_hint = None;
                cx.request_paint();
            }
            Event::Drop {
                data: DragData::Widget(dragged),
                ..
            } => {
                cx.emit(RowDropped {
                    dragged: *dragged,
                    before: self.drop_hint != Some(false),
                });
                self.drop_hint = None;
                cx.request_paint();
            }
            Event::DragEnd { .. } => {
                self.dragging = false;
                cx.request_paint();
            }
            _ => {}
        }
    }

    fn removed(&mut self, text: &mut TextStore) {
        if let Some(id) = self.layout.take() {
            text.remove(id);
        }
    }
}

struct DragDemo {
    rows: Vec<(WidgetId, &'static str)>,
    list_status: WidgetId,
    zone: WidgetId,
    dropped: WidgetId,
    /// Files are being chosen for the drop zone.
    choosing: bool,
}

impl DragDemo {
    fn show_files(&self, cx: &mut DemoCx, verb: &str, files: &[std::path::PathBuf]) {
        let names: Vec<String> = files
            .iter()
            .map(|p| {
                p.file_name()
                    .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
            })
            .collect();
        let text = format!("{verb}: {}", names.join(", "));
        cx.tree
            .update::<Label, _>(self.dropped, |l, cx| l.set_text(cx, text));
    }
}

impl Demo for DragDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(RowDropped { dragged, before }) = message.downcast_ref::<RowDropped>() {
            let Some(&(_, dragged_name)) = self.rows.iter().find(|&&(id, _)| id == *dragged) else {
                return false;
            };
            if !self.rows.iter().any(|&(id, _)| id == message.source) {
                return false;
            }
            let Some(parent) = cx.tree.parent(message.source) else {
                return false;
            };
            let siblings = cx.tree.children(parent);
            let from = siblings.iter().position(|id| id == dragged).unwrap_or(0);
            let target = siblings
                .iter()
                .position(|&id| id == message.source)
                .unwrap_or(0);
            let mut index = if *before { target } else { target + 1 };
            if from < index {
                index -= 1;
            }
            cx.tree.move_child(*dragged, index);
            set_result(
                cx.tree,
                self.list_status,
                "Last event",
                format!("moved {dragged_name} to row {}", index + 1),
            );
            return true;
        }
        if message.source != self.zone {
            return false;
        }
        if let Some(FilesDropped(files)) = message.downcast_ref() {
            self.show_files(cx, "Dropped", files);
        }
        // The OS's open panel on the desktop, the browser's file chooser on the Web.
        if let Some(request) = message.downcast_ref::<FileDialogRequested>() {
            let extensions: Vec<&str> = request.extensions.iter().map(String::as_str).collect();
            cx.file_transfers.push(
                noa_gpui_platform::FileTransfer::open("Choose Images", "Images", &extensions)
                    .multiple(request.multiple),
            );
            self.choosing = true;
        }
        true
    }

    fn file_transfer_finished(
        &mut self,
        cx: &mut DemoCx,
        result: &noa_gpui_platform::FileTransferResult,
    ) {
        use noa_gpui_platform::FileTransferResult;
        if !std::mem::take(&mut self.choosing) {
            return;
        }
        let text = match result {
            FileTransferResult::Opened(files) => {
                let names: Vec<String> = files
                    .iter()
                    .map(|f| format!("{} ({} bytes)", f.name, f.contents.len()))
                    .collect();
                format!("Chosen: {}", names.join(", "))
            }
            FileTransferResult::Failed(reason) => format!("Could not read: {reason}"),
            FileTransferResult::Cancelled | FileTransferResult::Saved { .. } => return,
        };
        cx.tree
            .update::<Label, _>(self.dropped, |l, cx| l.set_text(cx, text));
    }
}

fn drag_and_drop(kit: &mut Kit) -> Box<dyn Demo> {
    let list = kit.card(
        "`cx.start_drag(DragData::Widget(cx.id()))` · `tree.move_child(dragged, index)` Drag \
         a row onto another.",
    );
    let column = kit.tree.insert(
        Some(list),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 6.0),
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            ..Default::default()
        }),
    );
    let rows = ["Inbox", "Drafts", "Sent", "Archive", "Trash"]
        .iter()
        .map(|&name| (kit.tree.insert(Some(column), DragRow::new(name)), name))
        .collect();
    let list_status = result_label(kit.tree, list, "Last event", "—");

    let files = kit.card(
        "`FileDropZone::new().extensions(\n\
         [\"png\", \"jpg\", \"jpeg\", \"gif\"])` Dropping works on the desktop only.",
    );
    let zone = kit.tree.insert(
        Some(files),
        FileDropZone::new()
            .title("Drop images here")
            .extensions(["png", "jpg", "jpeg", "gif"])
            .width(240.0),
    );
    fluid_width(kit.tree, 264.0, zone);
    let dropped = kit.tree.insert(
        Some(files),
        Label::new("Drop images on the box above, or click it to choose them")
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    );
    Box::new(DragDemo {
        rows,
        list_status,
        zone,
        dropped,
        choosing: false,
    })
}

struct WindowsDemo {
    #[cfg(feature = "native")]
    open: WidgetId,
    #[cfg(feature = "native")]
    ask: WidgetId,
    #[cfg(feature = "native")]
    answer: WidgetId,
    /// An alert is up: its answer is this section's.
    #[cfg(feature = "native")]
    asking: bool,
}

impl Demo for WindowsDemo {
    #[cfg(feature = "native")]
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        if message.source == self.ask {
            cx.alerts.push(noa_gpui_platform::AlertRequest {
                level: noa_gpui_platform::AlertLevel::Warning,
                title: "Delete “Note 1”?".into(),
                message: "The note is removed from every window. This cannot be undone.".into(),
                confirm: "Delete".into(),
                cancel: "Cancel".into(),
            });
            self.asking = true;
            return true;
        }
        if message.source != self.open {
            return false;
        }
        let theme = cx.tree.theme().clone();
        cx.windows.push(next_note(cx.notes_opened, theme));
        true
    }

    #[cfg(feature = "native")]
    fn alert_finished(&mut self, cx: &mut DemoCx, result: noa_gpui_platform::AlertResult) {
        if !std::mem::take(&mut self.asking) {
            return;
        }
        let text = match result {
            noa_gpui_platform::AlertResult::Confirmed => "Answered: Delete",
            noa_gpui_platform::AlertResult::Cancelled => "Answered: Cancel",
        };
        cx.tree
            .update::<Label, _>(self.answer, |l, cx| l.set_text(cx, text));
    }
}

fn windows(kit: &mut Kit) -> Box<dyn Demo> {
    let content = kit.card(
        "`WindowRequest { title, screen,\n\
         size: (420.0, 360.0), min_size: None,\n\
         floating: false,\n\
         titlebar: Titlebar::default() }` Each window has its own surface, renderer and \
         widget tree. All share the GPU device and the text store. Desktop only.",
    );
    let open = kit.tree.insert(Some(content), Button::new("Open a window"));
    #[cfg(feature = "native")]
    {
        let alert = kit.card(
            "`AlertRequest { title, message,\n\
             level: AlertLevel::Warning,\n\
             confirm: \"Delete\".into(),\n\
             cancel: \"Cancel\".into() }` The OS's own alert, NSAlert on macOS.",
        );
        let ask = kit.tree.insert(Some(alert), Button::new("Delete note…"));
        let answer = result_label(kit.tree, alert, "Answered", "—");
        Box::new(WindowsDemo {
            open,
            ask,
            answer,
            asking: false,
        })
    }
    #[cfg(not(feature = "native"))]
    {
        kit.tree.set_enabled(open, false);
        kit.tree.insert(
            Some(content),
            Label::new("The Web build draws into a single canvas.")
                .font_size(12.0)
                .color(Role::Muted)
                .wrap(true),
        );
        Box::new(WindowsDemo {})
    }
}

/// Cards lifted by shadows of growing blur and offset.
struct ShadowSamples;

impl ShadowSamples {
    const CARD: f32 = 72.0;
    /// (offset y, blur, spread, alpha) of each card's shadow.
    const SHADOWS: [(f32, f32, f32, f32); 4] = [
        (1.0, 2.0, 0.0, 0.25),
        (4.0, 12.0, 0.0, 0.25),
        (12.0, 32.0, -4.0, 0.3),
        (0.0, 0.0, 3.0, 0.2),
    ];
}

impl Widget for ShadowSamples {
    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: length(4.0 * (Self::CARD + 32.0)),
                height: length(Self::CARD + 56.0),
            },
            ..Default::default()
        }
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let surface = cx.theme().color(Role::Surface);
        for (i, (dy, blur, spread, alpha)) in Self::SHADOWS.into_iter().enumerate() {
            let card = Rect::new(
                16.0 + i as f32 * (Self::CARD + 32.0),
                16.0,
                Self::CARD,
                Self::CARD,
            );
            let shadow = BoxShadow {
                color: Color::rgba(0.0, 0.0, 0.0, alpha),
                offset: Point::new(0.0, dy),
                blur,
                spread,
            };
            cx.box_shadow(card, [10.0; 4], &shadow);
            cx.rounded_rect(card, 10.0, surface, Border::default());
        }
    }
}

fn shadows(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.scrolling_card(
        "`BoxShadow { color: Color::rgba(0.0, 0.0, 0.0, 0.25),\n\
         offset: Point::new(0.0, 4.0), blur: 12.0, spread: 0.0 }` That is the second card. The \
         first has offset 1 and blur 2, the third 12, 32, spread -4 and alpha 0.3, the last \
         only spread 3 and alpha 0.2.",
        460.0,
    );
    kit.tree.insert(Some(card), ShadowSamples);
    Box::new(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::{Catalog, GROUPS};
    use noa_gpui_core::{Key, Modifiers, PointerButton, Theme};
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::ImageId;
    use noa_gpui_text::FontOptions;

    fn make_catalog() -> (Catalog, TextStore, Size) {
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut catalog = Catalog::new(&assets);
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let viewport = Size::new(1280.0, 800.0);
        catalog.tree.prepare(viewport, &mut text);
        (catalog, text, viewport)
    }

    #[test]
    fn a_row_disabled_mid_press_is_not_dragged_by_a_later_hover() {
        let mut tree = UiTree::new();
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let row = tree.insert(None, DragRow::new("Inbox"));
        tree.prepare(Size::new(300.0, 100.0), &mut text);
        let pressed = |tree: &UiTree| tree.get::<DragRow>(row).unwrap().pressed_at.is_some();
        let pos = noa_gpui_scene::Point::new(10.0, 10.0);
        let button = PointerButton::Primary;
        tree.dispatch(Event::PointerDown { pos, button }, &mut text);
        assert!(pressed(&tree));
        tree.set_enabled(row, false);
        tree.set_enabled(row, true);
        let pos = noa_gpui_scene::Point::new(60.0, 10.0);
        tree.dispatch(Event::PointerMove { pos }, &mut text);
        assert!(!pressed(&tree), "the press ended");
        assert!(!tree.get::<DragRow>(row).unwrap().dragging);
    }

    fn all_ids(tree: &UiTree) -> Vec<WidgetId> {
        let mut out = Vec::new();
        let mut stack = vec![tree.root().unwrap()];
        while let Some(id) = stack.pop() {
            out.push(id);
            stack.extend_from_slice(tree.children(id));
        }
        out
    }

    fn click(catalog: &mut Catalog, text: &mut TextStore, id: WidgetId, viewport: Size) {
        let r = catalog.tree.window_rect(id).unwrap();
        let pos = Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
        let button = PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, text);
        catalog.dispatch(Event::PointerUp { pos, button }, text);
        catalog.tree.prepare(viewport, text);
    }

    #[test]
    fn keyboard_demo_shortcut_fires_without_colliding_with_command_palette() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let index = catalog.section_index("Keyboard").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);

        let counter = all_ids(&catalog.tree)
            .into_iter()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Label>(id)
                    .is_some_and(|l| l.text() == "Press Cmd+J / Ctrl+J")
            })
            .expect("keyboard shortcut counter label");

        let cmd = Modifiers {
            command: true,
            ..Default::default()
        };
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Char('j'),
                modifiers: cmd,
            },
            &mut text,
        );
        assert!(catalog.palette.is_none());
        assert_eq!(
            catalog.tree.get::<Label>(counter).unwrap().text(),
            "Shortcut pressed 1 time(s)"
        );

        catalog.dispatch(
            Event::KeyDown {
                key: Key::Char('k'),
                modifiers: cmd,
            },
            &mut text,
        );
        assert!(catalog.palette.is_some());
        assert_eq!(
            catalog.tree.get::<Label>(counter).unwrap().text(),
            "Shortcut pressed 1 time(s)"
        );
    }

    #[test]
    fn theme_demo_shows_and_syncs_active_design_appearance_and_accent() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let index = catalog.section_index("Theme").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);

        let ids = all_ids(&catalog.tree);
        let design_button = |name: &str| {
            ids.iter()
                .copied()
                .find(|&id| {
                    catalog
                        .tree
                        .get::<Button>(id)
                        .is_some_and(|b| b.label() == name)
                })
                .expect(name)
        };
        let accent_chip = |name: &str| {
            ids.iter()
                .copied()
                .find(|&id| {
                    catalog
                        .tree
                        .get::<Pressable>(id)
                        .is_some_and(|p| p.label_text() == name)
                })
                .expect(name)
        };
        let appearance = ids
            .iter()
            .copied()
            .find(|&id| catalog.tree.accessible_label(id) == Some("Appearance"))
            .expect("appearance segmented control");

        let big_sur = design_button("Big Sur");
        let noa = design_button("Noa");
        let metro_btn = design_button("Metro");
        let blue = accent_chip("Blue");
        let green = accent_chip("Green");

        assert!(catalog.tree.get::<Button>(big_sur).unwrap().is_selected());
        assert!(!catalog.tree.get::<Button>(noa).unwrap().is_selected());
        assert_eq!(
            catalog
                .tree
                .get::<SegmentedControl>(appearance)
                .unwrap()
                .selected(),
            &[false, false, true]
        );
        assert!(catalog.tree.get::<Pressable>(blue).unwrap().is_selected());

        click(&mut catalog, &mut text, noa, viewport);
        assert_eq!(catalog.tree.theme().design, Design::Noa);
        assert!(catalog.tree.get::<Button>(noa).unwrap().is_selected());
        assert!(!catalog.tree.get::<Button>(big_sur).unwrap().is_selected());

        click(&mut catalog, &mut text, green, viewport);
        assert_eq!(catalog.tree.theme().accent, Color::hex(0x2f9e5b));
        assert!(catalog.tree.get::<Pressable>(green).unwrap().is_selected());
        assert!(!catalog.tree.get::<Pressable>(blue).unwrap().is_selected());

        catalog.perform("View", "Dark", &mut text);
        assert_eq!(catalog.tree.theme().appearance, Appearance::Dark);
        assert_eq!(
            catalog
                .tree
                .get::<SegmentedControl>(appearance)
                .unwrap()
                .selected(),
            &[false, true, false]
        );

        let r = catalog.tree.window_rect(appearance).unwrap();
        let light_pos = Point::new(r.x + r.width / 6.0, r.y + r.height / 2.0);
        let button = PointerButton::Primary;
        catalog.dispatch(
            Event::PointerDown {
                pos: light_pos,
                button,
            },
            &mut text,
        );
        catalog.dispatch(
            Event::PointerUp {
                pos: light_pos,
                button,
            },
            &mut text,
        );
        assert_eq!(catalog.tree.theme().appearance, Appearance::Light);
        assert!(!catalog.follow_system);
        assert_eq!(
            catalog
                .tree
                .get::<SegmentedControl>(appearance)
                .unwrap()
                .selected(),
            &[true, false, false]
        );

        let metro = Theme::new(Design::Metro, Appearance::Light);
        catalog.tree.set_theme(metro);
        catalog.after_input();
        assert!(catalog.tree.get::<Button>(metro_btn).unwrap().is_selected());
        assert!(!catalog.tree.get::<Button>(noa).unwrap().is_selected());
    }

    fn prose_holds_code(prose: &str) -> bool {
        let calls = prose.match_indices('(').any(|(at, _)| {
            let before = prose[..at].chars().next_back();
            before.is_some_and(|c| c.is_alphanumeric() || c == '_')
        });
        calls || prose.contains("::")
    }

    #[test]
    fn every_caption_marks_its_code() {
        for unmarked in ["Kbd::new", "try sync(tree)", "sort_keys()"] {
            assert!(prose_holds_code(unmarked), "{unmarked}");
        }
        assert!(!prose_holds_code("A panel in its own window (desktop)"));

        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        for (_, specs) in GROUPS {
            for spec in specs {
                let mut tree = UiTree::new();
                let grid = tree.insert(None, Container::column());
                let mut kit = Kit {
                    tree: &mut tree,
                    assets: &assets,
                    grid,
                    waker: None,
                    captions: Vec::new(),
                    cards: Vec::new(),
                };
                (spec.build)(&mut kit);
                assert!(!kit.captions.is_empty(), "{}", spec.title);
                for caption in &kit.captions {
                    let pieces: Vec<&str> = caption.split('`').collect();
                    let shown = format!("{}: {caption:?}", spec.title);
                    assert!(pieces.len() % 2 == 1, "an open backtick in {shown}");
                    for (at, piece) in pieces.into_iter().enumerate() {
                        if at % 2 == 1 {
                            assert!(!piece.contains(" · "), "two pieces of code in {shown}");
                            assert!(!piece.trim().is_empty(), "no code in {shown}");
                        } else {
                            assert!(!prose_holds_code(piece), "unmarked code in {shown}");
                            assert!(!piece.contains('—'), "a dash in {shown}");
                        }
                    }
                }
            }
        }
    }

    fn why_not_paste(piece: &str) -> Option<&'static str> {
        const FREE_FUNCTIONS: [&str; 1] = ["drive_find("];
        if piece.contains('…') {
            return Some("an ellipsis");
        }
        if piece.contains(" | ") {
            return Some("values to choose from");
        }
        if piece.contains("::{") {
            return Some("a list of names");
        }
        let is_a_value = |c: char| c.is_alphanumeric() || c == ')';
        for (at, _) in piece.match_indices("..") {
            let before = piece[..at].chars().next_back();
            let after = piece[at + 2..].chars().next();
            let ends = |c: char| is_a_value(c) || matches!(c, '=' | ']' | '(');
            if !before.is_some_and(is_a_value) || !after.is_some_and(ends) {
                return Some("two dots outside a range");
            }
        }
        let mut open = Vec::new();
        let mut rest = piece.chars();
        while let Some(c) = rest.next() {
            match c {
                '"' => loop {
                    match rest.next() {
                        Some('\\') => _ = rest.next(),
                        Some('"') => break,
                        Some(_) => {}
                        None => return Some("an open string"),
                    }
                },
                '\'' => {
                    let quoted = (rest.next(), rest.next());
                    if !matches!(quoted, (Some(_), Some('\''))) {
                        return Some("an open quote");
                    }
                }
                '(' => open.push(')'),
                '[' => open.push(']'),
                '{' => open.push('}'),
                ')' | ']' | '}' if open.pop() != Some(c) => {
                    return Some("brackets that do not match");
                }
                _ => {}
            }
        }
        if !open.is_empty() {
            return Some("an open bracket");
        }
        let name_ends = piece.find(|c: char| !(c.is_alphanumeric() || c == '_'));
        let (name, then) = piece.split_at(name_ends.unwrap_or(piece.len()));
        let names_a_type = name.starts_with(char::is_uppercase);
        let called_on_something =
            !name.is_empty() && (then.starts_with('.') || then.starts_with("::"));
        let free_function = FREE_FUNCTIONS.iter().any(|f| piece.starts_with(f));
        if !(names_a_type || called_on_something || free_function) {
            return Some("a method without its type");
        }
        None
    }

    #[test]
    fn every_code_piece_can_be_pasted() {
        for note in [
            "Label::new(…)",
            ".radius(0 | 6 | 16 | 24)",
            "Container::new(style).radius(0 | 6)",
            "ButtonStyle::{Push, Gradient}",
            "TableColumn::new(..)",
            "SvgIcon::new(VectorIcon::from_svg(..)?, 24.0)",
            "PathControl::new([home, ..])",
            "BoxShadow { blur: 4.0, ..shadow }",
            "go_back",
            "add_number(tree)",
            ".wrap(true)",
            "Label::new(text",
            "Label::new(text]",
            "Label::new(\"text)",
            "Shortcut::command('j)",
            "",
        ] {
            assert!(why_not_paste(note).is_some(), "{note}");
        }
        for code in [
            "ControlSize::Mini",
            "COMMAND_PALETTE_SHORTCUTS",
            "drive_find(tree, bar, log, message)",
            "kana::normalize_width(text)",
            "tree.update::<Chart, _>(chart, |c, cx| c.push(cx, \"21s\", &values))",
            "LogView::new().lines((0..2_000).map(line))",
            "Button::new(\"Don't (yet\").shortcut(Shortcut::command('('))",
        ] {
            assert_eq!(why_not_paste(code), None, "{code}");
        }

        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let (mut pieces, mut notes) = (0, Vec::new());
        for spec in GROUPS.iter().flat_map(|(_, specs)| specs.iter()) {
            let mut tree = UiTree::new();
            let grid = tree.insert(None, Container::column());
            let mut kit = Kit {
                tree: &mut tree,
                assets: &assets,
                grid,
                waker: None,
                captions: Vec::new(),
                cards: Vec::new(),
            };
            (spec.build)(&mut kit);
            for caption in &kit.captions {
                for piece in caption.split('`').skip(1).step_by(2) {
                    pieces += 1;
                    if let Some(why) = why_not_paste(piece) {
                        notes.push(format!("{}: {why}: {piece}", spec.title));
                    }
                }
            }
        }
        assert!(pieces > 200, "{pieces}");
        assert!(notes.is_empty(), "{notes:#?}");
    }

    #[test]
    fn every_token_of_a_captions_code_fits_a_card_at_320_points() {
        const MONOSPACE_ADVANCE: f32 = 0.6 * 12.0;
        let (mut catalog, mut text, _) = make_catalog();
        Screen::prepare(&mut catalog, Size::new(320.0, 640.0), &mut text);
        let (mut checked, mut broken) = (0, Vec::new());
        for &(card, _) in &catalog.cards {
            for &id in catalog.tree.children(card) {
                let Some(code) = catalog.tree.get::<Label>(id) else {
                    continue;
                };
                if catalog.tree.accessible_label(id).is_none() {
                    continue;
                }
                let width = catalog.tree.window_rect(id).unwrap().width;
                for token in code.text().split([' ', '\n', '\u{200B}']) {
                    let token = token.replace('\u{2060}', "");
                    checked += 1;
                    let needed = token.chars().count() as f32 * MONOSPACE_ADVANCE;
                    if needed > width {
                        broken.push(token);
                    }
                }
            }
        }
        assert!(checked > 200, "{checked}");
        assert!(broken.is_empty(), "wider than a card: {broken:#?}");
    }

    fn appearance_shown(catalog: &Catalog) -> &'static str {
        let control = (all_ids(&catalog.tree).into_iter())
            .find(|&id| catalog.tree.accessible_label(id) == Some("Appearance"))
            .unwrap();
        let control = catalog.tree.get::<SegmentedControl>(control).unwrap();
        match control.selected() {
            [true, false, false] => "Light",
            [false, true, false] => "Dark",
            [false, false, true] => "System",
            other => panic!("one appearance is chosen, not {other:?}"),
        }
    }

    fn checkbox_shown(catalog: &mut Catalog, label: &str) -> CheckState {
        let named = catalog.tree.accessibility_update(1.0).nodes;
        let named: Vec<_> = (named.into_iter())
            .filter(|(_, node)| node.label() == Some(label))
            .map(|(id, _)| id)
            .collect();
        (all_ids(&catalog.tree).into_iter())
            .filter(|&id| named.contains(&noa_gpui_core::access_id(id)))
            .find_map(|id| catalog.tree.get::<Checkbox>(id))
            .expect(label)
            .state()
    }

    #[test]
    fn the_theme_section_shows_a_look_set_elsewhere() {
        let (mut catalog, _, _) = make_catalog();
        catalog.after_input();
        assert_eq!(appearance_shown(&catalog), "System");
        assert_eq!(
            checkbox_shown(&mut catalog, "Reduce motion"),
            CheckState::Off
        );

        let green = Color::hex(0x2f9e5b);
        let look = Theme::new(Design::Metro, Appearance::Dark)
            .with_accent(green)
            .with_increased_contrast(true);
        catalog.tree.set_theme(look);
        catalog.tree.set_reduce_motion(true);
        catalog.after_input();

        let ids = all_ids(&catalog.tree);
        let chosen_designs: Vec<&str> = (ids.iter())
            .filter_map(|&id| catalog.tree.get::<Button>(id))
            .filter(|b| b.is_selected() && Design::ALL.iter().any(|d| d.name() == b.label()))
            .map(Button::label)
            .collect();
        assert_eq!(chosen_designs, ["Metro"]);
        let chosen_accents: Vec<&str> = (ids.iter())
            .filter_map(|&id| catalog.tree.get::<Pressable>(id))
            .filter(|p| p.is_selected() && ACCENTS.iter().any(|(name, _)| *name == p.label_text()))
            .map(Pressable::label_text)
            .collect();
        assert_eq!(chosen_accents, ["Green"]);
        assert_eq!(appearance_shown(&catalog), "Dark");
        assert_eq!(
            checkbox_shown(&mut catalog, "Increase contrast"),
            CheckState::On
        );
        assert_eq!(
            checkbox_shown(&mut catalog, "Reduce motion"),
            CheckState::On
        );

        catalog.tree.set_reduce_motion(false);
        catalog.after_input();
        assert_eq!(
            checkbox_shown(&mut catalog, "Reduce motion"),
            CheckState::Off
        );
    }

    #[test]
    fn an_appearance_set_on_the_tree_alone_ends_following_the_system() {
        for (system, set, shown) in [
            (Appearance::Light, Appearance::Dark, "Dark"),
            (Appearance::Dark, Appearance::Light, "Light"),
        ] {
            let (mut catalog, _, _) = make_catalog();
            catalog.set_system_appearance(system);
            catalog.after_input();
            assert_eq!(appearance_shown(&catalog), "System");
            let theme = catalog.tree.theme().clone().with_appearance(set);
            catalog.tree.set_theme(theme);
            catalog.after_input();
            assert_eq!(appearance_shown(&catalog), shown);
            assert!(!catalog.follow_system);
        }
    }

    #[test]
    fn a_dark_system_that_is_followed_still_shows_as_system() {
        let (mut catalog, mut text, viewport) = make_catalog();
        catalog.set_system_appearance(Appearance::Dark);
        catalog.after_input();
        assert_eq!(catalog.tree.theme().appearance, Appearance::Dark);
        assert_eq!(appearance_shown(&catalog), "System");

        catalog.keep_appearance(Appearance::Light);
        catalog.after_input();
        assert_eq!(appearance_shown(&catalog), "Light");
        catalog.perform("View", "System", &mut text);
        catalog.tree.prepare(viewport, &mut text);
        catalog.after_input();
        assert_eq!(catalog.tree.theme().appearance, Appearance::Dark);
        assert_eq!(appearance_shown(&catalog), "System");
    }

    #[test]
    fn foundation_cards_fit_at_320px_and_label_readouts() {
        let (mut catalog, mut text, _) = make_catalog();
        let narrow = Size::new(320.0, 640.0);
        Screen::prepare(&mut catalog, narrow, &mut text);

        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let start = catalog.section_index(SECTIONS[0].title).unwrap();
        let sections =
            catalog.tree.children(catalog.scroll)[start..start + SECTIONS.len()].to_vec();

        // Every Foundation card respects the 16 px right page margin at 320px, and
        // non-scrolling cards keep every child inside card inner width.
        for (idx, (spec, &section)) in SECTIONS.iter().zip(&sections).enumerate() {
            let grid = *catalog.tree.children(section).last().unwrap();
            for &card in catalog.tree.children(grid) {
                let cr = catalog.tree.window_rect(card).unwrap();
                assert!(
                    cr.right() <= view.right() - 16.0 + 0.5,
                    "{}: card ends at {:.1}, eating right page margin (expected <= {:.1})",
                    spec.title,
                    cr.right(),
                    view.right() - 16.0
                );
                if idx == 3 {
                    continue;
                }
                let mut walk = catalog.tree.children(card).to_vec();
                while let Some(id) = walk.pop() {
                    if catalog.tree.is_hidden(id) {
                        continue;
                    }
                    let r = catalog.tree.window_rect(id).unwrap();
                    assert!(
                        r.right() <= cr.right() - 16.0 + 0.5,
                        "{}: child {id:?} ends at {:.1}, past card inner {:.1}",
                        spec.title,
                        r.right(),
                        cr.right() - 16.0
                    );
                    walk.extend_from_slice(catalog.tree.children(id));
                }
            }
        }

        let mut labels = Vec::new();
        let mut stack = sections;
        while let Some(id) = stack.pop() {
            if let Some(l) = catalog.tree.get::<Label>(id) {
                labels.push(l.text().to_owned());
            }
            stack.extend_from_slice(catalog.tree.children(id));
        }
        assert_eq!(
            labels.iter().any(|t| t == "Answered: —"),
            cfg!(feature = "native"),
            "the OS alert card, in desktop builds only, should use Answered: —"
        );
        assert!(
            labels.iter().any(|t| t == "Target: 20%"),
            "Animation card should report its target"
        );
    }

    #[test]
    fn reduced_motion_takes_the_meter_to_its_end_in_one_frame() {
        use crate::a11y_audit::press_as_assistive_technology;
        for (reduced, shown_after_a_frame) in [(false, 0.2..0.5), (true, 1.0..1.1)] {
            let (mut catalog, mut text, viewport) = make_catalog();
            catalog.tree.set_reduce_motion(reduced);
            press_as_assistive_technology(&mut catalog, &mut text, viewport, "100 %");
            catalog.animate(catalog.tree.now() + 1.0 / 60.0, &mut text);
            let mut meters = all_ids(&catalog.tree).into_iter();
            let shown = meters
                .find_map(|id| catalog.tree.get::<Meter>(id))
                .unwrap()
                .shown;
            assert!(shown_after_a_frame.contains(&shown), "{reduced}: {shown}");
        }
    }
}
