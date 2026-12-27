use noa_gpui_core::style::{
    AlignItems, FlexDirection, JustifyContent, Size as LayoutSize, length, percent,
};
use noa_gpui_core::widgets::{
    Alert, AlertResponse, AlertStyle, Button, ButtonClicked, ColorPanel, Container, FontChoice,
    FontPanel, Label, Panel, PanelClosed, PanelStyle, PopUpButton, Popover, Sheet, SheetClosed,
    Slider, Switch, TextField, Toolbar, ToolbarDisplay, ToolbarItem, ToolbarItemClicked,
    ToolbarSymbol, WindowEvent, WindowManager,
};
use noa_gpui_core::{Edge, Message, OverlayDismissed, Role, Shortcut, Style, WidgetId};
use noa_gpui_scene::{Color, Point};

use super::kit::{Kit, gap, result_label, row_style, set_result, window_rect};
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 8] = [
    SectionSpec {
        title: "Alert",
        lead: "A message, details, an icon and buttons, shown in the middle of the window or as a \
               sheet. Nothing below it takes input until it is answered.",
        guide: &[
            ("[Return]", "Presses the first button, the default."),
            ("[Escape] or [Cmd+.]", "Answers Cancel."),
            (
                "[Tab]",
                "Reaches every button and the \"do not show again\" checkbox.",
            ),
        ],
        build: alert,
    },
    SectionSpec {
        title: "Sheet",
        lead: "A modal panel hanging from the top of the content area, sliding down and back up. \
               It blocks the window until finished or cancelled; its own controls work as usual.",
        guide: &[],
        build: sheet,
    },
    SectionSpec {
        title: "Drawer",
        lead: "A sheet that slides in from an edge of the window instead and runs its whole \
               length below the header, following the window as it is resized. Like a sheet it \
               blocks the window until it is closed.",
        guide: &[("Done or [Escape]", "Closes it.")],
        build: drawer,
    },
    SectionSpec {
        title: "Popover",
        lead: "A bubble with an arrow pointing at what it is about. It goes on the side asked \
               for, or the opposite side when there is no room.",
        guide: &[(
            "A click outside or [Escape]",
            "Closes it; the click still reaches what was clicked.",
        )],
        build: popover,
    },
    SectionSpec {
        title: "Tooltip",
        lead: "A control's help text. Screen readers get the text as the control's description.",
        guide: &[
            (
                "Rest the pointer on a control for a moment",
                "Shows its help text.",
            ),
            (
                "Move to the next control right after",
                "Shows its tooltip at once.",
            ),
            ("A click, a key or scrolling", "Hides it."),
        ],
        build: tooltip,
    },
    SectionSpec {
        title: "Panel",
        lead: "Floating utility panels and inspectors that do not block the window. The HUD style \
               is dark and translucent in either appearance.",
        guide: &[
            ("Drag the title bar", "Moves the panel."),
            ("The button on the left", "Closes it."),
            (
                "On the desktop",
                "An inspector can also be its own window that stays above the others.",
            ),
        ],
        build: panel,
    },
    SectionSpec {
        title: "Standard panels",
        lead: "Open and save use the operating system's own panels (NSOpenPanel / NSSavePanel on \
               macOS), so they know the user's files and places; the Web build has no access to \
               them. The color and font panels are drawn by the framework, the same on every \
               platform.",
        guide: &[],
        build: standard_panels,
    },
    SectionSpec {
        title: "Inner windows",
        lead: "Windows inside the window, managed like an operating system's. A sheet blocks only \
               its own window.",
        guide: &[
            (
                "Drag a title bar",
                "Moves the window: edges snap to the desktop and to other windows, and the left, \
                 right and top edges offer a half or the whole desktop.",
            ),
            ("Drag an edge or corner", "Resizes it."),
            ("Click", "Brings it forward."),
            (
                "Double-click the title bar, or the green button",
                "Zooms it.",
            ),
            ("The yellow button", "Sends the window to the dock."),
            ("[Cmd+`]", "Cycles through the windows."),
            ("[Cmd+W]", "Closes the window."),
            ("[Tab]", "Stays inside the window."),
            ("[Ctrl+Tab]", "Leaves it."),
            (
                "Drop a window outside the area",
                "On the desktop, moves it to its own OS window.",
            ),
        ],
        build: inner_windows,
    },
];

fn note(kit: &mut Kit, parent: WidgetId, text: &str) -> WidgetId {
    kit.tree.insert(
        Some(parent),
        Label::new(text)
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    )
}

fn viewport_size(tree: &noa_gpui_core::UiTree) -> noa_gpui_scene::Size {
    tree.root()
        .and_then(|r| tree.window_rect(r))
        .map_or(noa_gpui_scene::Size::new(1280.0, 800.0), |r| {
            noa_gpui_scene::Size::new(r.width, r.height)
        })
}

fn set_label(cx: &mut DemoCx, label: WidgetId, text: impl Into<String>) {
    let text = text.into();
    cx.tree
        .update::<Label, _>(label, |l, cx| l.set_text(cx, text));
}

fn clicked(message: &Message, button: WidgetId) -> bool {
    message.source == button && message.downcast_ref::<ButtonClicked>().is_some()
}

fn row(kit: &mut Kit, parent: WidgetId) -> WidgetId {
    kit.tree
        .insert(Some(parent), Container::new(row_style(8.0)))
}

struct AlertDemo {
    informational: WidgetId,
    critical: WidgetId,
    as_sheet: WidgetId,
    result: WidgetId,
    sheet_result: WidgetId,
    /// The open alert, its readout label, and its button labels.
    open: Option<(WidgetId, WidgetId, Vec<String>)>,
}

impl Demo for AlertDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some((alert, target, labels)) = &self.open
            && message.source == *alert
            && let Some(response) = message.downcast_ref::<AlertResponse>()
        {
            let target = *target;
            let text = format!(
                "Answered: {}{}",
                labels[response.button],
                if response.suppressed {
                    " · do not show again"
                } else {
                    ""
                }
            );
            self.open = None;
            set_label(cx, target, text);
            return true;
        }
        let (alert, target) = if clicked(message, self.informational) {
            (
                Alert::new("Software Update")
                    .informative_text("Version 2.0 is ready to install. It takes about a minute.")
                    .button("Install")
                    .button("Later"),
                self.result,
            )
        } else if clicked(message, self.critical) {
            (
                Alert::new("Delete “Quarterly Report”?")
                    .informative_text("This item will be deleted immediately. You can’t undo this.")
                    .style(AlertStyle::Critical)
                    .button("Cancel")
                    .button("Delete")
                    .suppression("Do not ask again"),
                self.result,
            )
        } else if clicked(message, self.as_sheet) {
            (
                Alert::new("Do you want to keep the changes you made to “Notes”?")
                    .informative_text("Your changes will be lost if you don’t save them.")
                    .style(AlertStyle::Warning)
                    .button("Save")
                    .button("Cancel")
                    .button("Don’t Save"),
                self.sheet_result,
            )
        } else {
            return false;
        };
        let labels = alert.buttons().to_vec();
        let id = if message.source == self.as_sheet {
            alert.open_as_sheet(cx.tree, cx.content_top)
        } else {
            alert.open(cx.tree)
        };
        self.open = Some((id, target, labels));
        true
    }
}

fn alert(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Alert::new(\"Software Update\")\n\
         .button(\"Install\").button(\"Later\")\n\
         .open(tree)` · `message.downcast_ref::<AlertResponse>()` The \
         alert fades in at the center. The other one is Critical and has a suppression box.",
    );
    let buttons = row(kit, card);
    let informational = kit
        .tree
        .insert(Some(buttons), Button::new("Informational…"));
    let critical = kit.tree.insert(Some(buttons), Button::new("Critical…"));
    let result = note(kit, card, "Answered: —");
    let card = kit.card(
        "`Alert::new(question)\n\
         .style(AlertStyle::Warning)\n\
         .button(\"Save\").button(\"Cancel\")\n\
         .button(\"Don’t Save\")\n\
         .open_as_sheet(tree, top)` The alert slides down.",
    );
    let as_sheet = kit.tree.insert(Some(card), Button::new("Close Document…"));
    let sheet_result = note(kit, card, "Answered: —");
    Box::new(AlertDemo {
        informational,
        critical,
        as_sheet,
        result,
        sheet_result,
        open: None,
    })
}

struct SheetDemo {
    open_button: WidgetId,
    result: WidgetId,
    open: Option<OpenSheet>,
}

struct OpenSheet {
    sheet: WidgetId,
    name: WidgetId,
    format: WidgetId,
    create: WidgetId,
    cancel: WidgetId,
}

const FORMATS: [&str; 3] = ["Rich Text", "Plain Text", "Markdown"];

impl Demo for SheetDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if clicked(message, self.open_button) {
            if self.open.is_none() {
                self.open = Some(open_sheet(cx));
            }
            return true;
        }
        let Some(open) = &self.open else {
            return false;
        };
        if message.source == open.sheet && message.downcast_ref::<SheetClosed>().is_some() {
            self.open = None;
            return true;
        }
        let create = clicked(message, open.create);
        if !create && !clicked(message, open.cancel) {
            return false;
        }
        if cx
            .tree
            .get::<Sheet>(open.sheet)
            .is_some_and(Sheet::is_closing)
        {
            return true;
        }
        let text = if create {
            let name = cx
                .tree
                .get::<TextField>(open.name)
                .map_or(String::new(), |f| f.text().to_owned());
            let format = cx
                .tree
                .get::<PopUpButton>(open.format)
                .map_or(0, PopUpButton::selected);
            let name = if name.is_empty() { "Untitled" } else { &name };
            format!("Created “{name}” ({})", FORMATS[format])
        } else {
            "Cancelled".to_owned()
        };
        set_result(cx.tree, self.result, "Result", text);
        Sheet::close(cx.tree, open.sheet);
        true
    }
}

fn open_sheet(cx: &mut DemoCx) -> OpenSheet {
    let vp = viewport_size(cx.tree);
    let width = 360.0_f32.min((vp.width - 24.0).max(240.0));
    let tree = &mut *cx.tree;
    let sheet = Sheet::new(width).open(tree, cx.content_top);
    tree.insert(
        Some(sheet),
        Label::new("New Document").font_size(15.0).weight(700),
    );
    let name = tree.insert(
        Some(sheet),
        TextField::new("Name", (width - 40.0).max(160.0)),
    );
    tree.set_accessible_label(name, "Name");
    let options = tree.insert(Some(sheet), Container::new(row_style(8.0)));
    tree.insert(Some(options), Label::new("Format:"));
    let format = tree.insert(Some(options), PopUpButton::new(FORMATS));
    tree.set_accessible_label(format, "Format");
    let buttons = tree.insert(
        Some(sheet),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::END,
            gap: gap(8.0, 0.0),
            margin: noa_gpui_core::style::Rect {
                top: length(6.0),
                ..noa_gpui_core::style::Rect::zero()
            },
            ..Default::default()
        }),
    );
    let cancel = tree.insert(Some(buttons), Button::new("Cancel").cancel_button(true));
    let create = tree.insert(Some(buttons), Button::new("Create").default_button(true));
    tree.set_focus(Some(name));
    OpenSheet {
        sheet,
        name,
        format,
        create,
        cancel,
    }
}

fn sheet(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("`Sheet::new(360.0).open(tree, top)` · `Sheet::close(tree, sheet)`");
    let open_button = kit.tree.insert(Some(card), Button::new("New Document…"));
    let result = result_label(kit.tree, card, "Result", "—");
    Box::new(SheetDemo {
        open_button,
        result,
        open: None,
    })
}

struct DrawerDemo {
    buttons: Vec<(WidgetId, &'static str, Edge)>,
    status: WidgetId,
    /// The open drawer, its edge name, and its Done button.
    open: Option<(WidgetId, &'static str, WidgetId)>,
}

impl Demo for DrawerDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(&(_, name, edge)) = self.buttons.iter().find(|(b, ..)| clicked(message, *b)) {
            if self.open.is_none() {
                let (drawer, done) = open_drawer(cx, edge);
                self.open = Some((drawer, name, done));
                set_result(
                    cx.tree,
                    self.status,
                    "Last event",
                    format!("opened {name} drawer"),
                );
            }
            return true;
        }
        let Some((drawer, name, done)) = self.open else {
            return false;
        };
        if message.source == drawer && message.downcast_ref::<SheetClosed>().is_some() {
            self.open = None;
            set_result(
                cx.tree,
                self.status,
                "Last event",
                format!("closed {name} drawer"),
            );
            return true;
        }
        if clicked(message, done) {
            Sheet::close(cx.tree, drawer);
            return true;
        }
        false
    }
}

fn open_drawer(cx: &mut DemoCx, edge: Edge) -> (WidgetId, WidgetId) {
    let vp = viewport_size(cx.tree);
    let tree = &mut *cx.tree;
    let extent = match edge {
        Edge::Left | Edge::Right => 280.0_f32.min((vp.width - 32.0).max(220.0)),
        Edge::Top | Edge::Bottom => 180.0,
    };
    let drawer = Sheet::drawer(edge, extent).open(tree, cx.content_top);
    tree.insert(
        Some(drawer),
        Label::new("Filters").font_size(15.0).weight(700),
    );
    for (label, on) in [("Only unread", true), ("Show attachments", false)] {
        let row = tree.insert(Some(drawer), Container::new(row_style(8.0)));
        let switch = tree.insert(Some(row), Switch::new(on));
        tree.set_accessible_label(switch, label);
        tree.insert(Some(row), Label::new(label));
    }
    let done = tree.insert(
        Some(drawer),
        Button::new("Done").default_button(true).cancel_button(true),
    );
    tree.set_focus(Some(done));
    (drawer, done)
}

fn drawer(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Sheet::drawer(Edge::Left, 280.0)\n\
         .open(tree, top)` Also from the Right, and 180 from the Bottom.",
    );
    let row = row(kit, card);
    let buttons = [
        ("Left", Edge::Left),
        ("Right", Edge::Right),
        ("Bottom", Edge::Bottom),
    ]
    .into_iter()
    .map(|(title, edge)| (kit.tree.insert(Some(row), Button::new(title)), title, edge))
    .collect();
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(DrawerDemo {
        buttons,
        status,
        open: None,
    })
}

struct PopoverDemo {
    buttons: Vec<(WidgetId, &'static str, Edge)>,
    status: WidgetId,
    open: Option<WidgetId>,
}

impl Demo for PopoverDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if self.open == Some(message.source) && message.downcast_ref::<OverlayDismissed>().is_some()
        {
            self.open = None;
            set_result(cx.tree, self.status, "Last event", "closed popover");
            return true;
        }
        let Some(&(button, name, edge)) = self.buttons.iter().find(|(b, ..)| clicked(message, *b))
        else {
            return false;
        };
        if let Some(open) = self.open.take() {
            cx.tree.close_overlay(open, cx.text);
        }
        let anchor = window_rect(cx.tree, button);
        let popover = Popover::new().open(cx.tree, anchor, edge);
        cx.tree
            .insert(Some(popover), Label::new("Brightness").weight(600));
        let brightness = cx.tree.insert(Some(popover), Slider::new(0.0, 100.0, 60.0));
        cx.tree.set_accessible_label(brightness, "Brightness");
        let row = cx
            .tree
            .insert(Some(popover), Container::new(row_style(8.0)));
        let automatic = cx.tree.insert(Some(row), Switch::new(true));
        cx.tree.set_accessible_label(automatic, "Automatic");
        cx.tree.insert(Some(row), Label::new("Automatic"));
        cx.tree.insert(
            Some(popover),
            Label::new("Click outside or press Escape to close.")
                .font_size(12.0)
                .color(Role::Muted)
                .wrap(true),
        );
        self.open = Some(popover);
        set_result(cx.tree, self.status, "Last event", format!("opened {name}"));
        true
    }
}

fn popover(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Popover::new()\n\
         .open(tree, anchor, Edge::Bottom)` The edge is the preferred side: Bottom, Top, \
         Right or Left.",
    );
    let buttons = row(kit, card);
    let edges = [
        ("Below", Edge::Bottom),
        ("Above", Edge::Top),
        ("Right", Edge::Right),
        ("Left", Edge::Left),
    ];
    let buttons = edges
        .iter()
        .map(|&(label, edge)| {
            (
                kit.tree.insert(Some(buttons), Button::new(label)),
                label,
                edge,
            )
        })
        .collect();
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(PopoverDemo {
        buttons,
        status,
        open: None,
    })
}

struct TooltipDemo {
    buttons: [(WidgetId, &'static str); 3],
    buttons_status: WidgetId,
    toolbar: WidgetId,
    toolbar_status: WidgetId,
}

impl Demo for TooltipDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(&(_, label)) = self.buttons.iter().find(|&&(id, _)| clicked(message, id)) {
            set_result(cx.tree, self.buttons_status, "Last event", label);
            return true;
        }
        if message.source == self.toolbar
            && let Some(&ToolbarItemClicked(i)) = message.downcast_ref()
        {
            let names = ["Back", "Forward", "New Item", "Share", "Get Info"];
            if let Some(&name) = names.get(i) {
                set_result(cx.tree, self.toolbar_status, "Last event", name);
            }
            return true;
        }
        false
    }
}

fn tooltip(kit: &mut Kit) -> Box<dyn Demo> {
    let saves = format!(
        "Save the document ({})",
        kit.written(Shortcut::command('s'))
    );
    let card = kit.card(&format!("`Button::new(\"Save\")\n.tooltip(\"{saves}\")`"));
    let buttons_row = row(kit, card);
    let save = kit
        .tree
        .insert(Some(buttons_row), Button::new("Save").tooltip(saves));
    let share = kit.tree.insert(
        Some(buttons_row),
        Button::new("Share").tooltip("Send a copy by Mail, Messages or AirDrop"),
    );
    let archive = kit.tree.insert(
        Some(buttons_row),
        Button::new("Archive").tooltip(
            "Move the selected messages to the Archive mailbox. They stay searchable and \
             can be moved back at any time.",
        ),
    );
    let buttons_status = result_label(kit.tree, card, "Last event", "—");
    let card = kit.card("Icon-only toolbar items show their names");
    let toolbar = kit.tree.insert(
        Some(card),
        Toolbar::new(vec![
            ToolbarItem::button("Back").symbol(ToolbarSymbol::Back),
            ToolbarItem::button("Forward").symbol(ToolbarSymbol::Forward),
            ToolbarItem::button("New Item").symbol(ToolbarSymbol::Add),
            ToolbarItem::button("Share").symbol(ToolbarSymbol::Share),
            ToolbarItem::button("Get Info").symbol(ToolbarSymbol::Info),
        ])
        .display(ToolbarDisplay::IconOnly),
    );
    let toolbar_status = result_label(kit.tree, card, "Last event", "—");
    Box::new(TooltipDemo {
        buttons: [(save, "Save"), (share, "Share"), (archive, "Archive")],
        buttons_status,
        toolbar,
        toolbar_status,
    })
}

struct PanelDemo {
    inspector_button: WidgetId,
    hud_button: WidgetId,
    status: WidgetId,
    #[cfg(feature = "native")]
    window_button: WidgetId,
    inspector: Option<WidgetId>,
    hud: Option<WidgetId>,
    #[cfg(feature = "native")]
    windows_opened: u32,
}

impl Demo for PanelDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<PanelClosed>().is_some() {
            if self.inspector == Some(message.source) {
                self.inspector = None;
                set_result(cx.tree, self.status, "Last event", "closed Inspector");
                return true;
            }
            if self.hud == Some(message.source) {
                self.hud = None;
                set_result(cx.tree, self.status, "Last event", "closed HUD");
                return true;
            }
            return false;
        }
        if clicked(message, self.inspector_button) {
            if self.inspector.is_none() {
                let at = beside(cx, self.inspector_button);
                self.inspector = Some(inspector(cx, at));
                set_result(cx.tree, self.status, "Last event", "opened Inspector");
            }
            return true;
        }
        if clicked(message, self.hud_button) {
            if self.hud.is_none() {
                let at = beside(cx, self.hud_button);
                self.hud = Some(hud(cx, at));
                set_result(cx.tree, self.status, "Last event", "opened HUD");
            }
            return true;
        }
        #[cfg(feature = "native")]
        if clicked(message, self.window_button) {
            self.windows_opened += 1;
            cx.windows.push(noa_gpui_platform::WindowRequest {
                title: format!("Inspector {}", self.windows_opened),
                size: (260.0, 220.0),
                screen: Box::new(super::note_window::PanelWindow::new(
                    cx.tree.theme().clone(),
                )),
                floating: true,
                titlebar: Default::default(),
                min_size: None,
            });
            return true;
        }
        false
    }
}

/// Where to open a panel for `button` (in a row of buttons in a card): right of the
/// section's cards when there is room, clamped inside the viewport otherwise.
fn beside(cx: &DemoCx, button: WidgetId) -> Point {
    let vp = viewport_size(cx.tree);
    let r = window_rect(cx.tree, button);
    let cards = cx.tree.ancestors(button).nth(4).unwrap_or(button);
    let right = cx
        .tree
        .children(cards)
        .iter()
        .map(|&card| window_rect(cx.tree, card).right())
        .fold(r.right(), f32::max);
    let x = (right + 16.0).min((vp.width - 252.0).max(12.0));
    let y = (r.y - 40.0).clamp(
        cx.content_top + 8.0,
        (vp.height - 220.0).max(cx.content_top + 8.0),
    );
    Point::new(x, y)
}

fn inspector(cx: &mut DemoCx, at: Point) -> WidgetId {
    let tree = &mut *cx.tree;
    let panel = Panel::new("Inspector").open(tree, at);
    tree.insert(Some(panel), Label::new("Opacity").font_size(12.0));
    let opacity = tree.insert(Some(panel), Slider::new(0.0, 100.0, 80.0));
    tree.set_accessible_label(opacity, "Opacity");
    let row = tree.insert(Some(panel), Container::new(row_style(8.0)));
    let snap = tree.insert(Some(row), Switch::new(false));
    tree.set_accessible_label(snap, "Snap to grid");
    tree.insert(Some(row), Label::new("Snap to grid").font_size(12.0));
    tree.insert(
        Some(panel),
        Label::new("The window below still takes clicks.")
            .font_size(11.0)
            .color(Role::Muted),
    );
    panel
}

fn hud(cx: &mut DemoCx, at: Point) -> WidgetId {
    let tree = &mut *cx.tree;
    let white = Color::rgba(1.0, 1.0, 1.0, 0.92);
    let panel = Panel::new("Adjust")
        .style(PanelStyle::Hud)
        .width(220.0)
        .open(tree, at);
    for (name, value) in [("Exposure", 0.4), ("Contrast", 0.6)] {
        tree.insert(Some(panel), Label::new(name).font_size(12.0).color(white));
        let slider = tree.insert(Some(panel), Slider::new(0.0, 1.0, value));
        tree.set_accessible_label(slider, name);
    }
    panel
}

fn panel(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Panel::new(\"Inspector\").open(tree, at)` · `Panel::new(\"Adjust\")\n\
         .style(PanelStyle::Hud).open(tree, at)` The default PanelStyle is Utility.",
    );
    let buttons = row(kit, card);
    let inspector_button = kit.tree.insert(Some(buttons), Button::new("Inspector"));
    let hud_button = kit.tree.insert(Some(buttons), Button::new("HUD"));
    let status = result_label(kit.tree, card, "Last event", "—");
    let card = kit.card("A panel in its own window (desktop)");
    let window_button = kit.tree.insert(Some(card), Button::new("Inspector Window"));
    if cfg!(feature = "native") {
        note(kit, card, "Stays above the app's other windows.");
    } else {
        kit.tree.set_enabled(window_button, false);
        note(kit, card, "The Web build draws into a single canvas.");
    }
    Box::new(PanelDemo {
        inspector_button,
        hud_button,
        status,
        #[cfg(feature = "native")]
        window_button,
        inspector: None,
        hud: None,
        #[cfg(feature = "native")]
        windows_opened: 0,
    })
}

struct StandardDemo {
    #[cfg(feature = "native")]
    open_button: WidgetId,
    #[cfg(feature = "native")]
    save_button: WidgetId,
    #[cfg(feature = "native")]
    file_result: WidgetId,
    #[cfg(feature = "native")]
    choosing: bool,
    colors_button: WidgetId,
    fonts_button: WidgetId,
    sample: WidgetId,
    color: Color,
    font: FontChoice,
    color_panel: Option<ColorPanel>,
    font_panel: Option<FontPanel>,
}

impl Demo for StandardDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(panel) = &self.color_panel {
            if let Some(color) = panel.handle(message) {
                self.color = color;
                cx.tree
                    .update::<Label, _>(self.sample, |l, cx| l.set_color(cx, color));
                return true;
            }
            if message.source == panel.panel() && message.downcast_ref::<PanelClosed>().is_some() {
                self.color_panel = None;
                return true;
            }
        }
        if let Some(panel) = &mut self.font_panel {
            if let Some(font) = panel.handle(cx.tree, message) {
                cx.tree.update::<Label, _>(self.sample, |l, cx| {
                    l.set_font(
                        cx,
                        Some(font.family.clone()),
                        font.size.min(36.0),
                        font.weight(),
                        font.italic,
                    );
                });
                self.font = font;
                return true;
            }
            if message.source == panel.panel() && message.downcast_ref::<PanelClosed>().is_some() {
                self.font_panel = None;
                return true;
            }
        }
        if clicked(message, self.colors_button) {
            if self.color_panel.is_none() {
                let at = beside(cx, self.colors_button);
                self.color_panel = Some(ColorPanel::open(cx.tree, self.color, at));
            }
            return true;
        }
        if clicked(message, self.fonts_button) {
            if self.font_panel.is_none() {
                let at = beside(cx, self.fonts_button);
                self.font_panel = Some(FontPanel::open(cx.tree, cx.text, self.font.clone(), at));
            }
            return true;
        }
        #[cfg(feature = "native")]
        {
            use noa_gpui_platform::FileDialogRequest;
            let text = vec![("Text".to_owned(), vec!["txt".to_owned(), "md".to_owned()])];
            if clicked(message, self.open_button) {
                cx.file_dialogs.push(FileDialogRequest {
                    save: false,
                    title: "Open".into(),
                    file_name: String::new(),
                    filters: text,
                });
                self.choosing = true;
                return true;
            }
            if clicked(message, self.save_button) {
                cx.file_dialogs.push(FileDialogRequest {
                    save: true,
                    title: "Save".into(),
                    file_name: "Untitled.txt".into(),
                    filters: text,
                });
                self.choosing = true;
                return true;
            }
        }
        false
    }

    #[cfg(feature = "native")]
    fn file_dialog_finished(
        &mut self,
        cx: &mut DemoCx,
        result: &noa_gpui_platform::FileDialogResult,
    ) {
        use noa_gpui_platform::FileDialogResult;
        if !std::mem::take(&mut self.choosing) {
            return;
        }
        let text = match result {
            FileDialogResult::Opened(paths) => match paths.as_slice() {
                [one] => format!("Opened {}", one.display()),
                many => format!("Opened {} files", many.len()),
            },
            FileDialogResult::Saved(path) => format!("Save to {}", path.display()),
            FileDialogResult::Cancelled => "Cancelled".into(),
        };
        set_result(cx.tree, self.file_result, "Result", text);
    }
}

fn standard_panels(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("The OS's open and save panels (desktop)");
    let buttons = row(kit, card);
    let open_button = kit.tree.insert(Some(buttons), Button::new("Open…"));
    let save_button = kit.tree.insert(Some(buttons), Button::new("Save…"));
    let available = cfg!(all(
        feature = "native",
        any(
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )
    ));
    let status = if available {
        "Result: —"
    } else {
        "Not available in this build."
    };
    #[cfg(feature = "native")]
    let file_result = note(kit, card, status);
    #[cfg(not(feature = "native"))]
    note(kit, card, status);
    if !available {
        kit.tree.set_enabled(open_button, false);
        kit.tree.set_enabled(save_button, false);
    }

    let card = kit.card(
        "`ColorPanel::open(tree, color, at)` · `FontPanel::open(tree, text, font, at)` The \
         framework draws both.",
    );
    let buttons = row(kit, card);
    let colors_button = kit.tree.insert(Some(buttons), Button::new("Colors…"));
    let fonts_button = kit.tree.insert(Some(buttons), Button::new("Fonts…"));
    let color = Color::hex(0x2f6fde);
    let sample_box = kit.tree.insert(
        Some(card),
        Container::new(Style {
            align_items: AlignItems::CENTER,
            size: LayoutSize {
                width: percent(1.0),
                height: length(56.0),
            },
            ..Default::default()
        }),
    );
    let sample = kit
        .tree
        .insert(Some(sample_box), Label::new("Sample text").color(color));
    Box::new(StandardDemo {
        #[cfg(feature = "native")]
        open_button,
        #[cfg(feature = "native")]
        save_button,
        #[cfg(feature = "native")]
        file_result,
        #[cfg(feature = "native")]
        choosing: false,
        colors_button,
        fonts_button,
        sample,
        color,
        font: FontChoice {
            family: "Inter".into(),
            size: 14.0,
            bold: false,
            italic: false,
        },
        color_panel: None,
        font_panel: None,
    })
}

#[derive(Clone, Copy)]
struct WindowSheet {
    sheet: WidgetId,
    cancel: WidgetId,
    done: WidgetId,
}

struct InnerWindowsDemo {
    manager: WindowManager,
    new_button: WidgetId,
    sheet_button: WidgetId,
    alert_button: WidgetId,
    status: WidgetId,
    opened: u32,
    sheets: Vec<WindowSheet>,
}

fn window_content(tree: &mut noa_gpui_core::UiTree, window: WidgetId, note: &str) {
    let body = tree.insert(
        Some(window),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            padding: noa_gpui_core::style::Rect::length(12.0),
            ..Default::default()
        }),
    );
    tree.insert(
        Some(body),
        Label::new(note).font_size(12.0).color(Role::Muted),
    );
    let text = tree.insert(Some(body), TextField::new("Type here", 180.0));
    tree.set_accessible_label(text, "Sample text");
    let amount = tree.insert(Some(body), Slider::new(0.0, 100.0, 40.0));
    tree.set_accessible_label(amount, "Amount");
    let row = tree.insert(Some(body), Container::new(row_style(8.0)));
    tree.insert(Some(row), Button::new("Cancel").cancel_button(true));
    tree.insert(Some(row), Button::new("OK").default_button(true));
}

impl InnerWindowsDemo {
    fn open_window(&mut self, tree: &mut noa_gpui_core::UiTree) {
        self.opened += 1;
        let window = self
            .manager
            .open(tree, &format!("Window {}", self.opened), None);
        window_content(tree, window, "Return presses this window's OK.");
    }
}

impl Demo for InnerWindowsDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if let Some(event) = self.manager.handle(cx.tree, cx.text, message) {
            // Closing a window removes its sheet without a SheetClosed.
            self.sheets.retain(|open| cx.tree.contains(open.sheet));
            match event {
                WindowEvent::Activated(_) | WindowEvent::Closed(_) => {}
                #[cfg(feature = "native")]
                WindowEvent::TornOff { window, .. } => {
                    // The sheet's buttons are handled here, not in the torn-off window,
                    // so dismiss it instead of passing it on.
                    self.sheets.retain(|open| {
                        let torn_off = cx.tree.parent(open.sheet) == Some(window);
                        if torn_off {
                            cx.tree.remove(open.sheet, cx.text);
                        }
                        !torn_off
                    });
                    if let Some((title, content)) =
                        self.manager.take_window(cx.tree, cx.text, window)
                    {
                        cx.windows.push(noa_gpui_platform::WindowRequest {
                            title: title.clone(),
                            size: (380.0, 280.0),
                            screen: Box::new(super::note_window::TornWindow::new(
                                noa_gpui_platform::Detached { title, content },
                                cx.tree.theme().clone(),
                            )),
                            floating: false,
                            titlebar: Default::default(),
                            min_size: None,
                        });
                        set_result(
                            cx.tree,
                            self.status,
                            "Last event",
                            "Moved to its own OS window",
                        );
                    }
                }
                #[cfg(not(feature = "native"))]
                WindowEvent::TornOff { .. } => {}
            }
            return true;
        }
        if clicked(message, self.new_button) {
            self.open_window(cx.tree);
            set_result(
                cx.tree,
                self.status,
                "Last event",
                format!("opened Window {}", self.opened),
            );
            return true;
        }
        // One sheet or alert per window at a time.
        let active = self
            .manager
            .active()
            .filter(|&w| !self.manager.is_blocked(cx.tree, w));
        if clicked(message, self.sheet_button) {
            if let Some(window) = active {
                let sheet = self
                    .manager
                    .present_sheet(cx.tree, window, Sheet::new(240.0));
                cx.tree
                    .insert(Some(sheet), Label::new("Rename window").weight(700));
                let name = cx.tree.insert(Some(sheet), TextField::new("Name", 200.0));
                cx.tree.set_accessible_label(name, "Window name");
                let row = cx.tree.insert(Some(sheet), Container::new(row_style(8.0)));
                let cancel = cx
                    .tree
                    .insert(Some(row), Button::new("Cancel").cancel_button(true));
                let done = cx
                    .tree
                    .insert(Some(row), Button::new("Done").default_button(true));
                cx.tree.set_focus(Some(name));
                self.sheets.push(WindowSheet {
                    sheet,
                    cancel,
                    done,
                });
            }
            return true;
        }
        if clicked(message, self.alert_button) {
            if let Some(window) = active {
                self.manager.present_alert(
                    cx.tree,
                    window,
                    Alert::new("Discard the changes in this window?")
                        .informative_text("Only this window waits for the answer.")
                        .button("Discard")
                        .button("Cancel"),
                );
            }
            return true;
        }
        if message.downcast_ref::<SheetClosed>().is_some()
            && let Some(closed) = (self.sheets.iter()).position(|open| open.sheet == message.source)
        {
            self.sheets.remove(closed);
            return true;
        }
        for &WindowSheet {
            sheet,
            cancel,
            done,
        } in &self.sheets
        {
            if clicked(message, cancel) || clicked(message, done) {
                let action = if clicked(message, done) {
                    "sheet Done"
                } else {
                    "sheet Cancel"
                };
                set_result(cx.tree, self.status, "Last event", action);
                Sheet::close(cx.tree, sheet);
                return true;
            }
        }
        if let Some(response) = message.downcast_ref::<AlertResponse>()
            && cx
                .tree
                .parent(message.source)
                .is_some_and(|p| self.manager.windows().contains(&p))
        {
            let text = if response.button == 0 {
                "Alert: Discard"
            } else {
                "Alert: Cancel"
            };
            set_result(cx.tree, self.status, "Last event", text);
            return true;
        }
        false
    }

    #[cfg(feature = "native")]
    fn adopt(&mut self, cx: &mut DemoCx, detached: &mut Option<noa_gpui_platform::Detached>) {
        if let Some(detached) = detached.take() {
            self.manager
                .adopt(cx.tree, &detached.title, detached.content);
            set_result(cx.tree, self.status, "Last event", "Back on the desktop");
        }
    }
}

fn inner_windows(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`WindowManager::new(tree, parent, style)` · `manager.open(tree, \"Window 1\", \
         Some(Rect::new(24.0, 20.0, 300.0, 230.0)))` The manager makes the Desktop and, for \
         each call, an InnerWindow.",
        720.0,
    );
    let buttons = row(kit, card);
    let new_button = kit.tree.insert(Some(buttons), Button::new("New Window"));
    let sheet_button = kit
        .tree
        .insert(Some(buttons), Button::new("Sheet in Active Window"));
    let alert_button = kit
        .tree
        .insert(Some(buttons), Button::new("Alert in Active Window"));
    let scroll = kit.scrolling_box(card);
    let mut manager = WindowManager::new(
        kit.tree,
        scroll,
        Style {
            size: LayoutSize {
                width: length(684.0),
                height: length(440.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let first = manager.open(
        kit.tree,
        "Window 1",
        Some(noa_gpui_scene::Rect::new(24.0, 20.0, 300.0, 230.0)),
    );
    window_content(kit.tree, first, "Drag my title bar; resize from my edges.");
    let second = manager.open(
        kit.tree,
        "Window 2",
        Some(noa_gpui_scene::Rect::new(250.0, 110.0, 320.0, 240.0)),
    );
    window_content(kit.tree, second, "Return presses this window's OK.");
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(InnerWindowsDemo {
        manager,
        new_button,
        sheet_button,
        alert_button,
        status,
        opened: 2,
        sheets: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_core::{Event, Key, Modifiers, PointerButton, UiTree};
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::{ImageId, Size};
    use noa_gpui_text::{FontOptions, TextStore};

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
    fn critical_alert_defaults_to_cancel_and_reports_answer_in_trigger_card() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let index = catalog.section_index("Alert").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);

        let ids = all_ids(&catalog.tree);
        let critical = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label() == "Critical…")
            })
            .expect("critical alert button");
        let close_doc = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label() == "Close Document…")
            })
            .expect("close document button");

        let trigger_card = catalog
            .tree
            .parent(catalog.tree.parent(critical).unwrap())
            .unwrap();
        let sheet_card = catalog.tree.parent(close_doc).unwrap();

        click(&mut catalog, &mut text, critical, viewport);
        let alert_id = catalog
            .tree
            .focused()
            .filter(|&id| catalog.tree.get::<Alert>(id).is_some())
            .expect("critical alert overlay");
        let buttons = catalog.tree.get::<Alert>(alert_id).unwrap().buttons();
        assert_eq!(buttons, &["Cancel", "Delete"]);

        catalog.dispatch(
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        let has_label = |tree: &UiTree, parent: WidgetId, expected: &str| {
            tree.children(parent)
                .iter()
                .any(|&id| tree.get::<Label>(id).is_some_and(|l| l.text() == expected))
        };
        assert!(has_label(&catalog.tree, trigger_card, "Answered: Cancel"));

        let mut now = catalog.tree.now();
        for _ in 0..30 {
            now += 1.0 / 60.0;
            catalog.tree.animate(now, &mut text);
            catalog.tree.prepare(viewport, &mut text);
        }

        click(&mut catalog, &mut text, close_doc, viewport);
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        assert!(has_label(&catalog.tree, sheet_card, "Answered: Save"));
    }

    #[test]
    fn presentation_cards_and_overlays_fit_at_320px_and_label_readouts() {
        let (mut catalog, mut text, _) = make_catalog();
        let narrow = Size::new(320.0, 640.0);
        Screen::prepare(&mut catalog, narrow, &mut text);

        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let start = catalog.section_index(SECTIONS[0].title).unwrap();
        let sections =
            catalog.tree.children(catalog.scroll)[start..start + SECTIONS.len()].to_vec();

        for (spec, &section) in SECTIONS.iter().zip(&sections) {
            let mut stack = vec![section];
            while let Some(id) = stack.pop() {
                if let Some(l) = catalog.tree.get::<Label>(id) {
                    assert_ne!(
                        l.text(),
                        "—",
                        "section {} has an unlabelled bare dash",
                        spec.title
                    );
                }
                stack.extend_from_slice(catalog.tree.children(id));
            }
            let grid = *catalog.tree.children(section).last().unwrap();
            for &card in catalog.tree.children(grid) {
                let cr = catalog.tree.window_rect(card).unwrap();
                assert!(
                    cr.right() <= view.right() + 0.5,
                    "{}: card ends at {:.1}, past viewport {:.1}",
                    spec.title,
                    cr.right(),
                    view.right()
                );
            }
        }

        // Standard panels card 2 sample_box fits inside 320px card inner width.
        let std_section = sections[6];
        let std_grid = *catalog.tree.children(std_section).last().unwrap();
        let color_card = catalog.tree.children(std_grid)[1];
        let cr = catalog.tree.window_rect(color_card).unwrap();
        let mut walk = catalog.tree.children(color_card).to_vec();
        while let Some(id) = walk.pop() {
            let r = catalog.tree.window_rect(id).unwrap();
            assert!(
                r.right() <= cr.right() - 16.0 + 0.5,
                "Standard panels child ends at {:.1}, past card inner {:.1}",
                r.right(),
                cr.right() - 16.0
            );
            walk.extend_from_slice(catalog.tree.children(id));
        }

        // Opening Sheet at 320px keeps the sheet within the 320px window.
        let sheet_idx = catalog.section_index("Sheet").unwrap();
        catalog.scroll_to(sheet_idx);
        Screen::prepare(&mut catalog, narrow, &mut text);
        let new_doc = all_ids(&catalog.tree)
            .into_iter()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label() == "New Document…")
            })
            .expect("New Document button");
        click(&mut catalog, &mut text, new_doc, narrow);
        let focused = catalog.tree.focused().expect("focused name field in sheet");
        let sheet_id = catalog.tree.parent(focused).expect("open sheet");
        assert!(catalog.tree.get::<Sheet>(sheet_id).is_some());
        let sr = catalog.tree.window_rect(sheet_id).unwrap();
        assert!(
            sr.width <= narrow.width + 0.5,
            "Sheet width {:.1} exceeds 320px viewport",
            sr.width
        );
    }
}
