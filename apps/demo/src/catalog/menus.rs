use noa_gpui_core::style::{
    AlignItems, FlexDirection, Rect as LayoutRect, Size as LayoutSize, auto, length, percent,
};
use noa_gpui_core::widgets::{
    Container, ContextMenuArea, Label, MenuBar, MenuBarChosen, MenuBarMenu, MenuChosen, MenuItem,
    SegmentMode, SegmentedControl, SelectionChanged, Switch, TextChanged, TextField, TextSubmitted,
    Toggled, Toolbar, ToolbarDisplay, ToolbarItem, ToolbarItemClicked, ToolbarSymbol, menu_item,
};
use noa_gpui_core::{Message, Role, Shortcut, Style, WidgetId};

use super::kit::{Kit, fluid_width, gap, result_label, set_result};
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 4] = [
    SectionSpec {
        title: "Context menu",
        lead: "A menu for the box or the field it is opened on. Items can have checkmarks, \
               shortcuts, submenus and be disabled.",
        guide: &[
            (
                "Right-click the box, or [Ctrl] click on a Mac",
                "Opens its menu.",
            ),
            (
                "Focus the field, then [Shift+F10] or the context menu key",
                "Opens its menu from the keyboard.",
            ),
            ("Hover or [Right]", "Opens a submenu."),
            ("[Left]", "Closes it."),
            ("Type", "Jumps to an item."),
            ("[Escape]", "Closes every level."),
        ],
        build: context_menu,
    },
    SectionSpec {
        title: "Menu bar",
        lead: "The application's menus (File, View, Go, Help). The bar below is a second, \
               self-contained one.",
        guide: &[
            (
                "On macOS",
                "The desktop app gives the menus to the system menu bar, since the global menu \
                 bar cannot be drawn by the app.",
            ),
            (
                "On Windows, Linux and the Web",
                "They are drawn in the window, at the top of this catalog.",
            ),
            ("Click a title", "Opens its menu."),
            (
                "Hover across titles, or [Left] / [Right] inside a menu",
                "Moves to the next menu.",
            ),
            ("Press an item's shortcut", "Chooses the item."),
        ],
        build: menu_bar,
    },
    SectionSpec {
        title: "Toolbar",
        lead: "Buttons with built-in symbols, spaces, a flexible space, a separator and a search \
               field.",
        guide: &[(
            "Narrow the window",
            "The search field shrinks first, then items move into the » menu from the right.",
        )],
        build: toolbar,
    },
    SectionSpec {
        title: "Menu bar extra",
        lead: "An icon in the macOS menu bar (a tray icon on Windows) with its own menu. It needs \
               the operating system, so it exists only in the desktop app on macOS and Windows.",
        guide: &[("The switch below", "Shows or hides it.")],
        build: menu_bar_extra,
    },
];

fn edit_items(grid: bool) -> Vec<MenuItem> {
    vec![
        MenuItem::new("Cut").key(Shortcut::command('x')),
        MenuItem::new("Copy").key(Shortcut::command('c')),
        MenuItem::new("Paste").enabled(false),
        MenuItem::separator(),
        MenuItem::new("Share").submenu(vec![
            MenuItem::new("Mail"),
            MenuItem::new("Messages").submenu(vec![
                MenuItem::new("Alice"),
                MenuItem::new("Bob"),
                MenuItem::new("Carol"),
            ]),
            MenuItem::new("AirDrop").enabled(false),
        ]),
        MenuItem::separator(),
        MenuItem::new("Show Grid")
            .checked(grid)
            .key(Shortcut::command('g').with_shift()),
    ]
}

struct ContextDemo {
    area: WidgetId,
    status: WidgetId,
    grid: bool,
}

impl Demo for ContextDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source != self.area {
            return false;
        }
        if let Some(&MenuChosen(i)) = message.downcast_ref() {
            let items = edit_items(self.grid);
            let label = menu_item(&items, i).map_or("", MenuItem::label).to_owned();
            if label == "Show Grid" {
                self.grid = !self.grid;
                let items = edit_items(self.grid);
                cx.tree
                    .update::<ContextMenuArea, _>(self.area, |a, cx| a.set_items(cx, items));
            }
            set_result(
                cx.tree,
                self.status,
                "Last event",
                format!("chose {label} (item {i})"),
            );
        }
        true
    }
}

fn context_menu(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`ContextMenuArea::new(style, items)` · \
         `MenuItem::new(\"Cut\").key(Shortcut::command('x'))` · \
         `MenuItem::new(\"Share\").submenu(items)`",
        420.0,
    );
    let area = kit.tree.insert(
        Some(card),
        ContextMenuArea::new(
            Style {
                flex_direction: FlexDirection::Column,
                size: LayoutSize {
                    width: percent(1.0),
                    height: auto(),
                },
                ..Default::default()
            },
            edit_items(true),
        ),
    );
    let well = kit.tree.insert(
        Some(area),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::CENTER,
            justify_content: noa_gpui_core::style::JustifyContent::CENTER,
            gap: gap(0.0, 10.0),
            padding: LayoutRect::length(12.0),
            size: LayoutSize {
                width: percent(1.0),
                height: length(150.0),
            },
            ..Default::default()
        })
        .background(Role::SurfaceAlt)
        .border(1.0, Role::Outline)
        .radius(8.0),
    );
    kit.tree.insert(
        Some(well),
        Label::new("Right-click or Ctrl-click here")
            .color(Role::Muted)
            .wrap(true),
    );
    let field = kit.tree.insert(
        Some(well),
        TextField::new("Focus me, then Shift+F10", 220.0),
    );
    fluid_width(kit.tree, 220.0, field);
    kit.tree.set_accessible_label(field, "Sample text");
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(ContextDemo {
        area,
        status,
        grid: true,
    })
}

fn document_menus(bold: bool) -> Vec<MenuBarMenu> {
    vec![
        MenuBarMenu::new(
            "Document",
            vec![
                MenuItem::new("Duplicate"),
                MenuItem::new("Rename…"),
                MenuItem::new("Move To").submenu(vec![
                    MenuItem::new("Desktop"),
                    MenuItem::new("Documents"),
                    MenuItem::separator(),
                    MenuItem::new("Other…"),
                ]),
                MenuItem::separator(),
                MenuItem::new("Revert").enabled(false),
            ],
        ),
        MenuBarMenu::new(
            "Format",
            vec![
                MenuItem::new("Bold")
                    .checked(bold)
                    .key(Shortcut::command('b')),
                MenuItem::new("Italic").key(Shortcut::command('i')),
                MenuItem::separator(),
                MenuItem::new("Text Size").submenu(vec![
                    MenuItem::new("Bigger").key(Shortcut::command('=')),
                    MenuItem::new("Smaller").key(Shortcut::command('-')),
                ]),
            ],
        ),
        MenuBarMenu::new(
            "Share",
            vec![MenuItem::new("Mail"), MenuItem::new("Messages")],
        ),
    ]
}

struct MenuBarDemo {
    bar: WidgetId,
    status: WidgetId,
    app: WidgetId,
    bold: bool,
}

impl Demo for MenuBarDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source != self.bar {
            return false;
        }
        if let Some(&MenuBarChosen { menu, item }) = message.downcast_ref() {
            let menus = document_menus(self.bold);
            let title = menus[menu].title.clone();
            let label = menu_item(&menus[menu].items, item)
                .map_or("", MenuItem::label)
                .to_owned();
            if label == "Bold" {
                self.bold = !self.bold;
                let menus = document_menus(self.bold);
                cx.tree
                    .update::<MenuBar, _>(self.bar, |b, cx| b.set_menus(cx, menus));
            }
            set_result(
                cx.tree,
                self.status,
                "Last event",
                format!("chose {title} › {label}"),
            );
        }
        true
    }

    fn app_menu_chosen(&mut self, cx: &mut DemoCx, path: &str) {
        set_result(cx.tree, self.app, "App menus", format!("chose {path}"));
    }
}

fn menu_bar(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`MenuBar::new(menus)` · `MenuBarMenu::new(\"Document\", items)`",
        560.0,
    );
    let frame = kit.tree.insert(
        Some(card),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: percent(1.0),
                height: length(120.0),
            },
            ..Default::default()
        })
        .background(Role::Background)
        .border(1.0, Role::Outline)
        .clip(true),
    );
    let bar = kit
        .tree
        .insert(Some(frame), MenuBar::new(document_menus(false)));
    kit.tree.set_accessible_label(bar, "Document menus");
    let status = result_label(kit.tree, card, "Last event", "—");
    let app = result_label(kit.tree, card, "App menus", "—");
    Box::new(MenuBarDemo {
        bar,
        status,
        app,
        bold: false,
    })
}

fn toolbar_items() -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::button("Sidebar").symbol(ToolbarSymbol::Sidebar),
        ToolbarItem::space(),
        ToolbarItem::button("Back").symbol(ToolbarSymbol::Back),
        ToolbarItem::button("Forward")
            .symbol(ToolbarSymbol::Forward)
            .enabled(false),
        ToolbarItem::flexible_space(),
        ToolbarItem::button("New").symbol(ToolbarSymbol::Add),
        ToolbarItem::separator(),
        ToolbarItem::button("Share").symbol(ToolbarSymbol::Share),
        ToolbarItem::button("Info").symbol(ToolbarSymbol::Info),
        ToolbarItem::search("Search", 180.0, 110.0),
    ]
}

struct ToolbarDemo {
    toolbars: Vec<WidgetId>,
    mode: WidgetId,
    status: WidgetId,
}

impl Demo for ToolbarDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source == self.mode
            && let Some(&SelectionChanged(i)) = message.downcast_ref()
        {
            let (display, name) = [
                (ToolbarDisplay::IconAndLabel, "Icon and label"),
                (ToolbarDisplay::IconOnly, "Icon only"),
                (ToolbarDisplay::LabelOnly, "Label only"),
            ][i];
            for &t in &self.toolbars {
                cx.tree
                    .update::<Toolbar, _>(t, |t, cx| t.set_display(cx, display));
            }
            set_result(
                cx.tree,
                self.status,
                "Last event",
                format!("display {name}"),
            );
            return true;
        }
        if !self.toolbars.contains(&message.source) {
            return false;
        }
        let text = if let Some(&ToolbarItemClicked(i)) = message.downcast_ref() {
            format!("clicked {}", toolbar_items()[i].label())
        } else if let Some(TextChanged(s)) = message.downcast_ref() {
            format!("searching for \"{s}\"")
        } else if let Some(TextSubmitted(s)) = message.downcast_ref() {
            format!("searched for \"{s}\"")
        } else {
            return true;
        };
        set_result(cx.tree, self.status, "Last event", text);
        true
    }
}

fn toolbar(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`Toolbar::new(items)` · \
         `ToolbarItem::button(\"Sidebar\").symbol(ToolbarSymbol::Sidebar)` · \
         `ToolbarItem::search(\"Search\", 180.0, 110.0)`",
        720.0,
    );
    let scroll = kit.scrolling_box(card);
    let mode = kit.tree.insert(
        Some(scroll),
        SegmentedControl::new(
            ["Icon and label", "Icon only", "Label only"],
            SegmentMode::SelectOne,
        )
        .with_selected(&[0]),
    );
    kit.tree.set_accessible_label(mode, "Toolbar display");
    let mut toolbars = Vec::new();
    for (width, name) in [(680.0, "Actions, wide"), (340.0, "Actions, narrow")] {
        let frame = kit.tree.insert(
            Some(scroll),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                size: LayoutSize {
                    width: length(width),
                    height: auto(),
                },
                ..Default::default()
            })
            .border(1.0, Role::Outline)
            .clip(true),
        );
        let toolbar = kit.tree.insert(Some(frame), Toolbar::new(toolbar_items()));
        kit.tree.set_accessible_label(toolbar, name);
        toolbars.push(toolbar);
    }
    kit.tree.insert(
        Some(card),
        Label::new("The narrow bar keeps the rest in its » menu.")
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    );
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(ToolbarDemo {
        toolbars,
        mode,
        status,
    })
}

struct ExtraDemo {
    switch: Option<WidgetId>,
    status: WidgetId,
}

impl ExtraDemo {
    fn describe(cx: &DemoCx) -> String {
        let item = &cx.status_item;
        if item.visible {
            format!("shown · count {}", item.count)
        } else {
            format!("hidden · count {}", item.count)
        }
    }
}

impl Demo for ExtraDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if Some(message.source) != self.switch {
            return false;
        }
        if let Some(&Toggled(on)) = message.downcast_ref() {
            cx.status_item.visible = on;
            cx.status_item.changed = true;
            let text = Self::describe(cx);
            set_result(cx.tree, self.status, "Status", text);
        }
        true
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn status_menu_chosen(&mut self, cx: &mut DemoCx, label: &str) {
        if let Some(switch) = self.switch {
            let on = cx.status_item.visible;
            cx.tree
                .update::<Switch, _>(switch, |s, cx| s.set_on(cx, on));
        }
        let text = format!("{} · chose {label}", Self::describe(cx));
        set_result(cx.tree, self.status, "Status", text);
    }
}

fn menu_bar_extra(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Screen::status_menu(&screen)` It fills a menu bar extra or a tray icon, on the \
             desktop.",
    );
    let available = cfg!(all(
        feature = "native",
        any(
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )
    ));
    if !available {
        let note = "The Web has no menu bar to add an icon to.";
        let status = kit
            .tree
            .insert(Some(card), Label::new(note).color(Role::Muted).wrap(true));
        return Box::new(ExtraDemo {
            switch: None,
            status,
        });
    }
    let row = kit.tree.insert(
        Some(card),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: gap(10.0, 0.0),
            ..Default::default()
        }),
    );
    let switch = kit.tree.insert(Some(row), Switch::new(true));
    kit.tree
        .set_accessible_label(switch, "Show in the menu bar");
    kit.tree
        .insert(Some(row), Label::new("Show in the menu bar"));
    let status = result_label(kit.tree, card, "Status", "shown · count 0");
    Box::new(ExtraDemo {
        switch: Some(switch),
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::{ImageId, Size};
    use noa_gpui_text::{FontOptions, TextStore};

    #[test]
    fn menus_cards_fit_at_320px_and_label_their_readouts() {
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
        Screen::prepare(&mut catalog, Size::new(320.0, 640.0), &mut text);

        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let start = catalog.section_index(SECTIONS[0].title).unwrap();
        let sections =
            catalog.tree.children(catalog.scroll)[start..start + SECTIONS.len()].to_vec();

        // Context menu and Menu bar fit directly inside 320px without horizontal overflow.
        for &idx in &[0usize, 1, 3] {
            let section = sections[idx];
            let grid = *catalog.tree.children(section).last().unwrap();
            for &card in catalog.tree.children(grid) {
                let cr = catalog.tree.window_rect(card).unwrap();
                assert!(
                    cr.right() <= view.right() + 0.5,
                    "{}: card overflows viewport",
                    SECTIONS[idx].title
                );
                let mut walk = catalog.tree.children(card).to_vec();
                while let Some(id) = walk.pop() {
                    if catalog.tree.is_hidden(id) {
                        continue;
                    }
                    let r = catalog.tree.window_rect(id).unwrap();
                    assert!(
                        r.right() <= cr.right() - 16.0 + 0.5,
                        "{}: child {id:?} ends at {:.1}, past card inner {:.1}",
                        SECTIONS[idx].title,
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
        assert!(
            labels
                .iter()
                .filter(|t| t.as_str() == "Last event: —")
                .count()
                >= 3,
            "expected labelled Last event readouts in Menus, got {labels:?}"
        );
    }
}
