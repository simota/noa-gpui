mod controls;
mod data;
mod foundation;
mod icons;
mod inputs;
mod kit;
mod layout;
mod menus;
mod navigation;
#[cfg(feature = "native")]
mod note_window;
mod notices;
mod overview;
mod presentation;
mod status;
mod text;
mod values;

use std::ops::Range;

use noa_gpui_core::style::{
    AlignItems, Dimension, FlexDirection, Rect as LayoutRect, Size as LayoutSize, auto, length,
    percent,
};
use noa_gpui_core::widgets::{
    Alert, AnchorNav, AnchorSelected, Button, ButtonClicked, COMMAND_PALETTE_SHORTCUTS,
    CommandChosen, CommandPalette, Container, Kbd, Label, MenuBar, MenuBarChosen, MenuBarMenu,
    MenuItem, PaletteCommand, RecentCommands, ScrollView, Separator, Sheet, SheetClosed,
    menu_commands, menu_item,
};
use noa_gpui_core::{
    Appearance, Edge, Event, Key, Length, Message, Role, Shortcut, ShortcutPressed, Style,
    StylePatch, UiTree, WidgetId,
};
use noa_gpui_scene::{Point, Size};
use noa_gpui_text::TextStore;

use crate::assets::Assets;
use crate::bench::{Meter, center_of};
use crate::header::{DemoChosen, DemoScene, Header};
use kit::{
    CARD_GAP, CARD_WIDTH, CardColumns, DIVIDER, FoldingGuide, GuideColumns, GuideEntry,
    HeaderButton, HeaderButtonClicked, HeaderButtonKind, Kit, NavItem, NavSelected, NominalWidth,
    fit_card, fold_guide, gap, words_of_action,
};
#[cfg(feature = "native")]
use noa_gpui_platform::{
    AlertRequest, AlertResult, FileDialogRequest, FileDialogResult, WindowRequest,
};
use noa_gpui_platform::{FrameReport, Screen};
use overview::Overview;

const SECTION_GAP: f32 = 40.0;
const CONTENT_PAD: f32 = 32.0;
/// The content's padding in a [`COMPACT`] window, where cards fill the one column.
const COMPACT_PAD: f32 = 16.0;
const SIDEBAR_WIDTH: f32 = 200.0;
const SIDEBAR_PAD: f32 = 12.0;
const BESIDE_THE_OVERVIEW_DIVIDER: f32 = 8.0;
const PAGE_WIDTH: f32 = 1040.0;
const WINDOW_WIDTH_BUILT_FOR: f32 = 1280.0;
/// Below this window width the sidebar gives its room to the content and the sections
/// open in a drawer instead: the sidebar docks only beside two columns of cards, so
/// widening the window never takes a column away.
const NARROW: f32 = SIDEBAR_WIDTH + 2.0 * CONTENT_PAD + 2.0 * CARD_WIDTH + CARD_GAP;
/// Below this width the header leaves out the renderer's status, to keep the title
/// and the search box, and the cards fill the one column there is room for.
const COMPACT: f32 = 560.0;
const SIDEBAR_SHORTCUT: Shortcut = Shortcut::command('s').with_alt();
const TOP_SHORTCUT: Shortcut = Shortcut {
    command: true,
    ..Shortcut::key(Key::ArrowUp)
};

pub struct SectionSpec {
    pub title: &'static str,
    pub lead: &'static str,
    pub guide: &'static [GuideEntry],
    pub build: fn(&mut Kit) -> Box<dyn Demo>,
}

pub trait Demo {
    /// Returns whether the message was this section's.
    fn handle(&mut self, _cx: &mut DemoCx, _message: &Message) -> bool {
        false
    }

    /// `path` is "Menu › Item".
    fn app_menu_chosen(&mut self, _cx: &mut DemoCx, _path: &str) {}

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    /// Called after the catalog has acted on the item.
    fn status_menu_chosen(&mut self, _cx: &mut DemoCx, _label: &str) {}

    /// The event loop was woken (see [`Kit::waker`]): take what arrived in the
    /// background.
    fn woken(&mut self, _cx: &mut DemoCx) {}

    /// Called after every input event, to follow state that changes without a message,
    /// such as a scroll position.
    fn after_input(&mut self, _tree: &mut UiTree) {}

    /// Takes content coming back from a secondary window if it is this section's.
    #[cfg(feature = "native")]
    fn adopt(&mut self, _cx: &mut DemoCx, _detached: &mut Option<noa_gpui_platform::Detached>) {}

    #[cfg(feature = "native")]
    fn file_dialog_finished(&mut self, _cx: &mut DemoCx, _result: &FileDialogResult) {}

    /// How a transfer this section asked for in [`DemoCx::file_transfers`] ended.
    fn file_transfer_finished(
        &mut self,
        _cx: &mut DemoCx,
        _result: &noa_gpui_platform::FileTransferResult,
    ) {
    }

    #[cfg(feature = "native")]
    fn alert_finished(&mut self, _cx: &mut DemoCx, _result: AlertResult) {}
}

#[derive(Debug, Clone)]
pub struct StatusItem {
    pub visible: bool,
    pub count: u32,
    /// Set when the menu must be rebuilt.
    pub changed: bool,
}

impl Demo for () {}

pub struct DemoCx<'a> {
    pub tree: &'a mut UiTree,
    pub text: &'a mut TextStore,
    /// The OS appearance, for the theme section's "System" choice.
    pub system_appearance: Appearance,
    pub follow_system: &'a mut bool,
    #[cfg(feature = "native")]
    pub windows: &'a mut Vec<WindowRequest>,
    #[cfg(feature = "native")]
    pub notes_opened: &'a mut u32,
    #[cfg(feature = "native")]
    pub file_dialogs: &'a mut Vec<FileDialogRequest>,
    /// Files to open or save, on the desktop and the Web.
    pub file_transfers: &'a mut Vec<noa_gpui_platform::FileTransfer>,
    #[cfg(feature = "native")]
    pub alerts: &'a mut Vec<AlertRequest>,
    pub status_item: &'a mut StatusItem,
    /// The top of the content area (below the menu bar and header), where sheets hang.
    pub content_top: f32,
}

const GROUPS: [(&str, &[SectionSpec]); 12] = [
    ("LAYOUT", &layout::SECTIONS),
    ("TEXT", &text::SECTIONS),
    ("CONTROLS", &controls::SECTIONS),
    ("VALUES", &values::SECTIONS),
    ("INPUTS", &inputs::SECTIONS),
    ("STATUS", &status::SECTIONS),
    ("NOTICES", &notices::SECTIONS),
    ("DATA", &data::SECTIONS),
    ("MENUS", &menus::SECTIONS),
    ("NAVIGATION", &navigation::SECTIONS),
    ("PRESENTATION", &presentation::SECTIONS),
    ("FOUNDATION", &foundation::SECTIONS),
];

fn section_count() -> usize {
    GROUPS.iter().map(|(_, specs)| specs.len()).sum()
}

fn section_titled(title: &str) -> Option<usize> {
    let mut sections = GROUPS.iter().flat_map(|(_, specs)| specs.iter());
    sections.position(|s| s.title == title)
}

struct CardGrid {
    cards: Range<usize>,
    guide: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PageColumn {
    width: f32,
    left_pad: f32,
    right_pad: f32,
}

#[derive(Debug, Default)]
struct LeftForOverview {
    focus_moved_to: Option<WidgetId>,
}

pub struct Catalog {
    tree: UiTree,
    /// The app menus drawn in the window (hidden when the system menu bar shows them).
    menu_bar: WidgetId,
    menus: Vec<MenuBarMenu>,
    /// The state `menus` was built from, so rebuilding is skipped when it is unchanged.
    menu_key: Option<(bool, bool, bool, bool, Appearance)>,
    sidebar: WidgetId,
    /// Whether the sidebar is wanted (View › Show Sidebar); a narrow window leaves it
    /// out all the same and offers the sections in a drawer.
    sidebar_visible: bool,
    /// The header's sidebar button and search box.
    sidebar_button: WidgetId,
    search_button: WidgetId,
    header: Header,
    demo_switch: Option<DemoScene>,
    /// The window is narrower than [`NARROW`] / [`COMPACT`] (as of the last frame).
    narrow: bool,
    compact: bool,
    /// The sections in a drawer, open in a narrow window: the sheet, its nav and its
    /// Close button.
    nav_drawer: Option<(WidgetId, WidgetId, WidgetId)>,
    drawer_overview_link: Option<WidgetId>,
    drawer_left_for_overview: bool,
    palette_left_for_overview: Option<LeftForOverview>,
    palette_answered: Option<WidgetId>,
    /// Help › Keyboard Shortcuts, while it is open: the sheet, its button to the
    /// Keyboard section and its Done button.
    shortcuts_sheet: Option<(WidgetId, WidgetId, WidgetId)>,
    cards: Vec<(WidgetId, NominalWidth)>,
    card_grids: Vec<CardGrid>,
    guides: Vec<FoldingGuide>,
    page_fitted_to: Option<(PageColumn, bool)>,
    section_read_in: Option<PageLayout>,
    guides_fold_for: Option<f32>,
    /// The drawer's nav has yet to scroll to its highlighted section.
    reveal_in_drawer: bool,
    /// The sidebar has just been shown again: after the next layout, scroll it to the
    /// section being read, which it could not do while it was hidden.
    reveal_in_sidebar: bool,
    /// For each section, what the command palette also finds it by.
    keywords: Vec<String>,
    system_menus_changed: bool,
    status_item: StatusItem,
    #[cfg(feature = "native")]
    notes_opened: u32,
    scroll: WidgetId,
    overview: Overview,
    overview_link: WidgetId,
    nav: WidgetId,
    demos: Vec<Box<dyn Demo>>,
    palette: Option<(WidgetId, Vec<PaletteAction>)>,
    palette_commands: Vec<PaletteCommand>,
    /// Recently chosen palette commands, listed first the next time it opens.
    recent: RecentCommands,
    system_appearance: Appearance,
    follow_system: bool,
    #[cfg(feature = "native")]
    window_requests: Vec<WindowRequest>,
    #[cfg(feature = "native")]
    file_dialogs: Vec<FileDialogRequest>,
    file_transfers: Vec<noa_gpui_platform::FileTransfer>,
    /// File › Export as PDF… was chosen; the PDF is written in the next `prepare`.
    pdf_requested: bool,
    /// PDFs of the window to save (File › Export as PDF…).
    pdf_exports: Vec<noa_gpui_platform::FileTransfer>,
    /// For each transfer handed out and not yet answered, whether it is a PDF export
    /// (answered here) or a section's.
    awaiting: std::collections::VecDeque<bool>,
    /// The images the sections draw, for the PDF.
    images: Vec<(noa_gpui_scene::ImageId, noa_gpui_platform::RgbaImage)>,
    #[cfg(feature = "native")]
    alerts: Vec<AlertRequest>,
    meter: Meter,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PageLayout {
    view_height: f32,
    content: Size,
}

impl Catalog {
    /// Without a waker, as the tests draw it.
    #[cfg(test)]
    pub fn new(assets: &Assets) -> Self {
        Self::with_waker(assets, None)
    }

    /// `waker` wakes the event loop for sections that load in the background; without
    /// one (drawing without a window) they show what they have.
    pub fn with_waker(assets: &Assets, waker: Option<noa_gpui_platform::Waker>) -> Self {
        let mut tree = UiTree::new();
        // Menus write shortcuts as ⌘S where the command key is Cmd (also on the Web).
        tree.set_shortcut_glyphs(noa_gpui_platform::command_is_meta());
        let root = tree.insert(
            None,
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                size: LayoutSize {
                    width: percent(1.0),
                    height: percent(1.0),
                },
                ..Default::default()
            })
            .background(Role::Background),
        );

        let header = Header::insert(&mut tree, root, DemoScene::Catalog);
        let icons = icons::Icons::load();
        let glyphs = tree.shortcut_glyphs();
        let sidebar_button = tree.insert(
            Some(header.tools),
            HeaderButton::new(HeaderButtonKind::Icon, icons.sidebar, "Hide sidebar")
                .hint(&SIDEBAR_SHORTCUT.label(glyphs)),
        );
        let search_button = tree.insert(
            Some(header.tools),
            HeaderButton::new(
                HeaderButtonKind::Search,
                icons.search,
                "Search sections and commands",
            )
            .label("Search sections and commands")
            .short_label("Search")
            .hint(&COMMAND_PALETTE_SHORTCUTS[0].label(glyphs)),
        );

        // The app menus, unless the system menu bar shows them (macOS desktop).
        let menu_bar = tree.insert(Some(root), MenuBar::new(Vec::new()));
        tree.set_accessible_label(menu_bar, "App menus");

        let body = tree.insert(
            Some(root),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: auto(),
                    height: length(0.0),
                },
                ..Default::default()
            }),
        );

        let sidebar = tree.insert(
            Some(body),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                size: LayoutSize {
                    width: length(SIDEBAR_WIDTH),
                    height: Dimension::auto(),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .background(Role::Surface)
            .border(1.0, DIVIDER),
        );
        let above_the_sections = tree.insert(
            Some(sidebar),
            Container::new(Style {
                padding: LayoutRect {
                    bottom: length(BESIDE_THE_OVERVIEW_DIVIDER),
                    ..LayoutRect::length(SIDEBAR_PAD)
                },
                flex_shrink: 0.0,
                ..Default::default()
            }),
        );
        let overview_link = tree.insert(Some(above_the_sections), overview_link().selected(true));
        tree.insert(Some(sidebar), Separator::horizontal());
        let nav_list = tree.insert(
            Some(sidebar),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                gap: gap(0.0, 2.0),
                padding: LayoutRect {
                    top: length(BESIDE_THE_OVERVIEW_DIVIDER),
                    ..LayoutRect::length(SIDEBAR_PAD)
                },
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: auto(),
                    height: length(0.0),
                },
                ..Default::default()
            }),
        );

        let scroll = tree.insert(
            Some(body),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: length(0.0),
                    height: auto(),
                },
                gap: gap(0.0, SECTION_GAP),
                padding: LayoutRect::length(CONTENT_PAD),
                ..Default::default()
            })
            // Wide specimens (tables, the desktop, the terminal) stay reachable in a
            // narrow window.
            .horizontal(true),
        );

        // Opens again at the section that was being read (with --view-state).
        tree.set_autosave_name(scroll, "catalog.content");
        let overview_then_first_section =
            tree.insert(Some(scroll), Container::column().gap(SECTION_GAP));
        let overview = Overview::insert(&mut tree, overview_then_first_section);
        let mut nav = sections_nav(scroll);
        let mut demos = Vec::new();
        let mut keywords = Vec::new();
        let mut cards = Vec::new();
        let mut card_grids = Vec::new();
        let mut guides = Vec::new();
        for (group, specs) in GROUPS {
            nav = nav.heading(group);
            for spec in specs {
                let parent = if demos.is_empty() {
                    overview_then_first_section
                } else {
                    scroll
                };
                let made = kit::section(&mut tree, parent, spec.title, spec.lead, spec.guide);
                nav = nav.anchor(spec.title, made.section);
                let guide = made.guide.map(|guide| {
                    guides.push(guide);
                    guides.len() - 1
                });
                let mut kit = Kit {
                    tree: &mut tree,
                    assets,
                    grid: made.grid,
                    waker: waker.clone(),
                    captions: Vec::new(),
                    cards: Vec::new(),
                };
                demos.push((spec.build)(&mut kit));
                keywords.push(section_keywords(group, spec, &kit.captions));
                let first_card = cards.len();
                cards.append(&mut kit.cards);
                card_grids.push(CardGrid {
                    cards: first_card..cards.len(),
                    guide,
                });
            }
        }
        let nav = tree.insert(Some(nav_list), nav);
        tree.set_accessible_label(nav, "Sections");
        // Opening the inner windows specimen focused one of its windows, far down the
        // page and out of sight. Start with nothing focused: Tab begins at the top.
        tree.set_focus(None);

        // A spacer so the last section can scroll to the top of the viewport.
        tree.insert(
            Some(scroll),
            Container::new(Style {
                size: LayoutSize {
                    width: auto(),
                    height: length(400.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            }),
        );

        let mut catalog = Self {
            meter: Meter::default(),
            tree,
            menu_bar,
            menus: Vec::new(),
            menu_key: None,
            sidebar,
            sidebar_visible: true,
            sidebar_button,
            search_button,
            header,
            demo_switch: None,
            narrow: false,
            compact: false,
            nav_drawer: None,
            drawer_overview_link: None,
            drawer_left_for_overview: false,
            palette_left_for_overview: None,
            palette_answered: None,
            shortcuts_sheet: None,
            cards,
            card_grids,
            guides,
            page_fitted_to: None,
            section_read_in: None,
            guides_fold_for: None,
            reveal_in_drawer: false,
            reveal_in_sidebar: false,
            keywords,
            system_menus_changed: false,
            status_item: StatusItem {
                visible: true,
                count: 0,
                changed: false,
            },
            #[cfg(feature = "native")]
            notes_opened: 0,
            scroll,
            overview,
            overview_link,
            nav,
            demos,
            palette: None,
            palette_commands: Vec::new(),
            recent: RecentCommands::default(),
            system_appearance: Appearance::Light,
            follow_system: true,
            #[cfg(feature = "native")]
            window_requests: Vec::new(),
            #[cfg(feature = "native")]
            file_dialogs: Vec::new(),
            file_transfers: Vec::new(),
            pdf_requested: false,
            pdf_exports: Vec::new(),
            awaiting: std::collections::VecDeque::new(),
            images: assets.pixels.clone(),
            #[cfg(feature = "native")]
            alerts: Vec::new(),
        };
        // ⌘K is the View menu's; ⇧⌘P is only a shortcut.
        catalog
            .tree
            .add_shortcut(COMMAND_PALETTE_SHORTCUTS[1], catalog.scroll);
        catalog.apply_width();
        catalog.refresh_menus();
        catalog
    }

    fn build_menus(&self) -> Vec<MenuBarMenu> {
        let appearance = if self.follow_system {
            0
        } else if self.tree.theme().appearance == Appearance::Light {
            1
        } else {
            2
        };
        let file = vec![
            MenuItem::new("New Note Window")
                .key(Shortcut::command('n'))
                .enabled(cfg!(feature = "native")),
            MenuItem::new("Export as PDF…").key(Shortcut::command('p')),
        ];
        // In a narrow window the same item opens the sections in a drawer.
        let sidebar = if self.narrow {
            MenuItem::new("Show Sections").checked(self.nav_drawer.is_some())
        } else {
            MenuItem::new("Show Sidebar").checked(self.sidebar_visible)
        };
        let view = vec![
            MenuItem::new("Command Palette…").key(COMMAND_PALETTE_SHORTCUTS[0]),
            MenuItem::separator(),
            sidebar.key(SIDEBAR_SHORTCUT),
            MenuItem::separator(),
            MenuItem::new("Appearance").submenu(
                ["System", "Light", "Dark"]
                    .iter()
                    .enumerate()
                    .map(|(i, name)| MenuItem::new(*name).checked(i == appearance))
                    .collect(),
            ),
        ];
        let mut go = vec![
            MenuItem::new("Go to Top").key(TOP_SHORTCUT),
            MenuItem::separator(),
        ];
        go.extend(GROUPS.iter().map(|(group, specs)| {
            MenuItem::new(title_case(group))
                .submenu(specs.iter().map(|s| MenuItem::new(s.title)).collect())
        }));
        go.push(MenuItem::separator());
        go.extend(
            DemoScene::ALL
                .into_iter()
                .filter(|demo| *demo != DemoScene::Catalog)
                .map(|demo| MenuItem::new(demo.command())),
        );
        let help = vec![
            MenuItem::new("Keyboard Shortcuts"),
            MenuItem::new("About This Catalog"),
        ];
        vec![
            MenuBarMenu::new("File", file),
            MenuBarMenu::new("View", view),
            MenuBarMenu::new("Go", go),
            MenuBarMenu::new("Help", help),
        ]
    }

    fn refresh_menus(&mut self) {
        // Everything `build_menus` reads that can change.
        let key = Some((
            self.sidebar_visible,
            self.narrow,
            self.nav_drawer.is_some(),
            self.follow_system,
            self.tree.theme().appearance,
        ));
        if key == self.menu_key {
            return;
        }
        self.menu_key = key;
        let menus = self.build_menus();
        if menus != self.menus {
            self.menus = menus.clone();
            self.tree
                .update::<MenuBar, _>(self.menu_bar, |b, cx| b.set_menus(cx, menus));
            self.system_menus_changed = true;
        }
    }

    /// Ask to save what the window shows as a one-page vector PDF, the size of the
    /// window: a file panel on the desktop, a download on the Web.
    /// Done in the next frame's [`Screen::prepare`], once the menu the command was
    /// chosen from is gone, so the frame still presents what changed.
    fn export_pdf(&mut self) {
        self.pdf_requested = true;
    }

    fn write_pdf(&mut self, viewport: Size, text: &mut TextStore) {
        let mut pdf = noa_gpui_platform::PdfDocument::new();
        for (id, image) in &self.images {
            pdf.set_image(*id, image.clone());
        }
        let background = Screen::background(self);
        pdf.add_page(self.tree.display_list(), text, viewport, Some(background));
        self.pdf_exports.push(noa_gpui_platform::FileTransfer::save(
            "Export as PDF",
            "catalog.pdf",
            "PDF",
            &["pdf"],
            pdf.finish(),
        ));
    }

    fn pdf_exported(&mut self, result: &noa_gpui_platform::FileTransferResult) {
        use noa_gpui_platform::FileTransferResult;
        let message = match result {
            FileTransferResult::Saved { name, .. } => format!("Saved the window as {name}"),
            FileTransferResult::Failed(reason) => format!("Could not save the PDF: {reason}"),
            FileTransferResult::Cancelled | FileTransferResult::Opened(_) => return,
        };
        noa_gpui_core::widgets::Toast::new(message).show(&mut self.tree);
    }

    fn section_index(&self, title: &str) -> Option<usize> {
        section_titled(title)
    }

    fn set_appearance(&mut self, choice: &str) {
        let appearance = match choice {
            "Light" => Appearance::Light,
            "Dark" => Appearance::Dark,
            _ => self.system_appearance,
        };
        self.follow_system = choice == "System";
        let theme = self.tree.theme().clone().with_appearance(appearance);
        self.tree.set_theme(theme);
    }

    /// `item` counts the items of menu `menu` depth first.
    fn perform_app_menu(&mut self, menu: usize, item: usize, text: &mut TextStore) {
        let Some(m) = self.menus.get(menu) else {
            return;
        };
        let title = m.title.clone();
        let Some(label) = menu_item(&m.items, item).map(|i| i.label().to_owned()) else {
            return;
        };
        self.perform(&title, &label, text);
    }

    fn may_perform(&self, title: &str, label: &str) -> bool {
        match (title, label) {
            ("Go", "Go to Top") => self.may_go_to_top(),
            ("View", "Show Sidebar" | "Show Sections") => {
                !self.a_modal_other_than_the_drawer_is_open()
            }
            _ => true,
        }
    }

    fn perform(&mut self, title: &str, label: &str, text: &mut TextStore) {
        self.try_perform(title, label, text);
    }

    fn try_perform(&mut self, title: &str, label: &str, text: &mut TextStore) -> bool {
        if !self.may_perform(title, label) {
            return false;
        }
        match (title, label) {
            #[cfg(feature = "native")]
            ("File", "New Note Window") => {
                let theme = self.tree.theme().clone();
                let note = note_window::next_note(&mut self.notes_opened, theme);
                self.window_requests.push(note);
            }
            ("File", "Export as PDF…") => self.export_pdf(),
            ("Go", "Go to Top") => self.go_to_overview(),
            ("Help", "About This Catalog") => self.open_about(),
            ("View", "Command Palette…") => self.open_palette(),
            ("Help", "Keyboard Shortcuts") => self.open_shortcuts(),
            ("View", "Show Sidebar" | "Show Sections") => self.toggle_sidebar(),
            ("View", choice @ ("System" | "Light" | "Dark")) => self.set_appearance(choice),
            ("Go", label) => {
                if let Some(i) = self.section_index(label) {
                    self.scroll_to(i);
                } else if let Some(demo) = DemoScene::from_command(label) {
                    self.demo_switch = Some(demo);
                }
            }
            _ => {}
        }
        let path = format!("{title} › {label}");
        self.with_demos(text, |demo, cx| demo.app_menu_chosen(cx, &path));
        self.refresh_menus();
        true
    }

    fn palette_is_open(&self) -> bool {
        self.palette
            .as_ref()
            .is_some_and(|(id, _)| self.tree.contains(*id))
    }

    fn open_palette(&mut self) {
        if self.palette_is_open() {
            return;
        }
        let mut commands = Vec::new();
        let mut actions = Vec::new();
        // The sections first: what the palette is mostly for. Among commands that match
        // equally well, it keeps this order.
        let sections = GROUPS
            .iter()
            .flat_map(|(group, specs)| specs.iter().map(move |s| (*group, s.title)));
        for (index, (group, title)) in sections.enumerate() {
            commands.push(
                // The bare title: a prefix such as "Go to" would let every query with
                // a "g", "o" or "t" in it match every section.
                PaletteCommand::new(title)
                    .detail(format!("{} section", title_case(group)))
                    .keywords(self.keywords[index].clone()),
            );
            actions.push(PaletteAction::Section(index));
        }
        for (command, chosen) in menu_commands(&self.menus) {
            let menu = &self.menus[chosen.menu];
            let Some(item) = menu_item(&menu.items, chosen.item) else {
                continue;
            };
            // The Go menu's sections are listed above; the palette does not open itself.
            if (menu.title == "Go" && self.section_index(item.label()).is_some())
                || command.title() == "Command Palette…"
            {
                continue;
            }
            actions.push(PaletteAction::Menu(
                menu.title.clone(),
                item.label().to_owned(),
            ));
            commands.push(if DemoScene::from_command(item.label()).is_some() {
                command.title_ranks_as_keyword()
            } else {
                command
            });
        }
        let top = self.content_top() + 12.0;
        self.palette_commands = commands.clone();
        // A choice already in effect (the appearance just picked) is not offered first
        // again: choosing it would change nothing.
        let mut recent = RecentCommands::default();
        for title in self.recent.titles().iter().rev() {
            if let Some(command) = commands
                .iter()
                .find(|c| c.title() == title && !c.is_checked())
            {
                recent.note_command(command);
            }
        }
        let id = CommandPalette::new(commands)
            .recent(&recent)
            .placeholder("Go to a section or run a command…")
            .empty_text("No section or command matches. Try a component name, such as Table.")
            .top(top)
            .open(&mut self.tree);
        self.palette = Some((id, actions));
    }

    fn with_demos(&mut self, text: &mut TextStore, mut f: impl FnMut(&mut dyn Demo, &mut DemoCx)) {
        let content_top = self.content_top();
        let mut cx = DemoCx {
            tree: &mut self.tree,
            text,
            system_appearance: self.system_appearance,
            follow_system: &mut self.follow_system,
            #[cfg(feature = "native")]
            windows: &mut self.window_requests,
            #[cfg(feature = "native")]
            notes_opened: &mut self.notes_opened,
            #[cfg(feature = "native")]
            file_dialogs: &mut self.file_dialogs,
            file_transfers: &mut self.file_transfers,
            #[cfg(feature = "native")]
            alerts: &mut self.alerts,
            status_item: &mut self.status_item,
            content_top,
        };
        for demo in &mut self.demos {
            f(demo.as_mut(), &mut cx);
        }
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn status_items(&self) -> Vec<MenuItem> {
        vec![
            MenuItem::new(format!("Count: {}", self.status_item.count)).enabled(false),
            MenuItem::separator(),
            MenuItem::new("Count Up"),
            MenuItem::new("Reset").enabled(self.status_item.count > 0),
            MenuItem::separator(),
            MenuItem::new("Show Catalog Sidebar").checked(self.sidebar_visible && !self.narrow),
            MenuItem::new("Hide Menu Bar Extra"),
        ]
    }

    /// The header's sidebar button and View › Show Sidebar: hide or show the sidebar,
    /// or in a narrow window, where there is no room for it, open or close the drawer
    /// of sections.
    fn toggle_sidebar(&mut self) {
        if self.a_modal_other_than_the_drawer_is_open() {
            return;
        }
        if self.narrow {
            match self.nav_drawer {
                Some((sheet, _, _)) => Sheet::close(&mut self.tree, sheet),
                None => self.open_nav_drawer(),
            }
            return;
        }
        self.sidebar_visible = !self.sidebar_visible;
        self.apply_width();
    }

    /// Fit the sidebar and the header to the window's width, from [`Catalog::prepare`].
    fn fit_to(&mut self, width: f32) {
        let (narrow, compact) = (width < NARROW, width < COMPACT);
        if (narrow, compact) != (self.narrow, self.compact) {
            self.narrow = narrow;
            self.compact = compact;
            self.apply_width();
            // View › Show Sidebar is checked only while the sidebar shows.
            self.refresh_menus();
        }
    }

    fn pad(&self) -> f32 {
        if self.compact {
            COMPACT_PAD
        } else {
            CONTENT_PAD
        }
    }

    fn room_on_the_page(&self, window_width: f32) -> f32 {
        let sidebar = if self.tree.is_hidden(self.sidebar) {
            0.0
        } else {
            SIDEBAR_WIDTH
        };
        (window_width - sidebar - 2.0 * self.pad()).max(0.0)
    }

    fn page_column(&self, window_width: f32) -> PageColumn {
        let room = self.room_on_the_page(window_width);
        let width = room.min(PAGE_WIDTH);
        let beside_it = room - width;
        let left = (beside_it / 2.0).floor();
        PageColumn {
            width,
            left_pad: self.pad() + left,
            right_pad: self.pad() + beside_it - left,
        }
    }

    fn fit_page(&mut self, window_width: f32) {
        let column = self.page_column(window_width);
        if self.page_fitted_to == Some((column, self.compact)) {
            return;
        }
        self.page_fitted_to = Some((column, self.compact));
        let mut padding = StylePatch::EMPTY;
        padding.padding = [self.pad(), column.right_pad, self.pad(), column.left_pad]
            .map(|p| Some(Length::Px(p)));
        self.tree.set_inline_style(self.scroll, padding);
        self.overview.fit(&mut self.tree, column.width);
        self.fit_cards(window_width);
    }

    fn fit_cards(&mut self, window_width: f32) {
        let page_width = self.page_column(window_width).width;
        let columns = CardColumns::on_page(page_width, self.compact);
        for grid in &self.card_grids {
            let cards = &self.cards[grid.cards.clone()];
            let halves = columns.halves_suit(cards);
            for &(card, nominal) in cards {
                let width = if halves {
                    columns.half_width()
                } else {
                    columns.card_width(nominal)
                };
                fit_card(&mut self.tree, card, width);
            }
            if let Some(guide) = grid.guide {
                let guide_columns = if self.compact {
                    GuideColumns::One
                } else if halves {
                    GuideColumns::Halves
                } else {
                    GuideColumns::LikeCards(columns)
                };
                self.guides[guide].set_columns(&mut self.tree, guide_columns);
            }
        }
    }

    fn fold_guides(&mut self, window_width: f32) {
        let room = self.room_on_the_page(window_width);
        if self.guides_fold_for == Some(room) {
            return;
        }
        self.guides_fold_for = Some(room);
        let page_width = self.page_column(window_width).width;
        let on_a_fold = self.tree.focused();
        for guide in &mut self.guides {
            let keeps_the_focus = guide.is_folded() && on_a_fold == Some(guide.fold);
            let folded = guide.folds_in(page_width) || keeps_the_focus;
            fold_guide(&mut self.tree, guide, folded);
        }
    }

    fn apply_width(&mut self) {
        let shown = self.sidebar_visible && !self.narrow;
        if shown && self.tree.is_hidden(self.sidebar) {
            self.reveal_in_sidebar = true;
        }
        self.tree.set_hidden(self.sidebar, !shown);
        self.tree.set_hidden(self.header.status, self.compact);
        self.header.set_compact(&mut self.tree, self.narrow);
        match self.tree.viewport() {
            Some(viewport) => {
                self.fit_page(viewport.width);
                self.fold_guides(viewport.width);
            }
            None => self.fit_page(WINDOW_WIDTH_BUILT_FOR),
        }
        self.sync_sidebar_button();
        if !self.narrow
            && let Some((sheet, _, _)) = self.nav_drawer
        {
            Sheet::close(&mut self.tree, sheet);
        }
    }

    /// The header's sidebar button toggles the sidebar in a wide window and the drawer
    /// of sections in a narrow one, and shows which is open.
    fn sync_sidebar_button(&mut self) {
        let hint = SIDEBAR_SHORTCUT.label(self.tree.shortcut_glyphs());
        let (name, open) = if self.narrow {
            ("Sections", self.nav_drawer.is_some())
        } else {
            ("Sidebar", self.sidebar_visible)
        };
        let action = if open { "Hide" } else { "Show" };
        let tooltip = format!("{action} {} ({hint})", name.to_lowercase());
        self.tree
            .update::<HeaderButton, _>(self.sidebar_button, |b, cx| {
                b.set_name(cx, name, &tooltip);
                b.set_toggled(cx, Some(open));
            });
    }

    /// The sidebar's sections in a drawer from the left, for a narrow window. Choosing
    /// one goes there and closes the drawer; so do Close and Escape.
    fn open_nav_drawer(&mut self) {
        if self.nav_drawer.is_some() {
            return;
        }
        let top = self.content_top();
        let tree = &mut self.tree;
        tree.set_focus(None);
        let sheet = Sheet::drawer(Edge::Left, 264.0).open(tree, top);
        tree.set_accessible_label(sheet, "Sections");
        let bar = tree.insert(
            Some(sheet),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                gap: gap(8.0, 0.0),
                flex_shrink: 0.0,
                ..Default::default()
            }),
        );
        tree.insert(
            Some(bar),
            Label::new("Sections").font_size(15.0).weight(700),
        );
        tree.insert(
            Some(bar),
            Container::new(Style {
                flex_grow: 1.0,
                ..Default::default()
            }),
        );
        // Escape answers it too.
        let close = tree.insert(Some(bar), Button::new("Close").cancel_button(true));
        let main = tree.get::<AnchorNav>(self.nav).expect("the sidebar's nav");
        let at_the_overview = main.active().is_none();
        let overview_link = overview_link()
            .shortcut(TOP_SHORTCUT)
            .selected(at_the_overview);
        let overview_link = tree.insert(Some(sheet), overview_link);
        tree.insert(Some(sheet), Separator::horizontal());
        let list = tree.insert(
            Some(sheet),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: auto(),
                    height: length(0.0),
                },
                ..Default::default()
            }),
        );
        let main = tree.get::<AnchorNav>(self.nav).expect("the sidebar's nav");
        let mut nav = sections_nav(self.scroll);
        let mut index = 0;
        for (group, specs) in GROUPS {
            nav = nav.heading(group);
            for spec in specs {
                if let Some(target) = main.target(index) {
                    nav = nav.anchor(spec.title, target);
                }
                index += 1;
            }
        }
        let active = main.active();
        let nav = tree.insert(Some(list), nav);
        tree.set_accessible_label(nav, "Sections");
        tree.update::<AnchorNav, _>(nav, |n, cx| n.set_active(cx, active));
        tree.set_focus(Some(nav));
        self.nav_drawer = Some((sheet, nav, close));
        self.drawer_overview_link = Some(overview_link);
        // Shown at the section being read, once the drawer is laid out.
        self.reveal_in_drawer = true;
        self.sync_sidebar_button();
        self.refresh_menus();
    }

    /// While the drawer is open everything below it is blocked, the header too: its
    /// sidebar button and the sidebar shortcut still close the drawer, as they opened
    /// it. Returns whether `event` was taken for that.
    fn closes_drawer(&mut self, event: &Event) -> bool {
        let Some((sheet, _, _)) = self.nav_drawer else {
            return false;
        };
        let toggles = match event {
            Event::PointerDown {
                pos,
                button: noa_gpui_core::PointerButton::Primary,
            } => self
                .tree
                .window_rect(self.sidebar_button)
                .is_some_and(|r| r.contains(*pos)),
            Event::KeyDown { key, modifiers } => SIDEBAR_SHORTCUT.matches(*key, *modifiers),
            _ => false,
        };
        if toggles {
            Sheet::close(&mut self.tree, sheet);
        }
        toggles
    }

    /// Help › Keyboard Shortcuts: the catalog's own shortcuts, as the menus give them,
    /// with a way to the Keyboard section, which shows how to add shortcuts.
    fn open_shortcuts(&mut self) {
        if self.shortcuts_sheet.is_some() {
            return;
        }
        let glyphs = self.tree.shortcut_glyphs();
        let mut rows: Vec<(String, Shortcut)> = Vec::new();
        for menu in &self.menus {
            for item in &menu.items {
                if let Some(key) = item.shortcut_key()
                    && item.is_enabled()
                {
                    rows.push((format!("{} › {}", menu.title, item.label()), key));
                }
            }
        }
        rows.push((
            "Command Palette… (as in VS Code)".into(),
            COMMAND_PALETTE_SHORTCUTS[1],
        ));
        rows.extend([
            ("Next control".into(), Shortcut::key(Key::Tab)),
            (
                "Previous control".into(),
                Shortcut::key(Key::Tab).with_shift(),
            ),
            (
                "Out of a control that takes Tab".into(),
                Shortcut::key(Key::Tab).with_ctrl(),
            ),
            (
                "Close a sheet, drawer or menu".into(),
                Shortcut::key(Key::Escape),
            ),
        ]);
        let width = self.tree.viewport().map_or(440.0, |v| {
            440.0_f32.min(v.width - 2.0 * COMPACT_PAD).max(0.0)
        });
        let top = self.content_top();
        let tree = &mut self.tree;
        let sheet = Sheet::new(width).open(tree, top);
        tree.set_accessible_label(sheet, "Keyboard shortcuts");
        // No taller than the room below the header: the list scrolls instead.
        tree.set_inline_style(sheet, {
            let mut fit = StylePatch::EMPTY;
            fit.max_height = Some(noa_gpui_core::Length::Percent(1.0));
            fit
        });
        tree.insert(
            Some(sheet),
            Label::new("Keyboard shortcuts").font_size(15.0).weight(700),
        );
        let list = tree.insert(
            Some(sheet),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                gap: gap(0.0, 6.0),
                flex_shrink: 1.0,
                min_size: LayoutSize {
                    width: auto(),
                    height: length(0.0),
                },
                ..Default::default()
            }),
        );
        for (name, key) in rows {
            let row = tree.insert(
                Some(list),
                Container::new(Style {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: gap(12.0, 0.0),
                    ..Default::default()
                }),
            );
            let label = tree.insert(Some(row), Label::new(name).wrap(true));
            tree.set_inline_style(label, {
                let mut grow = StylePatch::EMPTY;
                grow.flex_grow = Some(1.0);
                grow.flex_shrink = Some(1.0);
                grow
            });
            tree.insert(Some(row), Kbd::shortcut_with(key, glyphs));
        }
        tree.insert(
            Some(sheet),
            Label::new("The Keyboard section shows how an app adds shortcuts of its own.")
                .color(Role::Muted)
                .wrap(true),
        );
        let buttons = tree.insert(
            Some(sheet),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                justify_content: noa_gpui_core::style::JustifyContent::END,
                gap: gap(8.0, 0.0),
                ..Default::default()
            }),
        );
        let section = tree.insert(Some(buttons), Button::new("Keyboard Section"));
        // Return and Escape both answer it.
        let done = tree.insert(
            Some(buttons),
            Button::new("Done").default_button(true).cancel_button(true),
        );
        tree.set_focus(Some(done));
        self.shortcuts_sheet = Some((sheet, section, done));
    }

    /// Help › About This Catalog.
    fn open_about(&mut self) {
        let sections = section_count();
        Alert::new("noa-gpui UI catalog")
            .informative_text(format!(
                "Version {}. {sections} sections in {} groups show every widget of \
                 noa-gpui, live: open one from the sidebar, the Go menu or the command \
                 palette.",
                env!("CARGO_PKG_VERSION"),
                GROUPS.len(),
            ))
            .button("OK")
            .open(&mut self.tree);
    }

    fn scroll_to(&mut self, index: usize) {
        self.drawer_left_for_overview = false;
        self.palette_left_for_overview = None;
        AnchorNav::scroll_to(&mut self.tree, self.nav, index);
        self.mark_what_is_read();
    }

    fn a_modal_other_than_the_drawer_is_open(&self) -> bool {
        let outside_the_window = Point::new(-1.0, -1.0);
        let modal = self.tree.hit_test(outside_the_window);
        let drawer = self.nav_drawer.map(|(sheet, _, _)| sheet);
        modal.is_some() && modal != drawer
    }

    fn something_open_takes_every_key(&self) -> bool {
        let focused = self.tree.focused();
        let mut unanswered = (self.tree.overlays()).filter(|&o| Some(o) != self.palette_answered);
        unanswered.any(|overlay| {
            Some(overlay) == focused || self.tree.get::<CommandPalette>(overlay).is_some()
        })
    }

    fn may_go_to_top(&self) -> bool {
        !self.a_modal_other_than_the_drawer_is_open() && !self.something_open_takes_every_key()
    }

    fn go_to_overview(&mut self) {
        self.take_focus_from_the_page();
        self.tree
            .update::<ScrollView, _>(self.scroll, |s, cx| s.set_offset(cx, 0.0));
        AnchorNav::sync(&mut self.tree, self.nav);
        self.tree
            .update::<AnchorNav, _>(self.nav, |n, cx| n.set_active(cx, None));
        self.mark_what_is_read();
        self.tab_goes_on_from_the_overview();
        self.palette_left_for_overview = self.palette_is_open().then(LeftForOverview::default);
        if let Some((sheet, _, _)) = self.nav_drawer {
            self.drawer_left_for_overview = true;
            Sheet::close(&mut self.tree, sheet);
        }
    }

    fn tab_goes_on_from_the_overview(&mut self) {
        self.tree.set_focus(None);
        self.tree.continue_tab_from(self.overview.page_part);
    }

    fn follow_the_focus_until_the_palette_has_closed(&mut self) {
        let Some(left) = self.palette_left_for_overview.take() else {
            return;
        };
        if self.palette_is_open() {
            let focus_moved_to = self.tree.focused();
            self.palette_left_for_overview = Some(LeftForOverview { focus_moved_to });
        } else if !(left.focus_moved_to).is_some_and(|taken_by| self.tree.contains(taken_by)) {
            self.tab_goes_on_from_the_overview();
        }
    }

    fn follow_moved_sections(&mut self) -> bool {
        let (Some(view), Some(page)) = (
            self.tree.window_rect(self.scroll),
            self.tree.layout(self.scroll),
        ) else {
            return false;
        };
        let layout = PageLayout {
            view_height: view.height,
            content: page.content_size,
        };
        if self.section_read_in.replace(layout) == Some(layout) {
            return false;
        }
        let (Some(nav), Some(offset)) = (
            self.tree.get::<AnchorNav>(self.nav),
            (self.tree.get::<ScrollView>(self.scroll)).map(ScrollView::offset),
        ) else {
            return false;
        };
        let top_in_view = |part| Some(self.tree.window_rect(part)?.y - view.y);
        let shown = nav.active();
        let part_shown = match shown {
            Some(index) => nav.target(index),
            None => Some(self.overview.page_part),
        };
        let still_where_it_was_gone_to = part_shown
            .and_then(top_in_view)
            .is_some_and(|top| ((top + offset - CONTENT_PAD).max(0.0) - offset).abs() < 0.5);
        if still_where_it_was_gone_to {
            return false;
        }
        let reading_line = CONTENT_PAD + view.height / 3.0;
        let read = (0..nav.anchor_count()).rposition(|index| {
            let top = nav.target(index).and_then(top_in_view);
            top.is_some_and(|top| top <= reading_line)
        });
        if read == shown {
            return false;
        }
        self.tree
            .update::<AnchorNav, _>(self.nav, |n, cx| n.set_active(cx, read));
        AnchorNav::reveal_highlighted(&mut self.tree, self.nav);
        true
    }

    fn take_focus_from_the_page(&mut self) {
        AnchorNav::scroll_to(&mut self.tree, self.nav, 0);
    }

    fn mark_what_is_read(&mut self) -> bool {
        let read = (self.tree.get::<AnchorNav>(self.nav)).and_then(AnchorNav::active);
        let mut changed = false;
        if let Some((_, nav, _)) = self.nav_drawer
            && (self.tree.get::<AnchorNav>(nav)).is_some_and(|nav| nav.active() != read)
        {
            self.tree
                .update::<AnchorNav, _>(nav, |n, cx| n.set_active(cx, read));
            self.reveal_in_drawer = true;
            changed = true;
        }
        for link in [Some(self.overview_link), self.drawer_overview_link] {
            let Some(link) = link else {
                continue;
            };
            if (self.tree.get::<NavItem>(link)).is_some_and(|l| l.is_selected() != read.is_none()) {
                self.tree
                    .update::<NavItem, _>(link, |l, cx| l.set_selected(cx, read.is_none()));
                changed = true;
            }
        }
        changed
    }

    /// The top of the scrolling content in window coordinates.
    fn content_top(&self) -> f32 {
        self.tree.window_rect(self.scroll).map_or(0.0, |r| r.y)
    }
}

fn overview_link() -> NavItem {
    NavItem::new("Overview").link()
}

fn sections_nav(scroll: WidgetId) -> AnchorNav {
    AnchorNav::new(scroll)
        .scroll_margin(CONTENT_PAD)
        .wrap_titles(true)
        .idle_above_first(true)
}

/// "DATA" → "Data".
fn title_case(group: &str) -> String {
    let lower = group.to_lowercase();
    let mut chars = lower.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Other names a section's widget goes by, on other platforms and in other toolkits,
/// so a search with the word someone knows finds it ("modal" finds the alert), and the
/// Rust type a section's human name stands for ("ScrollView").
const SYNONYMS: &[(&str, &str)] = &[
    ("Container", "div box flex flexbox"),
    ("Stack view", "vstack hstack column row"),
    ("Grid view", "grid columns rows"),
    ("Box & separator", "divider rule hr fieldset card group"),
    ("Split view", "splitter pane resizable"),
    ("Tab view", "tabs tabbar"),
    (
        "Disclosure group",
        "accordion collapse collapsible expander",
    ),
    ("Resizable box", "resize handle"),
    (
        "Scroll view",
        "ScrollView scroll scrollbar scrollarea overflow",
    ),
    ("Visual effect view", "blur vibrancy glass material frosted"),
    ("Label", "text caption heading"),
    ("Text field", "TextField input textbox entry"),
    ("Secure field", "password secret masked"),
    ("Search field", "search filter searchbox searchbar"),
    ("Token field", "tags chips pills multiselect"),
    ("Combo box", "dropdown select autocomplete"),
    ("Text view", "textarea editor multiline"),
    ("Rich text", "styled spans bold attributed"),
    ("Log view", "console logs output"),
    ("Terminal", "console shell tty pty"),
    ("Web view", "browser iframe html"),
    ("Checkbox", "check tick"),
    ("Radio group", "radio option choice"),
    ("Switch", "toggle"),
    ("Disclosure", "chevron triangle expand"),
    ("Pop-up button", "dropdown select picker"),
    ("Pull-down & combo", "dropdown split"),
    ("Segmented control", "toggle buttongroup"),
    ("Control size", "small large mini density"),
    ("Slider", "range scrubber"),
    ("Stepper", "increment decrement counter"),
    ("Color well", "colour picker swatch"),
    (
        "Date picker",
        "calendar date time timepicker clock datetime",
    ),
    ("Path control", "path file"),
    ("Number input", "numeric integer spinbox"),
    ("Shortcut recorder", "hotkey keybinding"),
    ("Form field", "form validation error"),
    ("Inline editing", "rename inplace"),
    ("Find bar", "find replace"),
    ("Field affixes", "prefix suffix unit adornment"),
    ("Completions", "autocomplete suggestions typeahead"),
    ("Furigana", "ruby reading kana japanese"),
    ("Progress bar", "progress loading percent"),
    (
        "Spinner",
        "loading loader busy activity indeterminate throbber",
    ),
    ("Level indicator", "rating meter gauge stars"),
    ("Image view", "image picture photo"),
    ("Vector icon", "icon svg glyph symbol"),
    ("Toast", "snackbar notification"),
    ("Notification banner", "banner infobar callout"),
    ("Badge and tag", "chip pill count"),
    ("Keycaps", "kbd shortcut keys"),
    ("Skeleton", "placeholder shimmer loading"),
    ("Hover card", "preview hovercard"),
    (
        "Empty state and status bar",
        "placeholder blank statusbar footer",
    ),
    (
        "Table view",
        "table list listbox listview rows columns virtual virtualized",
    ),
    ("Data grid", "spreadsheet cells editable"),
    ("Charts", "chart graph plot sparkline"),
    ("Inspector", "properties attributes"),
    ("Following the end", "tail autoscroll follow"),
    ("Outline view", "tree hierarchy treeview nested"),
    ("Sidebar", "sourcelist navigation"),
    ("Collection view", "gallery thumbnails"),
    ("Browser", "columns miller finder"),
    ("Rule editor", "predicate filter query builder conditions"),
    ("Grouping", "group aggregate pivot"),
    (
        "Remote rows",
        "lazy paging pagination infinite scroll virtual",
    ),
    ("Context menu", "rightclick popup"),
    ("Menu bar", "menubar menus"),
    ("Toolbar", "navbar appbar actionbar"),
    ("Menu bar extra", "tray statusitem"),
    ("Command palette", "cmdk spotlight launcher quickopen"),
    ("Breadcrumbs", "breadcrumb trail"),
    ("Anchor navigation", "toc anchors scrollspy"),
    ("Navigation rail", "rail"),
    ("Alert", "modal dialog confirm messagebox"),
    ("Sheet", "modal dialog"),
    ("Drawer", "offcanvas slideout"),
    ("Popover", "popup flyout bubble"),
    ("Tooltip", "hint help"),
    ("Panel", "floating utility hud"),
    (
        "Standard panels",
        "dialog open save font print file picker chooser",
    ),
    ("Inner windows", "mdi windows desktop"),
    ("Theme", "dark light mode appearance accent design"),
    ("Disabled state", "disabled inactive greyed"),
    ("Overlay", "layer portal zindex"),
    ("Shadows", "shadow elevation"),
    ("Animation", "motion transition easing"),
    ("Keyboard", "shortcuts focus hotkeys"),
    (
        "Text editing",
        "ime caret selection undo clipboard copy paste",
    ),
    ("Drag and drop", "dnd drag drop reorder upload dropzone"),
    ("Windows", "window multiwindow"),
];

/// Types nearly every section's code calls, which say nothing about what it shows:
/// as keywords they would make a search for "tree" find every section that touches
/// the `UiTree`.
const PLUMBING: &[&str] = &[
    "UiTree",
    "WidgetId",
    "Style",
    "Role",
    "Color",
    "Rect",
    "Point",
    "Size",
    "Message",
    "Event",
    "EventCx",
    "PaintCx",
    "TextStore",
    "Some",
    "None",
    "Vec",
    "String",
    "usize",
];

/// What the command palette also finds a section by: its group, other names for what
/// it shows ([`SYNONYMS`]) and the API it shows, so "table" finds the data grid and
/// "kbd" the keycaps. The type and event names in its lead and guide (`TableView`,
/// `ValueChanged`), the types its cards' captions call (`Slider::new(…)`) and the values
/// they choose (`LevelStyle::ContinuousCapacity`), without plain words, which would match
/// almost any query, the keys a guide's action is pressed with, or [`PLUMBING`].
fn section_keywords(group: &str, spec: &SectionSpec, captions: &[String]) -> String {
    let title = spec.title;
    let mut text = spec.lead.to_owned();
    for (action, effect) in spec.guide {
        text = format!("{text} {} {effect}", words_of_action(action));
    }
    let mut words: Vec<String> = vec![group.to_owned()];
    let mut add = |word: &str| {
        if !word.is_empty() && !PLUMBING.contains(&word) && !words.iter().any(|w| w == word) {
            words.push(word.to_owned());
        }
    };
    for (section, synonyms) in SYNONYMS {
        if *section == title {
            synonyms.split_whitespace().for_each(&mut add);
        }
    }
    let split = |text: &str| -> Vec<String> {
        text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
            .map(str::to_owned)
            .collect()
    };
    let camel = |word: &str| word.chars().skip(1).any(char::is_uppercase);
    for word in split(&text) {
        let word = word.trim_matches(':');
        // `UiTree::set_theme` names the type `UiTree`, as a caption's call does.
        let word = word.split_once("::").map_or(word, |(ty, _)| ty);
        if camel(word) && word.chars().next().is_some_and(char::is_uppercase) {
            add(word);
        }
    }
    for caption in captions {
        for word in split(caption) {
            // "AlertRequest: the OS's own alert" names the type `AlertRequest`.
            let word = word.trim_matches(':');
            // `Sheet::drawer` names the type `Sheet`.
            if let Some((ty, name)) = word.split_once("::") {
                add(ty);
                let a_word_of_its_own = camel(name) && name.contains(char::is_lowercase);
                if a_word_of_its_own && name.starts_with(char::is_uppercase) {
                    add(name);
                }
            } else if camel(word) && word.chars().next().is_some_and(char::is_uppercase) {
                add(word);
            }
        }
    }
    words.join(" ")
}

#[derive(Debug, Clone)]
enum PaletteAction {
    /// An app menu item: menu title and item label.
    Menu(String, String),
    Section(usize),
}

impl Catalog {
    pub fn metered(mut self, meter: Meter) -> Self {
        self.meter = meter;
        self
    }

    pub fn take_demo_switch(&mut self) -> Option<DemoScene> {
        self.demo_switch.take()
    }

    #[cfg(feature = "native")]
    pub fn follows_system_appearance(&self) -> bool {
        self.follow_system
    }

    pub fn keep_appearance(&mut self, appearance: Appearance) {
        self.set_appearance(match appearance {
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        });
        self.refresh_menus();
    }

    fn bench_step(&mut self, text: &mut TextStore) {
        let pos = center_of(&self.tree, self.scroll);
        self.dispatch(
            Event::Wheel {
                pos,
                delta: Point::new(0.0, -7.0),
                glide: false,
            },
            text,
        );
    }
}

impl Screen for Catalog {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        if !self.closes_drawer(&event) {
            self.tree.dispatch(event, text);
        }
        for message in self.tree.take_messages() {
            self.handle(message, text);
        }
        self.after_input();
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }

    fn animate(&mut self, now: f64, text: &mut TextStore) {
        self.follow_the_focus_until_the_palette_has_closed();
        self.tree.animate(now, text);
        self.follow_the_focus_until_the_palette_has_closed();
        for message in self.tree.take_messages() {
            self.handle(message, text);
        }
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.fit_to(viewport.width);
        self.fit_page(viewport.width);
        self.fold_guides(viewport.width);
        self.follow_the_focus_until_the_palette_has_closed();
        let mut changed = self.tree.prepare(viewport, text).is_some();
        // Momentum and scroll animations move the page between inputs: the sidebar
        // follows them too, in the same frame.
        let mut again = AnchorNav::sync(&mut self.tree, self.nav);
        again |= self.follow_moved_sections();
        again |= self.mark_what_is_read();
        if std::mem::take(&mut self.reveal_in_sidebar) {
            AnchorNav::reveal_highlighted(&mut self.tree, self.nav);
            again = true;
        }
        if std::mem::take(&mut self.reveal_in_drawer)
            && let Some((_, nav, _)) = self.nav_drawer
        {
            AnchorNav::reveal_highlighted(&mut self.tree, nav);
            again = true;
        }
        if again {
            self.tree.prepare(viewport, text);
            changed = true;
        }
        if std::mem::take(&mut self.pdf_requested) {
            self.write_pdf(viewport, text);
        }
        changed
    }

    fn before_frame(&mut self, text: &mut TextStore) {
        if self.meter.bench() {
            self.bench_step(text);
        }
        let status = self.meter.status();
        self.tree
            .update::<Label, _>(self.header.status, |l, cx| l.set_text(cx, status));
    }

    fn woken(&mut self, text: &mut TextStore) {
        self.with_demos(text, |demo, cx| demo.woken(cx));
    }

    fn frame_presented(&mut self, report: &FrameReport<'_>) {
        let widgets = self.widget_count();
        self.meter.presented(report, Some(widgets));
    }

    fn continuous(&self) -> bool {
        self.meter.bench()
    }

    fn wants_close(&self) -> bool {
        self.meter.finished()
    }

    fn set_system_appearance(&mut self, appearance: Appearance) {
        self.system_appearance = appearance;
        if self.follow_system {
            let theme = self.tree.theme().clone().with_appearance(appearance);
            self.tree.set_theme(theme);
        }
    }

    fn handle(&mut self, message: Message, text: &mut TextStore) {
        if message.source == self.nav
            && let Some(&AnchorSelected(index)) = message.downcast_ref()
        {
            self.scroll_to(index);
            return;
        }
        if message.downcast_ref::<NavSelected>().is_some()
            && (message.source == self.overview_link
                || Some(message.source) == self.drawer_overview_link)
        {
            if self.may_go_to_top() {
                self.go_to_overview();
            }
            return;
        }
        if Some(message.source) == self.drawer_overview_link
            && message.downcast_ref::<ShortcutPressed>().is_some()
        {
            self.perform("Go", "Go to Top", text);
            return;
        }
        if message.downcast_ref::<ButtonClicked>().is_some() {
            if message.source == self.overview.search {
                self.open_palette();
                return;
            }
            if let Some(index) = self.overview.section_behind(message.source) {
                self.scroll_to(index);
                return;
            }
        }
        if let Some(&DemoChosen(demo)) = message.downcast_ref() {
            self.demo_switch = Some(demo);
            return;
        }
        if message.downcast_ref::<HeaderButtonClicked>().is_some() {
            if message.source == self.search_button {
                self.open_palette();
            } else if message.source == self.sidebar_button {
                self.toggle_sidebar();
                self.refresh_menus();
            }
            return;
        }
        if let Some((sheet, nav, close)) = self.nav_drawer {
            if message.source == nav
                && let Some(&AnchorSelected(index)) = message.downcast_ref()
            {
                self.scroll_to(index);
                Sheet::close(&mut self.tree, sheet);
                return;
            }
            if message.source == close && message.downcast_ref::<ButtonClicked>().is_some() {
                Sheet::close(&mut self.tree, sheet);
                return;
            }
            if message.source == sheet && message.downcast_ref::<SheetClosed>().is_some() {
                self.nav_drawer = None;
                self.drawer_overview_link = None;
                let left_for_overview = std::mem::take(&mut self.drawer_left_for_overview);
                if self.tree.focused().is_none() {
                    if left_for_overview {
                        self.tab_goes_on_from_the_overview();
                    } else {
                        // Back where the drawer was opened from.
                        self.tree.set_focus(Some(self.sidebar_button));
                    }
                }
                self.sync_sidebar_button();
                self.refresh_menus();
                return;
            }
        }
        if let Some((sheet, section, done)) = self.shortcuts_sheet {
            if message.downcast_ref::<ButtonClicked>().is_some()
                && (message.source == section || message.source == done)
            {
                if message.source == section
                    && let Some(i) = self.section_index("Keyboard")
                {
                    self.scroll_to(i);
                }
                Sheet::close(&mut self.tree, sheet);
                return;
            }
            if message.source == sheet && message.downcast_ref::<SheetClosed>().is_some() {
                self.shortcuts_sheet = None;
                return;
            }
        }
        if message.source == self.scroll && message.downcast_ref::<ShortcutPressed>().is_some() {
            self.open_palette();
            return;
        }
        if let Some((id, actions)) = &self.palette
            && message.source == *id
            && let Some(&CommandChosen(i)) = message.downcast_ref()
        {
            self.palette_answered = Some(*id);
            let performed = match actions[i].clone() {
                PaletteAction::Menu(title, label) => self.try_perform(&title, &label, text),
                PaletteAction::Section(index) => {
                    self.scroll_to(index);
                    true
                }
            };
            if performed && let Some(command) = self.palette_commands.get(i) {
                self.recent.note_command(command);
            }
            return;
        }
        if message.source == self.menu_bar
            && let Some(&MenuBarChosen { menu, item }) = message.downcast_ref()
        {
            self.perform_app_menu(menu, item, text);
            return;
        }
        let content_top = self.content_top();
        let mut cx = DemoCx {
            tree: &mut self.tree,
            text,
            system_appearance: self.system_appearance,
            follow_system: &mut self.follow_system,
            #[cfg(feature = "native")]
            windows: &mut self.window_requests,
            #[cfg(feature = "native")]
            notes_opened: &mut self.notes_opened,
            #[cfg(feature = "native")]
            file_dialogs: &mut self.file_dialogs,
            file_transfers: &mut self.file_transfers,
            #[cfg(feature = "native")]
            alerts: &mut self.alerts,
            status_item: &mut self.status_item,
            content_top,
        };
        for demo in &mut self.demos {
            if demo.handle(&mut cx, &message) {
                break;
            }
        }
        if std::mem::take(&mut self.status_item.changed) {
            self.system_menus_changed = true;
        }
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn app_menus(&self) -> Vec<MenuBarMenu> {
        self.menus.clone()
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn app_menu_chosen(&mut self, menu: usize, item: usize, text: &mut TextStore) {
        self.perform_app_menu(menu, item, text);
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn use_system_menu_bar(&mut self) {
        self.tree.set_hidden(self.menu_bar, true);
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn take_system_menus_changed(&mut self) -> bool {
        std::mem::take(&mut self.system_menus_changed)
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn status_menu(&self) -> Option<Vec<MenuItem>> {
        self.status_item.visible.then(|| self.status_items())
    }

    #[cfg(all(
        feature = "native",
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    ))]
    fn status_menu_chosen(&mut self, item: usize, text: &mut TextStore) {
        let items = self.status_items();
        let Some(label) = menu_item(&items, item).map(|i| i.label().to_owned()) else {
            return;
        };
        match label.as_str() {
            "Count Up" => self.status_item.count += 1,
            "Reset" => self.status_item.count = 0,
            "Show Catalog Sidebar" => self.toggle_sidebar(),
            "Hide Menu Bar Extra" => self.status_item.visible = false,
            _ => return,
        }
        self.system_menus_changed = true;
        self.with_demos(text, |demo, cx| demo.status_menu_chosen(cx, &label));
        self.refresh_menus();
    }

    #[cfg(feature = "native")]
    fn take_window_requests(&mut self) -> Vec<WindowRequest> {
        std::mem::take(&mut self.window_requests)
    }

    #[cfg(feature = "native")]
    fn take_file_dialogs(&mut self) -> Vec<FileDialogRequest> {
        std::mem::take(&mut self.file_dialogs)
    }

    #[cfg(feature = "native")]
    fn adopt(&mut self, detached: noa_gpui_platform::Detached, text: &mut TextStore) {
        let mut detached = Some(detached);
        self.with_demos(text, |demo, cx| demo.adopt(cx, &mut detached));
    }

    #[cfg(feature = "native")]
    fn file_dialog_finished(&mut self, result: FileDialogResult, text: &mut TextStore) {
        self.with_demos(text, |demo, cx| demo.file_dialog_finished(cx, &result));
    }

    fn take_file_transfers(&mut self) -> Vec<noa_gpui_platform::FileTransfer> {
        let mut transfers = std::mem::take(&mut self.file_transfers);
        self.awaiting.extend(transfers.iter().map(|_| false));
        self.awaiting.extend(self.pdf_exports.iter().map(|_| true));
        transfers.append(&mut self.pdf_exports);
        transfers
    }

    fn file_transfer_finished(
        &mut self,
        result: noa_gpui_platform::FileTransferResult,
        text: &mut TextStore,
    ) {
        if self.awaiting.pop_front() == Some(true) {
            self.pdf_exported(&result);
            return;
        }
        self.with_demos(text, |demo, cx| demo.file_transfer_finished(cx, &result));
    }

    #[cfg(feature = "native")]
    fn take_alerts(&mut self) -> Vec<AlertRequest> {
        std::mem::take(&mut self.alerts)
    }

    #[cfg(feature = "native")]
    fn alert_finished(&mut self, result: AlertResult, text: &mut TextStore) {
        self.with_demos(text, |demo, cx| demo.alert_finished(cx, result));
    }

    fn after_input(&mut self) {
        if self.tree.theme().appearance != self.system_appearance {
            self.follow_system = false;
        }
        // The theme section's buttons change what the View menu checks.
        self.refresh_menus();
        AnchorNav::sync(&mut self.tree, self.nav);
        self.mark_what_is_read();
        self.follow_the_focus_until_the_palette_has_closed();
        for demo in &mut self.demos {
            demo.after_input(&mut self.tree);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y_audit::{describe, unnamed_controls};
    use noa_gpui_scene::{ImageId, Size};
    use noa_gpui_text::FontOptions;

    #[test]
    fn every_control_has_an_accessible_name() {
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
        catalog.tree.prepare(Size::new(1280.0, 800.0), &mut text);
        let unnamed: Vec<String> = unnamed_controls(&catalog.tree)
            .into_iter()
            .map(|c| describe(&catalog.tree, c))
            .collect();
        eprintln!("AUDIT catalog unnamed {}", unnamed.len());
        assert!(
            unnamed.is_empty(),
            "controls without a name:\n{}",
            unnamed.join("\n")
        );
    }

    #[test]
    fn the_palette_runs_the_app_menus_items_including_those_in_submenus() {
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
        catalog.tree.prepare(Size::new(1280.0, 800.0), &mut text);
        catalog.open_palette();
        let (id, _) = catalog.palette.clone().unwrap();
        let titles: Vec<String> = catalog
            .tree
            .get::<CommandPalette>(id)
            .unwrap()
            .commands()
            .iter()
            .map(|c| c.title().to_owned())
            .collect();
        assert!(titles.iter().any(|t| t == "Go to Top"));
        assert!(titles.iter().any(|t| t == "Appearance: Dark"));
        assert!(!titles.iter().any(|t| t == "Command Palette…"));
        catalog.tree.prepare(Size::new(1280.0, 800.0), &mut text);
        assert_ne!(catalog.tree.theme().appearance, Appearance::Dark);
        catalog.dispatch(Event::Text("Appearance: Dark".into()), &mut text);
        let modifiers = noa_gpui_core::Modifiers::default();
        catalog.dispatch(
            Event::KeyDown {
                key: noa_gpui_core::Key::Enter,
                modifiers,
            },
            &mut text,
        );
        assert_eq!(catalog.tree.theme().appearance, Appearance::Dark);

        // Once the palette has gone, it opens again without offering first the
        // appearance now in effect, which choosing would not change.
        let viewport = Size::new(1280.0, 800.0);
        settle(&mut catalog, &mut text, viewport);
        catalog.open_palette();
        let (id, _) = catalog.palette.clone().unwrap();
        let palette = catalog.tree.get::<CommandPalette>(id).unwrap();
        let first = palette.highlighted().unwrap();
        assert_ne!(palette.commands()[first].title(), "Appearance: Dark");
    }

    #[test]
    fn the_files_table_filters_by_kind_and_its_status_counts_the_rows_shown() {
        use noa_gpui_core::widgets::{Label, TableView};
        use noa_gpui_core::{Key, Modifiers, PointerButton, ViewState};
        let build = || {
            let mut next = 0;
            let assets = Assets::generate(|_, _, _| {
                next += 1;
                ImageId(next)
            });
            Catalog::new(&assets)
        };
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let viewport = Size::new(1280.0, 800.0);
        let find = |catalog: &Catalog| {
            let mut ids = vec![catalog.tree.root().unwrap()];
            let (mut files, mut labels) = (None, Vec::new());
            while let Some(id) = ids.pop() {
                if catalog.tree.accessible_label(id) == Some("Files") {
                    files = Some(id);
                }
                if catalog.tree.get::<Label>(id).is_some() {
                    labels.push(id);
                }
                ids.extend_from_slice(catalog.tree.children(id));
            }
            (files.expect("the files table"), labels)
        };
        let says = |catalog: &Catalog, labels: &[WidgetId], status: &str| {
            labels.iter().any(|&l| {
                catalog
                    .tree
                    .get::<Label>(l)
                    .is_some_and(|l| l.text() == status)
            })
        };
        let mut catalog = build();
        catalog.tree.prepare(viewport, &mut text);
        let index = catalog.section_index("Table view").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        let (files, labels) = find(&catalog);
        let r = catalog.tree.window_rect(files).unwrap();
        let send = |catalog: &mut Catalog, text: &mut TextStore, event: Event| {
            catalog.dispatch(event, text);
            catalog.tree.prepare(viewport, text);
        };
        let key = |catalog: &mut Catalog, text: &mut TextStore, key: Key| {
            let modifiers = Modifiers::default();
            catalog.dispatch(Event::KeyDown { key, modifiers }, text);
            catalog.tree.prepare(viewport, text);
        };
        // Right-click Kind's header (Name is 200 wide, Size 120) and filter by values.
        let kind = Point::new(r.x + 1.0 + 330.0, r.y + 14.0);
        let button = PointerButton::Secondary;
        send(
            &mut catalog,
            &mut text,
            Event::PointerDown { pos: kind, button },
        );
        send(
            &mut catalog,
            &mut text,
            Event::PointerUp { pos: kind, button },
        );
        send(&mut catalog, &mut text, Event::Text("f".into()));
        key(&mut catalog, &mut text, Key::Enter);

        // Search for Archive, uncheck what is listed, and apply.
        send(&mut catalog, &mut text, Event::Text("arch".into()));
        key(&mut catalog, &mut text, Key::ArrowDown);
        key(&mut catalog, &mut text, Key::Space);
        key(&mut catalog, &mut text, Key::Enter);
        let table = catalog.tree.get::<TableView>(files).unwrap();
        assert_eq!(table.matching_row_count(), 80_000);
        let hidden: Vec<&str> = table
            .hidden_values(2)
            .unwrap()
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(hidden, ["Archive"]);
        assert!(
            says(
                &catalog,
                &labels,
                "80000 of 100000 rows · 0 selected · filtered by Kind"
            ),
            "the status counts the rows shown"
        );

        // The filter comes back with the view state, and the status follows it.
        let state = ViewState::parse(&catalog.tree.view_state().to_text());
        assert!(
            state
                .get("catalog.files")
                .is_some_and(|s| s.contains("hide2:Archive")),
            "{state:?}"
        );
        let mut next = build();
        next.tree.restore_view_state(state);
        next.tree.prepare(viewport, &mut text);
        let (files, labels) = find(&next);
        let table = next.tree.get::<TableView>(files).unwrap();
        assert_eq!(table.matching_row_count(), 80_000);
        send(
            &mut next,
            &mut text,
            Event::PointerMove {
                pos: Point::new(5.0, 5.0),
            },
        );
        assert!(says(
            &next,
            &labels,
            "80000 of 100000 rows · 0 selected · filtered by Kind"
        ));
    }

    #[test]
    fn the_catalog_reopens_at_the_section_and_sort_it_was_left_with() {
        use noa_gpui_core::ViewState;
        use noa_gpui_core::widgets::{ScrollView, TableView};
        let build = || {
            let mut next = 0;
            let assets = Assets::generate(|_, _, _| {
                next += 1;
                ImageId(next)
            });
            Catalog::new(&assets)
        };
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let viewport = Size::new(1280.0, 800.0);
        let mut catalog = build();
        catalog.tree.prepare(viewport, &mut text);
        catalog.scroll_to(5);
        catalog.tree.prepare(viewport, &mut text);
        let offset = catalog
            .tree
            .get::<ScrollView>(catalog.scroll)
            .unwrap()
            .offset();
        assert!(offset > 0.0);
        let mut state = ViewState::parse(&catalog.tree.view_state().to_text());
        state.set("catalog.files", "columns:4;sort:1,desc");

        let mut next = build();
        next.tree.restore_view_state(state);
        next.tree.prepare(viewport, &mut text);
        let restored = next.tree.get::<ScrollView>(next.scroll).unwrap().offset();
        assert!((restored - offset).abs() < 0.01, "{restored} vs {offset}");
        let mut stack = vec![next.tree.root().unwrap()];
        let mut files = None;
        while let Some(id) = stack.pop() {
            if next.tree.autosave_name(id) == Some("catalog.files") {
                files = Some(id);
            }
            stack.extend_from_slice(next.tree.children(id));
        }
        let files = files.expect("the files table is named");
        assert_eq!(
            next.tree.get::<TableView>(files).unwrap().sort_column(),
            Some((1, false))
        );
    }

    #[test]
    fn the_project_outline_adds_names_and_deletes_folders() {
        use noa_gpui_core::widgets::{Button, OutlineView};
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
        let index = catalog.section_index("Outline view").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        let mut ids = vec![catalog.tree.root().unwrap()];
        let (mut outline, mut buttons) = (None, Vec::new());
        while let Some(id) = ids.pop() {
            if catalog.tree.autosave_name(id) == Some("catalog.project-files") {
                outline = Some(id);
            }
            if let Some(b) = catalog.tree.get::<Button>(id)
                && matches!(b.label(), "New Folder" | "Delete")
            {
                buttons.push((b.label().to_owned(), id));
            }
            ids.extend_from_slice(catalog.tree.children(id));
        }
        let outline = outline.expect("the project outline is named");
        let button = |name: &str| buttons.iter().find(|(n, _)| n == name).unwrap().1;
        let click = |catalog: &mut Catalog, text: &mut TextStore, id: WidgetId| {
            let r = catalog.tree.window_rect(id).unwrap();
            let pos = noa_gpui_scene::Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
            let button = noa_gpui_core::PointerButton::Primary;
            catalog.dispatch(Event::PointerDown { pos, button }, text);
            catalog.dispatch(Event::PointerUp { pos, button }, text);
            catalog.tree.prepare(viewport, text);
        };
        let count = |c: &Catalog| c.tree.get::<OutlineView>(outline).unwrap().item_count();
        let before = count(&catalog);

        catalog
            .tree
            .update::<OutlineView, _>(outline, |v, cx| v.set_filter_text(cx, "lib"));
        click(&mut catalog, &mut text, button("New Folder"));
        assert!(
            !catalog
                .tree
                .get::<OutlineView>(outline)
                .unwrap()
                .is_filtered()
        );
        assert_eq!(count(&catalog), before + 1);
        let view = catalog.tree.get::<OutlineView>(outline).unwrap();
        let new = view.renaming().expect("the new folder is being named");
        assert_eq!(view.parent(new), None);
        assert_eq!(view.selected_items(), [new]);
        catalog.dispatch(Event::Text("assets".into()), &mut text);
        let modifiers = noa_gpui_core::Modifiers::default();
        let key = noa_gpui_core::Key::Enter;
        catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
        let view = catalog.tree.get::<OutlineView>(outline).unwrap();
        assert_eq!(view.title(new), "assets");
        assert!(view.renaming().is_none());

        // Deleting asks first, and Return (the default, Cancel) keeps the folder.
        let alerts = |c: &Catalog| {
            c.tree
                .overlays()
                .filter(|&o| c.tree.get::<noa_gpui_core::widgets::Alert>(o).is_some())
                .count()
        };
        let press = |catalog: &mut Catalog, text: &mut TextStore, key| {
            let modifiers = noa_gpui_core::Modifiers::default();
            catalog.dispatch(Event::KeyDown { key, modifiers }, text);
            catalog.tree.prepare(viewport, text);
        };
        click(&mut catalog, &mut text, button("Delete"));
        assert_eq!(alerts(&catalog), 1, "Delete asks before deleting");
        assert_eq!(count(&catalog), before + 1, "nothing is gone while it asks");
        press(&mut catalog, &mut text, noa_gpui_core::Key::Enter);
        assert_eq!(count(&catalog), before + 1, "Return keeps the folder");
        for now in [10.0, 11.0] {
            catalog.animate(now, &mut text);
        }
        catalog.tree.prepare(viewport, &mut text);
        assert_eq!(alerts(&catalog), 0);
        let view = catalog.tree.get::<OutlineView>(outline).unwrap();
        assert_eq!(view.selected_items(), [new], "the selection is kept");

        click(&mut catalog, &mut text, button("Delete"));
        press(&mut catalog, &mut text, noa_gpui_core::Key::Tab);
        press(&mut catalog, &mut text, noa_gpui_core::Key::Space);
        assert_eq!(count(&catalog), before);
        let view = catalog.tree.get::<OutlineView>(outline).unwrap();
        assert!(!view.items().iter().any(|i| i.title() == "assets"));
    }

    #[test]
    fn document_tabs_open_and_ask_before_closing_a_changed_one() {
        use noa_gpui_core::widgets::{Alert, TabView, TextArea};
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
        let index = catalog.section_index("Tab view").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        let mut ids = vec![catalog.tree.root().unwrap()];
        let mut tabs = None;
        while let Some(id) = ids.pop() {
            if catalog.tree.get::<TabView>(id).is_some_and(|t| {
                t.titles()
                    .first()
                    .is_some_and(|t| t.starts_with("Untitled"))
            }) {
                tabs = Some(id);
            }
            ids.extend_from_slice(catalog.tree.children(id));
        }
        let tabs = tabs.expect("the document tabs");
        let act = |catalog: &mut Catalog, text: &mut TextStore, item: usize| {
            use noa_gpui_core::accesskit;
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node: noa_gpui_core::access_item_id(tabs, item),
                data: None,
            };
            catalog.tree.accessibility_action(&request, text);
            for message in catalog.tree.take_messages() {
                catalog.handle(message, text);
            }
            catalog.tree.prepare(viewport, text);
        };
        let key = |catalog: &mut Catalog, text: &mut TextStore, key: noa_gpui_core::Key| {
            let modifiers = noa_gpui_core::Modifiers::default();
            catalog.dispatch(Event::KeyDown { key, modifiers }, text);
            catalog.tree.prepare(viewport, text);
        };
        let titles = |c: &Catalog| c.tree.get::<TabView>(tabs).unwrap().titles().to_vec();
        assert_eq!(titles(&catalog), ["Untitled 1", "Untitled 2"]);
        // "+" (the item after the two tabs and their close buttons) opens a third.
        act(&mut catalog, &mut text, 4);
        assert_eq!(titles(&catalog), ["Untitled 1", "Untitled 2", "Untitled 3"]);
        let page = TabView::page(&catalog.tree, tabs, 2).unwrap();
        assert!(catalog.tree.get::<TextArea>(page).is_some());
        catalog.tree.set_focus(Some(page));
        catalog.dispatch(Event::Text("draft".into()), &mut text);
        catalog.tree.prepare(viewport, &mut text);
        assert!(catalog.tree.get::<TabView>(tabs).unwrap().is_modified(2));
        let draft = catalog
            .tree
            .get::<TextArea>(page)
            .unwrap()
            .text()
            .to_owned();
        let alerts = |c: &Catalog| {
            c.tree
                .overlays()
                .filter(|&o| c.tree.get::<Alert>(o).is_some())
                .count()
        };
        catalog.tree.set_focus(Some(tabs));
        key(&mut catalog, &mut text, noa_gpui_core::Key::Delete);
        assert_eq!(alerts(&catalog), 1);
        let update = catalog.tree.accessibility_update(1.0);
        let prompt = update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == noa_gpui_core::accesskit::Role::AlertDialog)
            .unwrap();
        assert!(
            prompt
                .1
                .description()
                .unwrap_or_default()
                .contains("This demo does not save documents"),
            "the demo must not promise to save a document it will discard"
        );
        let buttons: Vec<_> = update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == noa_gpui_core::accesskit::Role::Button)
            .filter_map(|(_, node)| node.label())
            .collect();
        assert!(buttons.contains(&"Simulate Save"));
        assert!(buttons.contains(&"Don’t Save"));
        assert!(buttons.contains(&"Cancel"));
        key(&mut catalog, &mut text, noa_gpui_core::Key::Escape);
        for now in [10.0, 11.0] {
            catalog.animate(now, &mut text);
        }
        catalog.tree.prepare(viewport, &mut text);
        assert_eq!(alerts(&catalog), 0);
        assert_eq!(titles(&catalog).len(), 3, "Cancel keeps the tab");
        assert_eq!(catalog.tree.get::<TextArea>(page).unwrap().text(), draft);
        assert!(catalog.tree.get::<TabView>(tabs).unwrap().is_modified(2));
        catalog.tree.set_focus(Some(tabs));
        key(&mut catalog, &mut text, noa_gpui_core::Key::Delete);
        key(&mut catalog, &mut text, noa_gpui_core::Key::Enter);
        assert_eq!(titles(&catalog), ["Untitled 1", "Untitled 2"]);
        assert!(!catalog.tree.contains(page));
        for now in [20.0, 21.0] {
            catalog.animate(now, &mut text);
        }
        // An unchanged tab closes without asking (Close Untitled 1).
        act(&mut catalog, &mut text, 2);
        assert_eq!(alerts(&catalog), 0);
        assert_eq!(titles(&catalog), ["Untitled 2"]);
    }

    #[test]
    fn the_data_grid_finds_and_replaces_through_its_find_bar() {
        use noa_gpui_core::widgets::{Chart, FindBar, Label, TableText, TableView};
        use noa_gpui_core::{Key, Modifiers};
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
        let index = catalog.section_index("Data grid").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        let mut ids = vec![catalog.tree.root().unwrap()];
        let (mut grid, mut labels) = (None, Vec::new());
        while let Some(id) = ids.pop() {
            if catalog.tree.accessible_label(id) == Some("Figures by region") {
                grid = Some(id);
            }
            if catalog.tree.get::<Label>(id).is_some() {
                labels.push(id);
            }
            ids.extend_from_slice(catalog.tree.children(id));
        }
        let grid = grid.expect("the data grid");
        let bar = catalog
            .tree
            .children(catalog.tree.parent(grid).unwrap())
            .iter()
            .copied()
            .find(|&id| catalog.tree.get::<FindBar>(id).is_some())
            .expect("the grid's find bar");
        assert!(catalog.tree.is_hidden(bar));
        let key = |catalog: &mut Catalog, text: &mut TextStore, key: Key, command: bool| {
            let modifiers = Modifiers {
                command,
                ..Default::default()
            };
            catalog.dispatch(Event::KeyDown { key, modifiers }, text);
            catalog.tree.prepare(viewport, text);
        };

        // ⌘F in the grid opens its find bar; the query goes to the matching cell.
        catalog.tree.set_focus(Some(grid));
        key(&mut catalog, &mut text, Key::Char('f'), true);
        assert!(!catalog.tree.is_hidden(bar));
        assert_eq!(catalog.tree.focused(), Some(bar));
        catalog.dispatch(Event::Text("120".into()), &mut text);
        catalog.tree.prepare(viewport, &mut text);
        let status = catalog.tree.get::<FindBar>(bar).unwrap().status().clone();
        assert_eq!((status.total, status.current), (1, Some(0)));
        let table = catalog.tree.get::<TableView>(grid).unwrap();
        assert_eq!(table.focused_cell(), Some((0, 1)));

        // Return in the replace field replaces it: the grid, the app's copy and the
        // status all see the edit, and it can be undone.
        key(&mut catalog, &mut text, Key::Tab, false);
        catalog.dispatch(Event::Text("999".into()), &mut text);
        key(&mut catalog, &mut text, Key::Enter, false);
        let table = catalog.tree.get::<TableView>(grid).unwrap();
        assert!(
            table.export_text(TableText::Csv).contains("\nNorth,999,"),
            "{}",
            table.export_text(TableText::Csv)
        );
        assert!(table.can_undo());
        assert!(
            labels.iter().any(|&l| catalog
                .tree
                .get::<Label>(l)
                .is_some_and(|l| l.text() == "replaced in 1 cell")),
            "the status says what changed"
        );
        // The chart is drawn from the app's copy of the rows: it shows the new value.
        let chart = catalog
            .tree
            .children(
                catalog
                    .tree
                    .parent(catalog.tree.parent(grid).unwrap())
                    .unwrap(),
            )
            .iter()
            .copied()
            .find(|&id| catalog.tree.get::<Chart>(id).is_some())
            .expect("the grid's chart");
        let series = &catalog.tree.get::<Chart>(chart).unwrap().series_list()[0];
        assert_eq!(series.values[0], 999.0);

        // A match in another region takes the chart there.
        let north = catalog.tree.get::<Chart>(chart).unwrap().series_list()[0]
            .name
            .clone();
        // Back to the find field, and a query for another region.
        let shift_tab = Modifiers {
            shift: true,
            ..Default::default()
        };
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Tab,
                modifiers: shift_tab,
            },
            &mut text,
        );
        let select_all = Modifiers {
            command: true,
            ..Default::default()
        };
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Char('a'),
                modifiers: select_all,
            },
            &mut text,
        );
        catalog.dispatch(Event::Text("South".into()), &mut text);
        catalog.tree.prepare(viewport, &mut text);
        let table = catalog.tree.get::<TableView>(grid).unwrap();
        let (row, _) = table.focused_cell().unwrap();
        let series = &catalog.tree.get::<Chart>(chart).unwrap().series_list()[0];
        assert_ne!(series.name, north);
        assert_eq!(
            series.name,
            table
                .export_text(TableText::Csv)
                .lines()
                .nth(row + 1)
                .unwrap()
                .split(',')
                .next()
                .unwrap()
        );

        // Escape closes the bar and gives the grid the focus back, marks cleared.
        key(&mut catalog, &mut text, Key::Escape, false);
        assert!(catalog.tree.is_hidden(bar));
        assert_eq!(catalog.tree.focused(), Some(grid));
        assert_eq!(
            catalog.tree.get::<TableView>(grid).unwrap().found_cell(),
            None
        );

        // Selecting cells adds them up in the status, as a spreadsheet does.
        key(&mut catalog, &mut text, Key::Char('a'), true);
        let status = labels
            .iter()
            .filter_map(|&l| catalog.tree.get::<Label>(l))
            .map(|l| l.text().to_owned())
            .find(|t| t.starts_with("56 cells selected"))
            .expect("the status of the selection");
        assert!(
            status.contains(" · Sum ") && status.ends_with(" · Count 56"),
            "{status}"
        );
    }

    #[test]
    fn the_data_grid_exports_and_imports_csv_through_file_transfers() {
        use noa_gpui_core::widgets::{Button, Label, TableText, TableView};
        use noa_gpui_platform::{FileTransfer, FileTransferResult, OpenedFile};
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
        let index = catalog.section_index("Data grid").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        let mut ids = vec![catalog.tree.root().unwrap()];
        let (mut grid, mut buttons, mut labels) = (None, Vec::new(), Vec::new());
        while let Some(id) = ids.pop() {
            if catalog.tree.accessible_label(id) == Some("Figures by region") {
                grid = Some(id);
            }
            if let Some(b) = catalog.tree.get::<Button>(id) {
                buttons.push((b.label().to_owned(), id));
            }
            if catalog.tree.get::<Label>(id).is_some() {
                labels.push(id);
            }
            ids.extend_from_slice(catalog.tree.children(id));
        }
        let grid = grid.expect("the data grid");
        let button = |name: &str| buttons.iter().find(|(n, _)| n == name).unwrap().1;
        // As assistive technology (or the Web's ARIA mirror) presses a button.
        let click = |catalog: &mut Catalog, text: &mut TextStore, id: WidgetId| {
            use noa_gpui_core::accesskit;
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node: noa_gpui_core::access_id(id),
                data: None,
            };
            catalog.tree.accessibility_action(&request, text);
            for message in catalog.tree.take_messages() {
                catalog.handle(message, text);
            }
            catalog.tree.prepare(viewport, text);
        };
        let shows = |c: &Catalog, wanted: &str| {
            labels
                .iter()
                .any(|&l| c.tree.get::<Label>(l).is_some_and(|l| l.text() == wanted))
        };
        let csv = |c: &Catalog| {
            c.tree
                .get::<TableView>(grid)
                .unwrap()
                .export_text(TableText::Csv)
        };

        // Export: the grid as CSV, with a header row, offered as figures.csv.
        click(&mut catalog, &mut text, button("Export CSV…"));
        let transfers = catalog.take_file_transfers();
        let [
            FileTransfer::Save {
                file_name,
                contents,
                filters,
                ..
            },
        ] = transfers.as_slice()
        else {
            panic!("one save: {transfers:?}");
        };
        assert_eq!(file_name, "figures.csv");
        assert_eq!(filters, &[("CSV".to_owned(), vec!["csv".to_owned()])]);
        let exported = String::from_utf8(contents.clone()).unwrap();
        assert!(exported.starts_with("Region,Jan,Feb,Mar,Apr,May,Jun\nNorth,120,"));
        assert_eq!(exported, csv(&catalog) + "\n");
        catalog.file_transfer_finished(
            FileTransferResult::Saved {
                name: "figures.csv".into(),
                path: None,
            },
            &mut text,
        );
        assert!(shows(&catalog, "exported 8 rows to figures.csv"));

        // Import: what the export wrote, changed in a spreadsheet, with its BOM.
        click(&mut catalog, &mut text, button("Import CSV…"));
        let transfers = catalog.take_file_transfers();
        assert!(
            matches!(
                transfers.as_slice(),
                [FileTransfer::Open {
                    multiple: false,
                    ..
                }]
            ),
            "{transfers:?}"
        );
        let changed = exported.replacen("North,120,", "Northeast,999,", 1);
        let file = |name: &str, contents: &[u8]| OpenedFile {
            name: name.into(),
            path: None,
            contents: contents.to_vec(),
        };
        let mut bytes = "\u{feff}".as_bytes().to_vec();
        bytes.extend_from_slice(changed.as_bytes());
        catalog.file_transfer_finished(
            FileTransferResult::Opened(vec![file("figures.csv", &bytes)]),
            &mut text,
        );
        assert!(shows(&catalog, "imported 8 regions from figures.csv"));
        assert!(
            csv(&catalog).contains("\nNortheast,999,"),
            "{}",
            csv(&catalog)
        );
        assert!(!catalog.tree.get::<TableView>(grid).unwrap().can_undo());

        // Tab-separated text, as a spreadsheet's copy saved to a file.
        click(&mut catalog, &mut text, button("Import CSV…"));
        let _ = catalog.take_file_transfers();
        catalog.file_transfer_finished(
            FileTransferResult::Opened(vec![file("copied.tsv", b"Hills\t1\t2\n")]),
            &mut text,
        );
        assert!(shows(&catalog, "imported 1 regions from copied.tsv"));
        assert_eq!(catalog.tree.get::<TableView>(grid).unwrap().row_count(), 1);

        // Files the grid cannot show leave it as it was and say why.
        let before = csv(&catalog);
        for (result, status) in [
            (
                FileTransferResult::Opened(vec![file("empty.csv", b"Region,Jan\n")]),
                "could not import empty.csv: the file has no rows",
            ),
            (
                FileTransferResult::Opened(vec![file("binary.csv", b"\xff\xfe\0")]),
                "could not import binary.csv: it is not UTF-8 text",
            ),
            (
                FileTransferResult::Failed("permission denied".into()),
                "could not import: permission denied",
            ),
            (FileTransferResult::Cancelled, "cancelled"),
        ] {
            click(&mut catalog, &mut text, button("Import CSV…"));
            let _ = catalog.take_file_transfers();
            catalog.file_transfer_finished(result, &mut text);
            assert!(shows(&catalog, status), "{status}");
            assert_eq!(csv(&catalog), before);
        }
        // An answer nobody asked for is ignored.
        catalog.file_transfer_finished(FileTransferResult::Failed("late".into()), &mut text);
        assert!(!shows(&catalog, "could not import: late"));
    }

    #[test]
    fn a_month_dragged_in_the_data_grid_exports_in_its_place_and_imports_back_by_title() {
        use noa_gpui_core::widgets::{Button, Label, TABLE_HEADER, TableText, TableView};
        use noa_gpui_core::{Event, PointerButton};
        use noa_gpui_platform::{FileTransfer, FileTransferResult, OpenedFile};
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
        Screen::prepare(&mut catalog, viewport, &mut text);
        let index = catalog.section_index("Data grid").unwrap();
        catalog.scroll_to(index);
        settle(&mut catalog, &mut text, viewport);
        let mut ids = vec![catalog.tree.root().unwrap()];
        let (mut grid, mut buttons, mut labels) = (None, Vec::new(), Vec::new());
        while let Some(id) = ids.pop() {
            if catalog.tree.accessible_label(id) == Some("Figures by region") {
                grid = Some(id);
            }
            if let Some(b) = catalog.tree.get::<Button>(id) {
                buttons.push((b.label().to_owned(), id));
            }
            if catalog.tree.get::<Label>(id).is_some() {
                labels.push(id);
            }
            ids.extend_from_slice(catalog.tree.children(id));
        }
        let grid = grid.expect("the data grid");
        let shows = |c: &Catalog, wanted: &str| {
            labels
                .iter()
                .any(|&l| c.tree.get::<Label>(l).is_some_and(|l| l.text() == wanted))
        };
        let csv = |c: &Catalog| {
            c.tree
                .get::<TableView>(grid)
                .unwrap()
                .export_text(TableText::Csv)
        };
        let before = csv(&catalog);
        let send = |catalog: &mut Catalog, text: &mut TextStore, event: Event| {
            catalog.dispatch(event, text);
            for message in catalog.tree.take_messages() {
                catalog.handle(message, text);
            }
            Screen::prepare(catalog, viewport, text);
        };

        // Mar's header (Region 104 wide, then 80 a month) dragged onto Jan's left half.
        let r = catalog.tree.window_rect(grid).unwrap();
        let y = r.y + TABLE_HEADER / 2.0;
        let (mar, jan) = (r.x + 1.0 + 104.0 + 160.0 + 40.0, r.x + 1.0 + 104.0 + 20.0);
        let button = PointerButton::Primary;
        let pos = noa_gpui_scene::Point::new(mar, y);
        send(&mut catalog, &mut text, Event::PointerDown { pos, button });
        for x in [mar - 60.0, jan] {
            let pos = noa_gpui_scene::Point::new(x, y);
            send(&mut catalog, &mut text, Event::PointerMove { pos });
        }
        let pos = noa_gpui_scene::Point::new(jan, y);
        send(&mut catalog, &mut text, Event::PointerUp { pos, button });
        assert_eq!(
            catalog.tree.get::<TableView>(grid).unwrap().column_order(),
            [0, 3, 1, 2, 4, 5, 6]
        );
        assert!(shows(&catalog, "Mar moved to column 2 of 7"));

        // Export writes what is shown; importing it puts each month back in its column.
        let click = |catalog: &mut Catalog, text: &mut TextStore, name: &str| {
            use noa_gpui_core::accesskit;
            let id = buttons.iter().find(|(n, _)| n == name).unwrap().1;
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node: noa_gpui_core::access_id(id),
                data: None,
            };
            catalog.tree.accessibility_action(&request, text);
            for message in catalog.tree.take_messages() {
                catalog.handle(message, text);
            }
            catalog.tree.prepare(viewport, text);
            catalog.take_file_transfers()
        };
        let transfers = click(&mut catalog, &mut text, "Export CSV…");
        let [FileTransfer::Save { contents, .. }] = transfers.as_slice() else {
            panic!("one save: {transfers:?}");
        };
        let exported = String::from_utf8(contents.clone()).unwrap();
        assert!(exported.starts_with("Region,Mar,Jan,Feb,Apr"), "{exported}");
        catalog.file_transfer_finished(
            FileTransferResult::Saved {
                name: "moved.csv".into(),
                path: None,
            },
            &mut text,
        );
        click(&mut catalog, &mut text, "Import CSV…");
        catalog.file_transfer_finished(
            FileTransferResult::Opened(vec![OpenedFile {
                name: "moved.csv".into(),
                path: None,
                contents: exported.clone().into_bytes(),
            }]),
            &mut text,
        );
        assert!(shows(&catalog, "imported 8 regions from moved.csv"));
        assert_eq!(
            csv(&catalog) + "\n",
            exported,
            "the same figures in the same places"
        );
        // With the columns back in their first order, the figures are the first ones.
        catalog
            .tree
            .update::<TableView, _>(grid, |t, cx| t.move_column(cx, 3, 3))
            .unwrap();
        assert_eq!(csv(&catalog), before);

        // Asked twice: the first chooser gives way to the second, whose file is read.
        click(&mut catalog, &mut text, "Import CSV…");
        click(&mut catalog, &mut text, "Import CSV…");
        catalog.file_transfer_finished(FileTransferResult::Cancelled, &mut text);
        catalog.file_transfer_finished(
            FileTransferResult::Opened(vec![OpenedFile {
                name: "second.csv".into(),
                path: None,
                contents: b"North,1,2,3,4,5,6\n".to_vec(),
            }]),
            &mut text,
        );
        assert!(shows(&catalog, "imported 1 regions from second.csv"));
    }

    #[test]
    fn export_as_pdf_saves_the_window_with_its_images_and_says_where() {
        use noa_gpui_core::widgets::Toast;
        use noa_gpui_platform::{FileTransfer, FileTransferResult};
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
        // Where the banner image shows.
        let index = catalog.section_index("Visual effect view").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        // The palette lists it with the other menu items.
        catalog.open_palette();
        let (palette, _) = catalog.palette.clone().unwrap();
        assert!(
            catalog
                .tree
                .get::<CommandPalette>(palette)
                .unwrap()
                .commands()
                .iter()
                .any(|c| c.title() == "Export as PDF…")
        );
        catalog.tree.close_overlay(palette, &mut text);

        catalog.perform("File", "Export as PDF…", &mut text);
        assert!(
            catalog.take_file_transfers().is_empty(),
            "written in the next frame"
        );
        assert!(Screen::prepare(&mut catalog, viewport, &mut text));
        let transfers = catalog.take_file_transfers();
        let [
            FileTransfer::Save {
                file_name,
                contents,
                filters,
                ..
            },
        ] = transfers.as_slice()
        else {
            panic!("one save: {transfers:?}");
        };
        assert_eq!(file_name, "catalog.pdf");
        assert_eq!(filters, &[("PDF".to_owned(), vec!["pdf".to_owned()])]);
        let pdf = String::from_utf8_lossy(contents);
        assert!(pdf.starts_with("%PDF-"), "a PDF file");
        assert!(
            pdf.contains("/MediaBox [0 0 1280 800]"),
            "the window's size"
        );
        assert!(pdf.contains("/Subtype /Image"), "the banner is embedded");
        assert!(pdf.trim_end().ends_with("%%EOF"));

        let toasts = |c: &Catalog| -> Vec<String> {
            // Toasts sit in a stack overlay.
            c.tree
                .overlays()
                .flat_map(|o| c.tree.children(o).iter().copied())
                .filter_map(|t| c.tree.get::<Toast>(t))
                .map(|t| t.message().to_owned())
                .collect()
        };
        catalog.file_transfer_finished(
            FileTransferResult::Saved {
                name: "catalog.pdf".into(),
                path: None,
            },
            &mut text,
        );
        assert_eq!(toasts(&catalog), ["Saved the window as catalog.pdf"]);

        // A section's transfer asked for in the same frame is answered first, and goes
        // to the section, not to the PDF.
        catalog
            .file_transfers
            .push(FileTransfer::open("Other", "CSV", &["csv"]));
        catalog.perform("File", "Export as PDF…", &mut text);
        Screen::prepare(&mut catalog, viewport, &mut text);
        assert_eq!(catalog.take_file_transfers().len(), 2);
        assert_eq!(catalog.awaiting, [false, true]);
        catalog.file_transfer_finished(FileTransferResult::Failed("disk full".into()), &mut text);
        assert!(
            !toasts(&catalog)
                .iter()
                .any(|t| t == "Could not save the PDF: disk full")
        );
        catalog.file_transfer_finished(FileTransferResult::Failed("disk full".into()), &mut text);
        assert!(
            toasts(&catalog)
                .iter()
                .any(|t| t == "Could not save the PDF: disk full")
        );
        assert!(catalog.awaiting.is_empty());
    }

    fn catalog_at(width: f32) -> (Catalog, TextStore, Size) {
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
        let viewport = Size::new(width, 800.0);
        Screen::prepare(&mut catalog, viewport, &mut text);
        (catalog, text, viewport)
    }

    fn click(catalog: &mut Catalog, text: &mut TextStore, id: WidgetId, viewport: Size) {
        let pos = crate::bench::center_of(&catalog.tree, id);
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, text);
        catalog.dispatch(Event::PointerUp { pos, button }, text);
        Screen::prepare(catalog, viewport, text);
    }

    /// A second of frames, so what slides in or out has finished.
    fn settle(catalog: &mut Catalog, text: &mut TextStore, viewport: Size) {
        let mut now = catalog.tree.now();
        for _ in 0..60 {
            now += 1.0 / 60.0;
            catalog.tree.animate(now, text);
            Screen::prepare(catalog, viewport, text);
            for message in catalog.tree.take_messages() {
                Screen::handle(catalog, message, text);
            }
        }
    }

    fn found(catalog: &Catalog) -> Vec<String> {
        let (id, _) = catalog.palette.clone().unwrap();
        let palette = catalog.tree.get::<CommandPalette>(id).unwrap();
        palette
            .matches()
            .into_iter()
            .map(|i| palette.commands()[i].title().to_owned())
            .collect()
    }

    #[test]
    fn the_header_search_box_finds_sections_by_the_api_they_show() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let button = catalog.search_button;
        click(&mut catalog, &mut text, button, viewport);
        assert!(
            catalog.palette.is_some(),
            "the search box opened no palette"
        );
        catalog.dispatch(Event::Text("table".into()), &mut text);
        let titles = found(&catalog);
        assert_eq!(titles[0], "Table view");
        // Sections that show a table without saying so in their title.
        for section in ["Data grid", "Grouping", "Remote rows"] {
            assert!(
                titles.iter().any(|t| t == section),
                "{section} in {titles:?}"
            );
        }
        // Nothing found only by letters scattered across its words.
        for noise in ["Button", "Label"] {
            assert!(!titles.iter().any(|t| t == noise), "{titles:?}");
        }

        catalog.dispatch(
            Event::KeyDown {
                key: noa_gpui_core::Key::Escape,
                modifiers: Default::default(),
            },
            &mut text,
        );
        settle(&mut catalog, &mut text, viewport);
        assert!(!catalog.tree.contains(catalog.palette.clone().unwrap().0));
        let button = catalog.search_button;
        click(&mut catalog, &mut text, button, viewport);
        catalog.dispatch(Event::Text("kbd".into()), &mut text);
        // The widget is `Kbd`; the section is called Keycaps.
        let titles = found(&catalog);
        assert!(titles.iter().take(3).any(|t| t == "Keycaps"), "{titles:?}");
    }

    #[test]
    fn the_sidebar_button_hides_and_shows_the_sidebar_as_the_view_menu_does() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        assert!(!catalog.tree.is_hidden(catalog.sidebar));
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        assert!(catalog.tree.is_hidden(catalog.sidebar));
        let view = catalog.menus.iter().find(|m| m.title == "View").unwrap();
        let item = view
            .items
            .iter()
            .find(|i| i.label() == "Show Sidebar")
            .unwrap();
        assert!(
            !item.is_checked(),
            "the View menu still checks Show Sidebar"
        );
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        assert!(!catalog.tree.is_hidden(catalog.sidebar));
    }

    #[test]
    fn a_narrow_window_offers_the_sections_in_a_drawer() {
        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        assert!(
            catalog.tree.is_hidden(catalog.sidebar),
            "no room for the sidebar"
        );
        // The cards fit beside nothing.
        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        assert!(view.width >= 300.0 + 2.0 * CONTENT_PAD, "{view:?}");

        // The View menu does not claim a sidebar that is not there: it offers the
        // drawer of sections instead.
        assert_eq!(sidebar_item(&catalog), ("Show Sections".into(), false));

        // Reading far down the page, then opening the drawer: it shows that section.
        let index = catalog.section_index("Slider").unwrap();
        catalog.scroll_to(index);
        Screen::prepare(&mut catalog, viewport, &mut text);
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        let (sheet, nav, _) = catalog.nav_drawer.expect("a drawer of sections");
        assert_eq!(catalog.tree.focused(), Some(nav));
        settle(&mut catalog, &mut text, viewport);
        let accessibility = catalog.tree.accessibility_update(1.0);
        let list = catalog.tree.parent(nav).unwrap();
        let list = catalog.tree.window_rect(list).unwrap();
        let row = accessibility
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == noa_gpui_core::accesskit::Role::Link)
            .filter(|(_, n)| n.is_selected() == Some(true) && n.label() == Some("Slider"))
            .find_map(|(_, n)| n.bounds())
            .unwrap();
        assert!(
            row.y0 as f32 >= list.y && row.y1 as f32 <= list.bottom(),
            "the drawer opened with its highlighted section out of view"
        );

        // With the keyboard: from the section being read down one, then Return.
        let key = |key| Event::KeyDown {
            key,
            modifiers: Default::default(),
        };
        catalog.dispatch(key(noa_gpui_core::Key::ArrowDown), &mut text);
        catalog.dispatch(key(noa_gpui_core::Key::Enter), &mut text);
        Screen::prepare(&mut catalog, viewport, &mut text);
        // It scrolls the page there and slides away.
        assert_eq!(
            catalog.tree.get::<AnchorNav>(catalog.nav).unwrap().active(),
            Some(index + 1)
        );
        settle(&mut catalog, &mut text, viewport);
        assert!(!catalog.tree.contains(sheet));
        assert!(catalog.nav_drawer.is_none());
        assert_eq!(catalog.tree.focused(), Some(catalog.sidebar_button));

        // Widening the window brings the sidebar back, and the menu's check.
        Screen::prepare(&mut catalog, Size::new(1280.0, 800.0), &mut text);
        assert!(!catalog.tree.is_hidden(catalog.sidebar));
        assert_eq!(sidebar_item(&catalog), ("Show Sidebar".into(), true));
    }

    #[test]
    fn the_header_keeps_the_way_to_the_other_demos_beside_the_search_down_to_320_points() {
        use crate::a11y_audit::{control_named, has_control};
        for width in [320.0, 390.0, 700.0, NARROW - 1.0, NARROW, 1280.0] {
            let (catalog, _text, _) = catalog_at(width);
            let tree = &catalog.tree;
            let header = tree.parent(catalog.search_button).unwrap();
            let mut end = 0.0;
            for &child in tree.children(header) {
                if tree.is_hidden(child) {
                    continue;
                }
                let r = tree.window_rect(child).unwrap();
                assert!(r.x >= end, "{width}: {r:?} overlaps what ends at {end}");
                end = r.right();
            }
            assert!(end <= width, "{width}: the header ends at {end}");
            let search = tree.window_rect(catalog.search_button).unwrap();
            assert!(
                search.width >= 36.0,
                "{width}: the search box is {search:?}"
            );
            if width < NARROW {
                let menu = tree.window_rect(control_named(tree, "Demo: UI Catalog"));
                assert!(menu.unwrap().width > 0.0, "{width}");
                assert!(!has_control(tree, "Mini OS demo"), "{width}");
            } else {
                for demo in DemoScene::ALL {
                    let name = format!("{} demo", demo.name());
                    let button = tree.window_rect(control_named(tree, &name));
                    assert!(button.unwrap().width > 0.0, "{width}: {name}");
                }
            }
        }
    }

    #[test]
    fn the_palette_and_the_go_menu_open_the_other_demos() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.open_palette();
        let (id, _) = catalog.palette.clone().unwrap();
        let titles: Vec<String> = catalog
            .tree
            .get::<CommandPalette>(id)
            .unwrap()
            .commands()
            .iter()
            .map(|c| c.title().to_owned())
            .collect();
        for command in ["Open Benchmark", "Open Mini OS"] {
            assert_eq!(titles.iter().filter(|t| *t == command).count(), 1);
        }
        assert!(!titles.iter().any(|t| t == "Open UI Catalog"));
        Screen::prepare(&mut catalog, viewport, &mut text);
        assert_eq!(catalog.take_demo_switch(), None);
        catalog.dispatch(Event::Text("Open Mini OS".into()), &mut text);
        catalog.dispatch(
            Event::KeyDown {
                key: noa_gpui_core::Key::Enter,
                modifiers: Default::default(),
            },
            &mut text,
        );
        assert_eq!(catalog.take_demo_switch(), Some(DemoScene::MiniOs));
        assert_eq!(catalog.take_demo_switch(), None);

        let go = catalog.menus.iter().position(|m| m.title == "Go").unwrap();
        let count = catalog.menus[go].items.iter().map(MenuItem::count).sum();
        let item = (0..count)
            .find(|&i| {
                menu_item(&catalog.menus[go].items, i)
                    .is_some_and(|m| m.label() == "Open Benchmark")
            })
            .expect("Go lists the UI tree demo");
        catalog.perform_app_menu(go, item, &mut text);
        assert_eq!(catalog.take_demo_switch(), Some(DemoScene::Benchmark));
    }

    /// The View menu's item that shows the sidebar or the drawer: its label and check.
    fn sidebar_item(catalog: &Catalog) -> (String, bool) {
        let view = catalog.menus.iter().find(|m| m.title == "View").unwrap();
        let item = view
            .items
            .iter()
            .find(|i| i.shortcut_key() == Some(SIDEBAR_SHORTCUT))
            .unwrap();
        (item.label().to_owned(), item.is_checked())
    }

    fn header_toggled(catalog: &Catalog) -> bool {
        let update = catalog.tree.accessibility_update(1.0);
        let node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == noa_gpui_core::access_id(catalog.sidebar_button))
            .map(|(_, node)| node)
            .unwrap();
        node.toggled() == Some(noa_gpui_core::accesskit::Toggled::True)
    }

    #[test]
    fn the_header_button_and_the_shortcut_close_the_drawer_they_opened() {
        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        assert!(!header_toggled(&catalog));
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        let (sheet, _, _) = catalog.nav_drawer.expect("a drawer of sections");
        settle(&mut catalog, &mut text, viewport);
        // The button and the menu show that it is open.
        assert!(header_toggled(&catalog));
        assert_eq!(sidebar_item(&catalog), ("Show Sections".into(), true));

        // The drawer blocks the page, but not the button that opened it.
        click(&mut catalog, &mut text, button, viewport);
        settle(&mut catalog, &mut text, viewport);
        assert!(
            !catalog.tree.contains(sheet),
            "the button left the drawer open"
        );
        assert!(catalog.nav_drawer.is_none());
        assert!(!header_toggled(&catalog));
        assert_eq!(sidebar_item(&catalog), ("Show Sections".into(), false));

        // Nor the shortcut: ⌥⌘S opens it and closes it again.
        let shortcut = Event::KeyDown {
            key: SIDEBAR_SHORTCUT.key,
            modifiers: noa_gpui_core::Modifiers {
                alt: true,
                command: true,
                command_is_meta: true,
                meta: true,
                ..Default::default()
            },
        };
        catalog.dispatch(shortcut.clone(), &mut text);
        settle(&mut catalog, &mut text, viewport);
        assert!(
            catalog.nav_drawer.is_some(),
            "the shortcut opened no drawer"
        );
        catalog.dispatch(shortcut, &mut text);
        settle(&mut catalog, &mut text, viewport);
        assert!(
            catalog.nav_drawer.is_none(),
            "the shortcut left the drawer open"
        );
    }

    fn choose_in_palette(catalog: &mut Catalog, text: &mut TextStore, query: &str) {
        let viewport = Size::new(1280.0, 800.0);
        catalog.open_palette();
        catalog.dispatch(Event::Text(query.into()), text);
        catalog.dispatch(
            Event::KeyDown {
                key: noa_gpui_core::Key::Enter,
                modifiers: Default::default(),
            },
            text,
        );
        settle(catalog, text, viewport);
    }

    fn highlighted_title(catalog: &Catalog) -> String {
        let (id, _) = catalog.palette.clone().unwrap();
        let palette = catalog.tree.get::<CommandPalette>(id).unwrap();
        palette.commands()[palette.highlighted().unwrap()]
            .title()
            .to_owned()
    }

    #[test]
    fn the_palette_lists_sections_first_and_recent_choices_that_would_change_something() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.open_palette();
        let sections: Vec<&str> = GROUPS
            .iter()
            .flat_map(|(_, specs)| specs.iter().map(|s| s.title))
            .collect();
        let shown = found(&catalog);
        assert!(
            shown.iter().take(8).all(|t| sections.contains(&t.as_str())),
            "the first rows are not sections: {:?}",
            &shown[..8]
        );
        // Every menu command is still there, after the sections.
        assert!(shown.iter().any(|t| t == "Go to Top"));
        assert!(shown.iter().any(|t| t == "Appearance: Dark"));
        settle(&mut catalog, &mut text, viewport);

        choose_in_palette(&mut catalog, &mut text, "Go to Top");
        choose_in_palette(&mut catalog, &mut text, "Appearance: Dark");
        assert_eq!(catalog.tree.theme().appearance, Appearance::Dark);
        catalog.open_palette();
        // The latest choice is in effect: the one before comes first.
        assert_eq!(highlighted_title(&catalog), "Go to Top");
    }

    #[test]
    fn the_palette_finds_sections_by_the_names_other_toolkits_use() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let search = |catalog: &mut Catalog, text: &mut TextStore, query: &str| {
            catalog.open_palette();
            catalog.dispatch(Event::Text(query.into()), text);
            let titles = found(catalog);
            catalog.dispatch(
                Event::KeyDown {
                    key: noa_gpui_core::Key::Escape,
                    modifiers: Default::default(),
                },
                text,
            );
            settle(catalog, text, viewport);
            titles
        };
        for (query, wanted) in [
            ("modal", &["Alert", "Sheet"][..]),
            ("dialog", &["Alert", "Sheet", "Standard panels"]),
            ("dropdown", &["Pop-up button", "Combo box"]),
            ("password", &["Secure field"]),
            ("tree", &["Outline view"]),
            ("accordion", &["Disclosure group"]),
            ("snackbar", &["Toast"]),
        ] {
            let titles = search(&mut catalog, &mut text, query);
            for section in wanted {
                assert!(
                    titles.iter().any(|t| t == section),
                    "{query}: no {section} in {titles:?}"
                );
            }
        }
        // The tree every section's code builds on finds none of them.
        let titles = search(&mut catalog, &mut text, "tree");
        for plumbing in ["Keyboard", "Overlay", "Drag and drop"] {
            assert!(!titles.iter().any(|t| t == plumbing), "{titles:?}");
        }
        // A section another name finds comes before titles holding the query's letters
        // scattered ("Shortcut recorder" for "tree", "Keyboard" for "kbd").
        for (query, section) in [
            ("tree", "Outline view"),
            ("kbd", "Keycaps"),
            ("modal", "Alert"),
            ("dialog", "Alert"),
            ("dropdown", "Combo box"),
            ("password", "Secure field"),
            ("table", "Table view"),
            ("scroll", "Scroll view"),
        ] {
            let titles = search(&mut catalog, &mut text, query);
            assert_eq!(titles[0], section, "{query}: {titles:?}");
        }
        // Human names in the sidebar; the Rust type still finds the section first.
        for (query, section) in [("ScrollView", "Scroll view"), ("TextField", "Text field")] {
            let titles = search(&mut catalog, &mut text, query);
            assert_eq!(titles[0], section, "{query}: {titles:?}");
        }
    }

    fn palette_finds(catalog: &mut Catalog, text: &mut TextStore, query: &str) -> Vec<String> {
        let viewport = Size::new(1280.0, 800.0);
        catalog.open_palette();
        catalog.dispatch(Event::Text(query.into()), text);
        let titles = found(catalog);
        catalog.dispatch(
            Event::KeyDown {
                key: noa_gpui_core::Key::Escape,
                modifiers: Default::default(),
            },
            text,
        );
        settle(catalog, text, viewport);
        titles
    }

    #[test]
    fn the_palette_finds_sections_by_plurals_several_words_and_what_a_developer_would_type() {
        let (mut catalog, mut text, _) = catalog_at(1280.0);
        for (query, first) in [
            ("tables", "Table view"),
            ("themes", "Theme"),
            ("dark mode", "Theme"),
            ("light mode", "Theme"),
            ("buttons", "Button"),
            ("tabs", "Tab view"),
            ("dialogs", "Alert"),
            ("menus", "Menu bar"),
            ("data table", "Table view"),
            ("select", "Combo box"),
            ("spinner", "Spinner"),
            ("datagrid", "Data grid"),
            ("treeview", "Outline view"),
            ("tree view", "Outline view"),
            ("tooltips", "Tooltip"),
            ("popovers", "Popover"),
            ("drawer", "Drawer"),
            ("breadcrumb", "Breadcrumbs"),
            ("pagination", "Remote rows"),
            ("infinite scroll", "Remote rows"),
            ("stepper", "Stepper"),
            ("checkboxes", "Checkbox"),
            ("switches", "Switch"),
            ("toggle", "Switch"),
            ("slider", "Slider"),
            ("combobox", "Combo box"),
            ("autocomplete", "Combo box"),
            ("listbox", "Table view"),
            ("virtual list", "Table view"),
            ("divider", "Box & separator"),
            ("navbar", "Toolbar"),
            ("statusbar", "Empty state and status bar"),
            ("notification", "Notification banner"),
            ("chip", "Badge and tag"),
            ("progressbar", "Progress bar"),
            ("loader", "Spinner"),
            ("skeleton", "Skeleton"),
            ("calendar", "Date picker"),
            ("datepicker", "Date picker"),
            ("timepicker", "Date picker"),
            ("colorpicker", "Color well"),
            ("color picker", "Color well"),
            ("file picker", "Standard panels"),
            ("rating", "Level indicator"),
            ("upload", "Drag and drop"),
            ("sparkline", "Charts"),
            ("splitter", "Split view"),
            ("scrollbar", "Scroll view"),
            ("clipboard", "Text editing"),
            ("context menu", "Context menu"),
            ("spreadsheet", "Data grid"),
            ("properties", "Inspector"),
        ] {
            let titles = palette_finds(&mut catalog, &mut text, query);
            assert_eq!(titles.first().map(String::as_str), Some(first), "{query}");
        }
        for (query, sections) in [
            ("dialogs", &["Alert", "Sheet", "Standard panels"][..]),
            ("menus", &["Menu bar", "Menu bar extra", "Context menu"]),
            ("modals", &["Alert", "Sheet"]),
            ("dropdowns", &["Combo box", "Pop-up button"]),
            ("select", &["Pop-up button"]),
            ("textarea", &["Text view"]),
            ("card", &["Box & separator"]),
            ("accordions", &["Disclosure group"]),
            ("snackbars", &["Toast"]),
        ] {
            let titles = palette_finds(&mut catalog, &mut text, query);
            for section in sections {
                assert!(
                    titles.iter().any(|t| t == section),
                    "{query}: no {section} in {titles:?}"
                );
            }
        }
        for nothing_like_it in ["avatar", "carousel", "lightbox", "wizard", "kanban"] {
            let titles = palette_finds(&mut catalog, &mut text, nothing_like_it);
            assert!(titles.is_empty(), "{nothing_like_it}: {titles:?}");
        }
    }

    #[test]
    fn the_palette_finds_first_the_section_a_query_names_whole() {
        let (mut catalog, mut text, _) = catalog_at(1280.0);
        for (query, first) in [
            ("text box", "Text field"),
            ("button group", "Segmented control"),
            ("series", "Charts"),
            ("panes", "Split view"),
            ("status item", "Menu bar extra"),
        ] {
            let titles = palette_finds(&mut catalog, &mut text, query);
            assert_eq!(titles.first().map(String::as_str), Some(first), "{query}");
        }
        let series = palette_finds(&mut catalog, &mut text, "series");
        for scattered in ["Secure field", "Search field"] {
            assert!(
                !series.iter().any(|t| t == scattered),
                "series: {scattered} holds only the letters of \"serie\", apart"
            );
        }
    }

    #[test]
    fn the_palette_finds_a_section_before_the_demos_a_query_names_as_well() {
        let (mut catalog, mut text, _) = catalog_at(1280.0);
        let titles = palette_finds(&mut catalog, &mut text, "open");
        assert_eq!(titles.first().map(String::as_str), Some("Standard panels"));
        for demo in ["Open Benchmark", "Open Mini OS"] {
            assert!(titles.iter().any(|t| t == demo), "no {demo} in {titles:?}");
        }
        for (query, first) in [
            ("open mini", "Open Mini OS"),
            ("benchmark", "Open Benchmark"),
            ("mini os", "Open Mini OS"),
        ] {
            let titles = palette_finds(&mut catalog, &mut text, query);
            assert_eq!(titles.first().map(String::as_str), Some(first), "{query}");
        }
    }

    #[test]
    fn the_palette_finds_a_section_by_the_types_and_events_its_lead_and_guide_name() {
        let (mut catalog, mut text, _) = catalog_at(1280.0);
        for (query, section) in [
            ("ItemExpanded", "Outline view"),
            ("PanesChanged", "Split view"),
            ("WebViewEvent", "Web view"),
            ("RecentCommands", "Command palette"),
            ("TerminalInput", "Terminal"),
            ("DescriptionList", "Inspector"),
        ] {
            let titles = palette_finds(&mut catalog, &mut text, query);
            assert_eq!(titles.first().map(String::as_str), Some(section), "{query}");
        }
        let sections = GROUPS.iter().flat_map(|(_, specs)| specs.iter());
        for (spec, keywords) in sections.zip(&catalog.keywords) {
            for key in ["PageUp", "PageDown"] {
                assert!(
                    !keywords.split_whitespace().any(|k| k == key),
                    "{}: the key {key} is a keyword",
                    spec.title
                );
            }
        }
    }

    #[test]
    fn the_palette_finds_a_section_by_the_values_its_code_chooses() {
        let (mut catalog, mut text, _) = catalog_at(1280.0);
        for (query, section) in [
            ("TextFieldAndStepper", "Date picker"),
            ("DateAndTime", "Date picker"),
            ("ContinuousCapacity", "Level indicator"),
            ("DiscreteCapacity", "Level indicator"),
            ("FitDown", "Image view"),
            ("OutlinedBadge", "Table view"),
            ("EaseInOut", "Animation"),
        ] {
            let titles = palette_finds(&mut catalog, &mut text, query);
            assert_eq!(titles.first().map(String::as_str), Some(section), "{query}");
        }
        let menus = palette_finds(&mut catalog, &mut text, "menu");
        assert!(!menus.iter().any(|t| t == "Overlay"), "{menus:?}");
    }

    fn section_of(catalog: &Catalog, title: &str) -> WidgetId {
        let index = catalog.section_index(title).unwrap();
        let nav = catalog.tree.get::<AnchorNav>(catalog.nav).unwrap();
        nav.target(index).unwrap()
    }

    fn first_in<W: noa_gpui_core::Widget>(catalog: &Catalog, title: &str) -> WidgetId {
        let mut stack = vec![section_of(catalog, title)];
        while let Some(id) = stack.pop() {
            if catalog.tree.get::<W>(id).is_some() {
                return id;
            }
            stack.extend(catalog.tree.children(id).iter().rev());
        }
        panic!("{title} has no {}", std::any::type_name::<W>());
    }

    fn first_button_in(catalog: &Catalog, title: &str) -> WidgetId {
        first_in::<Button>(catalog, title)
    }

    fn sidebar_link(catalog: &Catalog, title: &str) -> Point {
        let link = catalog
            .tree
            .accessibility_update(1.0)
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == noa_gpui_core::accesskit::Role::Link && n.label() == Some(title)
            })
            .and_then(|(_, n)| n.bounds())
            .unwrap();
        Point::new(
            ((link.x0 + link.x1) / 2.0) as f32,
            ((link.y0 + link.y1) / 2.0) as f32,
        )
    }

    fn click_sidebar_link(catalog: &mut Catalog, text: &mut TextStore, title: &str) {
        let viewport = catalog.tree.viewport().unwrap();
        let sidebar = catalog.tree.window_rect(catalog.sidebar).unwrap();
        let list = catalog.tree.parent(catalog.nav).unwrap();
        let below_the_middle = sidebar_link(catalog, title).y - sidebar.y - sidebar.height / 2.0;
        catalog.tree.update::<ScrollView, _>(list, |s, cx| {
            s.set_offset(cx, s.offset() + below_the_middle);
        });
        Screen::prepare(catalog, viewport, text);
        let pos = sidebar_link(catalog, title);
        assert!(
            pos.y > sidebar.y && pos.y < sidebar.bottom(),
            "the link to {title} is out of the sidebar's view"
        );
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, text);
        catalog.dispatch(Event::PointerUp { pos, button }, text);
    }

    #[test]
    fn going_to_a_section_stays_there_and_tab_goes_on_from_it_whatever_had_the_focus() {
        type Way = fn(&mut Catalog, &mut TextStore);
        let ways: [(&str, &str, Way); 3] = [
            ("the palette", "Data grid", |catalog, text| {
                choose_in_palette(catalog, text, "Data grid")
            }),
            ("the sidebar", "Disabled state", |catalog, text| {
                click_sidebar_link(catalog, text, "Disabled state")
            }),
            ("the Go menu", "Data grid", |catalog, text| {
                catalog.perform("Go", "Data grid", text)
            }),
        ];
        for (way, destination, go) in ways {
            let (mut catalog, mut text, viewport) = catalog_at(1280.0);
            let far_down = first_button_in(&catalog, "Theme");
            catalog.tree.set_focus(Some(far_down));
            settle(&mut catalog, &mut text, viewport);
            let view = catalog.tree.window_rect(catalog.scroll).unwrap();
            let shown = catalog.tree.window_rect(far_down).unwrap();
            assert!(
                shown.y >= view.y && shown.bottom() <= view.bottom(),
                "the focused button is out of view before going anywhere"
            );

            go(&mut catalog, &mut text);
            settle(&mut catalog, &mut text, viewport);
            let section = section_of(&catalog, destination);
            let top = catalog.tree.window_rect(section).unwrap().y - view.y;
            assert!(
                (top - CONTENT_PAD).abs() < 1.0,
                "{way}: {destination} is {top} below the top of the page's view"
            );

            let modifiers = Default::default();
            let key = noa_gpui_core::Key::Tab;
            catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
            settle(&mut catalog, &mut text, viewport);
            let focused = catalog.tree.focused().unwrap();
            assert!(
                catalog.tree.ancestors(focused).any(|a| a == section),
                "{way}: Tab went on from the control that had the focus, not from {destination}"
            );
        }
    }

    const FIRST_CARD_STARTS_WITHIN_THIS_SHARE_OF_THE_WINDOW: f32 = 0.6;

    #[test]
    fn every_section_opens_with_a_lead_and_shows_its_first_card_in_the_window() {
        for viewport in [
            Size::new(1280.0, 800.0),
            Size::new(900.0, 700.0),
            Size::new(700.0, 700.0),
            Size::new(560.0, 700.0),
            Size::new(390.0, 780.0),
            Size::new(320.0, 640.0),
        ] {
            let (mut catalog, mut text, _) = catalog_at(viewport.width);
            catalog.tree.set_reduce_motion(true);
            Screen::prepare(&mut catalog, viewport, &mut text);
            let sections = GROUPS.iter().flat_map(|(_, specs)| specs.iter());
            for (index, spec) in sections.enumerate() {
                assert!(!spec.lead.trim().is_empty(), "{}: no lead", spec.title);
                catalog.scroll_to(index);
                settle(&mut catalog, &mut text, viewport);
                let view = catalog.tree.window_rect(catalog.scroll).unwrap();
                let section = catalog.tree.window_rect(section_of(&catalog, spec.title));
                let card = catalog
                    .tree
                    .window_rect(cards_of(&catalog, spec.title)[0])
                    .unwrap();
                let lowest = FIRST_CARD_STARTS_WITHIN_THIS_SHARE_OF_THE_WINDOW * viewport.height;
                assert!(
                    card.y >= view.y && card.y <= lowest,
                    "{} at {viewport:?}: its first card starts at {}, its section at {:?}",
                    spec.title,
                    card.y,
                    section.map(|s| s.y)
                );
            }
        }
    }

    fn guide_of<'a>(catalog: &'a Catalog, title: &str) -> &'a FoldingGuide {
        let section = section_of(catalog, title);
        catalog
            .guides
            .iter()
            .find(|g| catalog.tree.ancestors(g.fold).any(|a| a == section))
            .unwrap()
    }

    fn folded(catalog: &Catalog, title: &str) -> bool {
        let guide = guide_of(catalog, title);
        let fold_shows = !catalog.tree.is_hidden(guide.fold);
        let entries_in_it = catalog.tree.parent(guide.entries) == Some(guide.fold);
        assert_eq!(
            fold_shows, entries_in_it,
            "{title}: the fold and its entries disagree"
        );
        fold_shows
    }

    fn entries_show(catalog: &Catalog, title: &str) -> bool {
        !catalog.tree.is_hidden(guide_of(catalog, title).entries)
    }

    #[test]
    fn a_guide_shows_open_only_when_it_is_short_and_a_fold_stays_as_the_reader_left_it() {
        use noa_gpui_core::widgets::DisclosureGroup;
        let sizes = [
            Size::new(1280.0, 800.0),
            Size::new(900.0, 700.0),
            Size::new(700.0, 700.0),
            Size::new(390.0, 780.0),
            Size::new(320.0, 640.0),
        ];
        let [wide, mid, _, compact, small] = sizes;
        let (mut catalog, mut text, _) = catalog_at(wide.width);
        for size in sizes {
            Screen::prepare(&mut catalog, size, &mut text);
            assert!(
                folded(&catalog, "Data grid") && !entries_show(&catalog, "Data grid"),
                "{size:?}: 21 entries show open"
            );
            let columns = if size.width >= 1280.0 {
                3
            } else if size.width >= 700.0 {
                2
            } else {
                1
            };
            for (title, entries) in [("Button", 4), ("Context menu", 6), ("Slider", 5)] {
                assert_eq!(
                    folded(&catalog, title),
                    entries > 3 * columns,
                    "{size:?}: {title}, {entries} entries in {columns} columns"
                );
            }
        }
        Screen::prepare(&mut catalog, wide, &mut text);
        let guide = guide_of(&catalog, "Context menu");
        let entries = catalog.tree.children(guide.entries);
        let top = catalog.tree.window_rect(entries[0]).unwrap().y;
        let beside = entries
            .iter()
            .filter(|&&e| catalog.tree.window_rect(e).unwrap().y == top)
            .count();
        assert_eq!(beside, 3, "as many columns as fit");

        Screen::prepare(&mut catalog, compact, &mut text);
        assert!(
            !folded(&catalog, "Web view"),
            "3 entries fold in a column 358 pt wide"
        );
        Screen::prepare(&mut catalog, small, &mut text);
        assert!(
            folded(&catalog, "Web view"),
            "3 entries show open in a column 288 pt wide, where they wrap to more lines"
        );

        Screen::prepare(&mut catalog, compact, &mut text);
        let fold = guide_of(&catalog, "Data grid").fold;
        let opened = |catalog: &Catalog| {
            let fold = guide_of(catalog, "Data grid").fold;
            let group = catalog.tree.get::<DisclosureGroup>(fold).unwrap();
            group.is_expanded()
        };
        let says_how_many = catalog
            .tree
            .accessibility_update(1.0)
            .nodes
            .iter()
            .any(|(_, n)| {
                n.label() == Some("Guide · 21 entries") && n.is_expanded() == Some(false)
            });
        assert!(says_how_many, "the fold does not say what it holds");
        catalog.tree.set_focus(Some(fold));
        for (key, open) in [
            (noa_gpui_core::Key::Enter, true),
            (noa_gpui_core::Key::Enter, false),
            (noa_gpui_core::Key::Space, true),
        ] {
            let modifiers = Default::default();
            catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
            Screen::prepare(&mut catalog, compact, &mut text);
            assert_eq!(opened(&catalog), open, "{key:?}");
            assert_eq!(entries_show(&catalog, "Data grid"), open, "{key:?}");
        }
        let header = catalog.tree.window_rect(fold).unwrap();
        let pos = Point::new(header.x + 30.0, header.y + 10.0);
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
        catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
        Screen::prepare(&mut catalog, compact, &mut text);
        assert!(
            !opened(&catalog) && !entries_show(&catalog, "Data grid"),
            "a click"
        );

        for left_open in [false, true] {
            if left_open {
                catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
                catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
            }
            for size in [wide, mid, compact] {
                Screen::prepare(&mut catalog, size, &mut text);
                assert_eq!(
                    opened(&catalog),
                    left_open,
                    "{size:?}: resizing moved the fold"
                );
                assert_eq!(entries_show(&catalog, "Data grid"), left_open, "{size:?}");
            }
        }

        let context_menu = guide_of(&catalog, "Context menu").fold;
        catalog.tree.set_focus(Some(context_menu));
        let (key, modifiers) = (noa_gpui_core::Key::Enter, Default::default());
        catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
        catalog.tree.set_focus(None);
        for (size, in_a_fold) in [(compact, true), (wide, false), (compact, true)] {
            Screen::prepare(&mut catalog, size, &mut text);
            assert_eq!(folded(&catalog, "Context menu"), in_a_fold, "{size:?}");
            assert!(
                entries_show(&catalog, "Context menu"),
                "{size:?}: the guide the reader opened closed"
            );
        }
    }

    #[test]
    fn a_guide_folds_by_the_width_of_the_window_whatever_its_height() {
        let (mut catalog, mut text, _) = catalog_at(390.0);
        let titles: Vec<&str> = GROUPS
            .iter()
            .flat_map(|(_, specs)| specs.iter())
            .filter(|spec| !spec.guide.is_empty())
            .map(|spec| spec.title)
            .collect();
        for width in [1280.0, 900.0, 700.0, 560.0, 390.0, 320.0] {
            let folds = |catalog: &mut Catalog, text: &mut TextStore, height: f32| {
                Screen::prepare(catalog, Size::new(width, height), text);
                let folds: Vec<bool> = titles.iter().map(|t| folded(catalog, t)).collect();
                folds
            };
            let at_800 = folds(&mut catalog, &mut text, 800.0);
            for height in [300.0, 420.0, 640.0, 1000.0, 1600.0] {
                let at_height = folds(&mut catalog, &mut text, height);
                let differ: Vec<&str> = (titles.iter().zip(&at_height).zip(&at_800))
                    .filter(|((_, a), b)| a != b)
                    .map(|((title, _), _)| *title)
                    .collect();
                assert!(
                    differ.is_empty(),
                    "{width} wide: at {height} high these fold otherwise than at 800: {differ:?}"
                );
            }
        }
    }

    #[test]
    fn a_guide_keeps_the_page_in_place_when_only_the_height_of_the_window_changes() {
        for (from, to) in [
            (Size::new(390.0, 640.0), Size::new(390.0, 780.0)),
            (Size::new(390.0, 780.0), Size::new(390.0, 420.0)),
            (Size::new(1280.0, 800.0), Size::new(1280.0, 500.0)),
            (Size::new(900.0, 700.0), Size::new(900.0, 400.0)),
        ] {
            let (mut catalog, mut text, _) = catalog_at(from.width);
            catalog.tree.set_reduce_motion(true);
            Screen::prepare(&mut catalog, from, &mut text);
            let theme = catalog.section_index("Theme").unwrap();
            catalog.scroll_to(theme);
            settle(&mut catalog, &mut text, from);
            let top = |catalog: &Catalog| {
                let section = section_of(catalog, "Theme");
                catalog.tree.window_rect(section).unwrap().y
            };
            let before = top(&catalog);
            settle(&mut catalog, &mut text, to);
            assert_eq!(
                top(&catalog),
                before,
                "{from:?} to {to:?}: the section the reader was at moved"
            );
        }
    }

    #[test]
    fn a_guide_is_not_re_attached_while_the_window_grows_taller() {
        let (mut catalog, mut text, _) = catalog_at(390.0);
        Screen::prepare(&mut catalog, Size::new(390.0, 400.0), &mut text);
        let attached = |catalog: &Catalog| -> Vec<WidgetId> {
            catalog.guides.iter().map(|guide| guide.entries).collect()
        };
        let at_first = attached(&catalog);
        for frame in 1..=60 {
            let viewport = Size::new(390.0, 400.0 + 10.0 * frame as f32);
            Screen::prepare(&mut catalog, viewport, &mut text);
            assert_eq!(
                attached(&catalog),
                at_first,
                "{viewport:?}: a guide's entries were taken out and put back"
            );
        }
    }

    #[test]
    fn a_guide_stays_folded_while_the_keyboard_is_on_its_fold_and_the_window_widens() {
        let (compact, wide) = (Size::new(390.0, 780.0), Size::new(1280.0, 800.0));
        let (mut catalog, mut text, _) = catalog_at(compact.width);
        Screen::prepare(&mut catalog, compact, &mut text);
        assert!(folded(&catalog, "Context menu") && folded(&catalog, "Button"));
        let fold = guide_of(&catalog, "Context menu").fold;
        catalog.tree.set_focus(Some(fold));
        settle(&mut catalog, &mut text, wide);
        assert!(
            !folded(&catalog, "Button"),
            "a guide of 4 entries stayed folded in 3 columns"
        );
        assert_eq!(
            catalog.tree.focused(),
            Some(fold),
            "the fold the keyboard was on went away with the focus"
        );
        assert!(folded(&catalog, "Context menu"));

        let modifiers = Default::default();
        let key = noa_gpui_core::Key::Tab;
        catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
        let section = section_of(&catalog, "Context menu");
        settle(&mut catalog, &mut text, wide);
        let focused = catalog.tree.focused().unwrap();
        assert!(
            catalog.tree.ancestors(focused).any(|a| a == section),
            "Tab left the section of the fold it was on"
        );
        assert!(
            folded(&catalog, "Context menu"),
            "the guide opened under the reader when the focus left its fold"
        );

        Screen::prepare(&mut catalog, Size::new(1290.0, 800.0), &mut text);
        assert!(
            !folded(&catalog, "Context menu"),
            "6 entries stay folded in 3 columns after the focus left and the width changed"
        );
    }

    #[test]
    fn a_guide_reads_keys_as_the_platform_has_them() {
        use kit::shortcut_written;
        let redo = shortcut_written("Cmd+Shift+Z", true).unwrap();
        assert_eq!(redo, Shortcut::command('z').with_shift());
        assert_eq!(redo.keys(true), ["⇧", "⌘", "Z"]);
        assert_eq!(redo.keys(false), ["Ctrl", "Shift", "Z"]);
        let extend = shortcut_written("Shift", true).unwrap();
        assert_eq!(
            (extend.keys(true), extend.keys(false)),
            (vec!["⇧".to_owned()], vec!["Shift".to_owned()])
        );
        assert_eq!(
            shortcut_written("Shift+F10", false).unwrap().keys(false),
            ["Shift", "F10"]
        );
        assert_eq!(
            shortcut_written("PageDown", false),
            Some(Shortcut::key(Key::PageDown))
        );
        let copy = "Cmd+C|Ctrl+Shift+C";
        assert_eq!(shortcut_written(copy, true).unwrap().keys(true), ["⌘", "C"]);
        assert_eq!(
            shortcut_written(copy, false).unwrap().keys(false),
            ["Ctrl", "Shift", "C"]
        );
        assert_eq!(shortcut_written("Cmd+Enter", true), None);

        for spec in GROUPS.iter().flat_map(|(_, specs)| specs.iter()) {
            for (action, effect) in spec.guide {
                assert!(
                    !effect.trim().is_empty(),
                    "{}: {action} does nothing",
                    spec.title
                );
                for keys in action.split(['[', ']']).skip(1).step_by(2) {
                    for glyphs in [true, false] {
                        let shortcut = shortcut_written(keys, glyphs);
                        assert!(
                            shortcut.is_some_and(|s| !kit::guide_keycaps(s, glyphs).is_empty()),
                            "{}: [{keys}] is no key",
                            spec.title
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_guide_draws_modifiers_and_arrows_as_glyphs_and_names_every_other_key() {
        use kit::{guide_keycaps, shortcut_written};
        let drawn = |keys: &str, apple: bool| -> (Vec<String>, String) {
            let keys = guide_keycaps(shortcut_written(keys, apple).unwrap(), apple);
            let names: Vec<String> = keys.iter().map(|k| k.name.clone()).collect();
            (
                keys.into_iter().map(|k| k.keycap).collect(),
                names.join("+"),
            )
        };
        let cap = |keys: &[&str], name: &str| {
            (
                keys.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>(),
                name.to_owned(),
            )
        };
        for (keys, on_apple, elsewhere) in [
            ("Escape", cap(&["Esc"], "Escape"), cap(&["Esc"], "Escape")),
            (
                "Return",
                cap(&["Return"], "Return"),
                cap(&["Enter"], "Enter"),
            ),
            (
                "Backspace",
                cap(&["Delete"], "Delete"),
                cap(&["Backspace"], "Backspace"),
            ),
            (
                "Delete",
                cap(&["Forward Delete"], "Forward Delete"),
                cap(&["Delete"], "Delete"),
            ),
            ("Home", cap(&["Home"], "Home"), cap(&["Home"], "Home")),
            ("End", cap(&["End"], "End"), cap(&["End"], "End")),
            ("Tab", cap(&["Tab"], "Tab"), cap(&["Tab"], "Tab")),
            ("Space", cap(&["Space"], "Space"), cap(&["Space"], "Space")),
            (
                "PageUp",
                cap(&["Page Up"], "Page Up"),
                cap(&["Page Up"], "Page Up"),
            ),
            (
                "PageDown",
                cap(&["Page Down"], "Page Down"),
                cap(&["Page Down"], "Page Down"),
            ),
            ("Left", cap(&["←"], "Left Arrow"), cap(&["←"], "Left Arrow")),
            ("Up", cap(&["↑"], "Up Arrow"), cap(&["↑"], "Up Arrow")),
            ("Shift", cap(&["⇧"], "Shift"), cap(&["Shift"], "Shift")),
            (
                "Cmd+C",
                cap(&["⌘", "C"], "Command+C"),
                cap(&["Ctrl", "C"], "Ctrl+C"),
            ),
            (
                "Option+Cmd+Down",
                cap(&["⌥", "⌘", "↓"], "Option+Command+Down Arrow"),
                cap(&["Ctrl", "Alt", "↓"], "Ctrl+Alt+Down Arrow"),
            ),
            (
                "Ctrl+Tab",
                cap(&["⌃", "Tab"], "Control+Tab"),
                cap(&["Ctrl", "Tab"], "Ctrl+Tab"),
            ),
            (
                "Shift+F10",
                cap(&["⇧", "F10"], "Shift+F10"),
                cap(&["Shift", "F10"], "Shift+F10"),
            ),
        ] {
            assert_eq!(drawn(keys, true), on_apple, "[{keys}] on an Apple platform");
            assert_eq!(drawn(keys, false), elsewhere, "[{keys}] elsewhere");
        }
        assert_eq!(
            Kbd::shortcut_with(Shortcut::key(Key::Escape), true).keys(),
            ["⎋"],
            "a menu's keycap changed with the guide's"
        );

        let (catalog, _, _) = catalog_at(1280.0);
        let apple = catalog.tree.shortcut_glyphs();
        let names = catalog.tree.accessibility_update(1.0);
        let mut stack: Vec<WidgetId> = ["Button", "Slider", "Context menu"]
            .map(|title| section_of(&catalog, title))
            .to_vec();
        let mut keycaps = Vec::new();
        while let Some(id) = stack.pop() {
            if let Some(kbd) = catalog.tree.get::<Kbd>(id) {
                let name = names
                    .nodes
                    .iter()
                    .find(|(node, _)| *node == noa_gpui_core::access_id(id))
                    .and_then(|(_, node)| node.label().map(str::to_owned));
                keycaps.push((kbd.keys().to_vec(), name.unwrap_or_default()));
            }
            stack.extend_from_slice(catalog.tree.children(id));
        }
        for keys in [
            "Space",
            "Return",
            "Escape",
            "Left",
            "PageUp",
            "Home",
            "End",
            "Shift+F10",
            "Ctrl",
        ] {
            let written = drawn(keys, apple);
            assert!(
                keycaps.contains(&written),
                "[{keys}]: no {written:?} in the guide"
            );
        }
    }

    #[test]
    fn every_synonym_names_a_section() {
        for (title, _) in SYNONYMS {
            assert!(
                GROUPS
                    .iter()
                    .flat_map(|(_, specs)| specs.iter())
                    .any(|s| s.title == *title),
                "{title} is not a section"
            );
        }
    }

    /// Help › Keyboard Shortcuts in a window of `viewport`: the sheet, its Keyboard
    /// Section and Done buttons.
    fn shortcuts_in(viewport: Size) -> (Catalog, (WidgetId, WidgetId, WidgetId)) {
        let (mut catalog, mut text, _) = catalog_at(viewport.width);
        Screen::prepare(&mut catalog, viewport, &mut text);
        catalog.perform("Help", "Keyboard Shortcuts", &mut text);
        settle(&mut catalog, &mut text, viewport);
        let sheet = catalog.shortcuts_sheet.expect("a sheet of shortcuts");
        (catalog, sheet)
    }

    #[test]
    fn the_shortcuts_sheet_scrolls_in_a_short_window_and_both_panels_are_named() {
        for viewport in [Size::new(600.0, 440.0), Size::new(360.0, 480.0)] {
            let (catalog, (sheet, section, done)) = shortcuts_in(viewport);
            assert_eq!(
                catalog.tree.accessible_label(sheet),
                Some("Keyboard shortcuts")
            );
            let sheet_rect = catalog.tree.window_rect(sheet).unwrap();
            assert!(
                sheet_rect.y >= catalog.content_top() && sheet_rect.bottom() <= viewport.height,
                "{viewport:?}: hangs below the header and ends in the window: {sheet_rect:?}"
            );
            for button in [section, done] {
                let r = catalog.tree.window_rect(button).unwrap();
                assert!(
                    r.y >= sheet_rect.y && r.bottom() <= sheet_rect.bottom(),
                    "{viewport:?}: {button:?} at {r:?} is out of the sheet {sheet_rect:?}"
                );
            }
        }

        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        let (drawer, _, _) = catalog.nav_drawer.expect("a drawer of sections");
        assert_eq!(catalog.tree.accessible_label(drawer), Some("Sections"));

        // Narrower than the sheet's margins: it gets no width rather than less than none.
        let (catalog, (sheet, _, _)) = shortcuts_in(Size::new(20.0, 440.0));
        assert!(catalog.tree.window_rect(sheet).unwrap().width >= 0.0);
    }

    #[test]
    fn help_lists_the_catalogs_own_shortcuts_and_leads_to_the_keyboard_section() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.perform("Help", "Keyboard Shortcuts", &mut text);
        settle(&mut catalog, &mut text, viewport);
        let (sheet, section, _) = catalog.shortcuts_sheet.expect("a sheet of shortcuts");
        let mut shown = Vec::new();
        let mut stack = vec![sheet];
        while let Some(id) = stack.pop() {
            if let Some(kbd) = catalog.tree.get::<Kbd>(id) {
                shown.push(kbd.keys().to_vec());
            }
            stack.extend_from_slice(catalog.tree.children(id));
        }
        let glyphs = catalog.tree.shortcut_glyphs();
        let mut wanted = vec![COMMAND_PALETTE_SHORTCUTS[1]];
        for menu in &catalog.menus {
            wanted.extend(
                menu.items
                    .iter()
                    .filter(|i| i.is_enabled())
                    .filter_map(|i| i.shortcut_key()),
            );
        }
        assert!(wanted.contains(&TOP_SHORTCUT) && wanted.contains(&SIDEBAR_SHORTCUT));
        for key in wanted {
            assert!(
                shown.contains(&key.keys(glyphs)),
                "{:?} is not listed in {shown:?}",
                key.label(glyphs)
            );
        }

        // Its button goes to the section that shows how to add shortcuts.
        click(&mut catalog, &mut text, section, viewport);
        settle(&mut catalog, &mut text, viewport);
        assert!(!catalog.tree.contains(sheet));
        assert!(catalog.shortcuts_sheet.is_none());
        let keyboard = catalog.section_index("Keyboard");
        assert_eq!(
            catalog.tree.get::<AnchorNav>(catalog.nav).unwrap().active(),
            keyboard
        );
    }

    #[test]
    fn about_says_what_the_catalog_is_and_keeps_the_place() {
        use noa_gpui_core::widgets::Alert;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let index = catalog.section_index("Data grid").unwrap();
        catalog.scroll_to(index);
        settle(&mut catalog, &mut text, viewport);
        catalog.perform("Help", "About This Catalog", &mut text);
        let alert = catalog
            .tree
            .overlays()
            .find_map(|o| catalog.tree.get::<Alert>(o))
            .expect("an About alert");
        assert_eq!(alert.message(), "noa-gpui UI catalog");
        let sections: usize = GROUPS.iter().map(|(_, s)| s.len()).sum();
        let update = catalog.tree.accessibility_update(1.0);
        let about = update
            .nodes
            .iter()
            .find(|(_, n)| n.role() == noa_gpui_core::accesskit::Role::AlertDialog)
            .and_then(|(_, n)| n.description())
            .unwrap_or_default()
            .to_owned();
        assert!(about.contains(env!("CARGO_PKG_VERSION")), "{about}");
        assert!(about.contains(&format!("{sections} sections")), "{about}");
        settle(&mut catalog, &mut text, viewport);
        assert_eq!(
            catalog.tree.get::<AnchorNav>(catalog.nav).unwrap().active(),
            Some(index),
            "About moved the page"
        );
    }

    #[test]
    fn the_go_menu_goes_to_the_top_and_no_two_items_share_a_shortcut() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let go = catalog.menus.iter().find(|m| m.title == "Go").unwrap();
        assert_eq!(go.items[0].label(), "Go to Top");
        assert_eq!(go.items[0].shortcut_key(), Some(TOP_SHORTCUT));
        // Groups are named as the palette names them, not in capitals.
        assert!(go.items.iter().any(|i| i.label() == "Layout"));
        assert!(!go.items.iter().any(|i| i.label() == "LAYOUT"));
        let file = catalog.menus.iter().find(|m| m.title == "File").unwrap();
        assert!(!file.items.iter().any(|i| i.label() == "Go to Top"));

        fn keys(items: &[MenuItem], out: &mut Vec<Shortcut>) {
            for item in items {
                out.extend(item.shortcut_key());
                keys(item.submenu_items(), out);
            }
        }
        let mut all = vec![COMMAND_PALETTE_SHORTCUTS[1]];
        for menu in &catalog.menus {
            keys(&menu.items, &mut all);
        }
        for (i, key) in all.iter().enumerate() {
            assert!(!all[..i].contains(key), "{key:?} is used twice");
        }

        let index = catalog.section_index("Data grid").unwrap();
        catalog.scroll_to(index);
        settle(&mut catalog, &mut text, viewport);
        catalog.perform("Go", "Go to Top", &mut text);
        settle(&mut catalog, &mut text, viewport);
        let offset = catalog
            .tree
            .get::<ScrollView>(catalog.scroll)
            .unwrap()
            .offset();
        assert_eq!(offset, 0.0);
    }

    /// The cards of the section titled `title`, in order.
    fn cards_of(catalog: &Catalog, title: &str) -> Vec<WidgetId> {
        let index = catalog.section_index(title).unwrap();
        let section = catalog
            .tree
            .get::<AnchorNav>(catalog.nav)
            .unwrap()
            .target(index)
            .unwrap();
        let grid = *catalog.tree.children(section).last().unwrap();
        catalog.tree.children(grid).to_vec()
    }

    #[test]
    fn widening_the_window_never_takes_a_column_of_cards_away() {
        let columns = |width: f32| {
            let (catalog, _, _) = catalog_at(width);
            let cards = cards_of(&catalog, "Container");
            let top = catalog.tree.window_rect(cards[0]).unwrap().y;
            cards
                .iter()
                .filter(|&&c| catalog.tree.window_rect(c).unwrap().y == top)
                .count()
        };
        let mut before = 0;
        for width in [
            360.0,
            559.0,
            560.0,
            720.0,
            NARROW - 1.0,
            NARROW,
            1024.0,
            1600.0,
        ] {
            let now = columns(width);
            assert!(now >= before, "{width}: {now} columns, {before} narrower");
            before = now;
        }
        assert!(columns(NARROW) >= 2, "the sidebar docks beside one column");
    }

    #[test]
    fn a_compact_window_gives_its_one_column_the_same_margin_on_either_side() {
        for width in [360.0, 390.0, 520.0] {
            let (catalog, _, _) = catalog_at(width);
            let view = catalog.tree.window_rect(catalog.scroll).unwrap();
            let card = catalog
                .tree
                .window_rect(cards_of(&catalog, "Container")[0])
                .unwrap();
            let (left, right) = (card.x - view.x, view.right() - card.right());
            assert!((left - right).abs() < 0.5, "{width}: {left} | {right}");
        }
    }

    #[test]
    fn cards_fit_the_window_but_never_squeeze_what_they_hold() {
        for width in [360.0, 720.0, 1280.0] {
            let (catalog, _, _) = catalog_at(width);
            let tree = &catalog.tree;
            let view = tree.window_rect(catalog.scroll).unwrap();
            // A banner is as wide as its container: its card fits a narrow window.
            let banner = tree
                .window_rect(cards_of(&catalog, "Notification banner")[0])
                .unwrap();
            assert!(banner.right() <= view.right() + 0.5, "{width}: {banner:?}");
            for &(card, max) in &catalog.cards {
                let r = tree.window_rect(card).unwrap();
                let mut far = r.right();
                let mut stack = tree.children(card).to_vec();
                while let Some(id) = stack.pop() {
                    if tree.is_hidden(id) {
                        continue;
                    }
                    far = far.max(tree.window_rect(id).unwrap().right());
                    if tree.get::<ScrollView>(id).is_none() {
                        stack.extend_from_slice(tree.children(id));
                    }
                }
                // Only a card held at its widest may have more than fits in it.
                assert!(
                    far <= r.right() + 0.5 || (r.width - max).abs() < 0.5,
                    "{width}: a card {:.0} wide holds {:.0}",
                    r.width,
                    far - r.x
                );
            }
        }
    }

    #[test]
    fn no_card_is_wider_than_the_window_or_holds_more_than_it_shows() {
        for width in [360.0, 560.0, 1024.0, 1280.0] {
            let (catalog, _, _) = catalog_at(width);
            let tree = &catalog.tree;
            let view = tree.window_rect(catalog.scroll).unwrap();
            for &(card, _) in &catalog.cards {
                let r = tree.window_rect(card).unwrap();
                let mut far = r.right();
                let mut stack = tree.children(card).to_vec();
                while let Some(id) = stack.pop() {
                    if tree.is_hidden(id) {
                        continue;
                    }
                    far = far.max(tree.window_rect(id).unwrap().right());
                    // What scrolls inside the card may be as wide as it likes.
                    if tree.get::<ScrollView>(id).is_none() {
                        stack.extend_from_slice(tree.children(id));
                    }
                }
                let caption = tree
                    .children(card)
                    .iter()
                    .rev()
                    .find_map(|&c| tree.get::<Label>(c).map(|l| l.text().to_owned()));
                assert!(
                    r.right() <= view.right() + 0.5,
                    "{width}: a card {:.0} wide sticks out of the window: {caption:?}",
                    r.width
                );
                assert!(
                    far <= r.right() + 0.5,
                    "{width}: a card {:.0} wide holds {:.0}: {caption:?}",
                    r.width,
                    far - r.x
                );
            }
        }
    }

    #[test]
    fn every_card_is_as_tall_as_its_example_with_the_caption_right_under_it() {
        let (catalog, _, _) = catalog_at(1280.0);
        // Sections whose cards hold examples of very different heights side by side.
        for title in ["Container", "Stack view", "Form field", "Theme"] {
            let cards = cards_of(&catalog, title);
            let rect = |id: WidgetId| catalog.tree.window_rect(id).unwrap();
            let top = rect(cards[0]).y;
            let row: Vec<_> = cards.iter().filter(|&&c| rect(c).y == top).collect();
            assert!(row.len() > 1, "{title}: one card in its first row");
            for &&card in &row {
                let parts = catalog.tree.children(card);
                // The example's box, the divider, the caption: measure from what the
                // example's box holds, which a stretched box would leave behind.
                let example = catalog
                    .tree
                    .children(parts[0])
                    .iter()
                    .map(|&c| rect(c).bottom())
                    .fold(f32::MIN, f32::max);
                let divider = (below(&catalog.tree, card).into_iter())
                    .find(|&id| catalog.tree.get::<Separator>(id).is_some())
                    .unwrap();
                assert!(divider == parts[1] || catalog.tree.parent(divider) == Some(parts[1]));
                let space = rect(divider).y - example;
                assert!(
                    space <= 20.0,
                    "{title}: {space} pt of empty card between an example and its caption"
                );
            }
        }
    }

    #[test]
    fn the_sidebar_follows_a_page_that_coasts_and_shows_where_it_is() {
        use noa_gpui_core::widgets::ScrollView;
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
        Screen::prepare(&mut catalog, viewport, &mut text);
        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        // A flick: the page keeps moving after the last wheel event, with no input.
        let pos = Point::new(view.x + 40.0, view.y + 40.0);
        let mut now = 0.0;
        for _ in 0..6 {
            catalog.tree.set_now(now);
            catalog.dispatch(
                Event::Wheel {
                    pos,
                    delta: Point::new(0.0, -400.0),
                    glide: true,
                },
                &mut text,
            );
            Screen::prepare(&mut catalog, viewport, &mut text);
            now += 1.0 / 60.0;
        }
        let after_input = catalog
            .tree
            .get::<ScrollView>(catalog.scroll)
            .unwrap()
            .offset();
        for _ in 0..600 {
            now += 1.0 / 60.0;
            catalog.tree.animate(now, &mut text);
            Screen::prepare(&mut catalog, viewport, &mut text);
        }
        let offset = catalog
            .tree
            .get::<ScrollView>(catalog.scroll)
            .unwrap()
            .offset();
        assert!(
            offset > after_input,
            "the page did not coast ({after_input} → {offset})"
        );

        let shown = catalog.tree.get::<AnchorNav>(catalog.nav).unwrap().active();
        // The section being read: the last whose top is above a third of the view.
        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let line = view.y + CONTENT_PAD + view.height / 3.0;
        let nav = catalog.tree.get::<AnchorNav>(catalog.nav).unwrap();
        let reading = (0..nav.anchor_count())
            .rposition(|i| {
                let section = nav.target(i).unwrap();
                catalog.tree.window_rect(section).unwrap().y <= line
            })
            .unwrap();
        assert_eq!(
            shown,
            Some(reading),
            "the sidebar kept an old section highlighted"
        );
        assert!(shown.unwrap() > 3);

        // And the highlighted section is in view in the sidebar.
        let accessibility = catalog.tree.accessibility_update(1.0);
        let row = accessibility
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == noa_gpui_core::accesskit::Role::Link && n.is_selected() == Some(true)
            })
            .and_then(|(_, n)| n.bounds())
            .unwrap();
        let sidebar = catalog.tree.window_rect(catalog.sidebar).unwrap();
        assert!(
            row.y0 as f32 >= sidebar.y && row.y1 as f32 <= sidebar.bottom(),
            "the highlighted section is out of the sidebar's view"
        );
    }

    #[test]
    fn a_sidebar_shown_again_opens_at_the_section_being_read() {
        // Read far down the page in a narrow window, where the sidebar is hidden…
        let (mut catalog, mut text, narrow) = catalog_at(600.0);
        let nav = catalog.nav;
        let last = catalog.tree.get::<AnchorNav>(nav).unwrap().anchor_count() - 1;
        AnchorNav::scroll_to(&mut catalog.tree, nav, last / 2);
        settle(&mut catalog, &mut text, narrow);
        let reading = catalog.tree.get::<AnchorNav>(nav).unwrap().active();
        assert!(
            reading.unwrap() > 20,
            "the page did not go down: {reading:?}"
        );

        // …then widen it: the sidebar comes back showing where the reader is.
        let wide = Size::new(1280.0, 800.0);
        Screen::prepare(&mut catalog, wide, &mut text);
        let accessibility = catalog.tree.accessibility_update(1.0);
        let row = accessibility
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == noa_gpui_core::accesskit::Role::Link && n.is_selected() == Some(true)
            })
            .and_then(|(_, n)| n.bounds())
            .unwrap();
        let sidebar = catalog.tree.window_rect(catalog.sidebar).unwrap();
        assert!(
            row.y0 as f32 >= sidebar.y && row.y1 as f32 <= sidebar.bottom(),
            "the highlighted section is out of the sidebar's view"
        );
    }

    #[test]
    fn no_card_is_cut_off_or_needs_the_page_to_scroll_sideways() {
        use noa_gpui_core::widgets::GroupBox;
        for (width, height) in [
            (1280.0, 800.0),
            (1024.0, 768.0),
            (900.0, 700.0),
            (640.0, 480.0),
            (360.0, 640.0),
        ] {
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
            Screen::prepare(&mut catalog, Size::new(width, height), &mut text);
            let tree = &catalog.tree;
            let view = tree.window_rect(catalog.scroll).unwrap();
            let layout = tree.layout(catalog.scroll).unwrap();
            let reach = view.x + layout.content_size.width;
            let mut cut = 0;
            for &section in tree.children(catalog.scroll) {
                for &grid in tree.children(section) {
                    for &card in tree.children(grid) {
                        if tree.get::<GroupBox>(card).is_none() {
                            continue;
                        }
                        let right = tree.window_rect(card).unwrap().right();
                        cut += usize::from(right > view.right() + 0.5);
                        assert!(
                            right <= reach + 0.5,
                            "{width}: a card ends at {right}, past {reach}"
                        );
                    }
                }
            }
            assert_eq!(cut, 0, "{width}: cards cut off");
            assert_eq!(
                layout.content_size.width, layout.rect.width,
                "{width}: nothing to scroll to sideways"
            );
        }
    }

    #[test]
    fn the_keyboard_reaches_every_control_and_sees_it() {
        use noa_gpui_core::{Key, Modifiers};
        use std::collections::HashSet;
        for (width, height) in [(1280.0, 800.0), (640.0, 480.0)] {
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
            let size = Size::new(width, height);
            catalog.tree.prepare(size, &mut text);
            assert_eq!(catalog.tree.focused(), None, "focused before any key");
            let view = catalog.tree.window_rect(catalog.scroll).unwrap();
            let mut seen = HashSet::new();
            let (mut first, mut ctrl, mut escapes) = (None, false, 0);
            loop {
                let modifiers = Modifiers {
                    ctrl,
                    ..Default::default()
                };
                let key = Event::KeyDown {
                    key: Key::Tab,
                    modifiers,
                };
                catalog.tree.dispatch(key, &mut text);
                catalog.tree.prepare(size, &mut text);
                let focused = catalog.tree.focused().unwrap();
                if Some(focused) == first {
                    break;
                }
                if !seen.insert(focused) {
                    // Tab cycled inside something, so Ctrl+Tab must leave it.
                    assert!(!ctrl, "{width}: Ctrl+Tab did not leave {focused:?}");
                    (ctrl, escapes) = (true, escapes + 1);
                    continue;
                }
                (first, ctrl) = (first.or(Some(focused)), false);
                if catalog.tree.ancestors(focused).any(|a| a == catalog.scroll) {
                    // All of it, or its start when it is larger than the view.
                    let r = catalog.tree.window_rect(focused).unwrap();
                    let fits_x = r.right() <= view.right() + 0.5 || r.width > view.width;
                    let fits_y = r.bottom() <= view.bottom() + 0.5 || r.height > view.height;
                    assert!(
                        r.x >= view.x && r.y >= view.y && fits_x && fits_y,
                        "{width}: {focused:?} at {r:?} is out of view"
                    );
                }
            }
            assert!(seen.len() > 250, "{width}: only {} controls", seen.len());
            assert!(escapes > 0, "{width}: the test no longer covers Ctrl+Tab");
        }
    }

    fn below(tree: &UiTree, root: WidgetId) -> Vec<WidgetId> {
        let mut found = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            found.push(id);
            stack.extend(tree.children(id).iter().rev());
        }
        found
    }

    fn texts_below(tree: &UiTree, root: WidgetId) -> Vec<String> {
        let labels = below(tree, root).into_iter();
        labels
            .filter_map(|id| tree.get::<Label>(id).map(|l| l.text().to_owned()))
            .collect()
    }

    fn rect(catalog: &Catalog, id: WidgetId) -> noa_gpui_scene::Rect {
        catalog.tree.window_rect(id).unwrap()
    }

    fn page_offset(catalog: &Catalog) -> f32 {
        let page = catalog.tree.get::<ScrollView>(catalog.scroll).unwrap();
        page.offset()
    }

    fn active_section(catalog: &Catalog) -> Option<usize> {
        let nav = catalog.tree.get::<AnchorNav>(catalog.nav).unwrap();
        nav.active()
    }

    fn overview_is_marked(catalog: &Catalog, link: WidgetId) -> bool {
        catalog.tree.get::<NavItem>(link).unwrap().is_selected()
    }

    fn press(catalog: &mut Catalog, text: &mut TextStore, key: Key, viewport: Size) {
        let modifiers = Default::default();
        catalog.dispatch(Event::KeyDown { key, modifiers }, text);
        Screen::prepare(catalog, viewport, text);
    }

    fn first_line(catalog: &Catalog, title: &str) -> Vec<noa_gpui_scene::Rect> {
        let cards: Vec<_> = (cards_of(catalog, title).into_iter())
            .map(|card| rect(catalog, card))
            .collect();
        let top = cards[0].y;
        cards.into_iter().filter(|card| card.y == top).collect()
    }

    fn all_sections() -> impl Iterator<Item = &'static SectionSpec> {
        GROUPS.iter().flat_map(|(_, specs)| specs.iter())
    }

    #[test]
    fn the_catalog_opens_on_an_overview_that_counts_what_is_in_it() {
        use crate::a11y_audit::has_control;
        let (catalog, _, viewport) = catalog_at(1280.0);
        assert_eq!(page_offset(&catalog), 0.0);
        assert_eq!(active_section(&catalog), None);
        let part = catalog.overview.page_part;
        let view = rect(&catalog, catalog.scroll);
        assert_eq!(rect(&catalog, part).y, view.y + CONTENT_PAD);
        assert!(rect(&catalog, part).bottom() <= viewport.height);

        let sections = GROUPS.iter().map(|(_, specs)| specs.len()).sum::<usize>();
        let texts = texts_below(&catalog.tree, part);
        assert_eq!(texts[0], "UI Catalog");
        assert_eq!(
            texts[1],
            format!(
                "{sections} sections show every widget of noa-gpui, live. Operate a widget in \
                 its card, then copy the code under it."
            )
        );
        for (group, specs) in GROUPS {
            let name = title_case(group);
            let count = format!("{} sections", specs.len());
            let at = texts.iter().position(|t| *t == name).expect(&name);
            assert_eq!(texts[at + 1], count, "{name}");
            let link = format!("Go to {name}, {count}");
            assert!(has_control(&catalog.tree, &link), "{link}");
        }
        for title in ["Table view", "Data grid", "Charts", "Remote rows"] {
            assert!(texts.iter().any(|t| t == title), "{title}");
            assert!(has_control(&catalog.tree, &format!("Go to {title}")));
        }

        let first_section = rect(&catalog, section_of(&catalog, "Container"));
        let gap = first_section.y - rect(&catalog, part).bottom();
        assert_eq!(gap, SECTION_GAP);
    }

    #[test]
    fn the_overview_fills_whole_lines_and_is_one_column_at_320_points() {
        use crate::a11y_audit::control_named;
        let lines = |width: f32, names: &[String]| {
            let (catalog, _, _) = catalog_at(width);
            let mut tops: Vec<f32> = names
                .iter()
                .map(|name| rect(&catalog, control_named(&catalog.tree, name)).y)
                .collect();
            tops.dedup();
            tops.len()
        };
        let cards =
            ["Table view", "Data grid", "Charts", "Remote rows"].map(|t| format!("Go to {t}"));
        let links = GROUPS
            .map(|(group, specs)| format!("Go to {}, {} sections", title_case(group), specs.len()));
        for (width, card_lines, link_lines) in [
            (320.0, 4, 12),
            (1244.0, 1, 2),
            (1280.0, 1, 2),
            (1920.0, 1, 2),
        ] {
            assert_eq!(lines(width, &cards), card_lines, "{width}");
            assert_eq!(lines(width, &links), link_lines, "{width}");
        }
    }

    #[test]
    fn the_overview_leads_to_the_data_sections_and_every_group() {
        use crate::a11y_audit::control_named;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let mut ways: Vec<(String, &str)> = ["Table view", "Data grid", "Charts", "Remote rows"]
            .map(|title| (format!("Go to {title}"), title))
            .to_vec();
        ways.extend(GROUPS.iter().map(|(group, specs)| {
            let name = format!("Go to {}, {} sections", title_case(group), specs.len());
            (name, specs[0].title)
        }));
        for (name, title) in ways {
            let link = control_named(&catalog.tree, &name);
            for by_keyboard in [false, true] {
                if by_keyboard {
                    catalog.tree.set_focus(Some(link));
                    press(&mut catalog, &mut text, Key::Space, viewport);
                } else {
                    click(&mut catalog, &mut text, link, viewport);
                }
                assert_eq!(active_section(&catalog), section_titled(title), "{name}");
                let top = rect(&catalog, section_of(&catalog, title)).y;
                let view = rect(&catalog, catalog.scroll);
                assert!((top - view.y - CONTENT_PAD).abs() < 1.0, "{name}: {top}");
                assert_eq!(catalog.tree.focused(), None, "{name}");
                catalog.perform("Go", "Go to Top", &mut text);
                Screen::prepare(&mut catalog, viewport, &mut text);
            }
        }

        let search = catalog.overview.search;
        click(&mut catalog, &mut text, search, viewport);
        assert!(catalog.palette.is_some(), "Search sections opened nothing");
    }

    #[test]
    fn the_sidebar_marks_the_overview_until_the_first_section_is_read() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let link = catalog.overview_link;
        assert!(overview_is_marked(&catalog, link));
        assert_eq!(active_section(&catalog), None);

        let pos = center_of(&catalog.tree, catalog.scroll);
        let first = section_of(&catalog, "Container");
        let mut wheeled = 0;
        while active_section(&catalog).is_none() {
            let view = rect(&catalog, catalog.scroll);
            assert!(
                rect(&catalog, first).y > view.y + CONTENT_PAD + view.height / 3.0,
                "the first section is read and the overview still marked"
            );
            assert!(overview_is_marked(&catalog, link));
            let delta = Point::new(0.0, -20.0);
            let glide = false;
            catalog.dispatch(Event::Wheel { pos, delta, glide }, &mut text);
            Screen::prepare(&mut catalog, viewport, &mut text);
            wheeled += 1;
        }
        assert!(wheeled > 1);
        assert_eq!(active_section(&catalog), Some(0));
        assert!(!overview_is_marked(&catalog, link));

        catalog.scroll_to(section_titled("Theme").unwrap());
        Screen::prepare(&mut catalog, viewport, &mut text);
        click(&mut catalog, &mut text, link, viewport);
        assert_eq!(page_offset(&catalog), 0.0);
        assert!(overview_is_marked(&catalog, link));

        catalog.scroll_to(section_titled("Theme").unwrap());
        catalog.tree.set_focus(Some(link));
        press(&mut catalog, &mut text, Key::Enter, viewport);
        assert_eq!(page_offset(&catalog), 0.0);
        assert_eq!(catalog.tree.focused(), None);
        press(&mut catalog, &mut text, Key::Tab, viewport);
        assert_eq!(catalog.tree.focused(), Some(catalog.overview.search));
    }

    #[test]
    fn going_to_the_top_stays_there_whatever_had_the_focus() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        for by_palette in [true, false] {
            let far_down = first_button_in(&catalog, "Theme");
            catalog.tree.set_focus(Some(far_down));
            settle(&mut catalog, &mut text, viewport);
            assert!(page_offset(&catalog) > 0.0);
            if by_palette {
                choose_in_palette(&mut catalog, &mut text, "Go to Top");
            } else {
                let modifiers = noa_gpui_core::Modifiers {
                    command: true,
                    ..Default::default()
                };
                let key = Key::ArrowUp;
                catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
            }
            settle(&mut catalog, &mut text, viewport);
            assert_eq!(page_offset(&catalog), 0.0, "by the palette: {by_palette}");
            assert!(overview_is_marked(&catalog, catalog.overview_link));
            press(&mut catalog, &mut text, Key::Tab, viewport);
            assert_eq!(catalog.tree.focused(), Some(catalog.overview.search));
        }
    }

    fn press_top_shortcut(catalog: &mut Catalog, text: &mut TextStore, viewport: Size) {
        let modifiers = noa_gpui_core::Modifiers {
            command: true,
            ..Default::default()
        };
        let key = Key::ArrowUp;
        catalog.dispatch(Event::KeyDown { key, modifiers }, text);
        settle(catalog, text, viewport);
    }

    fn assert_at_the_overview(catalog: &mut Catalog, text: &mut TextStore, viewport: Size) {
        assert_eq!(page_offset(catalog), 0.0);
        assert_eq!(active_section(catalog), None);
        assert!(overview_is_marked(catalog, catalog.overview_link));
        assert_eq!(catalog.tree.focused(), None);
        press(catalog, text, Key::Tab, viewport);
        assert_eq!(catalog.tree.focused(), Some(catalog.overview.search));
    }

    #[test]
    fn the_top_shortcut_works_from_every_control_around_the_page() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let slider = section_titled("Slider").unwrap();
        for control in [
            catalog.sidebar_button,
            catalog.search_button,
            catalog.overview_link,
            catalog.nav,
        ] {
            catalog.scroll_to(slider);
            settle(&mut catalog, &mut text, viewport);
            catalog.tree.set_focus(Some(control));
            press_top_shortcut(&mut catalog, &mut text, viewport);
            assert_at_the_overview(&mut catalog, &mut text, viewport);
        }
    }

    #[test]
    fn the_top_shortcut_leaves_the_drawer_from_every_control_in_it() {
        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        let slider = section_titled("Slider").unwrap();
        for control in 0..4 {
            catalog.scroll_to(slider);
            let button = catalog.sidebar_button;
            click(&mut catalog, &mut text, button, viewport);
            settle(&mut catalog, &mut text, viewport);
            let (sheet, nav, close) = catalog.nav_drawer.unwrap();
            let controls = [Some(nav), catalog.drawer_overview_link, Some(close), None];
            catalog.tree.set_focus(controls[control]);
            press_top_shortcut(&mut catalog, &mut text, viewport);
            assert!(!catalog.tree.contains(sheet));
            assert_at_the_overview(&mut catalog, &mut text, viewport);
        }
    }

    #[test]
    fn a_plain_arrow_still_moves_through_the_sections() {
        for width in [1280.0, 390.0] {
            let (mut catalog, mut text, viewport) = catalog_at(width);
            let slider = section_titled("Slider").unwrap();
            catalog.scroll_to(slider);
            if width < NARROW {
                let button = catalog.sidebar_button;
                click(&mut catalog, &mut text, button, viewport);
            } else {
                catalog.tree.set_focus(Some(catalog.nav));
            }
            let offset = page_offset(&catalog);
            press(&mut catalog, &mut text, Key::ArrowUp, viewport);
            assert_eq!(page_offset(&catalog), offset);
            press(&mut catalog, &mut text, Key::Enter, viewport);
            assert_eq!(active_section(&catalog), Some(slider - 1), "{width}");
        }
    }

    #[test]
    fn the_top_shortcut_does_not_reach_past_a_sheet_over_the_sections() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.scroll_to(section_titled("Slider").unwrap());
        catalog.tree.set_focus(Some(catalog.nav));
        catalog.open_shortcuts();
        settle(&mut catalog, &mut text, viewport);
        let offset = page_offset(&catalog);
        press_top_shortcut(&mut catalog, &mut text, viewport);
        assert_eq!(page_offset(&catalog), offset);
    }

    #[derive(Debug, Clone, Copy)]
    enum AlsoOnScreen {
        Nothing,
        PersistentToast,
        Tooltip,
    }

    impl AlsoOnScreen {
        const ALL: [Self; 3] = [Self::Nothing, Self::PersistentToast, Self::Tooltip];

        fn show(
            self,
            catalog: &mut Catalog,
            text: &mut TextStore,
            viewport: Size,
            has_a_tooltip: WidgetId,
        ) {
            use noa_gpui_core::widgets::Toast;
            match self {
                Self::Nothing => {}
                Self::PersistentToast => {
                    let toast = Toast::new("Export finished").persistent();
                    let toast = toast.show(&mut catalog.tree);
                    settle(catalog, text, viewport);
                    assert!(catalog.tree.is_visible(toast));
                }
                Self::Tooltip => {
                    let pos = center_of(&catalog.tree, has_a_tooltip);
                    catalog.dispatch(Event::PointerMove { pos }, text);
                    settle(catalog, text, viewport);
                    assert!(catalog.tree.tooltip_overlay().is_some());
                }
            }
        }
    }

    #[derive(Debug, Clone, Copy)]
    enum ArrivesBy {
        KeyEvent,
        #[cfg(all(feature = "native", target_os = "macos"))]
        SystemMenu,
    }

    impl ArrivesBy {
        fn set_up(self, catalog: &mut Catalog) {
            match self {
                Self::KeyEvent => catalog.tree.set_hidden(catalog.menu_bar, false),
                #[cfg(all(feature = "native", target_os = "macos"))]
                Self::SystemMenu => catalog.use_system_menu_bar(),
            }
        }

        fn press_top_shortcut(self, catalog: &mut Catalog, text: &mut TextStore, viewport: Size) {
            match self {
                Self::KeyEvent => press_top_shortcut(catalog, text, viewport),
                #[cfg(all(feature = "native", target_os = "macos"))]
                Self::SystemMenu => {
                    let menus = catalog.app_menus();
                    let go = menus.iter().position(|menu| menu.title == "Go").unwrap();
                    assert_eq!(menus[go].items[0].shortcut_key(), Some(TOP_SHORTCUT));
                    catalog.app_menu_chosen(go, 0, text);
                    settle(catalog, text, viewport);
                }
            }
        }
    }

    #[derive(Debug, PartialEq)]
    struct Place {
        offset: f32,
        section: Option<usize>,
        focus: Option<WidgetId>,
    }

    fn place(catalog: &Catalog) -> Place {
        Place {
            offset: page_offset(catalog),
            section: active_section(catalog),
            focus: catalog.tree.focused(),
        }
    }

    const TOP: Place = Place {
        offset: 0.0,
        section: None,
        focus: None,
    };

    fn assert_the_top_shortcut_works_from_the_list_and_the_page(by: ArrivesBy) {
        type Focus = fn(&Catalog) -> Option<WidgetId>;
        let from: [(&str, Focus); 3] = [
            ("the list", |catalog| Some(catalog.nav)),
            ("a button of the page", |catalog| {
                Some(first_button_in(catalog, "Toast"))
            }),
            ("the page", |_| None),
        ];
        for also in AlsoOnScreen::ALL {
            for (from, focus) in from {
                let (mut catalog, mut text, viewport) = catalog_at(1280.0);
                by.set_up(&mut catalog);
                catalog.scroll_to(section_titled("Toast").unwrap());
                settle(&mut catalog, &mut text, viewport);
                catalog.tree.set_focus(focus(&catalog));
                let search = catalog.search_button;
                also.show(&mut catalog, &mut text, viewport, search);
                assert!(page_offset(&catalog) > 0.0);
                by.press_top_shortcut(&mut catalog, &mut text, viewport);
                let case = format!("{by:?} from {from}, on screen: {also:?}");
                assert_eq!(place(&catalog), TOP, "{case}");
                assert_at_the_overview(&mut catalog, &mut text, viewport);
            }
        }
    }

    fn assert_the_top_shortcut_works_from_the_drawer(by: ArrivesBy) {
        for (also, before_the_drawer) in [
            (AlsoOnScreen::Nothing, false),
            (AlsoOnScreen::PersistentToast, true),
            (AlsoOnScreen::PersistentToast, false),
            (AlsoOnScreen::Tooltip, false),
        ] {
            for in_the_list in [true, false] {
                let (mut catalog, mut text, viewport) = catalog_at(390.0);
                by.set_up(&mut catalog);
                catalog.scroll_to(section_titled("Toast").unwrap());
                settle(&mut catalog, &mut text, viewport);
                let button = catalog.sidebar_button;
                if before_the_drawer {
                    also.show(&mut catalog, &mut text, viewport, button);
                }
                click(&mut catalog, &mut text, button, viewport);
                let (sheet, nav, _) = catalog.nav_drawer.unwrap();
                let hinted = Button::new("Hinted").tooltip("A hint");
                let hinted = catalog.tree.insert(Some(sheet), hinted);
                settle(&mut catalog, &mut text, viewport);
                catalog.tree.set_focus(in_the_list.then_some(nav));
                if !before_the_drawer {
                    also.show(&mut catalog, &mut text, viewport, hinted);
                }
                assert!(page_offset(&catalog) > 0.0);
                by.press_top_shortcut(&mut catalog, &mut text, viewport);
                let case = format!("{by:?}, {also:?}, before the drawer: {before_the_drawer}");
                assert_eq!(place(&catalog), TOP, "{case}");
                assert!(!catalog.tree.contains(sheet), "{case}");
                assert_at_the_overview(&mut catalog, &mut text, viewport);
            }
        }
    }

    fn assert_the_top_shortcut_does_nothing_while_a_sheet_or_the_palette_is_open(by: ArrivesBy) {
        const LIST: &str = "the list";
        const PAGE: &str = "the page";
        const DRAWER: &str = "the drawer";
        type Open = fn(&mut Catalog);
        let sheet: Open = Catalog::open_shortcuts;
        let palette: Open = Catalog::open_palette;
        let alert: Open = Catalog::open_about;
        for (cover, open, from) in [
            ("the sheet", sheet, LIST),
            ("the sheet", sheet, PAGE),
            ("the sheet", sheet, DRAWER),
            ("the alert", alert, LIST),
            ("the palette", palette, LIST),
            ("the palette", palette, PAGE),
        ] {
            for also in AlsoOnScreen::ALL {
                let case = format!("{by:?}, {cover} over {from}, on screen: {also:?}");
                let width = if from == DRAWER { 390.0 } else { 1280.0 };
                let (mut catalog, mut text, viewport) = catalog_at(width);
                by.set_up(&mut catalog);
                catalog.scroll_to(section_titled("Toast").unwrap());
                settle(&mut catalog, &mut text, viewport);
                let focus = match from {
                    LIST => catalog.nav,
                    PAGE => first_button_in(&catalog, "Toast"),
                    _ => catalog.sidebar_button,
                };
                catalog.tree.set_focus(Some(focus));
                if from == DRAWER {
                    press(&mut catalog, &mut text, Key::Enter, viewport);
                    settle(&mut catalog, &mut text, viewport);
                }
                open(&mut catalog);
                let covering = catalog.tree.overlays().last().unwrap();
                let hinted = Button::new("Hinted").tooltip("A hint");
                let hinted = catalog.tree.insert(Some(covering), hinted);
                settle(&mut catalog, &mut text, viewport);
                also.show(&mut catalog, &mut text, viewport, hinted);
                let before = place(&catalog);
                assert!(before.offset > 0.0, "{case}");

                by.press_top_shortcut(&mut catalog, &mut text, viewport);
                assert_eq!(place(&catalog), before, "{case}");
                assert!(catalog.tree.contains(covering), "{case}");
                assert_eq!(catalog.nav_drawer.is_some(), from == DRAWER, "{case}");
                press(&mut catalog, &mut text, Key::Tab, viewport);
                let focused = catalog.tree.focused().unwrap();
                let mut around = catalog.tree.ancestors(focused);
                assert!(around.any(|a| a == covering), "{case}");
            }
        }
    }

    fn assert_the_top_shortcut_does_nothing_while_the_palette_is_open_over_the_drawer(
        by: ArrivesBy,
    ) {
        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        by.set_up(&mut catalog);
        catalog.scroll_to(section_titled("Toast").unwrap());
        settle(&mut catalog, &mut text, viewport);
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        settle(&mut catalog, &mut text, viewport);
        catalog.perform("View", "Command Palette…", &mut text);
        settle(&mut catalog, &mut text, viewport);
        let before = place(&catalog);
        by.press_top_shortcut(&mut catalog, &mut text, viewport);
        assert_eq!(place(&catalog), before, "{by:?}");
        assert!(catalog.palette_is_open() && catalog.nav_drawer.is_some());
    }

    #[derive(Debug, Clone, Copy)]
    enum TakesEveryKey {
        EditorPalette,
        PopUpMenu,
        ContextMenu,
        ColorPicker,
    }

    impl TakesEveryKey {
        fn open(self, catalog: &mut Catalog, text: &mut TextStore, viewport: Size) -> WidgetId {
            use noa_gpui_core::PointerButton::{Primary, Secondary};
            use noa_gpui_core::widgets::{ColorWell, ContextMenuArea, PopUpButton};
            type Find = fn(&Catalog, &str) -> WidgetId;
            let (title, find, button): (_, Find, _) = match self {
                Self::EditorPalette => ("Command palette", first_button_in, Primary),
                Self::PopUpMenu => ("Pop-up button", first_in::<PopUpButton>, Primary),
                Self::ContextMenu => ("Context menu", first_in::<ContextMenuArea>, Secondary),
                Self::ColorPicker => ("Color well", first_in::<ColorWell>, Primary),
            };
            catalog.scroll_to(section_titled(title).unwrap());
            settle(catalog, text, viewport);
            let pos = center_of(&catalog.tree, find(catalog, title));
            catalog.dispatch(Event::PointerDown { pos, button }, text);
            catalog.dispatch(Event::PointerUp { pos, button }, text);
            settle(catalog, text, viewport);
            let opened = catalog.tree.overlays().last().expect(title);
            assert_eq!(catalog.tree.focused(), Some(opened), "{title}");
            opened
        }
    }

    fn assert_the_top_shortcut_does_nothing_while_something_open_takes_every_key(by: ArrivesBy) {
        for (open, also) in [
            (TakesEveryKey::EditorPalette, AlsoOnScreen::Nothing),
            (TakesEveryKey::EditorPalette, AlsoOnScreen::PersistentToast),
            (TakesEveryKey::EditorPalette, AlsoOnScreen::Tooltip),
            (TakesEveryKey::PopUpMenu, AlsoOnScreen::Nothing),
            (TakesEveryKey::ContextMenu, AlsoOnScreen::Nothing),
            (TakesEveryKey::ColorPicker, AlsoOnScreen::Nothing),
        ] {
            let case = format!("{by:?}, {open:?}, on screen: {also:?}");
            let focus_after_tab = |shortcut_first: bool| {
                let (mut catalog, mut text, viewport) = catalog_at(1280.0);
                by.set_up(&mut catalog);
                let opened = open.open(&mut catalog, &mut text, viewport);
                let search = catalog.search_button;
                also.show(&mut catalog, &mut text, viewport, search);
                if shortcut_first {
                    let before = place(&catalog);
                    assert!(before.offset > 0.0, "{case}");
                    by.press_top_shortcut(&mut catalog, &mut text, viewport);
                    assert_eq!(place(&catalog), before, "{case}");
                    assert!(catalog.tree.contains(opened), "{case}");
                }
                press(&mut catalog, &mut text, Key::Tab, viewport);
                catalog.tree.focused()
            };
            assert_eq!(focus_after_tab(true), focus_after_tab(false), "{case}");
        }
    }

    #[test]
    fn the_top_shortcut_works_from_the_list_and_the_page_whatever_else_is_on_screen() {
        assert_the_top_shortcut_works_from_the_list_and_the_page(ArrivesBy::KeyEvent);
    }

    #[test]
    fn the_top_shortcut_works_from_the_drawer_whatever_else_is_on_screen() {
        assert_the_top_shortcut_works_from_the_drawer(ArrivesBy::KeyEvent);
    }

    #[test]
    fn the_top_shortcut_does_nothing_while_a_sheet_or_the_palette_is_open() {
        assert_the_top_shortcut_does_nothing_while_a_sheet_or_the_palette_is_open(
            ArrivesBy::KeyEvent,
        );
    }

    #[test]
    fn the_top_shortcut_does_nothing_while_the_palette_is_open_over_the_drawer() {
        assert_the_top_shortcut_does_nothing_while_the_palette_is_open_over_the_drawer(
            ArrivesBy::KeyEvent,
        );
    }

    #[test]
    fn the_top_shortcut_does_nothing_while_something_open_takes_every_key() {
        assert_the_top_shortcut_does_nothing_while_something_open_takes_every_key(
            ArrivesBy::KeyEvent,
        );
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    mod the_top_shortcut_of_the_system_menu {
        use super::*;

        #[test]
        fn works_from_the_list_and_the_page_whatever_else_is_on_screen() {
            assert_the_top_shortcut_works_from_the_list_and_the_page(ArrivesBy::SystemMenu);
        }

        #[test]
        fn works_from_the_drawer_whatever_else_is_on_screen() {
            assert_the_top_shortcut_works_from_the_drawer(ArrivesBy::SystemMenu);
        }

        #[test]
        fn does_nothing_while_a_sheet_or_the_palette_is_open() {
            assert_the_top_shortcut_does_nothing_while_a_sheet_or_the_palette_is_open(
                ArrivesBy::SystemMenu,
            );
        }

        #[test]
        fn does_nothing_while_something_open_takes_every_key() {
            assert_the_top_shortcut_does_nothing_while_something_open_takes_every_key(
                ArrivesBy::SystemMenu,
            );
        }

        #[test]
        fn does_nothing_while_the_palette_is_open_over_the_drawer() {
            assert_the_top_shortcut_does_nothing_while_the_palette_is_open_over_the_drawer(
                ArrivesBy::SystemMenu,
            );
        }
    }

    #[test]
    fn go_to_top_chosen_in_a_palette_over_a_sheet_leaves_the_covered_page_alone() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        choose_in_palette(&mut catalog, &mut text, "Go to Top");
        catalog.scroll_to(section_titled("Toast").unwrap());
        catalog.open_shortcuts();
        settle(&mut catalog, &mut text, viewport);
        let before = place(&catalog);
        let (sheet, _, done) = catalog.shortcuts_sheet.unwrap();
        assert_eq!(before.focus, Some(done));
        catalog.open_palette();
        settle(&mut catalog, &mut text, viewport);

        let shown = catalog.tree.accessibility_update(1.0).nodes;
        let mut named = shown.iter().map(|(_, node)| node);
        let row = named.find(|node| node.label() == Some("Go to Top"));
        let row = row.and_then(|node| node.bounds()).unwrap();
        let pos = Point::new(row.x0 as f32 + 1.0, row.y0 as f32 + 1.0);
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
        catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
        settle(&mut catalog, &mut text, viewport);
        assert!(!catalog.palette_is_open() && catalog.tree.contains(sheet));
        assert_eq!(place(&catalog), before);
    }

    #[derive(Debug, PartialEq)]
    struct CoveredPage {
        place: Place,
        drawer_is_open: bool,
        sidebar_is_wanted: bool,
        demos_were_told: String,
        recent_commands: Vec<String>,
    }

    fn covered_page(catalog: &Catalog) -> CoveredPage {
        let mut texts = texts_below(&catalog.tree, catalog.scroll).into_iter();
        CoveredPage {
            place: place(catalog),
            drawer_is_open: catalog.nav_drawer.is_some(),
            sidebar_is_wanted: catalog.sidebar_visible,
            demos_were_told: texts.find(|t| t.starts_with("App menus: ")).unwrap(),
            recent_commands: catalog.recent.titles().to_vec(),
        }
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    fn read_to_the_end(catalog: &mut Catalog, text: &mut TextStore, viewport: Size) {
        catalog.scroll_to(section_count() - 1);
        settle(catalog, text, viewport);
        let view = rect(catalog, catalog.scroll);
        let content = catalog.tree.layout(catalog.scroll).unwrap().content_size;
        let end = content.height - view.height;
        catalog
            .tree
            .update::<ScrollView, _>(catalog.scroll, |s, cx| s.set_offset(cx, end));
        settle(catalog, text, viewport);
        assert_eq!(page_offset(catalog), end);
    }

    fn click_in_the_open_palette(
        catalog: &mut Catalog,
        text: &mut TextStore,
        command: &str,
        viewport: Size,
    ) {
        let shown = catalog.tree.accessibility_update(1.0).nodes;
        let mut named = shown.iter().map(|(_, node)| node);
        let row = named.find(|node| node.label() == Some(command));
        let row = row.and_then(|node| node.bounds()).expect(command);
        let pos = Point::new(row.x0 as f32 + 1.0, row.y0 as f32 + 1.0);
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, text);
        catalog.dispatch(Event::PointerUp { pos, button }, text);
        settle(catalog, text, viewport);
    }

    #[cfg(all(feature = "native", target_os = "macos"))]
    mod the_system_menu_over_a_sheet {
        use super::*;

        const SMALL: Size = Size {
            width: 320.0,
            height: 640.0,
        };

        fn small_catalog() -> (Catalog, TextStore) {
            let (mut catalog, mut text, _) = catalog_at(SMALL.width);
            catalog.use_system_menu_bar();
            settle(&mut catalog, &mut text, SMALL);
            (catalog, text)
        }

        fn choose(catalog: &mut Catalog, text: &mut TextStore, title: &str, label: &str) {
            let menus = catalog.app_menus();
            let menu = menus.iter().position(|m| m.title == title).expect(title);
            let labels = (0..).map_while(|i| menu_item(&menus[menu].items, i));
            let item = labels.map(MenuItem::label).position(|l| l == label);
            catalog.app_menu_chosen(menu, item.expect(label), text);
            settle(catalog, text, SMALL);
        }

        #[test]
        fn show_sections_and_then_go_to_top_change_nothing() {
            let (mut catalog, mut text) = small_catalog();
            catalog.scroll_to(section_titled("Slider").unwrap());
            choose(&mut catalog, &mut text, "Help", "Keyboard Shortcuts");
            let (sheet, _, done) = catalog.shortcuts_sheet.unwrap();
            let before = covered_page(&catalog);
            assert!(before.place.offset > 0.0);
            assert_eq!(before.place.focus, Some(done));
            let after = [("View", "Show Sections"), ("Go", "Go to Top")].map(|(title, label)| {
                choose(&mut catalog, &mut text, title, label);
                covered_page(&catalog)
            });
            assert!(
                after.iter().all(|page| *page == before),
                "before: {before:#?}\nafter each choice: {after:#?}"
            );
            assert!(catalog.tree.contains(sheet));
        }

        #[test]
        fn go_to_top_tells_no_demo_and_keeps_a_page_read_to_its_end() {
            let (mut catalog, mut text) = small_catalog();
            choose(&mut catalog, &mut text, "Help", "Keyboard Shortcuts");
            let (_, _, done) = catalog.shortcuts_sheet.unwrap();
            click(&mut catalog, &mut text, done, SMALL);
            settle(&mut catalog, &mut text, SMALL);
            assert!(catalog.shortcuts_sheet.is_none());
            read_to_the_end(&mut catalog, &mut text, SMALL);
            choose(&mut catalog, &mut text, "Help", "Keyboard Shortcuts");
            let before = covered_page(&catalog);
            choose(&mut catalog, &mut text, "Go", "Go to Top");
            assert_eq!(covered_page(&catalog), before);
        }
    }

    #[test]
    fn showing_the_sections_leaves_everything_as_it_is_while_something_modal_is_open() {
        type Act = fn(&mut Catalog, &mut TextStore);
        let covers: [Act; 2] = [
            |catalog, _| catalog.open_shortcuts(),
            |catalog, _| catalog.open_about(),
        ];
        let ways: [Act; 2] = [
            |catalog, _| catalog.toggle_sidebar(),
            |catalog, text| catalog.perform("View", "Show Sections", text),
        ];
        for (width, drawer_first) in [(390.0, false), (390.0, true), (1280.0, false)] {
            for cover in covers {
                for show_the_sections in ways {
                    let (mut catalog, mut text, viewport) = catalog_at(width);
                    catalog.scroll_to(section_titled("Slider").unwrap());
                    if drawer_first {
                        catalog.toggle_sidebar();
                    }
                    settle(&mut catalog, &mut text, viewport);
                    cover(&mut catalog, &mut text);
                    settle(&mut catalog, &mut text, viewport);
                    let before = covered_page(&catalog);
                    assert_eq!(before.drawer_is_open, drawer_first);
                    show_the_sections(&mut catalog, &mut text);
                    settle(&mut catalog, &mut text, viewport);
                    assert_eq!(covered_page(&catalog), before, "{width}");
                }
            }
        }
    }

    #[test]
    fn go_to_top_refused_in_the_palette_tells_no_demo_and_is_not_a_recent_command() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        for command in ["Go to Top", "Slider"] {
            choose_in_palette(&mut catalog, &mut text, command);
        }
        assert_eq!(catalog.recent.titles(), ["Slider", "Go to Top"]);
        catalog.perform("Help", "Keyboard Shortcuts", &mut text);
        settle(&mut catalog, &mut text, viewport);
        let before = covered_page(&catalog);
        catalog.open_palette();
        settle(&mut catalog, &mut text, viewport);
        click_in_the_open_palette(&mut catalog, &mut text, "Go to Top", viewport);
        assert!(!catalog.palette_is_open());
        assert_eq!(covered_page(&catalog), before);
    }

    #[test]
    fn going_to_the_top_leaves_the_header_control_it_was_chosen_from() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let slider = section_titled("Slider").unwrap();
        catalog.scroll_to(slider);
        let search = catalog.search_button;
        click(&mut catalog, &mut text, search, viewport);
        catalog.dispatch(Event::Text("Go to Top".into()), &mut text);
        press(&mut catalog, &mut text, Key::Enter, viewport);
        settle(&mut catalog, &mut text, viewport);
        let (palette, _) = catalog.palette.clone().unwrap();
        assert!(!catalog.tree.contains(palette));
        assert_eq!(catalog.tree.focused(), None);
        press(&mut catalog, &mut text, Key::Enter, viewport);
        assert_eq!(catalog.palette.as_ref().unwrap().0, palette);
        assert_at_the_overview(&mut catalog, &mut text, viewport);

        catalog.scroll_to(slider);
        catalog.tree.set_focus(Some(search));
        let bar = rect(&catalog, catalog.menu_bar);
        let go = catalog.menus.iter().position(|m| m.title == "Go").unwrap();
        let button = noa_gpui_core::PointerButton::Primary;
        let mut x = bar.x;
        while (catalog.tree.get::<MenuBar>(catalog.menu_bar))
            .is_some_and(|menu_bar| menu_bar.open_menu() != Some(go))
        {
            x += 4.0;
            assert!(x < bar.right(), "no Go menu in the bar");
            let pos = Point::new(x, bar.y + bar.height / 2.0);
            catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
            catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
            Screen::prepare(&mut catalog, viewport, &mut text);
        }
        press(&mut catalog, &mut text, Key::ArrowDown, viewport);
        press(&mut catalog, &mut text, Key::Enter, viewport);
        settle(&mut catalog, &mut text, viewport);
        assert_at_the_overview(&mut catalog, &mut text, viewport);
    }

    #[test]
    fn a_section_chosen_while_the_palette_closes_for_the_overview_wins() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let search = catalog.search_button;
        click(&mut catalog, &mut text, search, viewport);
        catalog.dispatch(Event::Text("Go to Top".into()), &mut text);
        press(&mut catalog, &mut text, Key::Enter, viewport);
        let (palette, _) = catalog.palette.clone().unwrap();
        assert!(catalog.tree.contains(palette), "still fading away");
        let slider = section_titled("Slider").unwrap();
        catalog.scroll_to(slider);
        settle(&mut catalog, &mut text, viewport);
        assert_eq!(active_section(&catalog), Some(slider));
        press(&mut catalog, &mut text, Key::Tab, viewport);
        let focused = catalog.tree.focused().unwrap();
        let section = section_of(&catalog, "Slider");
        assert!(catalog.tree.ancestors(focused).any(|a| a == section));
    }

    fn show_frames(
        catalog: &mut Catalog,
        text: &mut TextStore,
        viewport: Size,
        frames: std::ops::Range<usize>,
        seconds_each: f64,
    ) {
        for _ in frames {
            let now = catalog.tree.now() + seconds_each;
            Screen::animate(catalog, now, text);
            Screen::prepare(catalog, viewport, text);
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum GoesToTopIn {
        Palette,
        Drawer,
    }

    impl GoesToTopIn {
        fn choose(self, catalog: &mut Catalog, text: &mut TextStore, viewport: Size) -> WidgetId {
            catalog.tree.set_hidden(catalog.menu_bar, true);
            catalog.scroll_to(section_titled("Slider").unwrap());
            Screen::prepare(catalog, viewport, text);
            let closing = match self {
                Self::Palette => {
                    let search = catalog.search_button;
                    click(catalog, text, search, viewport);
                    catalog.dispatch(Event::Text("Go to Top".into()), text);
                    press(catalog, text, Key::Enter, viewport);
                    catalog.palette.clone().unwrap().0
                }
                Self::Drawer => {
                    let sections = catalog.sidebar_button;
                    click(catalog, text, sections, viewport);
                    catalog.perform("Go", "Go to Top", text);
                    catalog.nav_drawer.unwrap().0
                }
            };
            assert_eq!(place(catalog), TOP);
            assert!(catalog.tree.contains(closing), "still closing");
            closing
        }
    }

    fn press_tab(catalog: &mut Catalog, text: &mut TextStore, shift: bool) {
        let modifiers = noa_gpui_core::Modifiers {
            shift,
            ..Default::default()
        };
        let key = Key::Tab;
        catalog.dispatch(Event::KeyDown { key, modifiers }, text);
    }

    #[test]
    fn what_takes_the_focus_while_go_to_top_closes_the_palette_or_the_drawer_keeps_it() {
        use GoesToTopIn::{Drawer, Palette};
        type Act = (&'static str, fn(&mut Catalog, &mut TextStore));
        let tab: Act = ("Tab", |c, text| press_tab(c, text, false));
        let back: Act = ("Shift+Tab", |c, text| press_tab(c, text, true));
        let sheet: Act = ("the sheet", |c, text| {
            c.perform("Help", "Keyboard Shortcuts", text);
        });
        let alert: Act = ("the alert", |c, text| {
            c.perform("Help", "About This Catalog", text);
        });
        let sections: Act = ("the drawer", |c, text| {
            c.perform("View", "Show Sections", text);
        });
        let palette: Act = ("the palette", |c, text| {
            c.perform("View", "Command Palette…", text);
        });
        let (wide, small) = (Size::new(1280.0, 800.0), Size::new(320.0, 640.0));
        let cases: [(GoesToTopIn, Size, &[Act]); 3] = [
            (Palette, wide, &[tab, back, sheet, alert]),
            (Palette, small, &[tab, back, sheet, alert, sections]),
            (Drawer, small, &[sheet, alert, palette]),
        ];
        let at_60_hertz = (3, 30, 1.0 / 60.0);
        let in_one_late_frame = (0, 1, 1.0);
        let mut lost = Vec::new();
        for (from, viewport, acts) in cases {
            for &(name, act) in acts {
                for (before, after, seconds_each) in [at_60_hertz, in_one_late_frame] {
                    let (mut catalog, mut text, _) = catalog_at(viewport.width);
                    let closing = from.choose(&mut catalog, &mut text, viewport);
                    show_frames(&mut catalog, &mut text, viewport, 0..before, seconds_each);
                    act(&mut catalog, &mut text);
                    let taken = catalog.tree.focused();
                    assert!(taken.is_some() && catalog.tree.contains(closing), "{name}");
                    show_frames(&mut catalog, &mut text, viewport, 0..after, seconds_each);
                    assert!(!catalog.tree.contains(closing), "{name}");
                    assert_eq!(page_offset(&catalog), 0.0, "{name}");
                    if catalog.tree.focused() != taken {
                        lost.push((from, viewport.width, name, before));
                    }
                }
            }
        }
        assert!(lost.is_empty(), "the focus was lost: {lost:#?}");
    }

    #[test]
    fn tab_and_space_right_after_go_to_top_open_the_search() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let closing = GoesToTopIn::Palette.choose(&mut catalog, &mut text, viewport);
        press(&mut catalog, &mut text, Key::Tab, viewport);
        show_frames(&mut catalog, &mut text, viewport, 0..30, 1.0 / 60.0);
        assert!(!catalog.tree.contains(closing));
        assert_eq!(catalog.tree.focused(), Some(catalog.overview.search));
        press(&mut catalog, &mut text, Key::Space, viewport);
        assert!(catalog.palette_is_open());
    }

    #[test]
    fn go_to_top_leaves_no_focus_behind_when_its_palette_or_drawer_has_closed() {
        type Press = fn(&Catalog, WidgetId, Size) -> Option<Point>;
        let presses: [Press; 3] = [
            |_, _, _| None,
            |_, _, window| Some(Point::new(window.width - 2.0, window.height - 2.0)),
            |catalog, closing, _| {
                let at = rect(catalog, closing);
                Some(Point::new(at.x + 4.0, at.y + 4.0))
            },
        ];
        for (from, width) in [
            (GoesToTopIn::Palette, 1280.0),
            (GoesToTopIn::Palette, 320.0),
            (GoesToTopIn::Drawer, 320.0),
        ] {
            for press in presses {
                let (mut catalog, mut text, viewport) = catalog_at(width);
                let closing = from.choose(&mut catalog, &mut text, viewport);
                if let Some(pos) = press(&catalog, closing, viewport) {
                    let button = noa_gpui_core::PointerButton::Primary;
                    catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
                    catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
                }
                show_frames(&mut catalog, &mut text, viewport, 0..30, 1.0 / 60.0);
                assert!(!catalog.tree.contains(closing));
                assert_at_the_overview(&mut catalog, &mut text, viewport);
            }
        }
    }

    #[test]
    fn the_last_input_before_a_late_frame_decides_the_focus_after_go_to_top() {
        let small = Size::new(320.0, 640.0);
        let (mut catalog, mut text, _) = catalog_at(small.width);
        let closing = GoesToTopIn::Palette.choose(&mut catalog, &mut text, small);
        press_tab(&mut catalog, &mut text, false);
        let taken = catalog.tree.focused();
        assert!(taken.is_some());
        let pos = Point::new(small.width - 2.0, small.height - 2.0);
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
        assert!(!catalog.tree.contains(closing));
        show_frames(&mut catalog, &mut text, small, 0..1, 1.0);
        assert_eq!(catalog.tree.focused(), taken);

        let (mut catalog, mut text, _) = catalog_at(small.width);
        let closing = GoesToTopIn::Palette.choose(&mut catalog, &mut text, small);
        for seconds_until_the_frame in [1.0 / 60.0, 1.0] {
            catalog.perform("View", "Show Sections", &mut text);
            show_frames(
                &mut catalog,
                &mut text,
                small,
                0..1,
                seconds_until_the_frame,
            );
        }
        assert!(!catalog.tree.contains(closing) && catalog.nav_drawer.is_none());
        assert_eq!(catalog.tree.focused(), Some(catalog.sidebar_button));
    }

    #[test]
    fn a_sheet_opened_while_the_drawer_closes_after_a_section_was_chosen_keeps_the_focus() {
        let (mut catalog, mut text, viewport) = catalog_at(320.0);
        let sections = catalog.sidebar_button;
        click(&mut catalog, &mut text, sections, viewport);
        settle(&mut catalog, &mut text, viewport);
        press(&mut catalog, &mut text, Key::Enter, viewport);
        let (drawer, _, _) = catalog.nav_drawer.unwrap();
        catalog.perform("Help", "Keyboard Shortcuts", &mut text);
        show_frames(&mut catalog, &mut text, viewport, 0..30, 1.0 / 60.0);
        assert!(!catalog.tree.contains(drawer));
        let (_, _, done) = catalog.shortcuts_sheet.unwrap();
        assert_eq!(catalog.tree.focused(), Some(done));
    }

    fn assert_the_open_drawer_marks(catalog: &Catalog, section: Option<usize>) {
        let (_, nav, _) = catalog.nav_drawer.expect("an open drawer");
        assert_eq!(active_section(catalog), section);
        let in_the_drawer = catalog.tree.get::<AnchorNav>(nav).unwrap().active();
        assert_eq!(in_the_drawer, section);
        for link in [Some(catalog.overview_link), catalog.drawer_overview_link] {
            assert_eq!(
                overview_is_marked(catalog, link.unwrap()),
                section.is_none()
            );
        }
    }

    #[test]
    fn the_open_drawer_marks_what_is_read_after_the_window_is_resized() {
        let (mut catalog, mut text, _) = catalog_at(800.0);
        let wide = Size::new(800.0, 800.0);
        catalog.scroll_to(0);
        Screen::prepare(&mut catalog, wide, &mut text);
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, wide);
        settle(&mut catalog, &mut text, wide);
        assert_the_open_drawer_marks(&catalog, Some(0));
        for (width, read) in [(390.0, None), (800.0, Some(0))] {
            Screen::prepare(&mut catalog, Size::new(width, 800.0), &mut text);
            assert_the_open_drawer_marks(&catalog, read);
        }
    }

    #[test]
    fn the_open_drawer_follows_a_page_that_still_glides_and_shows_the_section() {
        let (mut catalog, mut text, viewport) = catalog_at(600.0);
        let glide = |catalog: &mut Catalog, text: &mut TextStore, notches: usize| {
            let pos = center_of(&catalog.tree, catalog.scroll);
            let mut now = catalog.tree.now();
            for _ in 0..notches {
                let delta = Point::new(0.0, -65.0);
                let glide = true;
                catalog.dispatch(Event::Wheel { pos, delta, glide }, text);
                now += 1.0 / 60.0;
                catalog.tree.animate(now, text);
                Screen::prepare(catalog, viewport, text);
            }
        };
        glide(&mut catalog, &mut text, 6);
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        assert_the_open_drawer_marks(&catalog, None);
        settle(&mut catalog, &mut text, viewport);
        assert_the_open_drawer_marks(&catalog, Some(0));

        let (_, nav, _) = catalog.nav_drawer.unwrap();
        let slider = section_titled("Slider").unwrap();
        catalog.scroll_to(slider);
        settle(&mut catalog, &mut text, viewport);
        assert_the_open_drawer_marks(&catalog, Some(slider));
        let list = rect(&catalog, catalog.tree.parent(nav).unwrap());
        let accessibility = catalog.tree.accessibility_update(1.0);
        let rows: Vec<_> = (accessibility.nodes.iter())
            .filter(|(_, n)| n.is_selected() == Some(true) && n.label() == Some("Slider"))
            .filter_map(|(_, n)| n.bounds())
            .collect();
        assert!(!rows.is_empty());
        for row in rows {
            assert!(row.y0 as f32 >= list.y && row.y1 as f32 <= list.bottom());
        }
    }

    #[test]
    fn the_drawer_leads_to_the_overview_and_closes() {
        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        for (from, marked) in [(None, true), (section_titled("Slider"), false)] {
            if let Some(index) = from {
                catalog.scroll_to(index);
            }
            let button = catalog.sidebar_button;
            click(&mut catalog, &mut text, button, viewport);
            settle(&mut catalog, &mut text, viewport);
            let link = catalog.drawer_overview_link.expect("a link above the nav");
            assert_eq!(overview_is_marked(&catalog, link), marked);
            let (sheet, nav, _) = catalog.nav_drawer.unwrap();
            let list = catalog.tree.parent(nav).unwrap();
            assert!(rect(&catalog, link).bottom() <= rect(&catalog, list).y);
            click(&mut catalog, &mut text, link, viewport);
            settle(&mut catalog, &mut text, viewport);
            assert!(!catalog.tree.contains(sheet));
            assert_eq!(catalog.drawer_overview_link, None);
            assert_eq!(page_offset(&catalog), 0.0);
            assert_eq!(active_section(&catalog), None);
            assert_eq!(catalog.tree.focused(), None);
            press(&mut catalog, &mut text, Key::Tab, viewport);
            assert_eq!(catalog.tree.focused(), Some(catalog.overview.search));
        }
    }

    #[test]
    fn a_section_chosen_while_the_drawer_closes_for_the_overview_wins() {
        let (mut catalog, mut text, viewport) = catalog_at(390.0);
        let button = catalog.sidebar_button;
        click(&mut catalog, &mut text, button, viewport);
        settle(&mut catalog, &mut text, viewport);
        let link = catalog.drawer_overview_link.unwrap();
        click(&mut catalog, &mut text, link, viewport);
        assert!(catalog.nav_drawer.is_some(), "still sliding away");
        let slider = section_titled("Slider").unwrap();
        catalog.scroll_to(slider);
        settle(&mut catalog, &mut text, viewport);
        assert_eq!(active_section(&catalog), Some(slider));
        assert_eq!(catalog.tree.focused(), Some(catalog.sidebar_button));
    }

    #[test]
    fn the_sidebar_marks_what_is_read_after_the_window_is_resized() {
        let (mut catalog, mut text, wide) = catalog_at(1280.0);
        catalog.scroll_to(0);
        Screen::prepare(&mut catalog, wide, &mut text);
        assert_eq!(active_section(&catalog), Some(0));
        let offset = page_offset(&catalog);

        for (width, read) in [(900.0, None), (1280.0, Some(0))] {
            Screen::prepare(&mut catalog, Size::new(width, 800.0), &mut text);
            assert_eq!(page_offset(&catalog), offset);
            let view = rect(&catalog, catalog.scroll);
            let line = view.y + CONTENT_PAD + view.height / 3.0;
            let container = rect(&catalog, section_of(&catalog, "Container"));
            assert_eq!(container.y <= line, read.is_some(), "{width}");
            assert_eq!(active_section(&catalog), read, "{width}");
            let marked = overview_is_marked(&catalog, catalog.overview_link);
            assert_eq!(marked, read.is_none(), "{width}");
        }
    }

    #[test]
    fn a_section_gone_to_stays_marked_when_only_the_height_of_the_window_changes() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let taller = Size::new(1280.0, 1400.0);
        let mut followed_by_a_section_above_the_line = 0;
        for index in 0..section_count() - 1 {
            Screen::prepare(&mut catalog, viewport, &mut text);
            catalog.scroll_to(index);
            Screen::prepare(&mut catalog, viewport, &mut text);
            let offset = page_offset(&catalog);
            Screen::prepare(&mut catalog, taller, &mut text);
            if page_offset(&catalog) != offset {
                continue;
            }
            assert_eq!(active_section(&catalog), Some(index));
            let view = rect(&catalog, catalog.scroll);
            let nav = catalog.tree.get::<AnchorNav>(catalog.nav).unwrap();
            let next = rect(&catalog, nav.target(index + 1).unwrap());
            followed_by_a_section_above_the_line +=
                usize::from(next.y <= view.y + CONTENT_PAD + view.height / 3.0);
        }
        assert!(followed_by_a_section_above_the_line > 0);
    }

    #[test]
    fn the_first_sections_cards_keep_to_the_window_and_hold_what_they_show() {
        for (width, height) in [
            (1280.0, 800.0),
            (1024.0, 768.0),
            (900.0, 700.0),
            (640.0, 480.0),
            (360.0, 640.0),
            (320.0, 640.0),
        ] {
            let (mut catalog, mut text, _) = catalog_at(width);
            Screen::prepare(&mut catalog, Size::new(width, height), &mut text);
            let tree = &catalog.tree;
            let view = rect(&catalog, catalog.scroll);
            let first = tree.get::<AnchorNav>(catalog.nav).unwrap().title(0);
            let cards = cards_of(&catalog, first.unwrap());
            assert_eq!(cards.len(), 6);
            for card in cards {
                assert!(tree.get::<noa_gpui_core::widgets::GroupBox>(card).is_some());
                let edge = rect(&catalog, card).right();
                assert!(edge <= view.right() + 0.5, "{width}: a card ends at {edge}");
                let mut inside = tree.children(card).to_vec();
                while let Some(id) = inside.pop() {
                    if tree.is_hidden(id) {
                        continue;
                    }
                    let right = rect(&catalog, id).right();
                    assert!(right <= edge + 0.5, "{width}: {right} is past {edge}");
                    if tree.get::<ScrollView>(id).is_none() {
                        inside.extend_from_slice(tree.children(id));
                    }
                }
            }
        }
    }

    #[test]
    fn cards_fill_the_page_from_600_to_1920_points() {
        for width in [600.0, 720.0, 900.0, 1280.0, 1600.0, 1920.0] {
            let (catalog, _, _) = catalog_at(width);
            let view = rect(&catalog, catalog.scroll);
            let line = first_line(&catalog, "Container");
            let left = line[0].x - view.x;
            let right = view.right() - line.last().unwrap().right();
            assert!((left - right).abs() <= 1.0, "{width}: {left} | {right}");
        }
    }

    #[test]
    fn a_line_holds_as_many_cards_as_fit_at_every_width() {
        let (mut catalog, mut text, _) = catalog_at(560.0);
        for width in (560..=1400).step_by(9) {
            let viewport = Size::new(width as f32, 800.0);
            Screen::prepare(&mut catalog, viewport, &mut text);
            let page = catalog.page_column(viewport.width).width;
            let columns = CardColumns::on_page(page, false).count;
            assert_eq!(first_line(&catalog, "Container").len(), columns, "{width}");
            let layout = catalog.tree.layout(catalog.scroll).unwrap();
            assert_eq!(
                layout.content_size.width, layout.rect.width,
                "{width}: the page scrolls sideways"
            );
        }
    }

    #[test]
    fn at_1920_points_the_page_keeps_its_width_and_its_edges() {
        let (catalog, _, _) = catalog_at(1920.0);
        let tree = &catalog.tree;
        let column = rect(&catalog, catalog.overview.page_part);
        let view = rect(&catalog, catalog.scroll);
        assert_eq!(column.width, PAGE_WIDTH);
        assert_eq!(
            (column.x - view.x, view.right() - column.right()),
            (340.0, 340.0)
        );
        let same = |a: f32, b: f32| (a - b).abs() < 0.1;

        for spec in all_sections() {
            let section = section_of(&catalog, spec.title);
            let [title, text_box, _grid] = *tree.children(section) else {
                panic!("{}: a title, its words and its cards", spec.title);
            };
            let words = tree.children(text_box);
            for part in [title, words[0], *words.last().unwrap()] {
                assert_eq!(rect(&catalog, part).x, column.x, "{}", spec.title);
            }
            assert!(rect(&catalog, words[0]).width <= kit::LEAD_WIDTH);
            let cards = cards_of(&catalog, spec.title);
            assert_eq!(rect(&catalog, cards[0]).x, column.x, "{}", spec.title);
            for card in cards {
                assert!(rect(&catalog, card).width <= PAGE_WIDTH, "{}", spec.title);
            }
        }

        let overview = tree.children(catalog.overview.page_part);
        for &part in &overview[1..] {
            let grid = *tree.children(part).last().unwrap();
            let tiles = tree.children(grid);
            let ends = tiles.iter().map(|&t| rect(&catalog, t).right());
            assert!(same(ends.fold(0.0, f32::max), column.right()));
            assert_eq!(rect(&catalog, tiles[0]).x, column.x);
        }
        for title in ["Table view", "Data grid", "Charts"] {
            let line = first_line(&catalog, title);
            assert!(
                same(line.last().unwrap().right(), column.right()),
                "{title}"
            );
            let guide = guide_of(&catalog, title);
            let shown = if folded(&catalog, title) {
                guide.fold
            } else {
                guide.entries
            };
            assert!(
                same(rect(&catalog, shown).right(), column.right()),
                "{title}"
            );
        }
    }

    #[test]
    fn at_1305_points_the_odd_point_goes_to_the_right() {
        let (catalog, _, _) = catalog_at(1305.0);
        let view = rect(&catalog, catalog.scroll);
        let column = rect(&catalog, catalog.overview.page_part);
        assert_eq!(column.x - view.x, 32.0);
        assert_eq!(column.width, 1040.0);
        assert_eq!(view.right() - column.right(), 33.0);
    }

    #[test]
    fn guide_entries_start_where_cards_start() {
        use noa_gpui_core::widgets::DisclosureGroup;
        for width in [1280.0, 1305.0, 1920.0] {
            let (mut catalog, mut text, viewport) = catalog_at(width);
            for guide in &catalog.guides {
                let fold = guide.fold;
                let open = |group: &mut DisclosureGroup, cx: &mut _| group.set_expanded(cx, true);
                catalog.tree.update::<DisclosureGroup, _>(fold, open);
            }
            Screen::prepare(&mut catalog, viewport, &mut text);
            for spec in all_sections().filter(|spec| !spec.guide.is_empty()) {
                let entries = guide_of(&catalog, spec.title).entries;
                let entries: Vec<_> = (catalog.tree.children(entries).iter())
                    .map(|&entry| rect(&catalog, entry))
                    .collect();
                let from_column_to_column = entries[0].width + CARD_GAP;
                for card in cards_of(&catalog, spec.title) {
                    let card = rect(&catalog, card);
                    let columns = (card.x - entries[0].x) / from_column_to_column;
                    assert!(
                        (columns - columns.round()).abs() * from_column_to_column < 0.1,
                        "{} at {width}: a card starts {columns} guide columns in",
                        spec.title
                    );
                }
                if ["Tab view", "Charts"].contains(&spec.title) {
                    let cards = first_line(&catalog, spec.title);
                    assert_eq!(cards.len(), 2, "{} at {width}", spec.title);
                    assert!((entries[1].x - cards[1].x).abs() < 0.1, "{}", spec.title);
                }
            }
        }
    }

    #[test]
    fn sections_suit_1280_points_as_they_are_built() {
        let (prepared, _, viewport) = catalog_at(1280.0);
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut built = Catalog::new(&assets);
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        built.tree.prepare(viewport, &mut text);
        for spec in all_sections() {
            let places = |catalog: &Catalog| -> Vec<(f32, f32)> {
                (cards_of(catalog, spec.title).into_iter())
                    .map(|card| (rect(catalog, card).x, rect(catalog, card).width))
                    .collect()
            };
            assert_eq!(places(&built), places(&prepared), "{}", spec.title);
        }
        for title in ["Tab view", "Charts"] {
            let entries = guide_of(&built, title).entries;
            let second = rect(&built, built.tree.children(entries)[1]);
            assert_eq!(second.x, first_line(&built, title)[1].x, "{title}");
        }
    }

    #[test]
    fn a_small_table_keeps_to_one_column() {
        for (width, column) in [(1280.0, 328.0), (1920.0, 336.0)] {
            let (catalog, _, _) = catalog_at(width);
            for name in ["Pantry", "Services"] {
                let ids = below(&catalog.tree, catalog.scroll);
                let mut tables = ids.iter();
                let table = tables.find(|&&id| catalog.tree.accessible_label(id) == Some(name));
                let table = *table.expect(name);
                let (card, _) = *(catalog.cards.iter())
                    .find(|(card, _)| catalog.tree.ancestors(table).any(|a| a == *card))
                    .unwrap();
                assert_eq!(rect(&catalog, card).width, column, "{name} at {width}");
            }
        }
    }

    fn lines_of_cards(catalog: &Catalog, title: &str) -> Vec<Vec<noa_gpui_scene::Rect>> {
        let mut lines: Vec<Vec<noa_gpui_scene::Rect>> = Vec::new();
        for card in cards_of(catalog, title) {
            let card = rect(catalog, card);
            match lines.last_mut() {
                Some(line) if line[0].y == card.y => line.push(card),
                _ => lines.push(vec![card]),
            }
        }
        lines
    }

    #[test]
    fn only_the_last_line_of_cards_leaves_room() {
        for width in [900.0, 1100.0, 1280.0, 1920.0] {
            let (catalog, _, _) = catalog_at(width);
            let page = rect(&catalog, catalog.overview.page_part);
            for spec in all_sections() {
                let lines = lines_of_cards(&catalog, spec.title);
                for pair in lines.windows(2) {
                    let blank = page.right() - pair[0].last().unwrap().right();
                    assert!(
                        blank < 1.0,
                        "{} at {width}: {blank} pt are blank before a card of {} pt",
                        spec.title,
                        pair[1][0].width
                    );
                }
            }
        }
    }

    #[test]
    fn the_date_picker_shows_its_calendars_first() {
        use noa_gpui_core::widgets::DatePicker;
        for viewport in [Size::new(1280.0, 800.0), Size::new(1100.0, 760.0)] {
            let (mut catalog, mut text, _) = catalog_at(viewport.width);
            catalog.tree.set_reduce_motion(true);
            Screen::prepare(&mut catalog, viewport, &mut text);
            catalog.scroll_to(catalog.section_index("Date picker").unwrap());
            settle(&mut catalog, &mut text, viewport);
            let view = rect(&catalog, catalog.scroll);
            let section = section_of(&catalog, "Date picker");
            let pickers: Vec<_> = (below(&catalog.tree, section).into_iter())
                .filter(|&id| catalog.tree.get::<DatePicker>(id).is_some())
                .collect();
            for name in ["Appointment", "Date"] {
                let picker = (pickers.iter().copied())
                    .find(|&id| catalog.tree.accessible_label(id) == Some(name))
                    .expect(name);
                let whole = rect(&catalog, picker);
                assert!(whole.height > 200.0, "{name} is no graphical picker");
                let mut seen = whole.intersect(&view).expect(name);
                for around in catalog.tree.ancestors(picker) {
                    if catalog.tree.get::<ScrollView>(around).is_some() {
                        seen = seen.intersect(&rect(&catalog, around)).expect(name);
                    }
                }
                let share = seen.width * seen.height / (whole.width * whole.height);
                assert!(
                    share >= 0.75,
                    "{name} at {viewport:?}: {share} of {whole:?} in sight"
                );
                let card = (catalog.tree.ancestors(picker))
                    .find(|id| catalog.cards.iter().any(|(card, _)| card == id))
                    .unwrap();
                let first = &lines_of_cards(&catalog, "Date picker")[0];
                assert!(first.contains(&rect(&catalog, card)), "{name}: {first:?}");
            }
        }
    }

    #[test]
    fn cards_of_a_line_end_together() {
        for width in [720.0, 1280.0, 1920.0] {
            let (catalog, _, _) = catalog_at(width);
            for spec in all_sections() {
                let cards: Vec<_> = (cards_of(&catalog, spec.title).into_iter())
                    .map(|card| rect(&catalog, card))
                    .collect();
                for pair in cards.windows(2).filter(|pair| pair[0].y == pair[1].y) {
                    let (a, b) = (pair[0].bottom(), pair[1].bottom());
                    assert!((a - b).abs() < 0.1, "{} at {width}: {a} | {b}", spec.title);
                }
            }
        }
    }

    #[test]
    fn nothing_in_a_card_lies_over_what_comes_below_it() {
        for width in [320.0, 600.0, NARROW, 1280.0, 1920.0] {
            let (catalog, _, _) = catalog_at(width);
            let tree = &catalog.tree;
            for &(card, _) in &catalog.cards {
                for id in below(tree, card) {
                    if tree.get::<Container>(id).is_none()
                        || tree.ancestors(id).any(|a| tree.is_hidden(a))
                    {
                        continue;
                    }
                    for &child in tree.children(id) {
                        assert!(
                            rect(&catalog, child).bottom() <= rect(&catalog, id).bottom() + 0.5,
                            "{width}: {:?}",
                            texts_below(tree, card).last()
                        );
                    }
                }
            }
        }
    }

    fn code_of(tree: &UiTree, card: WidgetId) -> String {
        let shown = below(tree, card).into_iter();
        shown
            .filter(|&id| tree.get::<Label>(id).is_some())
            .find_map(|id| tree.accessible_label(id).map(str::to_owned))
            .expect("the card shows code")
    }

    #[test]
    fn the_code_of_a_level_says_whether_it_can_be_dragged() {
        use noa_gpui_core::{access_id, accesskit, widgets::LevelIndicator};
        let (catalog, _, _) = catalog_at(1280.0);
        let nodes = catalog.tree.accessibility_update(1.0).nodes;
        let can_be_dragged = |id: WidgetId| {
            let node = nodes.iter().find(|(n, _)| *n == access_id(id));
            node.expect("a level has a node").1.role() == accesskit::Role::Slider
        };
        let mut seen = Vec::new();
        for card in cards_of(&catalog, "Level indicator") {
            let levels: Vec<bool> = (below(&catalog.tree, card).into_iter())
                .filter(|&id| catalog.tree.get::<LevelIndicator>(id).is_some())
                .map(can_be_dragged)
                .collect();
            let code = code_of(&catalog.tree, card);
            let said: Vec<bool> = (code.split("LevelIndicator::new(").skip(1))
                .map(|made| made.contains(".editable(true)"))
                .collect();
            assert_eq!(said, levels, "{code}");
            seen.extend(levels);
        }
        assert_eq!(seen, [true, true, true, false]);
    }

    fn names_made_by<'a>(code: &'a str, constructor: &str) -> Vec<&'a str> {
        let made = code.split(constructor).skip(1);
        made.filter_map(|rest| rest.strip_prefix("(\"")?.split('"').next())
            .collect()
    }

    #[test]
    fn the_code_of_a_chart_draws_every_series_its_legend_lists() {
        use noa_gpui_core::{
            Widget,
            widgets::{Chart, ChartSeries},
        };
        let legend_of = |chart: &Chart| -> Vec<String> {
            let entries = chart.accessibility_items();
            let names = entries.iter().map(|entry| entry.label().unwrap());
            names.map(str::to_owned).collect()
        };
        let (catalog, _, _) = catalog_at(1280.0);
        let mut seen = Vec::new();
        for card in cards_of(&catalog, "Charts") {
            let code = code_of(&catalog.tree, card);
            let pasted: Vec<Chart> = (code.lines())
                .filter(|piece| piece.starts_with("Chart::"))
                .map(|piece| {
                    let names = names_made_by(piece, "ChartSeries::new").into_iter();
                    let labels = vec!["Jan".to_owned()];
                    let chart = if piece.starts_with("Chart::bar(") {
                        Chart::bar(labels)
                    } else {
                        Chart::line(labels)
                    };
                    let chart = names.fold(chart, |chart, name| {
                        chart.series(ChartSeries::new(name, vec![1.0]))
                    });
                    let chart = chart.stacked(piece.contains(".stacked(true)"));
                    if piece.contains(".sparkline()") {
                        chart.sparkline()
                    } else {
                        chart
                    }
                })
                .collect();
            let shown = below(&catalog.tree, card).into_iter();
            let shown: Vec<&Chart> = shown.filter_map(|id| catalog.tree.get(id)).collect();
            assert!(!pasted.is_empty() && pasted.len() <= shown.len(), "{code}");
            for (pasted, shown) in pasted.iter().zip(shown) {
                let legend = legend_of(shown);
                assert_eq!(legend_of(pasted), legend, "{code}");
                assert_eq!(pasted.kind(), shown.kind(), "{code}");
                assert_eq!(pasted.is_stacked(), shown.is_stacked(), "{code}");
                seen.push(legend.len());
            }
        }
        assert_eq!(seen, [2, 2, 3, 2, 0]);
    }

    #[test]
    fn the_code_of_a_sidebar_item_puts_it_under_the_heading_its_card_does() {
        use noa_gpui_core::widgets::OutlineView;
        let (catalog, _, _) = catalog_at(1280.0);
        let code = code_of(&catalog.tree, cards_of(&catalog, "Sidebar")[0]);
        let shown = first_in::<OutlineView>(&catalog, "Sidebar");
        let sections = catalog.tree.get::<OutlineView>(shown).unwrap().items();
        let titles = names_made_by(&code, "OutlineItem::new");
        let [heading, item] = titles[..] else {
            panic!("a heading and an item: {code}");
        };
        let nested = format!("OutlineItem::new(\"{heading}\").child(OutlineItem::new(\"{item}\")");
        assert!(code.contains(&nested), "{code}");
        let section = sections.iter().find(|section| section.title() == heading);
        let items = section.expect("the card has the heading").child_items();
        assert!(items.iter().any(|shown| shown.title() == item), "{code}");
    }

    #[test]
    fn the_code_of_new_folder_puts_it_where_the_button_does_with_nothing_selected() {
        use noa_gpui_core::widgets::{OutlineItem, OutlineView};
        let top_level = |tree: &UiTree, view: WidgetId| -> Vec<String> {
            let view = tree.get::<OutlineView>(view).unwrap();
            let items = view.items();
            items.iter().map(|item| item.title().to_owned()).collect()
        };
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.scroll_to(catalog.section_index("Outline view").unwrap());
        settle(&mut catalog, &mut text, viewport);
        let shown = first_in::<OutlineView>(&catalog, "Outline view");
        let view = catalog.tree.get::<OutlineView>(shown).unwrap();
        assert!(view.selected_items().is_empty());

        let mut tree = UiTree::new();
        let pasted = tree.insert(None, OutlineView::new(view.items()));
        tree.update::<OutlineView, _>(pasted, |v, cx| {
            let item = OutlineItem::new("untitled folder");
            v.insert_item(cx, None, usize::MAX, item)
        });
        let code = code_of(&catalog.tree, cards_of(&catalog, "Outline view")[0]);
        let call = "v.insert_item(cx, None, usize::MAX, item)";
        assert!(code.contains(call), "{code}");

        let new_folder = first_button_in(&catalog, "Outline view");
        let button = catalog.tree.get::<Button>(new_folder).unwrap();
        assert_eq!(button.label(), "New Folder");
        click(&mut catalog, &mut text, new_folder, viewport);
        let after = top_level(&catalog.tree, shown);
        assert_eq!(after, ["noa-gpui", "untitled folder"]);
        assert_eq!(top_level(&tree, pasted), after);
    }

    #[test]
    fn the_search_box_and_the_chosen_demo_do_not_look_alike() {
        use crate::a11y_audit::control_named;
        use noa_gpui_core::theme::{MARK_CONTRAST, TEXT_CONTRAST, contrast};
        use noa_gpui_scene::{Border, Color, DrawCommand};
        let (catalog, _, _) = catalog_at(1280.0);
        let look = |id: WidgetId| -> (Color, Border) {
            let at = rect(&catalog, id);
            let mut drawn = catalog.tree.display_list().commands().iter();
            drawn
                .find_map(|command| match command {
                    DrawCommand::Quad {
                        rect,
                        color,
                        border,
                        ..
                    } if *rect == at => Some((*color, *border)),
                    _ => None,
                })
                .expect("a box of its own")
        };
        let bar = crate::header::HEADER_BG;
        let (search, border) = look(catalog.search_button);
        let (chosen, no_border) = look(control_named(&catalog.tree, "UI Catalog demo"));
        assert_eq!(search, Color::hex(0x12151f));
        assert_eq!((border.width, border.color), (1.0, Color::hex(0x7b86a6)));
        assert_eq!(no_border.width, 0.0);
        assert!(contrast(search, chosen) > 10.0);
        assert!(contrast(chosen, bar) >= MARK_CONTRAST);
        assert!(contrast(border.color, bar) >= MARK_CONTRAST);
        let placeholder = crate::header::ON_HEADER_MUTED;
        assert!(contrast(placeholder, search) >= TEXT_CONTRAST);
    }

    #[test]
    fn a_page_at_rest_is_not_laid_out_again() {
        let (mut catalog, mut text, viewport) = catalog_at(1920.0);
        settle(&mut catalog, &mut text, viewport);
        assert!(!Screen::prepare(&mut catalog, viewport, &mut text));
    }

    fn press_control(catalog: &mut Catalog, text: &mut TextStore, name: &str, viewport: Size) {
        crate::a11y_audit::press_as_assistive_technology(catalog, text, viewport, name);
    }

    fn says(catalog: &Catalog, title: &str, line: &str) {
        let texts = texts_below(&catalog.tree, section_of(catalog, title));
        assert!(texts.iter().any(|t| t == line), "{line:?} in {texts:?}");
    }

    fn type_text(catalog: &mut Catalog, text: &mut TextStore, typed: &str, viewport: Size) {
        catalog.dispatch(Event::Text(typed.into()), text);
        Screen::prepare(catalog, viewport, text);
    }

    #[test]
    fn a_toasts_number_counts_the_messages_sent_and_no_other_button() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        for button in ["Disable the group", "Enable the group", "With Undo", "Show"] {
            press_control(&mut catalog, &mut text, button, viewport);
        }
        says(&catalog, "Toast", "Last event: Message 1 sent");
        press_control(&mut catalog, &mut text, "Show", viewport);
        says(&catalog, "Toast", "Last event: Message 2 sent");
    }

    #[test]
    fn a_badges_count_stops_at_the_largest_it_can_hold() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        for _ in 0..20 {
            press_control(&mut catalog, &mut text, "More", viewport);
        }
        let full = format!("Count: {} (shown as 99+)", u32::MAX);
        says(&catalog, "Badge and tag", &full);
    }

    #[test]
    fn the_logs_status_counts_the_lines_it_holds() {
        use noa_gpui_core::widgets::LogView;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let log = first_in::<LogView>(&catalog, "Log view");
        press_control(&mut catalog, &mut text, "Add 100 lines", viewport);
        says(&catalog, "Log view", "Status: 2100 lines");
        let add = first_button_in(&catalog, "Log view");
        assert_eq!(
            catalog.tree.get::<Button>(add).unwrap().label(),
            "Add 100 lines"
        );
        catalog.tree.set_focus(Some(add));
        for _ in 0..80 {
            let (key, modifiers) = (Key::Space, Default::default());
            catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
        }
        assert_eq!(
            catalog.tree.get::<LogView>(log).unwrap().line_count(),
            10_000
        );
        says(&catalog, "Log view", "Status: 10000 lines");
        press_control(&mut catalog, &mut text, "Copy all", viewport);
        let copied = catalog.tree.clipboard().read_text().unwrap();
        assert_eq!(copied.lines().count(), 10_000);
        says(&catalog, "Log view", "Status: copied 10000 lines");
    }

    #[test]
    fn a_password_is_as_long_as_its_characters() {
        use noa_gpui_core::widgets::{FormField, SecureTextField};
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let password = first_in::<SecureTextField>(&catalog, "Form field");
        let form = catalog.tree.parent(password).unwrap();
        for (typed, is_short) in [("ひみつ", true), ("のことば", true), ("です", false)] {
            catalog.tree.set_focus(Some(password));
            type_text(&mut catalog, &mut text, typed, viewport);
            press_control(&mut catalog, &mut text, "Sign Up", viewport);
            let error = catalog.tree.get::<FormField>(form).unwrap().error();
            assert_eq!(error.is_some(), is_short, "after {typed}");
        }
    }

    #[test]
    fn typing_inside_the_normalized_code_goes_on_where_the_caret_was() {
        use noa_gpui_core::widgets::TextField;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let fields = below(&catalog.tree, section_of(&catalog, "Furigana"));
        let mut fields = fields.into_iter();
        let code = fields.rfind(|&id| catalog.tree.get::<TextField>(id).is_some());
        let code = code.unwrap();
        catalog.tree.set_focus(Some(code));
        type_text(&mut catalog, &mut text, "ABCD", viewport);
        for _ in 0..2 {
            press(&mut catalog, &mut text, Key::ArrowLeft, viewport);
        }
        for typed in ["１", "ｶﾞ", "２"] {
            type_text(&mut catalog, &mut text, typed, viewport);
        }
        let field = catalog.tree.get::<TextField>(code).unwrap();
        assert_eq!(field.text(), "AB1ガ2CD");
        assert_eq!(field.caret(), "AB1ガ2".len());
    }

    #[test]
    fn a_recorded_shortcut_is_written_as_the_platform_writes_it() {
        use noa_gpui_core::widgets::ShortcutRecorder;
        for (glyphs, written) in [(true, "⌥⌘J"), (false, "Ctrl+Alt+J")] {
            let (mut catalog, mut text, viewport) = catalog_at(1280.0);
            catalog.tree.set_shortcut_glyphs(glyphs);
            let recorder = first_in::<ShortcutRecorder>(&catalog, "Shortcut recorder");
            catalog.tree.set_focus(Some(recorder));
            press(&mut catalog, &mut text, Key::Space, viewport);
            let modifiers = noa_gpui_core::Modifiers {
                command: true,
                meta: true,
                alt: true,
                command_is_meta: true,
                ..Default::default()
            };
            let key = Key::Char('j');
            catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
            let line = format!("Last event: ShortcutChanged({written})");
            says(&catalog, "Shortcut recorder", &line);
        }
    }

    #[test]
    fn a_section_writes_its_shortcuts_as_the_platform_does() {
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut written = Vec::new();
        for spec in GROUPS.iter().flat_map(|(_, specs)| specs.iter()) {
            let mut tree = UiTree::new();
            tree.set_shortcut_glyphs(false);
            let grid = tree.insert(None, Container::column());
            let mut kit = kit::Kit {
                tree: &mut tree,
                assets: &assets,
                grid,
                waker: None,
                captions: Vec::new(),
                cards: Vec::new(),
            };
            (spec.build)(&mut kit);
            written.append(&mut kit.captions);
            written.extend(texts_below(&tree, grid));
            let mut stack = vec![grid];
            while let Some(id) = stack.pop() {
                if let Some(button) = tree.get::<Button>(id) {
                    written.push(button.label().to_owned());
                }
                stack.extend(tree.children(id));
            }
        }
        for shortcut in ["Show Find Bar (Ctrl+F)", "Find & Replace… (Ctrl+F)"] {
            assert!(written.iter().any(|w| w == shortcut), "{shortcut}");
        }
        let glyphs: Vec<_> = written.iter().filter(|w| w.contains('⌘')).collect();
        assert!(glyphs.is_empty(), "{glyphs:?}");
    }

    #[cfg(feature = "native")]
    #[test]
    fn note_windows_are_numbered_in_one_row_wherever_they_are_opened() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.perform("File", "New Note Window", &mut text);
        let open = first_button_in(&catalog, "Windows");
        catalog.tree.set_focus(Some(open));
        press(&mut catalog, &mut text, Key::Space, viewport);
        catalog.perform("File", "New Note Window", &mut text);
        let titles: Vec<String> = catalog
            .take_window_requests()
            .into_iter()
            .map(|request| request.title)
            .collect();
        assert_eq!(titles, ["Note 1", "Note 2", "Note 3"]);
    }

    #[test]
    fn a_place_moved_to_is_counted_from_one() {
        use noa_gpui_core::widgets::TabView;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let tabs = below(&catalog.tree, section_of(&catalog, "Tab view"))
            .into_iter()
            .rfind(|&id| catalog.tree.get::<TabView>(id).is_some())
            .unwrap();
        catalog.tree.set_focus(Some(tabs));
        press(&mut catalog, &mut text, Key::Home, viewport);
        let modifiers = noa_gpui_core::Modifiers {
            alt: true,
            command: true,
            ..Default::default()
        };
        let key = Key::ArrowRight;
        catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
        says(&catalog, "Tab view", "Status: moved tab 1 to place 2");

        let tasks = below(&catalog.tree, section_of(&catalog, "Table view"))
            .into_iter()
            .find(|&id| catalog.tree.accessible_label(id) == Some("Tasks"))
            .unwrap();
        catalog.scroll_to(section_titled("Table view").unwrap());
        let tall = Size::new(viewport.width, 4000.0);
        settle(&mut catalog, &mut text, tall);
        let r = catalog.tree.window_rect(tasks).unwrap();
        let row = |i: f32| Point::new(r.x + 80.0, r.y + 28.0 + 24.0 * i);
        let button = noa_gpui_core::PointerButton::Primary;
        for event in [
            Event::PointerDown {
                pos: row(1.5),
                button,
            },
            Event::PointerMove { pos: row(1.0) },
            Event::PointerMove { pos: row(0.1) },
            Event::PointerUp {
                pos: row(0.1),
                button,
            },
        ] {
            catalog.dispatch(event, &mut text);
            settle(&mut catalog, &mut text, tall);
        }
        let texts = texts_below(&catalog.tree, section_of(&catalog, "Table view"));
        assert!(
            texts.iter().any(|t| t.starts_with("moved 1 to place 1: ")),
            "{texts:?}"
        );
    }

    #[test]
    fn a_quantity_typed_moves_the_stepper_its_line_reports() {
        use noa_gpui_core::widgets::TextField;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let field = first_in::<TextField>(&catalog, "Stepper");
        let all = noa_gpui_core::Modifiers {
            command: true,
            ..Default::default()
        };
        for (typed, stands_at) in [("50", "50.0"), ("1000", "100.0"), ("nan", "100.0")] {
            catalog.tree.set_focus(Some(field));
            let key = Key::Char('a');
            let modifiers = all;
            catalog.dispatch(Event::KeyDown { key, modifiers }, &mut text);
            type_text(&mut catalog, &mut text, typed, viewport);
            says(&catalog, "Stepper", &format!("Stepper: {stands_at}"));
        }
    }

    #[test]
    fn the_guides_active_section_is_the_one_its_list_highlights() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        catalog.scroll_to(section_titled("Anchor navigation").unwrap());
        settle(&mut catalog, &mut text, viewport);
        says(&catalog, "Anchor navigation", "Active section: Overview");
        let page = first_in::<ScrollView>(&catalog, "Anchor navigation");
        let pos = crate::bench::center_of(&catalog.tree, page);
        let delta = Point::new(0.0, -400.0);
        let glide = false;
        catalog.dispatch(Event::Wheel { pos, delta, glide }, &mut text);
        settle(&mut catalog, &mut text, viewport);
        catalog.dispatch(Event::PointerMove { pos }, &mut text);
        let nav = first_in::<AnchorNav>(&catalog, "Anchor navigation");
        let highlighted = catalog.tree.get::<AnchorNav>(nav).unwrap().active();
        assert_eq!(highlighted, Some(2));
        says(&catalog, "Anchor navigation", "Active section: Configure");
    }

    #[test]
    fn each_inner_window_can_have_a_sheet_of_its_own() {
        use noa_gpui_core::widgets::InnerWindow;
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        let sheets = |catalog: &Catalog| {
            below(&catalog.tree, section_of(catalog, "Inner windows"))
                .into_iter()
                .filter(|&id| catalog.tree.get::<Sheet>(id).is_some())
                .collect::<Vec<_>>()
        };
        let first = first_in::<InnerWindow>(&catalog, "Inner windows");
        press_control(&mut catalog, &mut text, "Sheet in Active Window", viewport);
        assert_eq!(sheets(&catalog).len(), 1);
        press_control(&mut catalog, &mut text, "Sheet in Active Window", viewport);
        assert_eq!(sheets(&catalog).len(), 1, "one at a time in a window");

        catalog.scroll_to(section_titled("Inner windows").unwrap());
        Screen::prepare(&mut catalog, viewport, &mut text);
        let r = rect(&catalog, first);
        let pos = Point::new(r.x + 100.0, r.y + 10.0);
        let button = noa_gpui_core::PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
        catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
        press_control(&mut catalog, &mut text, "Sheet in Active Window", viewport);
        let both = sheets(&catalog);
        assert_eq!(both.len(), 2, "one in each window");

        for sheet in both {
            let done = below(&catalog.tree, sheet).into_iter().find(|&id| {
                let button = catalog.tree.get::<Button>(id);
                button.is_some_and(|b| b.label() == "Done")
            });
            catalog.tree.set_focus(done);
            press(&mut catalog, &mut text, Key::Space, viewport);
            says(&catalog, "Inner windows", "Last event: sheet Done");
        }
        settle(&mut catalog, &mut text, viewport);
        assert!(sheets(&catalog).is_empty());
    }

    #[test]
    fn assistive_technology_chooses_an_item_of_the_menu_overlay() {
        let (mut catalog, mut text, viewport) = catalog_at(1280.0);
        press_control(&mut catalog, &mut text, "Edit menu", viewport);
        let menu = catalog.tree.overlays().last().unwrap();
        press_control(&mut catalog, &mut text, "Select All", viewport);
        says(&catalog, "Overlay", "Last event: Select All");
        assert!(!catalog.tree.contains(menu));
    }

    #[test]
    fn the_files_status_names_a_sort_restored_from_saved_view_state() {
        use noa_gpui_core::ViewState;
        use noa_gpui_core::widgets::TableView;
        let (mut left, mut text, viewport) = catalog_at(1280.0);
        let table = first_in::<TableView>(&left, "Table view");
        assert_eq!(left.tree.accessible_label(table), Some("Files"));
        left.scroll_to(section_titled("Table view").unwrap());
        Screen::prepare(&mut left, viewport, &mut text);
        let r = rect(&left, table);
        let pos = Point::new(r.x + 40.0, r.y + 10.0);
        let button = noa_gpui_core::PointerButton::Primary;
        left.dispatch(Event::PointerDown { pos, button }, &mut text);
        left.dispatch(Event::PointerUp { pos, button }, &mut text);
        says(
            &left,
            "Table view",
            "100000 rows · 0 selected · sorted by Name ↑",
        );

        let (mut next, mut text, viewport) = catalog_at(1280.0);
        let saved = ViewState::parse(&left.tree.view_state().to_text());
        next.tree.restore_view_state(saved);
        Screen::prepare(&mut next, viewport, &mut text);
        let pos = Point::new(5.0, 5.0);
        next.dispatch(Event::PointerMove { pos }, &mut text);
        says(
            &next,
            "Table view",
            "100000 rows · 0 selected · sorted by Name ↑",
        );
    }
}
