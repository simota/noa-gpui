use noa_gpui_core::style::{AlignItems, FlexDirection, Size as LayoutSize, length, percent};
use noa_gpui_core::widgets::{
    AnchorNav, AnchorSelected, COMMAND_PALETTE_SHORTCUTS, CommandChosen, CommandPalette, Container,
    DIVIDER, Menu, MenuBarChosen, MenuBarMenu, MenuItem, OUTLINE_RAIL_WIDTH, OutlineItem,
    OutlineView, PaletteCommand, PanesChanged, PathControl, PathItem, PathItemClicked,
    PathSeparator, PathStyle, RAIL_DURATION, RecentCommands, ScrollView, SplitPane, SplitView,
    menu_commands, menu_item,
};
use noa_gpui_core::{
    Event, Key, Message, Modifiers, PointerButton, Shortcut, ShortcutPressed, Style, UiTree,
    Widget, WidgetId, accesskit,
};
use noa_gpui_scene::{DrawCommand, Point, Rect, Size, VectorIcon};
use noa_gpui_text::{FontOptions, TextStore};

const VIEWPORT: Size = Size::new(800.0, 500.0);

struct Harness {
    tree: UiTree,
    text: TextStore,
    root: WidgetId,
}

impl Harness {
    fn new() -> Self {
        let mut tree = UiTree::new();
        let root = tree.insert(
            None,
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::START,
                size: LayoutSize {
                    width: percent(1.0),
                    height: percent(1.0),
                },
                ..Default::default()
            }),
        );
        let mut h = Self {
            tree,
            text: TextStore::new(FontOptions {
                locale: "en-US".into(),
                load_system_fonts: false,
            }),
            root,
        };
        h.prepare();
        h
    }

    fn add(&mut self, widget: impl Widget) -> WidgetId {
        let root = self.root;
        self.add_to(root, widget)
    }

    fn add_to(&mut self, parent: WidgetId, widget: impl Widget) -> WidgetId {
        let id = self.tree.insert(Some(parent), widget);
        self.prepare();
        id
    }

    fn sized(width: f32, height: f32) -> Container {
        Container::new(Style {
            size: LayoutSize {
                width: length(width),
                height: length(height),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
    }

    fn prepare(&mut self) {
        self.tree.prepare(VIEWPORT, &mut self.text);
    }

    fn frame(&mut self, now: f64) {
        self.tree.animate(now, &mut self.text);
        self.prepare();
    }

    fn dispatch(&mut self, event: Event) {
        self.tree.dispatch(event, &mut self.text);
        self.prepare();
    }

    fn rect(&self, id: WidgetId) -> Rect {
        self.tree.window_rect(id).unwrap()
    }

    fn at(&self, id: WidgetId, x: f32, y: f32) -> Point {
        let r = self.rect(id);
        Point::new(r.x + x, r.y + y)
    }

    fn click(&mut self, pos: Point) {
        let button = PointerButton::Primary;
        self.dispatch(Event::PointerDown { pos, button });
        self.dispatch(Event::PointerUp { pos, button });
    }

    fn key(&mut self, key: Key) {
        self.key_with(key, Modifiers::default());
    }

    fn key_with(&mut self, key: Key, modifiers: Modifiers) {
        self.dispatch(Event::KeyDown { key, modifiers });
    }

    fn type_text(&mut self, text: &str) {
        self.dispatch(Event::Text(text.into()));
    }

    fn messages(&mut self) -> Vec<Message> {
        self.tree.take_messages()
    }

    fn text_commands(&self) -> usize {
        self.tree
            .display_list()
            .commands()
            .iter()
            .filter(|c| matches!(c, DrawCommand::Text { .. }))
            .count()
    }
}

fn values<T: 'static + Clone>(messages: &[Message]) -> Vec<T> {
    messages
        .iter()
        .filter_map(|m| m.downcast_ref::<T>().cloned())
        .collect()
}

fn icon() -> VectorIcon {
    VectorIcon::from_svg(r#"<svg viewBox="0 0 16 16"><path d="M2 2h12v12H2z"/></svg>"#).unwrap()
}

fn commands() -> Vec<PaletteCommand> {
    vec![
        PaletteCommand::new("Toggle Sidebar")
            .detail("View")
            .shortcut(Shortcut::command('s').with_alt()),
        PaletteCommand::new("Go to Buttons").detail("Go to"),
        PaletteCommand::new("Go to Sliders").detail("Go to"),
        PaletteCommand::new("Dark Appearance")
            .detail("View")
            .keywords("theme night"),
        PaletteCommand::new("Show Keyboard Shortcuts").icon(icon()),
    ]
}

#[test]
fn menu_commands_list_every_item_that_can_be_chosen_with_its_place_in_the_menu_bar() {
    let menus = vec![
        MenuBarMenu::new(
            "File",
            vec![
                MenuItem::new("New").key(Shortcut::command('n')),
                MenuItem::separator(),
                MenuItem::new("Revert").enabled(false),
                MenuItem::new("Export").submenu(vec![
                    MenuItem::new("PDF"),
                    MenuItem::new("Image").submenu(vec![MenuItem::new("PNG")]),
                ]),
                MenuItem::new("Share")
                    .enabled(false)
                    .submenu(vec![MenuItem::new("Mail")]),
                MenuItem::new("Close"),
            ],
        ),
        MenuBarMenu::new("View", vec![MenuItem::new("Dark").checked(true)]),
    ];
    let commands = menu_commands(&menus);
    let expected = [
        (
            PaletteCommand::new("New")
                .detail("File")
                .shortcut(Shortcut::command('n')),
            0,
            0,
        ),
        (PaletteCommand::new("Export: PDF").detail("File"), 0, 4),
        (
            PaletteCommand::new("Export: Image: PNG").detail("File"),
            0,
            6,
        ),
        (PaletteCommand::new("Close").detail("File"), 0, 9),
        (
            PaletteCommand::new("Dark").detail("View").checked(true),
            1,
            0,
        ),
    ];
    assert_eq!(commands.len(), expected.len());
    for ((command, chosen), (want, menu, item)) in commands.iter().zip(expected) {
        assert_eq!(*command, want);
        assert_eq!(*chosen, MenuBarChosen { menu, item });
        let found = menu_item(&menus[menu].items, item).unwrap();
        assert!(want.title().ends_with(found.label()));
    }
}

#[test]
fn choosing_a_menu_command_in_the_palette_gives_its_menu_item() {
    let mut h = Harness::new();
    let menus = vec![MenuBarMenu::new(
        "Edit",
        vec![
            MenuItem::new("Undo"),
            MenuItem::new("Find").submenu(vec![MenuItem::new("Find Next")]),
        ],
    )];
    let (commands, chosen): (Vec<_>, Vec<_>) = menu_commands(&menus).into_iter().unzip();
    CommandPalette::new(commands).open(&mut h.tree);
    h.prepare();
    h.type_text("next");
    h.key(Key::Enter);
    let picked = values::<CommandChosen>(&h.messages());
    assert_eq!(picked.len(), 1);
    let picked = picked[0];
    assert_eq!(chosen[picked.0], MenuBarChosen { menu: 0, item: 2 });
}

#[test]
fn a_checked_command_shows_a_checkmark_and_reads_as_checked() {
    use noa_gpui_core::access_item_id;
    use noa_gpui_core::accesskit::Toggled;
    let open = |checked: bool| {
        let mut h = Harness::new();
        let id = CommandPalette::new(vec![
            PaletteCommand::new("Show Sidebar"),
            PaletteCommand::new("Dark").checked(checked),
        ])
        .open(&mut h.tree);
        h.prepare();
        let commands = h.tree.display_list().commands();
        let lines = commands.iter().filter(|c| {
            matches!(
                c,
                DrawCommand::Shape {
                    shape: noa_gpui_scene::Shape::Line { .. },
                    ..
                }
            )
        });
        let lines = lines.count();
        (h, id, lines)
    };
    let (_, _, unchecked) = open(false);
    let (h, id, checked) = open(true);
    // The checkmark's two strokes.
    assert_eq!(checked, unchecked + 2);
    assert!(palette(&h, id).commands()[1].is_checked());
    let update = h.tree.accessibility_update(1.0);
    let toggled = |i| {
        let node = update
            .nodes
            .iter()
            .find(|(n, _)| *n == access_item_id(id, i));
        node.unwrap().1.toggled()
    };
    assert_eq!((toggled(0), toggled(1)), (None, Some(Toggled::True)));
}

#[test]
fn palette_rows_keep_checkmarks_details_and_keycaps_in_columns() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Toggle Sidebar")
            .detail("View")
            .checked(true)
            .shortcut(Shortcut::command('s').with_alt()),
        PaletteCommand::new("Dark").detail("View").checked(true),
        PaletteCommand::new("Light").detail("View"),
        PaletteCommand::new("Open")
            .detail("File")
            .shortcut(Shortcut::command('o')),
        PaletteCommand::new("About"),
    ])
    .open(&mut h.tree);
    h.prepare();
    let panel = h.rect(id);
    let commands = h.tree.display_list().commands();
    let row_of = |y: f32| ((y - panel.y - 61.0) / 40.0).floor() as i32;
    let mut titles = Vec::new();
    let mut details = Vec::new();
    for c in commands {
        if let DrawCommand::Text { rect, layout, .. } = c {
            let text = h.text.layouts().buffer(*layout).lines[0].text().to_owned();
            match text.as_str() {
                "Toggle Sidebar" | "Dark" | "Light" | "Open" | "About" => titles.push(rect.x),
                "View" | "File" => details.push(rect.x),
                _ => {}
            }
        }
    }
    let checks: Vec<(i32, f32)> = commands
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Shape {
                shape: noa_gpui_scene::Shape::Line { from, to, .. },
                ..
            } => Some((row_of(from.y), from.x.min(to.x))),
            _ => None,
        })
        // Below the search field's magnifier.
        .filter(|&(row, _)| row >= 0)
        .collect();
    let same = |xs: &[f32]| xs.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5);
    assert_eq!(titles.len(), 5);
    assert!(same(&titles), "titles start in one column: {titles:?}");
    assert_eq!(details.len(), 4);
    assert!(same(&details), "details start in one column: {details:?}");
    let rows: Vec<i32> = checks.iter().map(|c| c.0).collect();
    assert_eq!(rows, [0, 0, 1, 1], "two strokes on each checked row");
    let check_x: Vec<f32> = checks.chunks(2).map(|c| c[0].1.min(c[1].1)).collect();
    assert!(same(&check_x), "{check_x:?}");
    assert!(check_x[0] < titles[0], "the checkmark leads the title");
    // Keycaps end at the same right edge, after the details.
    let keycap_right = |row: i32| {
        commands
            .iter()
            .filter_map(|c| match c {
                DrawCommand::Quad { rect, .. } if rect.width < 60.0 && row_of(rect.y) == row => {
                    Some(rect.right())
                }
                _ => None,
            })
            .fold(f32::MIN, f32::max)
    };
    let (first, fourth) = (keycap_right(0), keycap_right(3));
    assert!((first - fourth).abs() < 0.5, "{first} vs {fourth}");
    assert!(details[0] + 20.0 < first);
}

#[test]
fn keywords_match_one_at_a_time_and_say_what_to_try_when_nothing_matches() {
    let mut h = Harness::new();
    let commands = vec![
        PaletteCommand::new("Data grid").keywords("TableView TableData"),
        // Holds t, a, b, l, e in order, but across its words.
        PaletteCommand::new("Buttons").keywords("Tab Label Toggle"),
    ];
    let id = CommandPalette::new(commands)
        .empty_text("Try a component name, such as Table.")
        .open(&mut h.tree);
    h.prepare();
    h.type_text("table");
    assert_eq!(palette(&h, id).matches(), [0]);

    h.type_text("zzz");
    assert!(palette(&h, id).matches().is_empty());
    let says = h.tree.display_list().commands().iter().any(|c| match c {
        DrawCommand::Text { layout, .. } => {
            h.text.layouts().buffer(*layout).lines[0].text()
                == "Try a component name, such as Table."
        }
        _ => false,
    });
    assert!(says, "the empty list does not say what to try");
}

/// Sections as the catalog lists them: a title, the group as the detail, and other
/// names for what it shows as keywords.
fn sections() -> Vec<PaletteCommand> {
    vec![
        PaletteCommand::new("Keyboard")
            .detail("Platform section")
            .keywords("shortcuts focus hotkeys"),
        PaletteCommand::new("Shortcut recorder")
            .detail("Input section")
            .keywords("hotkey keybinding")
            .shortcut(Shortcut::command('r')),
        PaletteCommand::new("Keycaps")
            .detail("Display section")
            .keywords("kbd shortcut keys"),
        PaletteCommand::new("Outline view")
            .detail("Data section")
            .keywords("tree hierarchy treeview nested"),
        PaletteCommand::new("Tree map").detail("Data section"),
        PaletteCommand::new("Alert").keywords("modal dialog confirm"),
    ]
}

#[test]
fn a_keyword_the_query_starts_outranks_letters_scattered_across_a_title() {
    let mut h = Harness::new();
    let id = CommandPalette::new(sections()).open(&mut h.tree);
    h.prepare();
    // "Shortcut recorder" holds t, r, e, e in three runs; "Outline view" has the
    // keyword "tree". A title the query starts stays first.
    h.type_text("tree");
    assert_eq!(palette(&h, id).matches(), [4, 3, 1]);
    h.key_with(
        Key::Char('a'),
        Modifiers {
            command: true,
            meta: true,
            ..Default::default()
        },
    );
    // Letters scattered across a keyword ("keybinding") rank below every title.
    h.type_text("kbd");
    assert_eq!(palette(&h, id).matches(), [2, 0, 1]);
    h.key_with(
        Key::Char('a'),
        Modifiers {
            command: true,
            meta: true,
            ..Default::default()
        },
    );
    // A title the query starts outranks the keywords it starts ("shortcuts",
    // "shortcut"), which keep their order.
    h.type_text("short");
    assert_eq!(palette(&h, id).matches(), [1, 0, 2]);
}

#[test]
fn a_title_holding_the_query_as_typed_outranks_a_keyword_spelt_without_its_spaces() {
    let mut h = Harness::new();
    // The catalog gives many sections the type a card shows as a keyword.
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Inline editing").keywords("OutlineView"),
        PaletteCommand::new("Sidebar").keywords("OutlineView"),
        PaletteCommand::new("Outline view").keywords("OutlineView tree"),
    ])
    .open(&mut h.tree);
    h.prepare();
    h.type_text("outline view");
    let palette = palette(&h, id);
    assert_eq!(palette.matches()[0], 2, "the section named so comes first");
    h.key(Key::Enter);
    assert_eq!(values::<CommandChosen>(&h.messages()), [CommandChosen(2)]);
}

#[test]
fn a_title_spelt_with_a_space_outranks_a_keyword_the_query_spells_without_one() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Ranges").keywords("DatePicker"),
        PaletteCommand::new("Date picker").keywords("DatePickerStyle"),
    ])
    .open(&mut h.tree);
    h.prepare();
    h.type_text("datepicker");
    assert_eq!(palette(&h, id).matches(), [1, 0]);
}

fn retype(h: &mut Harness, query: &str) {
    h.key_with(
        Key::Char('a'),
        Modifiers {
            command: true,
            meta: true,
            ..Default::default()
        },
    );
    h.type_text(query);
}

#[test]
fn a_word_finds_what_holds_its_singular_or_plural() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Table view").keywords("list rows"),
        PaletteCommand::new("Theme").keywords("dark appearance"),
        PaletteCommand::new("Alert").keywords("modal dialog"),
        PaletteCommand::new("Inspector").keywords("properties"),
        PaletteCommand::new("Box & separator").keywords("divider"),
        PaletteCommand::new("Tabs").keywords("tabbar"),
    ])
    .open(&mut h.tree);
    h.prepare();
    for (query, found) in [
        ("tables", 0),
        ("themes", 1),
        ("dialogs", 2),
        ("property", 3),
        ("boxes", 4),
        ("dividers", 4),
        ("row", 0),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches(), [found], "{query}");
    }
    retype(&mut h, "tabs");
    assert_eq!(
        palette(&h, id).matches(),
        [5, 0],
        "the title holding the query as typed comes before the one holding its singular"
    );
    retype(&mut h, "als");
    assert!(
        palette(&h, id).matches().is_empty(),
        "three letters are read as a plural: \"als\" found what \"al\" starts"
    );
}

#[test]
fn a_words_other_number_is_found_as_a_word_or_the_start_of_one_never_by_its_letters_apart() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Start menu"),
        PaletteCommand::new("Form: custom"),
        PaletteCommand::new("Quick entry"),
        PaletteCommand::new("Can validate"),
        PaletteCommand::new("Secure field"),
        PaletteCommand::new("Search field"),
        PaletteCommand::new("Charts").keywords("ChartSeries"),
        PaletteCommand::new("Panel"),
        PaletteCommand::new("Standard panels"),
        PaletteCommand::new("Split view").keywords("PanesChanged"),
        PaletteCommand::new("Query builder"),
        PaletteCommand::new("Context menu"),
        PaletteCommand::new("Menu bar"),
    ])
    .empty_text("Nothing by that name.")
    .open(&mut h.tree);
    h.prepare();
    for (query, found) in [
        ("status", &[][..]),
        ("canvas", &[]),
        ("entries", &[2]),
        ("queries", &[10]),
        ("series", &[6]),
        ("panes", &[9, 7, 8]),
        ("menus", &[12, 0, 11]),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches(), found, "{query}");
    }

    retype(&mut h, "focus");
    assert_eq!(
        palette(&h, id).matches(),
        [1],
        "a title that holds the letters typed, in order, is still found"
    );

    retype(&mut h, "status");
    h.prepare();
    let says = h.tree.display_list().commands().iter().any(|c| match c {
        DrawCommand::Text { layout, .. } => {
            h.text.layouts().buffer(*layout).lines[0].text() == "Nothing by that name."
        }
        _ => false,
    });
    assert!(says, "a query nothing holds lists something else");
}

#[test]
fn a_command_holding_the_whole_query_comes_before_one_holding_its_words_apart() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Combo box").keywords("TextField dropdown"),
        PaletteCommand::new("Text field").keywords("TextField input textbox entry"),
        PaletteCommand::new("Table view").keywords("Button GroupBy"),
        PaletteCommand::new("Segmented control").keywords("toggle buttongroup"),
        PaletteCommand::new("Vector icon").keywords("StatusDot ItemIcon"),
        PaletteCommand::new("Menu bar extra").keywords("tray statusitem"),
    ])
    .open(&mut h.tree);
    h.prepare();
    for (query, found) in [
        ("text box", [1, 0]),
        ("button group", [3, 2]),
        ("status item", [5, 4]),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches(), found, "{query}");
    }
}

#[test]
fn a_title_ranked_as_a_keyword_leaves_first_an_earlier_command_a_keyword_finds() {
    let panels = || PaletteCommand::new("Standard panels").keywords("dialog open save");
    let open = |demo: &str| PaletteCommand::new(format!("Open {demo}")).detail("Go");
    let mut h = Harness::new();
    let by_title =
        CommandPalette::new(vec![panels(), open("Benchmark"), open("Mini OS")]).open(&mut h.tree);
    h.prepare();
    h.type_text("open");
    assert_eq!(palette(&h, by_title).matches(), [1, 2, 0]);
    h.key(Key::Escape);

    let id = CommandPalette::new(vec![
        panels(),
        open("Benchmark").title_ranks_as_keyword(),
        open("Mini OS").title_ranks_as_keyword(),
    ])
    .open(&mut h.tree);
    h.prepare();
    for (query, found) in [
        ("open", &[0, 1, 2][..]),
        ("opens", &[0, 1, 2]),
        ("open mini os", &[2]),
        ("open m", &[2, 1]),
        ("benchmark", &[1]),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches(), found, "{query}");
    }
}

#[test]
fn a_keyword_the_query_spells_out_comes_before_one_it_only_starts() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Tab view").keywords("SelectionChanged"),
        PaletteCommand::new("Combo box").keywords("dropdown SelectStyle select"),
        PaletteCommand::new("Selection").keywords("ranges"),
    ])
    .open(&mut h.tree);
    h.prepare();
    h.type_text("select");
    assert_eq!(
        palette(&h, id).matches(),
        [2, 1, 0],
        "the title the query starts, the keyword it spells, the keyword it starts"
    );
}

#[test]
fn several_words_find_a_command_when_each_starts_a_word_of_its_title_or_keywords() {
    use noa_gpui_core::access_item_id;
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Theme").keywords("dark light mode appearance"),
        PaletteCommand::new("Dark Appearance").detail("View"),
        PaletteCommand::new("Data grid").keywords("TableView spreadsheet"),
        PaletteCommand::new("Table view").keywords("DATA rows"),
        PaletteCommand::new("Command palette").keywords("commodity"),
    ])
    .open(&mut h.tree);
    h.prepare();
    for (query, found) in [
        ("dark mode", &[0][..]),
        ("mode dark", &[0]),
        ("dark modes", &[0]),
        ("dark zzz", &[]),
        ("data table", &[2, 3]),
        ("data tables", &[2, 3]),
        ("table view", &[3, 2]),
        ("command mode", &[]),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches(), found, "{query}");
    }

    retype(&mut h, "dark mode");
    let update = h.tree.accessibility_update(1.0);
    let row = update
        .nodes
        .iter()
        .find(|(n, _)| *n == access_item_id(id, 0))
        .unwrap();
    assert_eq!(row.1.description(), Some(r#"matches "dark mode""#));
}

#[test]
fn a_row_listed_for_a_keyword_shows_it_under_the_title_and_tells_screen_readers() {
    use noa_gpui_core::access_item_id;
    let mut h = Harness::new();
    let id = CommandPalette::new(sections()).open(&mut h.tree);
    h.prepare();
    h.type_text("tree");
    let texts: Vec<(String, Rect)> = h
        .tree
        .display_list()
        .commands()
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Text { rect, layout, .. } => Some((
                h.text.layouts().buffer(*layout).lines[0].text().to_owned(),
                *rect,
            )),
            _ => None,
        })
        .collect();
    let panel = h.rect(id);
    let list = panel.y + 52.0;
    let find = |s: &str| {
        let mut found = texts.iter().filter(|(t, r)| t == s && r.y > list);
        let rect = found.next().map(|(_, r)| *r);
        assert!(found.next().is_none(), "{s} twice in the list");
        rect
    };
    // Only the row the title does not explain shows the keyword it is listed for:
    // "Tree map" and "Shortcut recorder" match by their titles.
    let keyword = find("tree").expect("the keyword under Outline view");
    let title = find("Outline view").unwrap();
    assert_eq!(keyword.x, title.x, "under the title, in its column");
    assert!(
        keyword.y >= title.bottom() - 0.5,
        "{keyword:?} below {title:?}"
    );
    let words = ["hierarchy", "hotkey", "keybinding", "matches"];
    assert!(
        texts
            .iter()
            .all(|(t, _)| !words.iter().any(|w| t.contains(w)))
    );
    // The matched letters are marked on the keyword, as on a title.
    let marked = h.tree.display_list().commands().iter().any(|c| {
        matches!(c, DrawCommand::Quad { rect, .. }
            if rect.x >= keyword.x - 0.5
                && rect.right() <= keyword.right() + 0.5
                && rect.y >= keyword.y - 0.5
                && rect.bottom() <= keyword.bottom() + 0.5)
    });
    assert!(marked, "no mark on the keyword");
    let row = Rect::new(
        panel.x + 8.0,
        panel.y + 61.0 + 40.0,
        panel.width - 16.0,
        40.0,
    );
    assert!(
        row.y <= title.y && keyword.bottom() <= row.bottom(),
        "inside its row"
    );
    // The details still line up.
    let details: Vec<f32> = texts
        .iter()
        .filter(|(t, _)| t.ends_with(" section"))
        .map(|(_, r)| r.x)
        .collect();
    assert_eq!(details.len(), 3);
    assert!(
        details.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5),
        "{details:?}"
    );

    let update = h.tree.accessibility_update(1.0);
    let description = |i| {
        let node = update
            .nodes
            .iter()
            .find(|(n, _)| *n == access_item_id(id, i))
            .unwrap();
        node.1.description().map(str::to_owned)
    };
    assert_eq!(description(0).as_deref(), Some("Data section"));
    assert_eq!(
        description(1).as_deref(),
        Some(r#"Data section, matches "tree""#)
    );
}

#[test]
fn the_palette_fits_a_narrow_window() {
    let mut h = Harness::new();
    let narrow = Size::new(390.0, 600.0);
    h.tree.prepare(narrow, &mut h.text);
    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.tree.prepare(narrow, &mut h.text);
    let rect = h.rect(id);
    assert_eq!((rect.x, rect.right()), (8.0, 382.0), "{rect:?}");
    // Its rows still take clicks across the narrower width.
    let row = Point::new(rect.x + 30.0, rect.y + 52.0 + 1.0 + 8.0 + 20.0);
    h.tree.dispatch(
        Event::PointerDown {
            pos: row,
            button: PointerButton::Primary,
        },
        &mut h.text,
    );
    h.tree.dispatch(
        Event::PointerUp {
            pos: row,
            button: PointerButton::Primary,
        },
        &mut h.text,
    );
    assert_eq!(values::<CommandChosen>(&h.messages()), [CommandChosen(0)]);
}

#[test]
fn in_a_narrow_window_the_titles_keep_their_room_and_long_details_end_in_an_ellipsis() {
    let mut h = Harness::new();
    let narrow = Size::new(360.0, 600.0);
    h.tree.prepare(narrow, &mut h.text);
    // Shown first: no shortcuts. Further down: a command with long keycaps, which
    // must not take room from the rows above it while it is out of sight.
    let mut commands: Vec<PaletteCommand> = ["Disclosure group", "Visual effect view"]
        .into_iter()
        .map(|title| PaletteCommand::new(title).detail("Presentation section"))
        .collect();
    commands.extend((0..8).map(|i| PaletteCommand::new(format!("Filler {i}"))));
    commands.push(
        PaletteCommand::new("Toggle Sidebar")
            .detail("View")
            .shortcut(Shortcut::command('s').with_alt().with_shift()),
    );
    let id = CommandPalette::new(commands).open(&mut h.tree);
    h.tree.prepare(narrow, &mut h.text);
    let panel = h.rect(id);
    let mut title_right = f32::MIN;
    let mut detail_x = f32::MAX;
    let mut shown_details = Vec::new();
    for c in h.tree.display_list().commands() {
        if let DrawCommand::Text { rect, layout, .. } = c {
            let text = h.text.layouts().buffer(*layout).lines[0].text().to_owned();
            if text == "Disclosure group" || text == "Visual effect view" {
                title_right = title_right.max(rect.right());
            } else if text.starts_with("Pres") {
                detail_x = detail_x.min(rect.x);
                shown_details.push(text);
            }
        }
    }
    assert!(title_right > f32::MIN, "the titles are drawn");
    assert!(
        title_right <= detail_x,
        "titles end at {title_right}, before the details at {detail_x}"
    );
    assert!(
        shown_details.iter().all(|d| d.ends_with('…')),
        "a detail too long for its share is shortened: {shown_details:?}"
    );
    assert!(detail_x < panel.right(), "the details are still shown");
}

fn palette(h: &Harness, id: WidgetId) -> &CommandPalette {
    h.tree.get::<CommandPalette>(id).unwrap()
}

#[test]
fn the_palette_opens_from_its_shortcuts_with_focus() {
    let mut h = Harness::new();
    let owner = h.add(Harness::sized(10.0, 10.0));
    for shortcut in COMMAND_PALETTE_SHORTCUTS {
        h.tree.add_shortcut(shortcut, owner);
    }
    let command = Modifiers {
        command: true,
        meta: true,
        ..Default::default()
    };
    h.key_with(Key::Char('k'), command);
    let shift = Modifiers {
        shift: true,
        ..command
    };
    h.key_with(Key::Char('p'), shift);
    let pressed = values::<ShortcutPressed>(&h.messages());
    assert_eq!(
        pressed,
        [
            ShortcutPressed(Shortcut::command('k')),
            ShortcutPressed(Shortcut::command('p').with_shift())
        ]
    );

    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    assert_eq!(h.tree.overlays().last(), Some(id));
    assert_eq!(h.tree.focused(), Some(id));
    assert_eq!(palette(&h, id).matches(), [0, 1, 2, 3, 4]);
    assert_eq!(palette(&h, id).highlighted(), Some(0));
    let rect = h.rect(id);
    assert_eq!(rect.y, 72.0, "hangs near the top");
    assert_eq!(rect.x, (VIEWPORT.width - rect.width) / 2.0, "centered");
}

#[test]
fn a_command_is_found_whichever_sigma_it_is_spelt_with() {
    let mut h = Harness::new();
    let commands = vec![
        PaletteCommand::new("Νέα οδός"),
        PaletteCommand::new("Street").keywords("οδος"),
    ];
    let id = CommandPalette::new(commands).open(&mut h.tree);
    h.prepare();
    h.type_text("ΟΔΌΣ");
    assert_eq!(palette(&h, id).matches(), [0]);
    h.dispatch(Event::KeyDown {
        key: Key::Char('a'),
        modifiers: Modifiers {
            command: true,
            meta: true,
            ..Default::default()
        },
    });
    h.type_text("ΟΔΟΣ");
    assert_eq!(palette(&h, id).matches(), [1]);
}

#[test]
fn typing_filters_by_fuzzy_match_and_return_chooses() {
    let mut h = Harness::new();
    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    let before = h.rect(id).height;

    h.type_text("gos");
    assert_eq!(palette(&h, id).query_text(), "gos");
    // "Go to Sliders" matches at word starts; "Go to Buttons" only loosely.
    assert_eq!(palette(&h, id).matches()[0], 2);
    assert!(!palette(&h, id).matches().contains(&0));
    assert!(
        h.rect(id).height < before,
        "the list shrinks to the matches"
    );

    h.dispatch(Event::KeyDown {
        key: Key::Char('a'),
        modifiers: Modifiers {
            command: true,
            meta: true,
            ..Default::default()
        },
    });
    h.type_text("night");
    assert_eq!(palette(&h, id).matches(), [3]);

    h.type_text("zzz");
    assert!(palette(&h, id).matches().is_empty());
    h.key(Key::Enter);
    assert!(values::<CommandChosen>(&h.messages()).is_empty());

    for _ in 0.."nightzzz".len() {
        h.key(Key::Backspace);
    }
    assert_eq!(palette(&h, id).matches().len(), 5);
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    assert_eq!(palette(&h, id).highlighted(), Some(2));
    h.key(Key::ArrowUp);
    h.key(Key::ArrowUp);
    h.key(Key::ArrowUp);
    assert_eq!(palette(&h, id).highlighted(), Some(4));
    h.key(Key::Enter);
    let messages = h.messages();
    assert_eq!(values::<CommandChosen>(&messages), [CommandChosen(4)]);
    assert!(messages.iter().any(|m| m.source == id));

    h.frame(10.0);
    h.frame(11.0);
    assert!(!h.tree.contains(id));
    assert_eq!(h.tree.overlays().count(), 0);
}

#[test]
fn clicking_a_row_chooses_it_and_escape_or_an_outside_click_closes() {
    let mut h = Harness::new();
    let field = h.add(noa_gpui_core::widgets::TextField::new("", 100.0));
    h.tree.set_focus(Some(field));
    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    // The second row: field (52) + separator (1) + padding (8) + one row (40) + half.
    h.dispatch(Event::PointerMove {
        pos: h.at(id, 100.0, 52.0 + 1.0 + 8.0 + 60.0),
    });
    assert_eq!(palette(&h, id).highlighted(), Some(1));
    h.click(h.at(id, 100.0, 52.0 + 1.0 + 8.0 + 60.0));
    assert_eq!(values::<CommandChosen>(&h.messages()), [CommandChosen(1)]);
    h.frame(10.0);
    h.frame(11.0);
    assert!(!h.tree.contains(id));
    assert_eq!(h.tree.focused(), Some(field), "focus goes back");

    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    h.key(Key::Escape);
    h.frame(20.0);
    h.frame(21.0);
    assert!(!h.tree.contains(id));
    assert!(values::<CommandChosen>(&h.messages()).is_empty());

    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    h.click(Point::new(5.0, VIEWPORT.height - 5.0));
    assert!(!h.tree.contains(id));
    let messages = h.messages();
    assert!(values::<CommandChosen>(&messages).is_empty());
    assert!(values::<noa_gpui_core::OverlayDismissed>(&messages).len() == 1);
    assert_eq!(h.tree.focused(), Some(field), "the press went no further");

    h.tree.add_shortcut(Shortcut::command('k'), field);
    CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    h.key_with(
        Key::Char('k'),
        Modifiers {
            command: true,
            meta: true,
            ..Default::default()
        },
    );
    assert!(values::<ShortcutPressed>(&h.messages()).is_empty());
}

#[test]
fn the_palette_draws_shortcuts_as_keycaps_and_marks_matches() {
    let mut h = Harness::new();
    let id = CommandPalette::new(commands()).open(&mut h.tree);
    h.prepare();
    let quads_in = |h: &Harness, area: Rect| {
        h.tree
            .display_list()
            .commands()
            .iter()
            .filter(|c| matches!(c, DrawCommand::Quad { rect, .. } if area.contains(Point::new(rect.x, rect.y))))
            .count()
    };
    let first_row = {
        let r = h.rect(id);
        Rect::new(r.x + 8.0, r.y + 61.0, r.width - 16.0, 40.0)
    };
    // "Toggle Sidebar" has ⌥⌘S: three keycaps of two quads each, plus the highlight.
    assert!(quads_in(&h, first_row) >= 7);
    let plain = quads_in(&h, first_row);
    h.type_text("tog");
    assert_eq!(quads_in(&h, first_row), plain + 1);
}

const DEEP: [&str; 7] = [
    "Home",
    "Projects",
    "noa-gpui",
    "crates",
    "noa-gpui-core",
    "widgets",
    "path_control.rs",
];

#[test]
fn breadcrumbs_take_icons_and_slashes() {
    let mut h = Harness::new();
    let plain = h.add(PathControl::new(["Home", "Projects"]));
    let crumbs = h.add(
        PathControl::new([
            PathItem::new("Home").icon(icon()),
            PathItem::new("Projects"),
        ])
        .separator(PathSeparator::Slash),
    );
    assert_eq!(
        h.tree.get::<PathControl>(crumbs).unwrap().items()[0].title(),
        "Home"
    );
    assert!(
        h.rect(crumbs).width > h.rect(plain).width,
        "room for the icon"
    );
    let icons = h
        .tree
        .display_list()
        .commands()
        .iter()
        .filter(|c| matches!(c, DrawCommand::Icon { .. }))
        .count();
    assert_eq!(icons, 1);
    h.click(h.at(crumbs, 10.0, 12.0));
    assert_eq!(
        values::<PathItemClicked>(&h.messages()),
        [PathItemClicked(0)]
    );
}

#[test]
fn a_long_path_collapses_its_middle_into_a_menu() {
    let mut h = Harness::new();
    let wide = h.add(PathControl::new(DEEP));
    assert_eq!(h.tree.get::<PathControl>(wide).unwrap().collapsed(), 0..0);
    let full = h.rect(wide).width;

    let path = h.add(PathControl::new(DEEP).width(full * 0.6));
    let collapsed = h.tree.get::<PathControl>(path).unwrap().collapsed();
    assert_eq!(collapsed.start, 1, "the first component stays");
    assert!(collapsed.end < DEEP.len(), "the last component stays");
    assert!(collapsed.len() >= 2);

    let first = h
        .tree
        .accessibility_update(1.0)
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == noa_gpui_core::accesskit::Role::Button)
        .find_map(|(_, n)| n.bounds())
        .expect("the … is a button");
    let more = Point::new(first.x0 as f32 + 4.0, (first.y0 + first.y1) as f32 / 2.0);
    h.click(more);
    let menu = h
        .tree
        .overlays()
        .last()
        .expect("a menu of the collapsed part");
    let labels: Vec<String> = h
        .tree
        .get::<Menu>(menu)
        .unwrap()
        .items()
        .iter()
        .map(|i| i.label().to_owned())
        .collect();
    assert_eq!(labels, DEEP[collapsed.clone()]);
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.key(Key::Enter);
    assert_eq!(
        values::<PathItemClicked>(&h.messages()),
        [PathItemClicked(collapsed.start + 1)]
    );

    h.tree
        .update::<PathControl, _>(path, |p, cx| p.set_items(cx, DEEP[..3].iter().copied()));
    h.prepare();
    assert_eq!(h.tree.get::<PathControl>(path).unwrap().collapsed(), 0..0);
}

#[test]
fn a_path_is_never_wider_than_its_column() {
    let mut h = Harness::new();
    let column = h.add(Container::new(Style {
        flex_direction: FlexDirection::Column,
        size: LayoutSize {
            width: length(300.0),
            height: length(60.0),
        },
        ..Default::default()
    }));
    let path = h.add_to(column, PathControl::new(DEEP));
    assert!(h.rect(path).width <= 300.0);
    assert!(
        !h.tree
            .get::<PathControl>(path)
            .unwrap()
            .collapsed()
            .is_empty()
    );
}

#[test]
fn a_path_shrinks_with_its_container() {
    let mut h = Harness::new();
    let narrow = h.add(Harness::sized(300.0, 30.0));
    let path = h.add_to(narrow, PathControl::new(DEEP));
    assert!(h.rect(path).width <= 300.0);
    assert!(
        !h.tree
            .get::<PathControl>(path)
            .unwrap()
            .collapsed()
            .is_empty()
    );
    h.tree.set_focus(Some(path));
    h.key(Key::Home);
    for _ in 0..DEEP.len() {
        h.key(Key::ArrowLeft);
    }
    h.key(Key::Space);
    assert_eq!(
        values::<PathItemClicked>(&h.messages()),
        [PathItemClicked(0)]
    );
    h.key(Key::ArrowRight);
    h.key(Key::Space);
    assert!(h.tree.overlays().last().is_some(), "… opened its menu");
}

fn page(h: &mut Harness) -> (WidgetId, WidgetId, Vec<WidgetId>) {
    let scroll = h.add(ScrollView::new(Style {
        flex_direction: FlexDirection::Column,
        size: LayoutSize {
            width: length(400.0),
            height: length(300.0),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }));
    let sections: Vec<WidgetId> = (0..5)
        .map(|_| h.add_to(scroll, Harness::sized(400.0, 300.0)))
        .collect();
    let mut nav = AnchorNav::new(scroll).heading("GUIDE");
    for (i, &s) in sections.iter().enumerate() {
        nav = nav.anchor(format!("Section {i}"), s);
    }
    let nav = h.add(nav);
    (scroll, nav, sections)
}

fn active(h: &Harness, nav: WidgetId) -> Option<usize> {
    h.tree.get::<AnchorNav>(nav).unwrap().active()
}

fn scroll_by(h: &mut Harness, scroll: WidgetId, dy: f32) {
    let pos = h.at(scroll, 10.0, 10.0);
    h.dispatch(Event::Wheel {
        pos,
        delta: Point::new(0.0, -dy),
        glide: false,
    });
}

#[test]
fn the_anchor_nav_follows_the_scroll_position() {
    let mut h = Harness::new();
    let (scroll, nav, _) = page(&mut h);
    assert_eq!(active(&h, nav), Some(0));
    assert!(!AnchorNav::sync(&mut h.tree, nav), "nothing scrolled yet");

    // A section counts once its top passes a third of the way down the viewport.
    scroll_by(&mut h, scroll, 150.0);
    assert_eq!(h.tree.get::<ScrollView>(scroll).unwrap().offset(), 150.0);
    assert!(
        !AnchorNav::sync(&mut h.tree, nav),
        "section 1 is at 150, below 100"
    );
    assert_eq!(active(&h, nav), Some(0));
    scroll_by(&mut h, scroll, 100.0);
    assert!(AnchorNav::sync(&mut h.tree, nav));
    assert_eq!(active(&h, nav), Some(1));
    scroll_by(&mut h, scroll, 610.0);
    AnchorNav::sync(&mut h.tree, nav);
    assert_eq!(active(&h, nav), Some(3));
    assert!(!AnchorNav::sync(&mut h.tree, nav));
}

#[test]
fn a_long_anchor_nav_keeps_the_highlighted_anchor_in_its_sidebar_view() {
    let mut h = Harness::new();
    let row = h.add(Container::new(Style {
        flex_direction: FlexDirection::Row,
        ..Default::default()
    }));
    let sidebar = h.add_to(
        row,
        ScrollView::new(Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: length(160.0),
                height: length(120.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }),
    );
    let scroll = h.add_to(
        row,
        ScrollView::new(Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: length(400.0),
                height: length(300.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }),
    );
    let sections: Vec<WidgetId> = (0..12)
        .map(|_| h.add_to(scroll, Harness::sized(400.0, 300.0)))
        .collect();
    let mut nav = AnchorNav::new(scroll);
    for (i, &s) in sections.iter().enumerate() {
        if i % 4 == 0 {
            nav = nav.heading(format!("GROUP {}", i / 4));
        }
        nav = nav.anchor(format!("Section {i}"), s);
    }
    let nav = h.add_to(sidebar, nav);
    let sidebar_offset = |h: &Harness| h.tree.get::<ScrollView>(sidebar).unwrap().offset();
    let highlighted_row = |h: &Harness| {
        let accessibility = h.tree.accessibility_update(1.0);
        let bounds = accessibility
            .nodes
            .iter()
            .find(|(_, n)| n.is_selected() == Some(true))
            .and_then(|(_, n)| n.bounds())
            .unwrap();
        (bounds.y0 as f32, bounds.y1 as f32)
    };
    assert_eq!(sidebar_offset(&h), 0.0);

    // Reading far down the page: the sidebar scrolls to show the highlighted anchor.
    scroll_by(&mut h, scroll, 2950.0);
    assert!(AnchorNav::sync(&mut h.tree, nav));
    h.prepare();
    assert_eq!(active(&h, nav), Some(10));
    let offset = sidebar_offset(&h);
    assert!(offset > 0.0, "the sidebar did not follow");
    // In window coordinates.
    let (top, bottom) = highlighted_row(&h);
    let view = h.rect(sidebar);
    assert!(
        top >= view.y && bottom <= view.bottom(),
        "the highlighted row ({top}..{bottom}) is outside the sidebar ({view:?})"
    );

    // Choosing an anchor (from a menu or a palette) reveals it the same way.
    AnchorNav::scroll_to(&mut h.tree, nav, 0);
    h.prepare();
    assert_eq!(active(&h, nav), Some(0));
    assert_eq!(sidebar_offset(&h), 0.0, "back at the top, with its heading");
}

/// The drawn text runs inside `area`, as (text, x, right edge).
fn texts_in(h: &Harness, area: Rect) -> Vec<(String, f32, f32)> {
    h.tree
        .display_list()
        .commands()
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Text { rect, layout, .. } if area.contains(Point::new(rect.x, rect.y)) => {
                let line = h.text.layouts().buffer(*layout).lines[0].text().to_owned();
                Some((line, rect.x, rect.right()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_long_anchor_title_ends_in_an_ellipsis_and_shows_whole_in_a_tooltip() {
    let mut h = Harness::new();
    let (scroll, _, sections) = page(&mut h);
    let column = h.add(Harness::sized(150.0, 200.0));
    let long = "Empty state and status bar";
    let nav = h.add_to(
        column,
        AnchorNav::new(scroll)
            .anchor("Toast", sections[0])
            .anchor(long, sections[1]),
    );
    let area = h.tree.window_rect(nav).unwrap();
    let room = area.right() - 12.0;
    for active in [0, 1] {
        h.tree
            .update::<AnchorNav, _>(nav, |n, cx| n.set_active(cx, Some(active)));
        h.prepare();
        let texts = texts_in(&h, area);
        assert!(texts.iter().any(|(t, ..)| t == "Toast"), "{texts:?}");
        let (cut, _, right) = texts
            .iter()
            .find(|(t, ..)| t.starts_with("Empty"))
            .expect("the long title");
        assert!(
            cut.ends_with('\u{2026}') && cut.len() < long.len(),
            "{cut:?}"
        );
        assert!(*right <= room + 0.5, "fits its row: {right} > {room}");
    }
    // Over every row: only the cut title has a tooltip, and it is the whole title.
    let this = h.tree.get::<AnchorNav>(nav).unwrap();
    let mut tips: Vec<String> = (0..area.height as i32)
        .filter_map(|y| this.tooltip(Point::new(20.0, y as f32)))
        .collect();
    tips.dedup();
    assert_eq!(tips, [long]);
    let names: Vec<String> = h
        .tree
        .accessibility_update(1.0)
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == noa_gpui_core::accesskit::Role::Link)
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect();
    assert!(names.contains(&long.to_owned()), "{names:?}");
}

#[test]
fn the_navigation_landmark_does_not_take_one_anchors_title_as_its_description() {
    let mut h = Harness::new();
    let (scroll, _, sections) = page(&mut h);
    let column = h.add(Harness::sized(150.0, 100.0));
    let long = "Empty state and status bar";
    let nav = h.add_to(
        column,
        AnchorNav::new(scroll)
            .anchor("Toast", sections[0])
            .anchor(long, sections[1])
            .anchor("Badge", sections[2]),
    );
    h.prepare();
    let area = h.tree.window_rect(nav).unwrap();
    let this = h.tree.get::<AnchorNav>(nav).unwrap();
    let center = Point::new(area.width / 2.0, area.height / 2.0);
    assert_eq!(
        this.tooltip(center).as_deref(),
        Some(long),
        "the cut title is in the middle"
    );
    let update = h.tree.accessibility_update(1.0);
    let landmark = update
        .nodes
        .iter()
        .find(|(id, _)| *id == noa_gpui_core::access_id(nav))
        .unwrap();
    assert_eq!(
        landmark.1.role(),
        noa_gpui_core::accesskit::Role::Navigation
    );
    assert_eq!(landmark.1.description(), None);
}

/// The right edge of each text drawn in `area`, cut by the clips around it.
fn visible_text_rights(h: &Harness, area: Rect) -> Vec<f32> {
    let mut clips: Vec<Rect> = Vec::new();
    let mut rights = Vec::new();
    for c in h.tree.display_list().commands() {
        match c {
            DrawCommand::PushClip { rect } => clips.push(*rect),
            DrawCommand::PopClip => {
                clips.pop();
            }
            DrawCommand::Text { rect, .. } if area.contains(Point::new(rect.x, rect.y)) => {
                rights.push(clips.iter().fold(rect.right(), |r, c| r.min(c.right())));
            }
            _ => {}
        }
    }
    rights
}

#[test]
fn headings_too_long_for_a_narrow_nav_stay_inside_it() {
    let mut h = Harness::new();
    let (scroll, _, sections) = page(&mut h);
    let column = h.add(Harness::sized(20.0, 200.0));
    let nav = h.add_to(
        column,
        AnchorNav::new(scroll)
            .heading("COMPONENTS")
            .anchor("Toast", sections[0]),
    );
    h.prepare();
    let area = h.tree.window_rect(nav).unwrap();
    let rights = visible_text_rights(&h, area);
    assert_eq!(rights.len(), 2, "{rights:?}");
    assert!(
        rights.iter().all(|&r| r <= area.right() + 0.5),
        "{rights:?} past {}",
        area.right()
    );
}

#[test]
fn choosing_an_anchor_scrolls_its_section_to_the_top() {
    let mut h = Harness::new();
    let (scroll, nav, _) = page(&mut h);
    let accessibility = h.tree.accessibility_update(1.0);
    let rows: Vec<_> = accessibility
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == noa_gpui_core::accesskit::Role::Link)
        .filter_map(|(_, n)| n.bounds())
        .collect();
    assert_eq!(rows.len(), 5);
    let third = rows[2];
    h.click(Point::new(
        third.x0 as f32 + 20.0,
        (third.y0 + third.y1) as f32 / 2.0,
    ));
    let chosen = values::<AnchorSelected>(&h.messages());
    assert_eq!(chosen, [AnchorSelected(2)]);

    AnchorNav::scroll_to(&mut h.tree, nav, chosen[0].0);
    h.prepare();
    assert_eq!(h.tree.get::<ScrollView>(scroll).unwrap().offset(), 600.0);
    assert_eq!(active(&h, nav), Some(2));
    assert!(!AnchorNav::sync(&mut h.tree, nav), "already in sync");

    h.tree.set_focus(Some(nav));
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.key(Key::Enter);
    assert_eq!(values::<AnchorSelected>(&h.messages()), [AnchorSelected(4)]);
}

#[test]
fn an_arrow_with_command_control_or_alt_held_passes_the_nav_by() {
    let mut h = Harness::new();
    let (scroll, nav, _) = page(&mut h);
    AnchorNav::scroll_to(&mut h.tree, nav, 2);
    h.prepare();
    h.tree.set_focus(Some(nav));
    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    let control = Modifiers {
        ctrl: true,
        ..Modifiers::on_apple()
    };
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    for key in [Key::ArrowUp, Key::ArrowDown] {
        let plain = Shortcut::key(key);
        let with_command = Shortcut {
            command: true,
            ..plain
        };
        for (shortcut, modifiers) in [
            (with_command, command),
            (plain.with_ctrl(), control),
            (plain.with_alt(), alt),
        ] {
            h.tree.add_shortcut(shortcut, scroll);
            h.key_with(key, modifiers);
            assert_eq!(
                values::<ShortcutPressed>(&h.messages()),
                [ShortcutPressed(shortcut)]
            );
            h.key(Key::Enter);
            assert_eq!(
                values::<AnchorSelected>(&h.messages()),
                [AnchorSelected(2)],
                "{shortcut:?} moved the cursor"
            );
        }
    }
    h.key(Key::ArrowUp);
    h.key(Key::Enter);
    assert_eq!(values::<AnchorSelected>(&h.messages()), [AnchorSelected(1)]);
}

#[test]
fn going_to_an_anchor_leaves_a_control_of_the_page_and_tab_goes_on_from_the_section() {
    use noa_gpui_core::widgets::Button;
    let mut h = Harness::new();
    let (scroll, nav, sections) = page(&mut h);
    let above = h.add_to(sections[0], Button::new("Above"));
    let there = h.add_to(sections[3], Button::new("There"));
    h.prepare();

    h.tree.set_focus(Some(above));
    AnchorNav::scroll_to(&mut h.tree, nav, 3);
    h.prepare();
    assert_eq!(
        h.tree.focused(),
        None,
        "the control left behind kept the focus"
    );
    assert_eq!(h.tree.get::<ScrollView>(scroll).unwrap().offset(), 900.0);
    h.key(Key::Tab);
    h.prepare();
    assert_eq!(h.tree.focused(), Some(there));
    assert_eq!(
        h.tree.get::<ScrollView>(scroll).unwrap().offset(),
        900.0,
        "Tab scrolled the page away from the section"
    );

    h.tree.set_focus(Some(nav));
    AnchorNav::scroll_to(&mut h.tree, nav, 3);
    assert_eq!(
        h.tree.focused(),
        Some(nav),
        "the nav the reader is using lost the focus"
    );
    h.key(Key::Tab);
    assert_eq!(h.tree.focused(), Some(there));
}

struct FocusablePane;

impl Widget for FocusablePane {
    fn style(&self) -> Style {
        Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: length(400.0),
                height: length(120.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn paint(&mut self, _cx: &mut noa_gpui_core::PaintCx) {}

    fn focusable(&self) -> bool {
        true
    }
}

#[test]
fn going_to_an_anchor_leaves_the_focus_on_a_nav_inside_the_page_it_scrolls() {
    use noa_gpui_core::widgets::Button;
    let mut h = Harness::new();
    let scroll = h.add(ScrollView::new(Style {
        flex_direction: FlexDirection::Column,
        size: LayoutSize {
            width: length(400.0),
            height: length(300.0),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }));
    let contents = h.add_to(scroll, FocusablePane);
    let sections: Vec<WidgetId> = (0..4)
        .map(|_| h.add_to(scroll, Harness::sized(400.0, 300.0)))
        .collect();
    let mut nav = AnchorNav::new(scroll);
    for (i, &s) in sections.iter().enumerate() {
        nav = nav.anchor(format!("Section {i}"), s);
    }
    let nav = h.add_to(contents, nav);
    let there = h.add_to(sections[2], Button::new("There"));
    h.prepare();

    h.tree.set_focus(Some(nav));
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.key(Key::Enter);
    let chosen = values::<AnchorSelected>(&h.messages());
    assert_eq!(chosen, [AnchorSelected(2)]);
    AnchorNav::scroll_to(&mut h.tree, nav, 2);
    h.prepare();
    assert_eq!(
        h.tree.focused(),
        Some(nav),
        "the nav the reader chose the anchor in lost the focus"
    );
    h.key(Key::Tab);
    assert_eq!(h.tree.focused(), Some(there));

    h.tree.set_focus(Some(contents));
    AnchorNav::scroll_to(&mut h.tree, nav, 1);
    assert_eq!(
        h.tree.focused(),
        Some(contents),
        "the pane that holds the nav lost the focus"
    );
}

#[test]
fn an_overlay_open_while_going_to_an_anchor_returns_the_focus_only_outside_the_page() {
    use noa_gpui_core::widgets::Button;
    use noa_gpui_core::{OverlayOptions, Placement};
    let mut h = Harness::new();
    let (_, nav, sections) = page(&mut h);
    let above = h.add_to(sections[0], Button::new("Above"));
    let there = h.add_to(sections[3], Button::new("There"));
    let beside = h.add(Button::new("Beside the page"));
    h.prepare();

    for (had_the_focus, gets_it_back) in [(above, None), (beside, Some(beside))] {
        h.tree.set_focus(Some(had_the_focus));
        let overlay = h.tree.open_overlay(
            Harness::sized(200.0, 100.0),
            Placement::Sheet { top: 10.0 },
            OverlayOptions::MENU,
        );
        let inside = h.tree.insert(Some(overlay), Button::new("Go"));
        h.tree.set_focus(Some(inside));
        AnchorNav::scroll_to(&mut h.tree, nav, 3);
        h.tree.close_overlay(overlay, &mut h.text);
        assert_eq!(h.tree.focused(), gets_it_back);
        h.key(Key::Tab);
        assert_eq!(
            h.tree.focused(),
            Some(there),
            "Tab did not go on from the section"
        );
    }
}

#[test]
fn a_scroll_margin_keeps_space_above_the_section() {
    let mut h = Harness::new();
    let scroll = h.add(ScrollView::new(Style {
        flex_direction: FlexDirection::Column,
        padding: noa_gpui_core::style::Rect::length(20.0),
        size: LayoutSize {
            width: length(400.0),
            height: length(300.0),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }));
    let a = h.add_to(scroll, Harness::sized(300.0, 400.0));
    let b = h.add_to(scroll, Harness::sized(300.0, 400.0));
    let _ = h.add_to(scroll, Harness::sized(300.0, 400.0));
    let nav = h.add(
        AnchorNav::new(scroll)
            .anchor("A", a)
            .anchor("B", b)
            .scroll_margin(20.0),
    );
    AnchorNav::scroll_to(&mut h.tree, nav, 1);
    h.prepare();
    assert_eq!(h.rect(b).y - h.rect(scroll).y, 20.0);
}

fn rail_split(h: &mut Harness) -> (WidgetId, WidgetId, WidgetId) {
    let frame = h.add(Harness::sized(700.0, 300.0));
    let split = h.add_to(
        frame,
        SplitView::horizontal()
            .pane(SplitPane::fixed(220.0).min(160.0).rail(OUTLINE_RAIL_WIDTH))
            .pane(SplitPane::flexible().min(200.0)),
    );
    let sidebar = h.add_to(
        split,
        OutlineView::new(vec![OutlineItem::new("Library").children([
            OutlineItem::new("Photos").icon(icon()).badge("12"),
            OutlineItem::new("Albums").icon(icon()),
        ])])
        .sidebar()
        .height(300.0),
    );
    let content = h.add_to(split, Container::new(Style::default()).clip(true));
    (split, sidebar, content)
}

#[test]
fn a_rail_pane_narrows_to_its_rail_with_an_animation() {
    let mut h = Harness::new();
    let (split, sidebar, content) = rail_split(&mut h);
    assert_eq!(h.rect(sidebar).width, 220.0);
    h.tree.set_now(1.0);
    h.tree
        .update::<SplitView, _>(split, |s, cx| s.set_collapsed(cx, 0, true));
    h.prepare();
    assert!(h.tree.get::<SplitView>(split).unwrap().is_animating());

    h.frame(1.0 + RAIL_DURATION / 2.0);
    let midway = h.rect(sidebar).width;
    assert!(midway < 220.0 && midway > OUTLINE_RAIL_WIDTH, "{midway}");
    assert!(values::<PanesChanged>(&h.messages()).is_empty());

    h.frame(1.0 + RAIL_DURATION + 0.01);
    assert!(!h.tree.get::<SplitView>(split).unwrap().is_animating());
    assert_eq!(h.rect(sidebar).width, OUTLINE_RAIL_WIDTH);
    assert!(!h.tree.is_hidden(sidebar), "a rail is not hidden");
    assert_eq!(h.rect(content).x, h.rect(sidebar).right() + DIVIDER);
    assert_eq!(
        values::<PanesChanged>(&h.messages()),
        [PanesChanged(vec![
            OUTLINE_RAIL_WIDTH,
            700.0 - OUTLINE_RAIL_WIDTH - DIVIDER
        ])]
    );
    assert!(h.tree.get::<SplitView>(split).unwrap().is_collapsed(0));

    let divider = Point::new(h.rect(sidebar).right() + DIVIDER / 2.0, 100.0);
    let button = PointerButton::Primary;
    h.dispatch(Event::PointerDown {
        pos: divider,
        button,
    });
    h.dispatch(Event::PointerMove {
        pos: Point::new(divider.x + 80.0, 100.0),
    });
    h.dispatch(Event::PointerUp {
        pos: Point::new(divider.x + 80.0, 100.0),
        button,
    });
    assert_eq!(h.rect(sidebar).width, OUTLINE_RAIL_WIDTH);
    h.tree.set_now(5.0);
    h.click(divider);
    h.tree.set_now(5.1);
    h.click(divider);
    h.frame(5.1 + RAIL_DURATION + 0.01);
    assert_eq!(h.rect(sidebar).width, 220.0);
    assert!(!h.tree.get::<SplitView>(split).unwrap().is_collapsed(0));
}

#[test]
fn with_reduced_motion_a_rail_pane_narrows_on_the_next_frame() {
    let mut h = Harness::new();
    h.tree.set_reduce_motion(true);
    let (split, sidebar, _) = rail_split(&mut h);
    h.tree.set_now(1.0);
    h.tree
        .update::<SplitView, _>(split, |s, cx| s.set_collapsed(cx, 0, true));
    h.prepare();
    h.frame(1.0 + 1.0 / 60.0);
    assert!(!h.tree.get::<SplitView>(split).unwrap().is_animating());
    assert_eq!(h.rect(sidebar).width, OUTLINE_RAIL_WIDTH);
    assert_eq!(
        values::<PanesChanged>(&h.messages()),
        [PanesChanged(vec![
            OUTLINE_RAIL_WIDTH,
            700.0 - OUTLINE_RAIL_WIDTH - DIVIDER
        ])],
        "reported as for the animated change"
    );
}

#[test]
fn a_sidebar_at_rail_width_shows_only_its_icons() {
    let mut h = Harness::new();
    let (split, sidebar, _) = rail_split(&mut h);
    fn outline(h: &Harness, id: WidgetId) -> &OutlineView {
        h.tree.get::<OutlineView>(id).unwrap()
    }
    assert_eq!(outline(&h, sidebar).title_fade(), 1.0);
    let wide_text = h.text_commands();
    assert!(
        outline(&h, sidebar)
            .tooltip(Point::new(20.0, 42.0))
            .is_none()
    );

    h.tree.update::<SplitView, _>(split, |s, cx| {
        s.set_collapsed(cx, 0, true);
    });
    h.frame(100.0);
    assert_eq!(h.rect(sidebar).width, OUTLINE_RAIL_WIDTH);
    assert_eq!(outline(&h, sidebar).title_fade(), 0.0);
    // Heading, two titles and a badge are no longer drawn; the icons still are.
    assert_eq!(h.text_commands(), wide_text - 4);
    let icons = h
        .tree
        .display_list()
        .commands()
        .iter()
        .filter(|c| matches!(c, DrawCommand::Icon { .. }))
        .count();
    assert_eq!(icons, 2);
    // The pointer gets a row's title instead (row 1: "Photos").
    assert_eq!(
        outline(&h, sidebar)
            .tooltip(Point::new(20.0, 42.0))
            .as_deref(),
        Some("Photos")
    );
    assert_eq!(
        outline(&h, sidebar).tooltip(Point::new(20.0, 14.0)),
        None,
        "heading"
    );
}

#[test]
fn commands_chosen_lately_come_first_until_something_is_typed() {
    let mut recent = RecentCommands::new(3);
    for title in commands().iter().map(|c| c.title().to_owned()) {
        recent.note(title);
    }
    // Five noted, three kept: the last three chosen, latest first.
    let titles: Vec<String> = commands()[2..]
        .iter()
        .rev()
        .map(|c| c.title().to_owned())
        .collect();
    assert_eq!(recent.titles(), titles);
    recent.note(commands()[3].title());
    assert_eq!(recent.titles()[0], commands()[3].title());
    assert_eq!(recent.titles().len(), 3);
    let saved = RecentCommands::from_text(&recent.to_text(), 3);
    assert_eq!(saved, recent);

    let mut h = Harness::new();
    let id = CommandPalette::new(commands())
        .recent(&recent)
        .open(&mut h.tree);
    h.prepare();
    // 3, 4, 2 first, then the rest in their order; the latest is highlighted.
    assert_eq!(palette(&h, id).matches(), [3, 4, 2, 0, 1]);
    assert_eq!(palette(&h, id).highlighted(), Some(3));
    h.type_text("gos");
    assert_eq!(palette(&h, id).matches()[0], 2);
    let id = CommandPalette::new(commands())
        .recent(&RecentCommands::from_text("No such command", 3))
        .open(&mut h.tree);
    h.prepare();
    assert_eq!(palette(&h, id).matches(), [0, 1, 2, 3, 4]);
}

#[test]
fn a_command_without_a_title_does_not_pass_the_one_chosen_lately() {
    let mut recent = RecentCommands::new(1);
    recent.note("Open");
    for title in ["", " "] {
        for typed in ["", " "] {
            let commands = vec![
                PaletteCommand::new("Open"),
                PaletteCommand::new(title).detail("Other"),
            ];
            let mut h = Harness::new();
            let id = CommandPalette::new(commands)
                .recent(&recent)
                .open(&mut h.tree);
            h.prepare();
            h.type_text(typed);
            assert_eq!(
                palette(&h, id).matches(),
                [0, 1],
                "title {title:?}, typed {typed:?}"
            );
            h.key(Key::Enter);
            assert_eq!(values::<CommandChosen>(&h.messages()), [CommandChosen(0)]);
        }
    }
}

#[test]
fn a_command_chosen_lately_is_told_apart_from_one_with_the_same_title() {
    let commands = || {
        vec![
            PaletteCommand::new("Close").detail("File"),
            PaletteCommand::new("Close").detail("Window"),
            PaletteCommand::new("Minimize").detail("Window"),
        ]
    };
    let mut recent = RecentCommands::default();
    recent.note_command(&commands()[1]);
    recent.note_command(&commands()[0]);
    recent.note_command(&commands()[1]);
    assert_eq!(recent.titles(), ["Close", "Close"]);
    let saved = RecentCommands::from_text(&recent.to_text(), 8);
    assert_eq!(saved, recent);

    let mut h = Harness::new();
    let id = CommandPalette::new(commands())
        .recent(&saved)
        .open(&mut h.tree);
    h.prepare();
    // The one chosen last (Window's) is first and highlighted: Enter runs it.
    assert_eq!(palette(&h, id).matches(), [1, 0, 2]);
    assert_eq!(palette(&h, id).highlighted(), Some(1));
    h.key(Key::Enter);
    assert_eq!(values::<CommandChosen>(&h.messages()), [CommandChosen(1)]);

    // A title noted alone (as `note` and older saved lists do) is the first command
    // with that title.
    let id = CommandPalette::new(commands())
        .recent(&RecentCommands::from_text("Close", 8))
        .open(&mut h.tree);
    h.prepare();
    assert_eq!(palette(&h, id).matches(), [0, 1, 2]);

    let commands = || {
        vec![
            PaletteCommand::new("Close").detail("File"),
            PaletteCommand::new("Close"),
        ]
    };
    let mut recent = RecentCommands::default();
    recent.note_command(&commands()[1]);
    let saved = RecentCommands::from_text(&recent.to_text(), 8);
    assert_eq!(saved, recent);
    let id = CommandPalette::new(commands())
        .recent(&saved)
        .open(&mut h.tree);
    h.prepare();
    assert_eq!(palette(&h, id).highlighted(), Some(1));
}

#[test]
fn an_anchor_nav_without_anchors_lays_out_with_nothing_highlighted() {
    let mut h = Harness::new();
    let scroll = h.add(ScrollView::new(Style::default()));
    let nav = h.add(AnchorNav::new(scroll).heading("GUIDE"));
    h.prepare();
    assert_eq!(h.tree.get::<AnchorNav>(nav).unwrap().active(), None);
    assert!(!AnchorNav::sync(&mut h.tree, nav), "nothing to highlight");
    h.key(Key::ArrowDown);
}

#[test]
fn the_exact_title_comes_first() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Disclosure group"),
        PaletteCommand::new("Disclosure"),
        PaletteCommand::new("Tree map view"),
        PaletteCommand::new("Tree map"),
    ])
    .open(&mut h.tree);
    h.prepare();
    for (query, order) in [
        ("Disclosure", [1, 0]),
        ("disclosure", [1, 0]),
        ("treemap", [3, 2]),
        (" tree map ", [3, 2]),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches(), order, "{query:?}");
    }
    retype(&mut h, "Disclosure");
    h.key(Key::Enter);
    assert_eq!(values::<CommandChosen>(&h.messages()), [CommandChosen(1)]);
}

#[test]
fn a_long_keyword_is_not_found_by_scattered_letters() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Path control").keywords("PathItemClicked"),
        PaletteCommand::new("Shortcut recorder").keywords("keybinding"),
        PaletteCommand::new("Theme"),
        PaletteCommand::new("The Editor Menu"),
    ])
    .open(&mut h.tree);
    h.prepare();
    h.type_text("theme");
    assert_eq!(
        palette(&h, id).matches(),
        [2, 3],
        "titles match letters apart"
    );
    retype(&mut h, "itemcl");
    assert_eq!(palette(&h, id).matches(), [0], "side by side");
    retype(&mut h, "kbd");
    assert_eq!(palette(&h, id).matches(), [1], "short for a short keyword");
}

#[test]
fn a_long_keyword_is_found_by_any_letters_it_holds_side_by_side() {
    let mut h = Harness::new();
    let id = CommandPalette::new(vec![
        PaletteCommand::new("Path control").keywords("PathItemClicked"),
    ])
    .open(&mut h.tree);
    h.prepare();
    for (query, found) in [
        ("ic", true),
        ("ick", true),
        ("item cl", true),
        ("ed", true),
        ("theme", false),
        ("pic", false),
    ] {
        retype(&mut h, query);
        assert_eq!(palette(&h, id).matches().len(), found as usize, "{query}");
    }
}

const LONG_TITLE: &str = "Empty state and status bar";
const LONGER_TITLE: &str = "Empty state, status bar, toolbar and every other bar of a window";

fn wrapping_nav(h: &mut Harness) -> WidgetId {
    let (scroll, _, sections) = page(h);
    let column = h.add(Harness::sized(150.0, 300.0));
    h.add_to(
        column,
        AnchorNav::new(scroll)
            .wrap_titles(true)
            .anchor("Toast", sections[0])
            .anchor(LONG_TITLE, sections[1])
            .anchor(LONGER_TITLE, sections[2])
            .anchor("Badge", sections[3]),
    )
}

fn highlight(h: &mut Harness, nav: WidgetId, index: Option<usize>) {
    h.tree
        .update::<AnchorNav, _>(nav, |n, cx| n.set_active(cx, index));
    h.prepare();
}

fn anchor_rows(h: &Harness) -> Vec<(f64, f64)> {
    (h.tree.accessibility_update(1.0).nodes.iter())
        .filter(|(_, n)| n.role() == noa_gpui_core::accesskit::Role::Link)
        .filter_map(|(_, n)| n.bounds())
        .map(|b| (b.y0, b.y1))
        .collect()
}

#[test]
fn a_long_title_wraps_whole_when_asked() {
    let mut h = Harness::new();
    let nav = wrapping_nav(&mut h);
    let area = h.rect(nav);
    for active in [0, 1, 2] {
        highlight(&mut h, nav, Some(active));
        let texts: Vec<(String, Rect, usize, u16)> = (h.tree.display_list().commands().iter())
            .filter_map(|c| match c {
                DrawCommand::Text { rect, layout, .. }
                    if area.contains(Point::new(rect.x, rect.y)) =>
                {
                    let buffer = h.text.layouts().buffer(*layout);
                    let text = buffer.lines[0].text().to_owned();
                    let weight = buffer.lines[0].attrs_list().defaults().weight.0;
                    Some((text, *rect, buffer.layout_runs().count(), weight))
                }
                _ => None,
            })
            .collect();
        let lines: Vec<usize> = texts.iter().map(|&(_, _, lines, _)| lines).collect();
        let bold: Vec<bool> = texts.iter().map(|&(.., weight)| weight == 700).collect();
        assert_eq!(bold, [0, 1, 2, 3].map(|i| i == active));
        assert_eq!(lines, [1, 2, 2, 1], "{texts:?}");
        assert_eq!(texts[1].0, LONG_TITLE);
        assert!(
            texts[2].0.ends_with('\u{2026}') && LONGER_TITLE.starts_with(&texts[2].0[..20]),
            "{texts:?}"
        );
        for (text, rect, ..) in &texts {
            assert!(rect.right() <= area.right() - 12.0 + 0.5, "{text:?}");
        }
        for pair in texts.windows(2) {
            assert!(pair[0].1.bottom() <= pair[1].1.y, "{pair:?} overlap");
        }
    }
    let this = h.tree.get::<AnchorNav>(nav).unwrap();
    let mut tips: Vec<String> = (0..area.height as i32)
        .filter_map(|y| this.tooltip(Point::new(20.0, y as f32)))
        .collect();
    tips.dedup();
    assert_eq!(tips, [LONGER_TITLE], "only the cut title has a tooltip");
}

#[test]
fn moving_the_highlight_keeps_wrapped_rows_in_place() {
    let mut h = Harness::new();
    for width in (60..=260).step_by(5) {
        let (scroll, _, sections) = page(&mut h);
        let column = h.add(Harness::sized(width as f32, 300.0));
        let nav = h.add_to(
            column,
            AnchorNav::new(scroll)
                .wrap_titles(true)
                .anchor(LONG_TITLE, sections[0])
                .anchor("Navigation rail", sections[1])
                .anchor("Toast", sections[2]),
        );
        highlight(&mut h, nav, None);
        let (rows, height) = (anchor_rows(&h), h.rect(nav).height);
        for active in 0..3 {
            highlight(&mut h, nav, Some(active));
            assert_eq!(anchor_rows(&h), rows, "{active} highlighted at {width}");
            assert_eq!(h.rect(nav).height, height);
        }
        let root = h.root;
        let children: Vec<WidgetId> = h.tree.children(root).to_vec();
        for child in children {
            h.tree.remove(child, &mut h.text);
        }
    }
}

#[test]
fn nothing_is_highlighted_above_the_first_section_when_asked() {
    let mut h = Harness::new();
    let scroll = h.add(ScrollView::new(Style {
        flex_direction: FlexDirection::Column,
        size: LayoutSize {
            width: length(400.0),
            height: length(300.0),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }));
    h.add_to(scroll, Harness::sized(400.0, 400.0));
    let sections: Vec<WidgetId> = (0..3)
        .map(|_| h.add_to(scroll, Harness::sized(400.0, 300.0)))
        .collect();
    let nav_of = |idle: bool| {
        (sections.iter().enumerate()).fold(
            AnchorNav::new(scroll).idle_above_first(idle),
            |nav, (i, &s)| nav.anchor(format!("Section {i}"), s),
        )
    };
    let (idle, usual) = (h.add(nav_of(true)), h.add(nav_of(false)));
    assert_eq!((active(&h, idle), active(&h, usual)), (None, Some(0)));

    for (dy, expected) in [(250.0, None), (100.0, Some(0)), (-100.0, None)] {
        scroll_by(&mut h, scroll, dy);
        AnchorNav::sync(&mut h.tree, idle);
        AnchorNav::sync(&mut h.tree, usual);
        assert_eq!((active(&h, idle), active(&h, usual)), (expected, Some(0)));
    }
}

#[test]
fn a_component_replaced_while_pressed_or_listed_in_a_menu_is_not_chosen() {
    let mut h = Harness::new();
    let path = h.add(PathControl::new(["Home", "Notes"]));
    let set = |h: &mut Harness, path, items: &[&str]| {
        h.tree
            .update::<PathControl, _>(path, |p, cx| p.set_items(cx, items.iter().copied()));
        h.prepare();
    };
    let press = |h: &mut Harness, down: bool| {
        let (pos, button) = (h.at(path, 10.0, 10.0), PointerButton::Primary);
        h.dispatch(if down {
            Event::PointerDown { pos, button }
        } else {
            Event::PointerUp { pos, button }
        });
    };
    press(&mut h, true);
    set(&mut h, path, &["Trash", "Notes"]);
    press(&mut h, false);
    assert_eq!(values::<PathItemClicked>(&h.messages()), []);
    // The same path given again is still pressed.
    press(&mut h, true);
    set(&mut h, path, &["Trash", "Notes"]);
    press(&mut h, false);
    assert_eq!(
        values::<PathItemClicked>(&h.messages()),
        [PathItemClicked(0)]
    );

    for style in [PathStyle::PopUp, PathStyle::Standard] {
        let mut h = Harness::new();
        let column = h.add(Harness::sized(160.0, 60.0));
        let path = h.add_to(column, PathControl::new(DEEP).style(style));
        h.tree.set_focus(Some(path));
        if style == PathStyle::Standard {
            assert!(
                !h.tree
                    .get::<PathControl>(path)
                    .unwrap()
                    .collapsed()
                    .is_empty()
            );
            h.key(Key::ArrowLeft);
        }
        h.key(Key::Space);
        assert_eq!(h.tree.overlays().count(), 1);
        set(&mut h, path, &["Home"]);
        h.key(Key::ArrowDown);
        h.key(Key::Enter);
        assert_eq!(h.tree.overlays().count(), 0);
        assert_eq!(values::<PathItemClicked>(&h.messages()), [], "{style:?}");
        // A menu opened after that chooses again.
        set(&mut h, path, &DEEP);
        h.key(Key::Space);
        if style == PathStyle::PopUp {
            h.key(Key::Enter);
        }
        let last = PathItemClicked(DEEP.len() - 1);
        assert_eq!(
            values::<PathItemClicked>(&h.messages()),
            [last],
            "{style:?}"
        );
    }
}

#[test]
fn a_title_cut_short_is_as_bold_as_one_first_drawn_with_its_highlight() {
    let drawn = |width: f32, highlights: &[usize]| {
        let mut h = Harness::new();
        let (scroll, _, sections) = page(&mut h);
        let column = h.add(Harness::sized(width, 200.0));
        let nav = AnchorNav::new(scroll)
            .anchor("Windows inside a window", sections[0])
            .anchor("Empty state and status bar", sections[1]);
        let nav = h.tree.insert(Some(column), nav);
        for &i in highlights {
            highlight(&mut h, nav, Some(i));
        }
        texts_in(&h, h.rect(nav))
    };
    for width in 60..160 {
        let width = width as f32;
        assert_eq!(drawn(width, &[0, 1]), drawn(width, &[1]), "{width}");
        assert_eq!(drawn(width, &[1, 0]), drawn(width, &[0]), "{width}");
    }
}

#[test]
fn assistive_technology_chooses_the_palette_row_it_clicks() {
    let mut h = Harness::new();
    let commands = (0..12).map(|i| PaletteCommand::new(format!("Go to {i:02}")));
    let id = CommandPalette::new(commands.collect()).open(&mut h.tree);
    h.prepare();
    // Scrolled: the first row shown is the third command.
    for _ in 0..9 {
        h.key(Key::ArrowDown);
    }
    let update = h.tree.accessibility_update(1.0);
    let (node, _) = (update.nodes.iter())
        .find(|(_, n)| n.label() == Some("Go to 04"))
        .expect("in view");
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: *node,
        data: None,
    };
    h.tree.accessibility_action(&request, &mut h.text);
    let messages = h.messages();
    assert_eq!(values::<CommandChosen>(&messages), [CommandChosen(4)]);
    assert_eq!(messages[0].source, id);
}
