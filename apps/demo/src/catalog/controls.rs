use noa_gpui_core::style::{
    FlexDirection, FlexWrap, Rect as LayoutRect, Size as LayoutSize, auto, length, percent,
};
use noa_gpui_core::widgets::{
    Button, ButtonClicked, ButtonStyle, CheckState, Checkbox, CheckboxChanged, ComboButton,
    Container, ControlSize, Disclosure, Label, MenuChosen, MenuItem, PopUpButton, Pressable,
    PullDownButton, RadioGroup, SegmentClicked, SegmentMode, SegmentStyle, SegmentedControl,
    SegmentsChanged, SelectionChanged, Switch, Toggled,
};
use noa_gpui_core::{Key, Message, Role, Shortcut, Style, WidgetId};

use super::kit::{Kit, gap, result_label, row_style, set_result};
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 9] = [
    SectionSpec {
        title: "Button",
        lead: "Push buttons in the macOS bezel styles, with text, an icon or both. A selected \
               button is filled and framed; a Pressable is one button over whatever it holds.",
        guide: &[
            ("[Space]", "Presses the focused button."),
            ("[Return]", "Presses the default button, wherever focus is."),
            ("[Escape]", "Presses the cancel button, wherever focus is."),
            ("Emits", "ButtonClicked."),
        ],
        build: buttons,
    },
    SectionSpec {
        title: "Checkbox",
        lead: "A box that is on, off or mixed.",
        guide: &[
            (
                "Click the box or its label, or [Space]",
                "Toggles it, as assistive technology does; a mixed box turns on.",
            ),
            ("Emits", "CheckboxChanged."),
        ],
        build: checkboxes,
    },
    SectionSpec {
        title: "Radio group",
        lead: "Options of which exactly one is selected.",
        guide: &[
            (
                "[Left] [Right] [Up] [Down]",
                "Move the selection, wrapping at the ends.",
            ),
            ("Emits", "SelectionChanged."),
        ],
        build: radios,
    },
    SectionSpec {
        title: "Switch",
        lead: "An on / off switch whose knob slides over 150 ms.",
        guide: &[
            ("Click or [Space]", "Turns it on or off."),
            ("Emits", "Toggled."),
        ],
        build: switches,
    },
    SectionSpec {
        title: "Disclosure",
        lead: "A triangle (with a label) or a button that shows and hides content.",
        guide: &[
            ("Click or [Space]", "Shows or hides the content."),
            ("[Right] / [Left]", "Show / hide it."),
            ("Emits", "Toggled with the expanded state."),
        ],
        build: disclosures,
    },
    SectionSpec {
        title: "Pop-up button",
        lead: "Shows the chosen option and opens a menu with it checked.",
        guide: &[
            (
                "[Up] / [Down]",
                "Change the option without opening the menu.",
            ),
            (
                "In the menu: [Up] / [Down] then [Return]",
                "Choose an option.",
            ),
            ("[Escape] or a click outside", "Cancels the menu."),
            ("Emits", "SelectionChanged."),
        ],
        build: pop_ups,
    },
    SectionSpec {
        title: "Pull-down & combo",
        lead: "A pull-down button opens a menu of actions under a fixed title. A combo button \
               splits a primary action from a menu of related ones.",
        guide: &[(
            "Emits",
            "MenuChosen, and ButtonClicked for the combo's main part.",
        )],
        build: pull_downs,
    },
    SectionSpec {
        title: "Segmented control",
        lead: "Segments that select one, select any, or are momentary (button-like).",
        guide: &[
            ("[Left] / [Right]", "Move between segments."),
            ("[Space]", "Activates the segment."),
        ],
        build: segmented,
    },
    SectionSpec {
        title: "Control size",
        lead: "Every control takes control_size(ControlSize::Mini | Small | Regular | Large), \
               scaling its metrics and text from the regular size.",
        guide: &[],
        build: control_sizes,
    },
];

#[derive(Default)]
struct EventLog {
    sources: Vec<(WidgetId, &'static str, WidgetId)>,
}

impl EventLog {
    fn readout(kit: &mut Kit, parent: WidgetId) -> WidgetId {
        result_label(kit.tree, parent, "Last event", "—")
    }

    fn watch(&mut self, id: WidgetId, name: &'static str, label: WidgetId) -> WidgetId {
        self.sources.push((id, name, label));
        id
    }
}

impl Demo for EventLog {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        let Some(&(_, name, label)) = self.sources.iter().find(|(id, _, _)| *id == message.source)
        else {
            return false;
        };
        let what = if message.downcast_ref::<ButtonClicked>().is_some() {
            "ButtonClicked".to_owned()
        } else if let Some(CheckboxChanged(state)) = message.downcast_ref() {
            format!("CheckboxChanged({state:?})")
        } else if let Some(SelectionChanged(i)) = message.downcast_ref() {
            format!("SelectionChanged({i})")
        } else if let Some(Toggled(on)) = message.downcast_ref() {
            format!("Toggled({on})")
        } else if let Some(MenuChosen(i)) = message.downcast_ref() {
            format!("MenuChosen({i})")
        } else if let Some(SegmentsChanged(states)) = message.downcast_ref() {
            format!("SegmentsChanged({states:?})")
        } else if let Some(SegmentClicked(i)) = message.downcast_ref() {
            format!("SegmentClicked({i})")
        } else {
            return false;
        };
        set_result(cx.tree, label, "Last event", format!("{name} → {what}"));
        true
    }
}

fn row(kit: &mut Kit, parent: WidgetId) -> WidgetId {
    kit.tree
        .insert(Some(parent), Container::new(row_style(8.0)))
}

fn column(kit: &mut Kit, parent: WidgetId, gap_y: f32) -> WidgetId {
    kit.tree.insert(
        Some(parent),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: noa_gpui_core::style::AlignItems::START,
            gap: gap(0.0, gap_y),
            ..Default::default()
        }),
    )
}

struct ButtonDemo {
    log: EventLog,
    selectable: Vec<WidgetId>,
}

impl Demo for ButtonDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_some()
            && self.selectable.contains(&message.source)
        {
            for &id in &self.selectable {
                let selected = id == message.source;
                cx.tree
                    .update::<Button, _>(id, |b, cx| b.set_selected(cx, selected));
            }
        }
        self.log.handle(cx, message)
    }
}

fn buttons(kit: &mut Kit) -> Box<dyn Demo> {
    let mut log = EventLog::default();

    let styles = kit.card(
        "`Button::new(\"Push\")\n\
         .style(ButtonStyle::Push)` Also Recessed, Inline, RoundedRect, Textured and \
         Gradient.",
    );
    let r = row(kit, styles);
    let mut style_buttons = Vec::new();
    for (name, style) in [
        ("Push", ButtonStyle::Push),
        ("Recessed", ButtonStyle::Recessed),
        ("Inline", ButtonStyle::Inline),
    ] {
        style_buttons.push((
            kit.tree.insert(Some(r), Button::new(name).style(style)),
            name,
        ));
    }
    let r = row(kit, styles);
    for (name, style) in [
        ("Rounded", ButtonStyle::RoundedRect),
        ("Textured", ButtonStyle::Textured),
        ("+", ButtonStyle::Gradient),
        ("−", ButtonStyle::Gradient),
    ] {
        style_buttons.push((
            kit.tree.insert(Some(r), Button::new(name).style(style)),
            name,
        ));
    }
    let styles_readout = EventLog::readout(kit, styles);
    for (id, name) in style_buttons {
        log.watch(id, name, styles_readout);
    }

    let details = kit.card(
        "`Button::new(\"Containers\")\n\
         .style(ButtonStyle::Recessed)\n\
         .detail(\"12\")\n\
         .detail_font_family(\"monospace\")\n\
         .selected(true)`",
    );
    let r = row(kit, details);
    let mut selectable = Vec::new();
    let mut detail_buttons = Vec::new();
    for (name, count) in [("Containers", "12"), ("Images", "48"), ("Volumes", "3")] {
        let id = kit.tree.insert(
            Some(r),
            Button::new(name)
                .style(ButtonStyle::Recessed)
                .detail(count)
                .detail_font_family("monospace")
                .selected(name == "Containers"),
        );
        selectable.push(id);
        detail_buttons.push((id, name));
    }
    let details_readout = EventLog::readout(kit, details);
    for (id, name) in detail_buttons {
        log.watch(id, name, details_readout);
    }

    let dialog = kit.card(
        "`Button::new(title).default_button(true)` · `Button::new(title).cancel_button(true)` \
         · `Button::new(title)\n\
         .shortcut(Shortcut::command('d'))` Press Return, Escape or Cmd/Ctrl+D.",
    );
    let r = row(kit, dialog);
    let dont_save = kit.tree.insert(
        Some(r),
        Button::new("Don't Save").shortcut(Shortcut::command('d')),
    );
    let cancel = kit
        .tree
        .insert(Some(r), Button::new("Cancel").cancel_button(true));
    let save = kit
        .tree
        .insert(Some(r), Button::new("Save").default_button(true));
    let disabled = kit.tree.insert(Some(dialog), Button::new("Disabled"));
    kit.tree.set_enabled(disabled, false);
    let dialog_readout = EventLog::readout(kit, dialog);
    log.watch(dont_save, "Don't Save", dialog_readout);
    log.watch(cancel, "Cancel", dialog_readout);
    log.watch(save, "Save", dialog_readout);

    let pressable = kit.card(
        "`Pressable::new(style).label(name)\n\
         .tooltip(\"Choose the engine\")` Its children only show; the whole box is the \
         button.",
    );
    let engine = kit.tree.insert(
        Some(pressable),
        Pressable::new(Style {
            gap: gap(8.0, 4.0),
            flex_wrap: FlexWrap::Wrap,
            max_size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            padding: LayoutRect {
                left: length(8.0),
                right: length(8.0),
                top: length(4.0),
                bottom: length(4.0),
            },
            align_items: noa_gpui_core::style::AlignItems::CENTER,
            ..Default::default()
        })
        .label("Engine: Docker Desktop, running")
        .tooltip("Choose the engine"),
    );
    kit.tree
        .insert(Some(engine), Label::new("●").color(Role::Accent));
    kit.tree.insert(Some(engine), Label::new("Docker Desktop"));
    kit.tree.insert(
        Some(engine),
        Label::new("unix:///var/run/docker.sock")
            .color(Role::Muted)
            .font_family("monospace"),
    );
    kit.tree
        .insert(Some(engine), Label::new("▾").color(Role::Muted));
    let pressable_readout = EventLog::readout(kit, pressable);
    log.watch(engine, "engine", pressable_readout);

    let icons = kit.card(
        "`Button::new(\"Favorite\").icon(icon)` · `Button::icon_only(icon)` · \
         `Button::icon_only(icon)\n\
         .style(ButtonStyle::Circular)` · `Button::help()`",
    );
    let r = row(kit, icons);
    let favorite = kit
        .tree
        .insert(Some(r), Button::new("Favorite").icon(kit.assets.icons[0]));
    let ring = kit
        .tree
        .insert(Some(r), Button::icon_only(kit.assets.icons[1]));
    kit.tree.set_accessible_label(ring, "Ring");
    let gradient = kit.tree.insert(
        Some(r),
        Button::icon_only(kit.assets.icons[3]).style(ButtonStyle::Circular),
    );
    kit.tree.set_accessible_label(gradient, "Gradient");
    let help = kit.tree.insert(Some(r), Button::help());
    let icons_readout = EventLog::readout(kit, icons);
    log.watch(favorite, "Favorite", icons_readout);
    log.watch(ring, "icon only", icons_readout);
    log.watch(gradient, "circular", icons_readout);
    log.watch(help, "help", icons_readout);
    Box::new(ButtonDemo { log, selectable })
}

struct CheckboxDemo {
    log: EventLog,
    all: WidgetId,
    children: [WidgetId; 2],
}

impl Demo for CheckboxDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(&CheckboxChanged(state)) = message.downcast_ref() {
            if message.source == self.all {
                for id in self.children {
                    cx.tree
                        .update::<Checkbox, _>(id, |c, cx| c.set_state(cx, state));
                }
            } else if self.children.contains(&message.source) {
                let on = self
                    .children
                    .iter()
                    .filter(|&&id| {
                        cx.tree
                            .get::<Checkbox>(id)
                            .is_some_and(|c| c.state() == CheckState::On)
                    })
                    .count();
                let next = if on == 0 {
                    CheckState::Off
                } else if on == self.children.len() {
                    CheckState::On
                } else {
                    CheckState::Mixed
                };
                cx.tree
                    .update::<Checkbox, _>(self.all, |c, cx| c.set_state(cx, next));
            }
        }
        self.log.handle(cx, message)
    }
}

fn checkboxes(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Checkbox::new(label).checked(true)` · `tree.update::<Checkbox, _>(all, |c, cx| \
         c.set_state(cx, CheckState::Mixed))`",
    );
    let list = column(kit, card, 8.0);
    let all = kit.tree.insert(Some(list), Checkbox::new("All formats"));
    kit.tree
        .update::<Checkbox, _>(all, |c, cx| c.set_state(cx, CheckState::Mixed));
    let indented = kit.tree.insert(
        Some(list),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            padding: LayoutRect {
                left: length(22.0),
                right: length(0.0),
                top: length(0.0),
                bottom: length(0.0),
            },
            ..Default::default()
        }),
    );
    let png = kit
        .tree
        .insert(Some(indented), Checkbox::new("PNG").checked(true));
    let jpeg = kit.tree.insert(Some(indented), Checkbox::new("JPEG"));
    let off = kit
        .tree
        .insert(Some(list), Checkbox::new("Disabled option").checked(true));
    kit.tree.set_enabled(off, false);
    let mut log = EventLog::default();
    let readout = EventLog::readout(kit, card);
    log.watch(all, "All formats", readout);
    log.watch(png, "PNG", readout);
    log.watch(jpeg, "JPEG", readout);
    Box::new(CheckboxDemo {
        log,
        all,
        children: [png, jpeg],
    })
}

fn radios(kit: &mut Kit) -> Box<dyn Demo> {
    let mut log = EventLog::default();
    let vertical =
        kit.card("`RadioGroup::new([\"Small\", \"Medium\", \"Large\"]).selected_index(1)`");
    let size = kit.tree.insert(
        Some(vertical),
        RadioGroup::new(["Small", "Medium", "Large"]).selected_index(1),
    );
    kit.tree.set_accessible_label(size, "Size");
    let vertical_readout = EventLog::readout(kit, vertical);
    log.watch(size, "size", vertical_readout);
    let horizontal =
        kit.card("`RadioGroup::new([\"Left\", \"Center\", \"Right\"]).horizontal(true)`");
    let align = kit.tree.insert(
        Some(horizontal),
        RadioGroup::new(["Left", "Center", "Right"]).horizontal(true),
    );
    kit.tree.set_accessible_label(align, "Alignment");
    let horizontal_readout = EventLog::readout(kit, horizontal);
    log.watch(align, "alignment", horizontal_readout);
    Box::new(log)
}

fn labeled(
    kit: &mut Kit,
    parent: WidgetId,
    text: &str,
    widget: impl noa_gpui_core::Widget,
) -> WidgetId {
    let r = kit.tree.insert(
        Some(parent),
        Container::new(Style {
            align_items: noa_gpui_core::style::AlignItems::CENTER,
            justify_content: noa_gpui_core::style::JustifyContent::SPACE_BETWEEN,
            size: LayoutSize {
                width: length(220.0),
                height: noa_gpui_core::style::auto(),
            },
            ..Default::default()
        }),
    );
    kit.tree.insert(Some(r), Label::new(text));
    kit.tree.insert(Some(r), widget)
}

fn switches(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("`Switch::new(true)` True is on.");
    let list = column(kit, card, 10.0);
    let wifi = labeled(kit, list, "Wi-Fi", Switch::new(true));
    kit.tree.set_accessible_label(wifi, "Wi-Fi");
    let bluetooth = labeled(kit, list, "Bluetooth", Switch::new(false));
    kit.tree.set_accessible_label(bluetooth, "Bluetooth");
    let airdrop = labeled(kit, list, "AirDrop (disabled)", Switch::new(false));
    kit.tree.set_accessible_label(airdrop, "AirDrop");
    kit.tree.set_enabled(airdrop, false);
    let mut log = EventLog::default();
    let readout = EventLog::readout(kit, card);
    log.watch(wifi, "Wi-Fi", readout);
    log.watch(bluetooth, "Bluetooth", readout);
    Box::new(log)
}

fn disclosure_details_style(expanded: bool) -> Style {
    Style {
        display: if expanded {
            noa_gpui_core::style::Display::Flex
        } else {
            noa_gpui_core::style::Display::None
        },
        flex_direction: FlexDirection::Column,
        gap: gap(0.0, 4.0),
        padding: LayoutRect {
            left: length(18.0),
            right: length(0.0),
            top: length(0.0),
            bottom: length(0.0),
        },
        ..Default::default()
    }
}

struct DisclosureDemo {
    log: EventLog,
    triangle: WidgetId,
    details: WidgetId,
}

impl Demo for DisclosureDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source == self.triangle
            && let Some(Toggled(expanded)) = message.downcast_ref()
        {
            let style = disclosure_details_style(*expanded);
            cx.tree
                .update::<Container, _>(self.details, |c, cx| c.set_style(cx, style));
        }
        self.log.handle(cx, message)
    }
}

fn disclosures(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Disclosure::triangle(\"Advanced options\")\n\
         .expanded(true)` · `Disclosure::button()`",
    );
    let triangle = kit.tree.insert(
        Some(card),
        Disclosure::triangle("Advanced options").expanded(true),
    );
    let details = kit
        .tree
        .insert(Some(card), Container::new(disclosure_details_style(true)));
    kit.tree
        .insert(Some(details), Label::new("Proxy: none").color(Role::Muted));
    kit.tree.insert(
        Some(details),
        Label::new("Timeout: 30 s").color(Role::Muted),
    );
    let r = row(kit, card);
    let button = kit.tree.insert(Some(r), Disclosure::button());
    kit.tree.set_accessible_label(button, "Details");
    kit.tree
        .insert(Some(r), Label::new("Disclosure button").color(Role::Muted));
    let mut log = EventLog::default();
    let readout = EventLog::readout(kit, card);
    log.watch(triangle, "triangle", readout);
    log.watch(button, "button", readout);
    Box::new(DisclosureDemo {
        log,
        triangle,
        details,
    })
}

fn pop_ups(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("`PopUpButton::new(options)\n.selected_index(1)`");
    let r = row(kit, card);
    kit.tree.insert(Some(r), Label::new("Sort by"));
    let sort = kit.tree.insert(
        Some(r),
        PopUpButton::new(["Name", "Date Modified", "Size", "Kind"]).selected_index(1),
    );
    kit.tree.set_accessible_label(sort, "Sort by");
    let mut log = EventLog::default();
    let readout = EventLog::readout(kit, card);
    log.watch(sort, "Sort by", readout);
    Box::new(log)
}

fn pull_downs(kit: &mut Kit) -> Box<dyn Demo> {
    let items = || {
        vec![
            MenuItem::new("Duplicate").key(Shortcut::command('d')),
            MenuItem::new("Rename…"),
            MenuItem::separator(),
            MenuItem::new("Move to Trash").key(Shortcut {
                command: true,
                ..Shortcut::key(Key::Backspace)
            }),
            MenuItem::new("Unavailable").enabled(false),
        ]
    };
    let card = kit
        .card("`PullDownButton::new(\"Actions\", items)` · `ComboButton::new(\"Share\", items)`");
    let r = row(kit, card);
    let pull = kit
        .tree
        .insert(Some(r), PullDownButton::new("Actions", items()));
    let combo = kit.tree.insert(
        Some(r),
        ComboButton::new(
            "Share",
            vec![
                MenuItem::new("Mail"),
                MenuItem::new("Messages"),
                MenuItem::new("Copy Link"),
            ],
        ),
    );
    let mut log = EventLog::default();
    let readout = EventLog::readout(kit, card);
    log.watch(pull, "Actions", readout);
    log.watch(combo, "Share", readout);
    Box::new(log)
}

fn segmented(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`SegmentedControl::new(\n\
         labels, SegmentMode::SelectOne)\n\
         .style(SegmentStyle::Underline)` This is the last. The others are Bezel: \
         SelectOne, SelectAny and Momentary.",
    );
    let list = column(kit, card, 10.0);
    let view = kit.tree.insert(
        Some(list),
        SegmentedControl::new(["Day", "Week", "Month", "Year"], SegmentMode::SelectOne)
            .with_selected(&[1]),
    );
    kit.tree.set_accessible_label(view, "Calendar view");
    let style = kit.tree.insert(
        Some(list),
        SegmentedControl::new(["Bold", "Italic", "Underline"], SegmentMode::SelectAny)
            .with_selected(&[0]),
    );
    kit.tree.set_accessible_label(style, "Text style");
    let nav = kit.tree.insert(
        Some(list),
        SegmentedControl::new(["Back", "Forward"], SegmentMode::Momentary),
    );
    kit.tree.set_accessible_label(nav, "History");
    let tabs = kit.tree.insert(
        Some(list),
        SegmentedControl::new(["Logs", "Inspect", "Stats", "Exec"], SegmentMode::SelectOne)
            .style(SegmentStyle::Underline),
    );
    kit.tree.set_accessible_label(tabs, "Container details");
    let mut log = EventLog::default();
    let readout = EventLog::readout(kit, card);
    log.watch(tabs, "tabs", readout);
    log.watch(view, "view", readout);
    log.watch(style, "style", readout);
    log.watch(nav, "navigation", readout);
    Box::new(log)
}

fn control_sizes(kit: &mut Kit) -> Box<dyn Demo> {
    for (name, size, size_name) in [
        ("`ControlSize::Mini`", ControlSize::Mini, "mini"),
        ("`ControlSize::Small`", ControlSize::Small, "small"),
        ("`ControlSize::Regular`", ControlSize::Regular, "regular"),
        ("`ControlSize::Large`", ControlSize::Large, "large"),
    ] {
        let card = kit.card(name);
        let list = column(kit, card, 8.0);
        let r = row(kit, list);
        kit.tree
            .insert(Some(r), Button::new("Button").control_size(size));
        let choice = kit
            .tree
            .insert(Some(r), PopUpButton::new(["Pop-up"]).control_size(size));
        kit.tree
            .set_accessible_label(choice, format!("Choice, {size_name}"));
        let enabled = kit
            .tree
            .insert(Some(r), Switch::new(true).control_size(size));
        kit.tree
            .set_accessible_label(enabled, format!("Enabled, {size_name}"));
        let r = row(kit, list);
        kit.tree.insert(
            Some(r),
            Checkbox::new("Checkbox").checked(true).control_size(size),
        );
        let page = kit.tree.insert(
            Some(r),
            SegmentedControl::new(["One", "Two"], SegmentMode::SelectOne).control_size(size),
        );
        kit.tree
            .set_accessible_label(page, format!("Page, {size_name}"));
    }
    Box::new(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_core::{Event, PointerButton};
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::{ImageId, Point, Size};
    use noa_gpui_text::{FontOptions, TextStore};

    fn make_catalog(width: f32, height: f32) -> (Catalog, TextStore, Size) {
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
        let viewport = Size::new(width, height);
        Screen::prepare(&mut catalog, viewport, &mut text);
        (catalog, text, viewport)
    }

    fn click(catalog: &mut Catalog, text: &mut TextStore, id: WidgetId, viewport: Size) {
        let r = catalog.tree.window_rect(id).unwrap();
        let pos = Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
        let button = PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, text);
        catalog.dispatch(Event::PointerUp { pos, button }, text);
        Screen::prepare(catalog, viewport, text);
    }

    #[test]
    fn controls_cards_fit_at_320px_and_report_events_on_their_own_card() {
        let (catalog, _, _) = make_catalog(320.0, 640.0);
        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let start = catalog.section_index(SECTIONS[0].title).unwrap();
        let sections =
            catalog.tree.children(catalog.scroll)[start..start + SECTIONS.len()].to_vec();
        for (spec, &section) in SECTIONS.iter().zip(&sections) {
            let grid = *catalog.tree.children(section).last().unwrap();
            for &card in catalog.tree.children(grid) {
                let r = catalog.tree.window_rect(card).unwrap();
                assert!(
                    r.right() <= view.right() + 0.5,
                    "{}: card ends at {:.1}, past viewport {:.1}",
                    spec.title,
                    r.right(),
                    view.right()
                );
                let mut walk = catalog.tree.children(card).to_vec();
                while let Some(id) = walk.pop() {
                    if catalog.tree.is_hidden(id) {
                        continue;
                    }
                    let child = catalog.tree.window_rect(id).unwrap();
                    assert!(
                        child.right() <= r.right() + 0.5,
                        "{}: child {id:?} ends at {:.1}, past card {:.1}",
                        spec.title,
                        child.right(),
                        r.right()
                    );
                    walk.extend_from_slice(catalog.tree.children(id));
                }
            }
        }

        let count_readouts = |section_idx: usize| {
            let mut count = 0;
            let mut stack = vec![sections[section_idx]];
            while let Some(id) = stack.pop() {
                if catalog
                    .tree
                    .get::<Label>(id)
                    .is_some_and(|l| l.text() == "Last event: —")
                {
                    count += 1;
                }
                stack.extend_from_slice(catalog.tree.children(id));
            }
            count
        };
        assert_eq!(count_readouts(0), 5, "every Button card has a readout");
        assert_eq!(count_readouts(2), 2, "every Radio group card has a readout");
    }

    #[test]
    fn mixed_checkbox_syncs_parent_and_children() {
        let (mut catalog, mut text, viewport) = make_catalog(1280.0, 800.0);
        let index = catalog.section_index("Checkbox").unwrap();
        catalog.scroll_to(index);
        Screen::prepare(&mut catalog, viewport, &mut text);
        let section = catalog.tree.children(catalog.scroll)[index];
        let mut checkboxes = Vec::new();
        let mut stack = vec![section];
        while let Some(id) = stack.pop() {
            if catalog.tree.get::<Checkbox>(id).is_some() {
                checkboxes.push(id);
            }
            for &child in catalog.tree.children(id).iter().rev() {
                stack.push(child);
            }
        }
        let (all, png, jpeg) = (checkboxes[0], checkboxes[1], checkboxes[2]);
        assert_eq!(
            catalog.tree.get::<Checkbox>(all).unwrap().state(),
            CheckState::Mixed
        );

        click(&mut catalog, &mut text, all, viewport);
        assert_eq!(
            catalog.tree.get::<Checkbox>(all).unwrap().state(),
            CheckState::On
        );
        assert_eq!(
            catalog.tree.get::<Checkbox>(png).unwrap().state(),
            CheckState::On
        );
        assert_eq!(
            catalog.tree.get::<Checkbox>(jpeg).unwrap().state(),
            CheckState::On
        );

        click(&mut catalog, &mut text, jpeg, viewport);
        assert_eq!(
            catalog.tree.get::<Checkbox>(all).unwrap().state(),
            CheckState::Mixed
        );
    }
}
