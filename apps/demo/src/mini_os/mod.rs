use noa_gpui_core::style::{
    AlignItems, Display, FlexDirection, FlexWrap, GridTemplateComponent, JustifyContent, Position,
    Rect as LayoutRect, Size as LayoutSize, auto, fr, length, minmax, percent,
};
use noa_gpui_core::styling::Length;
use noa_gpui_core::widgets::{
    Alert, Badge, Button, ButtonClicked, CheckState, Checkbox, CheckboxChanged, Container,
    ControlSize, DESKTOP_DOCK, Desktop, InnerWindow, Label, Menu, MenuBar, MenuBarChosen,
    MenuBarMenu, MenuItem, OUTLINE_RAIL_WIDTH, OutlineItem, OutlineView, Pressable, RadioGroup,
    RowActivated, RowSelectionChanged, ScrollView, SearchField, SegmentMode, SegmentedControl,
    SelectionChanged, SelectionMode, Separator, SvgIcon, TABLE_HEADER, TABLE_ROW, TableColumn,
    TableView, TextArea, TextChanged, Toast, ToastAction, ToastClosed, WINDOW_MIN_SIZE,
    WINDOW_TITLE_BAR, WindowEvent, WindowGesture, WindowManager, WindowPlacement, menu_item,
};
use noa_gpui_core::{
    Appearance, Design, Event, Key, Message, OverlayDismissed, Paint, Placement, Role, Shortcut,
    Style, StylePatch, Theme, UiTree, Widget, WidgetId, WindowCorner,
};
use noa_gpui_scene::{Color, Point, Rect, Size, VectorIcon};
use noa_gpui_text::TextStore;

use crate::bench::Meter;
use crate::header::{DemoChosen, DemoScene, Header};
use noa_gpui_platform::{FrameReport, Screen};

mod notifications;
mod switcher;
mod viewer;

use notifications::NotificationCenter;
#[cfg(test)]
use switcher::SwitcherView;
use switcher::{SwitchStep, Switcher, SwitcherPicked};
use viewer::{Picture, VIEWER_SIZE, insert_viewer};

const APPS: [&str; 4] = ["Finder", "Notes", "Calculator", "Settings"];

const FINDER_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 18V6a1 1 0 0 1 1-1h5l2 3h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/></svg>"#;
const NOTES_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 8h8M8 12h8M8 16h5"/></svg>"#;
const CALCULATOR_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="2" width="16" height="20" rx="2"/><path d="M8 7h8M8 12h.01M12 12h.01M16 12h.01M8 17h.01M12 17h.01M16 17h.01"/></svg>"#;
const SETTINGS_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7h9M18 7h3M3 17h3M12 17h9"/><circle cx="15" cy="7" r="3"/><circle cx="9" cy="17" r="3"/></svg>"#;
const BELL_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>"#;

const DESKTOP_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/></svg>"#;
const DOCUMENTS_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/></svg>"#;
const DOWNLOADS_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11M7 10l5 5 5-5M4 20h16"/></svg>"#;
const APPLICATIONS_GLYPH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><rect x="14" y="14" width="6" height="6" rx="1"/></svg>"#;

const DOCK_TILE: f32 = 32.0;
const DOCK_TILE_RADIUS: f32 = 8.0;
const DOCK_GLYPH: f32 = 18.0;
const DOCK_BUTTON_MIN_WIDTH: f32 = 60.0;

/// A file in the Finder: name, kind, size, date modified.
type File = (&'static str, &'static str, &'static str, &'static str);

const FOLDERS: [(&str, &[File]); 4] = [
    (
        "Desktop",
        &[
            ("Screenshot 1.png", "PNG image", "1.2 MB", "Nov 12, 2026"),
            ("Screenshot 2.png", "PNG image", "840 KB", "Nov 12, 2026"),
            ("todo.txt", "Plain text", "2 KB", "Nov 3, 2026"),
        ],
    ),
    (
        "Documents",
        &[
            ("Budget.numbers", "Spreadsheet", "310 KB", "Oct 30, 2026"),
            ("Letter.pages", "Document", "96 KB", "Sep 18, 2026"),
            ("Notes", "Folder", "—", "Aug 2, 2026"),
            ("Report.pdf", "PDF document", "2.4 MB", "Nov 10, 2026"),
            ("Resume.pdf", "PDF document", "180 KB", "Jun 1, 2026"),
        ],
    ),
    (
        "Downloads",
        &[
            ("installer.dmg", "Disk image", "64 MB", "Nov 13, 2026"),
            ("photo.jpg", "JPEG image", "3.1 MB", "Oct 21, 2026"),
        ],
    ),
    (
        "Applications",
        &[
            ("Calculator", "Application", "5 MB", "Jan 5, 2026"),
            ("Finder", "Application", "12 MB", "Jan 5, 2026"),
            ("Notes", "Application", "9 MB", "Jan 5, 2026"),
            ("Settings", "Application", "7 MB", "Jan 5, 2026"),
        ],
    ),
];

const TO_DO_LIST: &str =
    "todo.txt\nTry the search in the Finder\nOpen a picture\nDelete a note and undo it";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opens {
    App(&'static str),
    Text(&'static str),
    Picture(Picture),
    Nothing,
}

fn opens(name: &'static str, kind: &str) -> Opens {
    match (name, kind) {
        (app, "Application") => Opens::App(app),
        ("Notes", "Folder") => Opens::App("Notes"),
        ("todo.txt", _) => Opens::Text(TO_DO_LIST),
        _ => Picture::in_file(name).map_or(Opens::Nothing, Opens::Picture),
    }
}

/// The folder the Finder opens on: Documents.
const START_FOLDER: usize = 1;

const NOTES: [(&str, &str); 3] = [
    (
        "Welcome",
        "This is a tiny desktop running inside one window.\n\nDrag windows by their title bars, resize them from the edges, and minimize them with the yellow button: they wait on the Minimized shelf above the dock.\n\nCtrl+F2 moves the keyboard to the menu bar, Ctrl+F3 to the dock and F6 between them and the front window.",
    ),
    ("Groceries", "Milk\nBread\nCoffee beans\nApples"),
    (
        "Ideas",
        "A status bar clock.\nA Trash that opens.\nMore apps.",
    ),
];

/// After "Default", the design's own accent.
const ACCENTS: [(&str, u32); 5] = [
    ("Blue", 0x2f6fde),
    ("Purple", 0x8e5bd8),
    ("Pink", 0xd6455d),
    ("Orange", 0xe8812d),
    ("Green", 0x2f9e5b),
];

const KEYS: [&str; 20] = [
    "C", "±", "%", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "0", ".", "⌫",
    "=",
];

const DIVIDE_BY_ZERO: &str = "Cannot divide by zero";
const TOO_LARGE: &str = "Result too large";
const DIGITS_AN_F64_KEEPS: usize = 15;
const FIRST_NUMBER_WITH_MORE_DIGITS: f64 = 1e15;
const DISPLAY_FONT: f32 = 24.0;
const CHARACTERS_AT_DISPLAY_FONT: f32 = 13.0;

/// Below this width the dock splits into a launcher row and a status + notifications row.
const NARROW: f32 = 640.0;
const COMPACT_BELOW: f32 = 600.0;
const FIRST_WINDOWS_SIDE_BY_SIDE_FROM: f32 = 1040.0;
const FIRST_WINDOWS_GAP: f32 = 12.0;
const FILE_NAMES_KEPT_IN_SIGHT_FROM: f32 = 1280.0;
const PLACE_MARGIN: f32 = 12.0;
const STACKED_WINDOW_MAX_HEIGHT: f32 = 300.0;
const FINDER_HEIGHT_WITHOUT_ROWS: f32 = 108.0;
const FINDER_HINT_HEIGHT: f32 = 22.0;
const NOTES_HEIGHT_FOR_THE_BEGINNING_OF_A_NOTE: f32 = 197.0;
const WINDOW_HEIGHT_FOR_ITS_CONTROLS_AND_ONE_LINE: f32 = 110.0;
const DATE_COLUMN: usize = 3;
const FINDER_WIDTH_FOR_EVERY_COLUMN: f32 = 624.0;
const FINDER_WIDTH_FOR_THE_HINT: f32 = 400.0;
const FINDER_WIDTH_FOR_FOLDER_NAMES: f32 = 300.0;
const FINDER_WIDTH_FOR_FOLDER_NAMES_ON_A_COMPACT_SCREEN: f32 = 464.0;
const FINDER_SIDEBAR_WIDTH: f32 = 150.0;
const FINDER_SEARCH_WIDTH: f32 = 180.0;
const FINDER_SEARCH_MIN_WIDTH: f32 = 100.0;
const FINDER_SEARCH_FONT_BESIDE_ICONS: f32 = 12.0;
/// Space kept between a window fitted to the desktop and the desktop's edges.
const FIT_MARGIN: f32 = 8.0;
const FOCUS_MENU_BAR: Shortcut = Shortcut {
    ctrl: true,
    ..Shortcut::key(Key::F2)
};
const FOCUS_DOCK: Shortcut = Shortcut {
    ctrl: true,
    ..Shortcut::key(Key::F3)
};
const NEXT_AREA: Shortcut = Shortcut::key(Key::F6);

#[derive(Debug, Default)]
struct Calculator {
    entry: String,
    left: Option<f64>,
    op: Option<char>,
    /// An operator was the last key: another one takes its place.
    awaits_operand: bool,
    /// The next digit starts a new number (after an operator or `=`).
    fresh: bool,
    /// Shown instead of the number until a digit or C starts again.
    error: Option<&'static str>,
}

impl Calculator {
    fn value(&self) -> f64 {
        self.entry.parse().unwrap_or(0.0)
    }

    fn display(&self) -> String {
        if let Some(error) = self.error {
            error.into()
        } else if self.entry.is_empty() {
            "0".into()
        } else {
            self.entry.clone()
        }
    }

    fn set(&mut self, value: f64) {
        if value.is_finite() {
            self.entry = shortest(value);
        } else {
            self.error = Some(TOO_LARGE);
        }
    }

    fn apply(&mut self) {
        if let (Some(left), Some(op)) = (self.left.take(), self.op.take()) {
            let right = self.value();
            if op == '÷' && right == 0.0 {
                self.error = Some(DIVIDE_BY_ZERO);
                return;
            }
            self.set(match op {
                '+' => left + right,
                '−' => left - right,
                '×' => left * right,
                _ => left / right,
            });
        }
    }

    fn press(&mut self, key: &str) {
        if self.error.is_some() {
            // Only a new number or C goes on from an error; the error is no operand.
            let digit = key == "." || key.chars().all(|c| c.is_ascii_digit());
            if !digit && key != "C" {
                return;
            }
            *self = Self::default();
        }
        let replaces_operator = std::mem::take(&mut self.awaits_operand);
        match key {
            "C" => *self = Self::default(),
            "±" => {
                let value = -self.value();
                self.set(value);
            }
            "%" => {
                let value = self.value() / 100.0;
                self.set(value);
            }
            "⌫" => {
                self.entry.pop();
                if matches!(self.entry.as_str(), "-" | "-0") || self.entry.contains('e') {
                    self.entry.clear();
                }
            }
            "=" => {
                self.apply();
                self.fresh = true;
            }
            "+" | "−" | "×" | "÷" => {
                if !replaces_operator {
                    self.apply();
                }
                if self.error.is_none() {
                    self.left = Some(self.value());
                    self.op = key.chars().next();
                    self.awaits_operand = true;
                    self.fresh = true;
                }
            }
            digit => {
                if self.fresh {
                    self.entry.clear();
                    self.fresh = false;
                }
                if digit == "." {
                    if self.entry.contains('.') {
                        return;
                    }
                    if self.entry.is_empty() {
                        self.entry.push('0');
                    }
                } else if self.entry == "0" {
                    self.entry.clear();
                }
                let digits = self.entry.chars().filter(char::is_ascii_digit).count();
                if digit != "." && digits >= DIGITS_AN_F64_KEEPS {
                    return;
                }
                self.entry.push_str(digit);
            }
        }
    }
}

/// `value` to [`DIGITS_AN_F64_KEEPS`] digits and 10 decimals, without trailing zeros.
fn shortest(value: f64) -> String {
    if value.abs() >= FIRST_NUMBER_WITH_MORE_DIGITS {
        let text = format!("{value:.*e}", DIGITS_AN_F64_KEEPS - 1);
        let (number, exponent) = text.split_once('e').expect("written with an exponent");
        let number = number.trim_end_matches('0').trim_end_matches('.');
        return format!("{number}e{exponent}");
    }
    let whole_digits = format!("{:.0}", value.abs().trunc()).len();
    let decimals = DIGITS_AN_F64_KEEPS.saturating_sub(whole_digits).min(10);
    let text = format!("{value:.decimals$}");
    let text = match text.split_once('.') {
        Some(_) => text.trim_end_matches('0').trim_end_matches('.'),
        None => &text,
    };
    if text == "-0" { "0" } else { text }.to_owned()
}

/// The calculator key a typed character stands for.
fn calculator_char(c: char) -> Option<&'static str> {
    let key = match c {
        '-' => "−",
        '*' | 'x' | 'X' => "×",
        '/' => "÷",
        c => {
            return KEYS
                .iter()
                .copied()
                .find(|k| k.len() == 1 && k.starts_with(c));
        }
    };
    Some(key)
}

/// One Notes window. The notes themselves are [`MiniOs::notes`], shared by every Notes
/// window.
#[derive(Debug, Clone)]
struct NotesWindow {
    list: WidgetId,
    area: WidgetId,
    search: WidgetId,
    new: WidgetId,
    delete: WidgetId,
    /// Says why the list is empty.
    empty: WidgetId,
    /// Indices into [`MiniOs::notes`] currently listed, in display order.
    shown: Vec<usize>,
    /// `None` when no note is shown.
    current: Option<usize>,
}

impl NotesWindow {
    fn query(&self, tree: &UiTree) -> String {
        tree.get::<SearchField>(self.search)
            .map(|f| f.text().trim().to_owned())
            .unwrap_or_default()
    }

    /// After notes were added or removed: lists them again with the search applied, and
    /// shows the current note, or the first one listed when it is not.
    fn refresh(&mut self, tree: &mut UiTree, notes: &[String]) {
        let query = self.query(tree);
        self.shown = notes
            .iter()
            .enumerate()
            .filter(|(_, text)| query.is_empty() || holds_words(text, &query))
            .map(|(i, _)| i)
            .collect();
        let items: Vec<OutlineItem> = self
            .shown
            .iter()
            .map(|&r| OutlineItem::new(note_title(&notes[r])))
            .collect();
        tree.update::<OutlineView, _>(self.list, |o, cx| o.set_items(cx, items));
        let current = self
            .current
            .filter(|r| self.shown.contains(r))
            .or_else(|| self.shown.first().copied());
        self.show(tree, notes, current);
    }

    /// Shows note `row` in the editor and selects it in the list; with no note, Delete
    /// has nothing to act on.
    fn show(&mut self, tree: &mut UiTree, notes: &[String], row: Option<usize>) {
        self.current = row.filter(|&r| r < notes.len());
        let current = self.current;
        let text = current.map_or(String::new(), |r| notes[r].clone());
        if tree
            .get::<TextArea>(self.area)
            .is_some_and(|a| a.text() != text)
        {
            tree.update::<TextArea, _>(self.area, |a, cx| a.set_text(cx, text));
        }
        let pos = current.and_then(|r| self.shown.iter().position(|&shown| shown == r));
        tree.update::<OutlineView, _>(self.list, |o, cx| o.select_item(cx, pos));
        if current.is_none() && tree.focused() == Some(self.delete) {
            tree.set_focus(Some(self.new));
        }
        tree.set_enabled(self.delete, current.is_some());
        let listed = !self.shown.is_empty();
        let message = if notes.is_empty() {
            "No notes yet. Press New, or start typing in the editor.".to_owned()
        } else {
            format!(
                "No notes match “{}”. Clear the search, or press New.",
                self.query(tree)
            )
        };
        set_label(tree, self.empty, message);
        tree.set_hidden(self.empty, listed);
    }
}

/// How far the notes changed, and so how much each Notes window shows again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotesSync {
    /// The text of a note, not its title.
    Text,
    /// Titles, with the same notes in the same order.
    Titles,
    /// Notes were added or removed.
    Rows,
}

/// A note just deleted, which the toast's Undo puts back.
#[derive(Debug)]
struct Deleted {
    toast: WidgetId,
    row: usize,
    text: String,
    window: WidgetId,
}

enum App {
    Finder {
        sidebar: WidgetId,
        open: WidgetId,
        search: WidgetId,
        table: WidgetId,
        /// Says why the table is empty.
        empty: WidgetId,
        how_to_open: WidgetId,
        /// The folder the table lists, as in [`FOLDERS`].
        folder: usize,
        fit: FinderFit,
    },
    Notes(NotesWindow),
    Calculator {
        display: WidgetId,
        keys: Vec<WidgetId>,
        calc: Calculator,
    },
    Settings {
        designs: WidgetId,
        appearance: WidgetId,
        /// "Default", then [`ACCENTS`].
        accents: Vec<WidgetId>,
        default_swatch: WidgetId,
        contrast: WidgetId,
        motion: WidgetId,
    },
    Viewer {
        picture: Picture,
    },
}

impl App {
    /// As in [`APPS`], and the Viewer, which only a file opens.
    fn name(&self) -> &'static str {
        match self {
            App::Finder { .. } => "Finder",
            App::Notes(_) => "Notes",
            App::Calculator { .. } => "Calculator",
            App::Settings { .. } => "Settings",
            App::Viewer { .. } => "Viewer",
        }
    }

    fn owns(&self, id: WidgetId) -> bool {
        match self {
            App::Finder {
                sidebar,
                open,
                search,
                table,
                ..
            } => [*sidebar, *open, *search, *table].contains(&id),
            App::Notes(w) => [w.list, w.area, w.search, w.new, w.delete].contains(&id),
            App::Calculator { keys, .. } => keys.contains(&id),
            App::Settings {
                designs,
                appearance,
                accents,
                contrast,
                motion,
                ..
            } => [*designs, *appearance, *contrast, *motion].contains(&id) || accents.contains(&id),
            App::Viewer { .. } => false,
        }
    }
}

/// The diameter of the dot below a running app's button.
const RUNNING_DOT: f32 = 5.0;

/// What the menus, the dock's count and the shelf of minimized windows show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chrome {
    active: bool,
    open: usize,
    minimized: usize,
}

/// The dock's structural containers and separators, swapped between a single row
/// (`launcher | status | notifications`) and two rows on narrow viewports.
#[derive(Debug, Clone, Copy)]
struct DockChrome {
    bar: WidgetId,
    launcher_group: WidgetId,
    row_sep: WidgetId,
    left_sep: WidgetId,
    utility_group: WidgetId,
    status_wrap: WidgetId,
    right_sep: WidgetId,
    bell_slot: WidgetId,
    narrow: Option<bool>,
}

pub struct MiniOs {
    tree: UiTree,
    manager: WindowManager,
    header: Header,
    menu_bar: WidgetId,
    menus: Vec<MenuBarMenu>,
    dock: DockChrome,
    launcher: Vec<WidgetId>,
    /// The dot below each app's button, shown while it has a window open.
    running: Vec<WidgetId>,
    status: WidgetId,
    apps: Vec<(WidgetId, App)>,
    /// Shared by every Notes window.
    notes: Vec<String>,
    notes_opened: usize,
    pictures_opened: Vec<Picture>,
    deleted: Option<Deleted>,
    about: Option<WidgetId>,
    notifications: NotificationCenter,
    test_notifications_sent: u32,
    bell: WidgetId,
    badge: WidgetId,
    unread_shown: usize,
    switcher: Switcher,
    chrome: Option<Chrome>,
    /// The viewport the windows were last fitted to.
    fitted: Option<Size>,
    zoomed_before_the_screen_changed: Vec<WidgetId>,
    /// Windows opened before the first layout, with their initial frames so the first
    /// `prepare` can place them for the real desktop size unless `--view-state` moved them.
    pending_placement: Vec<(WidgetId, Rect)>,
    meter: Meter,
    demo_switch: Option<DemoScene>,
}

fn column(gap: f32, padding: f32) -> Style {
    Style {
        flex_direction: FlexDirection::Column,
        gap: LayoutSize {
            width: length(0.0),
            height: length(gap),
        },
        padding: LayoutRect::length(padding),
        flex_grow: 1.0,
        // As small as the window: what does not fit scrolls rather than spilling out.
        min_size: LayoutSize {
            width: length(0.0),
            height: length(0.0),
        },
        ..Default::default()
    }
}

fn row(gap: f32) -> Style {
    Style {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::CENTER,
        gap: LayoutSize {
            width: length(gap),
            height: length(0.0),
        },
        ..Default::default()
    }
}

fn dock_bar_style(narrow: bool) -> Style {
    if narrow {
        Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::STRETCH,
            padding: LayoutRect {
                left: length(8.0),
                right: length(8.0),
                top: length(6.0),
                bottom: length(6.0),
            },
            flex_shrink: 0.0,
            gap: LayoutSize {
                width: length(0.0),
                height: length(6.0),
            },
            ..Default::default()
        }
    } else {
        Style {
            align_items: AlignItems::CENTER,
            padding: LayoutRect {
                left: length(12.0),
                right: length(14.0),
                top: length(8.0),
                bottom: length(6.0),
            },
            flex_shrink: 0.0,
            gap: LayoutSize {
                width: length(12.0),
                height: length(0.0),
            },
            ..row(12.0)
        }
    }
}

fn dock_launcher_style(narrow: bool) -> Style {
    Style {
        justify_content: if narrow {
            JustifyContent::SPACE_BETWEEN
        } else {
            JustifyContent::START
        },
        flex_shrink: 0.0,
        ..row(if narrow { 4.0 } else { 6.0 })
    }
}

fn dock_utility_style(narrow: bool) -> Style {
    Style {
        justify_content: if narrow {
            JustifyContent::SPACE_BETWEEN
        } else {
            JustifyContent::START
        },
        flex_grow: if narrow { 0.0 } else { 1.0 },
        padding: if narrow {
            LayoutRect {
                left: length(2.0),
                right: length(6.0),
                top: length(4.0),
                bottom: length(0.0),
            }
        } else {
            LayoutRect::length(0.0)
        },
        ..row(12.0)
    }
}

fn dock_status_wrap_style(narrow: bool) -> Style {
    Style {
        justify_content: if narrow {
            JustifyContent::START
        } else {
            JustifyContent::CENTER
        },
        flex_grow: if narrow { 0.0 } else { 1.0 },
        ..row(0.0)
    }
}

fn dock_bell_slot_style(narrow: bool) -> Style {
    Style {
        padding: LayoutRect {
            left: length(0.0),
            right: length(0.0),
            top: length(0.0),
            bottom: length(if narrow { 0.0 } else { RUNNING_DOT + 3.0 }),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }
}

struct DockButton {
    button: WidgetId,
    tile: WidgetId,
}

fn dock_button(
    tree: &mut UiTree,
    slot: WidgetId,
    name: &str,
    tooltip: String,
    glyph: SvgIcon,
    tile: impl Into<Paint>,
) -> DockButton {
    let button = tree.insert(
        Some(slot),
        Pressable::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::CENTER,
            gap: LayoutSize {
                width: length(0.0),
                height: length(2.0),
            },
            padding: LayoutRect {
                left: length(2.0),
                right: length(2.0),
                top: length(0.0),
                bottom: length(0.0),
            },
            min_size: LayoutSize {
                width: length(DOCK_BUTTON_MIN_WIDTH),
                height: auto(),
            },
            ..Default::default()
        })
        .radius(DOCK_TILE_RADIUS)
        .label(name)
        .tooltip(tooltip),
    );
    let tile = tree.insert(
        Some(button),
        Container::new(Style {
            justify_content: JustifyContent::CENTER,
            size: LayoutSize {
                width: length(DOCK_TILE),
                height: length(DOCK_TILE),
            },
            flex_shrink: 0.0,
            ..row(0.0)
        })
        .background(tile)
        .radius(DOCK_TILE_RADIUS),
    );
    tree.insert(Some(tile), glyph);
    tree.insert(Some(button), Label::new(name).font_size(11.0));
    DockButton { button, tile }
}

fn dock_glyph(svg: &str) -> SvgIcon {
    let icon = VectorIcon::from_svg(svg).expect("the dock's glyphs are valid SVG");
    SvgIcon::new(icon, DOCK_GLYPH)
}

fn app_glyph(app: &str) -> &'static str {
    match app {
        "Finder" => FINDER_GLYPH,
        "Notes" => NOTES_GLYPH,
        "Calculator" => CALCULATOR_GLYPH,
        _ => SETTINGS_GLYPH,
    }
}

fn color_of(app: &str) -> Color {
    Color::hex(match app {
        "Finder" => 0x2f7de1,
        "Notes" => 0xe0a526,
        "Calculator" => 0xe8762d,
        "Settings" => 0x7a7f8c,
        "Viewer" => 0x2f8f83,
        _ => 0x5b6170,
    })
}

/// Takes the space its parent has left along the parent's direction.
fn grow() -> Style {
    Style {
        flex_grow: 1.0,
        flex_basis: length(0.0),
        min_size: LayoutSize {
            width: length(0.0),
            height: length(0.0),
        },
        ..Default::default()
    }
}

/// A [`ScrollView`] that takes the space left and stacks its content, which keeps its
/// own height and so scrolls when taller.
fn scrolling() -> Style {
    Style {
        flex_direction: FlexDirection::Column,
        ..grow()
    }
}

/// Muted text laid over the top of a list in `parent`, saying why the list is empty,
/// as the Notification Center says "No Notifications". Hidden while the list has rows.
fn empty_state(tree: &mut UiTree, parent: WidgetId, top: f32) -> WidgetId {
    let holder = tree.insert(
        Some(parent),
        Container::new(Style {
            position: Position::Absolute,
            inset: LayoutRect {
                left: length(10.0),
                right: length(10.0),
                top: length(top),
                bottom: auto(),
            },
            ..Default::default()
        }),
    );
    tree.insert(Some(holder), Label::new("").color(Role::Muted).wrap(true));
    tree.set_hidden(holder, true);
    holder
}

/// Sets the text of the label in an [`empty_state`].
fn set_label(tree: &mut UiTree, holder: WidgetId, text: String) {
    let Some(&label) = tree.children(holder).first() else {
        return;
    };
    if tree.get::<Label>(label).is_some_and(|l| l.text() != text) {
        tree.update::<Label, _>(label, |l, cx| l.set_text(cx, text));
    }
}

/// `frame` (desktop coordinates) moved and shrunk, no more than needed, to lie inside
/// `area` with a margin.
fn fit(frame: Rect, area: Size) -> Rect {
    let width = frame
        .width
        .min(area.width - 2.0 * FIT_MARGIN)
        .max(WINDOW_MIN_SIZE.width);
    let height = frame
        .height
        .min(area.height - 2.0 * FIT_MARGIN)
        .max(WINDOW_MIN_SIZE.height);
    let x = frame.x.min(area.width - width - FIT_MARGIN).max(0.0);
    let y = frame.y.min(area.height - height - FIT_MARGIN).max(0.0);
    Rect::new(x, y, width, height)
}

fn covered(place: Rect, rects: &[Rect]) -> f32 {
    rects
        .iter()
        .filter_map(|rect| rect.intersect(&place))
        .map(|shared| shared.width * shared.height)
        .sum()
}

fn file_name_rects(tree: &UiTree, table: WidgetId) -> Vec<Rect> {
    let (Some(files), Some(view)) = (tree.window_rect(table), tree.get::<TableView>(table)) else {
        return Vec::new();
    };
    let names = Rect::new(
        files.x,
        files.y + TABLE_HEADER,
        view.column_width(0).min(files.width),
        files.height - TABLE_HEADER,
    );
    let first = names.y - view.scroll_offset();
    (0..view.displayed_rows().len())
        .map(|row| {
            Rect::new(
                names.x,
                first + row as f32 * TABLE_ROW,
                names.width,
                TABLE_ROW,
            )
        })
        .filter_map(|name| name.intersect(&names))
        .collect()
}

fn place_beside_file_names(
    tree: &UiTree,
    manager: &WindowManager,
    apps: &[(WidgetId, App)],
    size: Size,
    avoid: &[Rect],
) -> Rect {
    let default = manager.place_frame(tree, size, avoid);
    let desktop = tree.window_rect(manager.desktop()).unwrap_or_default();
    if desktop.width < FILE_NAMES_KEPT_IN_SIGHT_FROM {
        return default;
    }
    let on_desktop = |rect: Rect| rect.translate(-desktop.x, -desktop.y);
    let mut windows = Vec::new();
    let mut names: Vec<Rect> = Vec::new();
    for window in manager.windows() {
        if manager.is_minimized(window) {
            continue;
        }
        let Some(frame) = tree.window_rect(window).map(on_desktop) else {
            continue;
        };
        names.retain(|name| covered(frame, &[*name]) + 1.0 < name.width * name.height);
        windows.push(frame);
        if let Some((_, App::Finder { table, .. })) = apps.iter().find(|(w, _)| *w == window) {
            names.extend(file_name_rects(tree, *table).into_iter().map(on_desktop));
        }
    }

    let Rect { width, height, .. } = default;
    let right = desktop.width - PLACE_MARGIN - width;
    let bottom = desktop.height - DESKTOP_DOCK - PLACE_MARGIN - height;
    let (mut xs, mut ys) = (vec![PLACE_MARGIN, right], vec![PLACE_MARGIN, bottom]);
    for r in windows.iter().chain(avoid) {
        let (before, after) = (r.x - PLACE_MARGIN - width, r.right() + PLACE_MARGIN);
        xs.extend([before, r.x, r.right() - width, after]);
        let (above, below) = (r.y - PLACE_MARGIN - height, r.bottom() + PLACE_MARGIN);
        ys.extend([above, r.y, r.bottom() - height, below]);
    }
    xs.retain(|x| (PLACE_MARGIN..=right).contains(x));
    ys.retain(|y| (PLACE_MARGIN..=bottom).contains(y));
    let cost = |place: &Rect| {
        let away = (place.x - default.x).hypot(place.y - default.y);
        [
            covered(*place, avoid),
            covered(*place, &names),
            covered(*place, &windows),
            away,
        ]
        .map(|cost| cost.round() as u64)
    };
    (xs.iter())
        .flat_map(|&x| ys.iter().map(move |&y| Rect::new(x, y, width, height)))
        .chain([default])
        .min_by_key(cost)
        .unwrap_or(default)
}

struct FirstWindows {
    finder: Rect,
    notes: Rect,
}

impl FirstWindows {
    fn in_area(area: Size) -> Option<Self> {
        if area.width < COMPACT_BELOW {
            Self::stacked(area)
        } else {
            Self::side_by_side(area)
        }
    }

    fn stacked(area: Size) -> Option<Self> {
        let gap = FIT_MARGIN;
        let width = area.width - 2.0 * gap;
        let room = area.height - 3.0 * gap;
        let hint = if width < FINDER_WIDTH_FOR_THE_HINT {
            0.0
        } else {
            FINDER_HINT_HEIGHT
        };
        let finder_showing = |rows: f32| FINDER_HEIGHT_WITHOUT_ROWS + hint + rows * TABLE_ROW;
        let finder = (room / 2.0)
            .floor()
            .min(STACKED_WINDOW_MAX_HEIGHT)
            .max(finder_showing(5.0))
            .min(room - NOTES_HEIGHT_FOR_THE_BEGINNING_OF_A_NOTE)
            .max(finder_showing(3.0));
        let notes = (room - finder).min(STACKED_WINDOW_MAX_HEIGHT);
        (notes >= WINDOW_HEIGHT_FOR_ITS_CONTROLS_AND_ONE_LINE).then(|| Self {
            finder: Rect::new(gap, gap, width, finder),
            notes: Rect::new(gap, gap + finder + gap, width, notes),
        })
    }

    fn side_by_side(area: Size) -> Option<Self> {
        if area.width < FIRST_WINDOWS_SIDE_BY_SIDE_FROM {
            return None;
        }
        let gap = FIRST_WINDOWS_GAP;
        let content = area.width - 3.0 * gap;
        let finder = (content * 0.51).round().clamp(520.0, 880.0);
        let notes = (content - finder).round().clamp(470.0, 760.0);
        let height = (area.height * 0.62).round().clamp(300.0, 640.0);
        let left = ((area.width - finder - gap - notes) / 2.0).round();
        let top = ((area.height - height) * 0.4).round().max(gap);
        Some(Self {
            finder: Rect::new(left, top, finder, height),
            notes: Rect::new(left + finder + gap, top, notes, height),
        })
    }
}

/// A note's title: its first line that is not blank.
fn note_title(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("New Note")
        .to_owned()
}

/// Whether `text` holds each word of `query`, in any letter case.
fn holds_words(text: &str, query: &str) -> bool {
    let lowercase = |text: &str| text.to_lowercase().replace('ς', "σ");
    let text = lowercase(text);
    query
        .split_whitespace()
        .all(|word| text.contains(&lowercase(word)))
}

fn files(folder: usize) -> Vec<Vec<String>> {
    FOLDERS[folder]
        .1
        .iter()
        .map(|(name, kind, size, modified)| {
            vec![
                (*name).into(),
                (*kind).into(),
                (*size).into(),
                (*modified).into(),
            ]
        })
        .collect()
}

fn folder_glyph(folder: &str) -> &'static str {
    match folder {
        "Desktop" => DESKTOP_GLYPH,
        "Documents" => DOCUMENTS_GLYPH,
        "Downloads" => DOWNLOADS_GLYPH,
        _ => APPLICATIONS_GLYPH,
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct FinderFit {
    compact_screen: bool,
    folders_as_icons: bool,
}

impl FinderFit {
    fn new(compact_screen: bool, finder_width: f32) -> Self {
        let width_for_folder_names = if compact_screen {
            FINDER_WIDTH_FOR_FOLDER_NAMES_ON_A_COMPACT_SCREEN
        } else {
            FINDER_WIDTH_FOR_FOLDER_NAMES
        };
        Self {
            compact_screen,
            folders_as_icons: finder_width < width_for_folder_names,
        }
    }

    fn search_style(self) -> StylePatch {
        let mut style = StylePatch::EMPTY;
        style.flex_shrink = Some(1.0);
        style.min_width = Some(Length::Px(0.0));
        if self.compact_screen {
            style.flex_basis = Some(Length::Px(FINDER_SEARCH_MIN_WIDTH));
            style.flex_grow = Some(1.0);
            style.max_width = Some(Length::Px(FINDER_SEARCH_WIDTH));
            style.font_size = self
                .folders_as_icons
                .then_some(FINDER_SEARCH_FONT_BESIDE_ICONS);
        }
        style
    }
}

fn sidebar_items(as_icons: bool) -> Vec<OutlineItem> {
    let folder = |name: &str| {
        let item = OutlineItem::new(name);
        if as_icons {
            let glyph = VectorIcon::from_svg(folder_glyph(name));
            item.icon(glyph.expect("the folders' glyphs are valid SVG"))
        } else {
            item
        }
    };
    vec![OutlineItem::new("Favorites").children(FOLDERS.iter().map(|(name, _)| folder(name)))]
}

fn file_table(columns: Vec<TableColumn>, folder: usize) -> TableView {
    TableView::new(columns, files(folder))
        .column_chooser(true)
        .fill_height()
}

fn list_folder_without_the_last_click(
    tree: &mut UiTree,
    text: &mut TextStore,
    table: WidgetId,
    folder: usize,
) {
    tree.update::<TableView, _>(table, |t, cx| {
        let search = t.filter_text().to_owned();
        t.removed(text);
        *t = file_table(t.columns().to_vec(), folder);
        t.set_filter_text(cx, &search);
        cx.request_layout();
    });
}

fn selected_row_to_open(tree: &UiTree, table: WidgetId) -> Option<usize> {
    let view = tree.get::<TableView>(table)?;
    let selected = |row: &usize| view.is_selected(*row);
    let first = || view.displayed_rows().iter().copied().find(selected);
    view.lead_row().filter(selected).or_else(first)
}

fn welcome_body(glyphs: bool) -> &'static str {
    if glyphs {
        "Press ⌥Tab to switch windows."
    } else {
        "Press Ctrl+Tab to switch windows."
    }
}

/// The menus as they are while `chrome` holds: the Window menu's commands are enabled
/// only with a window to act on, and each shows its shortcut.
fn menus(chrome: Chrome, glyphs: bool, bench: bool) -> Vec<MenuBarMenu> {
    let active = chrome.active;
    let shown = chrome.open > chrome.minimized;
    let switch = if glyphs { "⌥Tab" } else { "Ctrl+Tab" };
    let apps = APPS
        .iter()
        .map(|a| MenuItem::new(*a))
        .chain([
            MenuItem::separator(),
            MenuItem::new("New Finder Window"),
            MenuItem::new("New Notes Window"),
        ])
        .collect();
    let mut items = vec![
        MenuBarMenu::new(
            "noa",
            vec![
                MenuItem::new("About This Mini OS"),
                MenuItem::separator(),
                MenuItem::new("Settings…"),
                MenuItem::separator(),
                MenuItem::new("Notification Center"),
                MenuItem::new("Send Test Notification"),
            ],
        ),
        MenuBarMenu::new("Apps", apps),
        MenuBarMenu::new(
            "Window",
            vec![
                MenuItem::new("Minimize")
                    .enabled(active)
                    .shortcut(Shortcut::command('m').label(glyphs)),
                MenuItem::new("Zoom").enabled(active),
                MenuItem::new("Close")
                    .enabled(active)
                    .shortcut(Shortcut::command('w').label(glyphs)),
                MenuItem::separator(),
                MenuItem::new("Minimize All").enabled(shown),
                MenuItem::new("Switch Windows…")
                    .enabled(chrome.open > 0)
                    .shortcut(switch),
                MenuItem::separator(),
                MenuItem::new("Focus Menu Bar").shortcut(FOCUS_MENU_BAR.label(glyphs)),
                MenuItem::new("Focus Dock").shortcut(FOCUS_DOCK.label(glyphs)),
                MenuItem::new("Focus Next Area").shortcut(NEXT_AREA.label(glyphs)),
            ],
        ),
    ];
    if !bench {
        items.push(MenuBarMenu::new(
            "Demos",
            DemoScene::ALL
                .into_iter()
                .map(|demo| MenuItem::new(demo.name()).checked(demo == DemoScene::MiniOs))
                .collect(),
        ));
    }
    items
}

impl MiniOs {
    pub fn new() -> Self {
        let mut tree = UiTree::new();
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
        let chrome = Chrome {
            active: false,
            open: 0,
            minimized: 0,
        };
        let header = Header::insert(&mut tree, root, DemoScene::MiniOs);
        tree.set_hidden(header.tools, true);
        let menus = menus(chrome, tree.shortcut_glyphs(), false);
        let menu_bar = tree.insert(Some(root), MenuBar::new(menus.clone()));
        tree.set_accessible_label(menu_bar, "App menus");
        let manager = WindowManager::new(
            &mut tree,
            root,
            Style {
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: length(0.0),
                    height: length(0.0),
                },
                ..Default::default()
            },
        );
        tree.update::<Desktop, _>(manager.desktop(), |d, cx| {
            d.set_empty_dock_hidden(cx, true);
        });
        tree.insert(Some(root), Separator::horizontal());
        let bar = tree.insert(
            Some(root),
            Container::new(dock_bar_style(false)).background(Role::Surface),
        );
        let launcher_group = tree.insert(Some(bar), Container::new(dock_launcher_style(false)));
        // Each app's button with a dot below it while the app has a window open, as a
        // dock marks the apps that are running.
        let (launcher, running) = APPS
            .iter()
            .map(|app| {
                let slot = tree.insert(
                    Some(launcher_group),
                    Container::new(Style {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::CENTER,
                        gap: LayoutSize {
                            width: length(0.0),
                            height: length(3.0),
                        },
                        ..Default::default()
                    }),
                );
                let DockButton { button, .. } = dock_button(
                    &mut tree,
                    slot,
                    app,
                    format!("Open {app}"),
                    dock_glyph(app_glyph(app)).color(Color::WHITE),
                    color_of(app),
                );
                let dot = tree.insert(
                    Some(slot),
                    Container::new(Style {
                        size: LayoutSize {
                            width: length(RUNNING_DOT),
                            height: length(RUNNING_DOT),
                        },
                        ..Default::default()
                    })
                    .radius(RUNNING_DOT / 2.0),
                );
                (button, dot)
            })
            .unzip();
        let row_sep = tree.insert(Some(bar), Separator::horizontal());
        tree.set_hidden(row_sep, true);
        let left_sep = tree.insert(Some(bar), Separator::vertical());
        let utility_group = tree.insert(Some(bar), Container::new(dock_utility_style(false)));
        let status_wrap = tree.insert(
            Some(utility_group),
            Container::new(dock_status_wrap_style(false)),
        );
        let status = tree.insert(
            Some(status_wrap),
            Label::new("").font_size(11.0).color(Role::Muted),
        );
        let right_sep = tree.insert(Some(utility_group), Separator::vertical());
        let bell_slot = tree.insert(
            Some(utility_group),
            Container::new(dock_bell_slot_style(false)),
        );
        let DockButton { button: bell, tile } = dock_button(
            &mut tree,
            bell_slot,
            "Notifications",
            "Notification Center".into(),
            dock_glyph(BELL_GLYPH),
            Role::SurfaceAlt,
        );
        let badge = tree.insert(Some(tile), Badge::count(0).attached());
        let dock = DockChrome {
            bar,
            launcher_group,
            row_sep,
            left_sep,
            utility_group,
            status_wrap,
            right_sep,
            bell_slot,
            narrow: None,
        };
        let mut os = Self {
            meter: Meter::default(),
            demo_switch: None,
            tree,
            manager,
            header,
            menu_bar,
            menus,
            dock,
            launcher,
            running,
            status,
            apps: Vec::new(),
            notes: NOTES
                .iter()
                .map(|(title, body)| format!("{title}\n{body}"))
                .collect(),
            notes_opened: 0,
            pictures_opened: Vec::new(),
            deleted: None,
            about: None,
            notifications: NotificationCenter::default(),
            test_notifications_sent: 0,
            bell,
            badge,
            unread_shown: 0,
            switcher: Switcher::default(),
            chrome: None,
            fitted: None,
            zoomed_before_the_screen_changed: Vec::new(),
            pending_placement: Vec::new(),
        };
        os.launch("Finder");
        os.launch("Notes");
        let welcome = welcome_body(os.tree.shortcut_glyphs());
        os.notifications
            .post(&mut os.tree, None, "Mini OS", "Welcome", welcome);
        os.after_input();
        os
    }

    /// The dock and the Apps menu bring the app's front window forward (restoring it if
    /// minimized), and open one only when the app has none.
    fn open_app(&mut self, app: &str) {
        let front = self.manager.windows().into_iter().rev().find(|&window| {
            self.apps
                .iter()
                .any(|(w, a)| *w == window && a.name() == app)
        });
        match front {
            Some(window) => self.manager.activate(&mut self.tree, window),
            None => self.launch(app),
        }
    }

    /// Opens a window of `app`. Calculator and Settings have a single window, which
    /// comes forward.
    fn launch(&mut self, app: &str) {
        let single = matches!(app, "Calculator" | "Settings");
        let existing = self.apps.iter().find(|(_, a)| a.name() == app);
        if let (true, Some(&(window, _))) = (single, existing) {
            self.manager.activate(&mut self.tree, window);
            return;
        }
        let desktop = self.desktop_rect();
        let avoid = self.kept_clear_of_windows();
        let mut initial_frame = None;
        let mut at = |tree: &UiTree, manager: &WindowManager, w: f32, h: f32| {
            let size = Size::new(w, h);
            let frame = if desktop.width > 0.0 && single {
                place_beside_file_names(tree, manager, &self.apps, size, &avoid)
            } else if desktop.width > 0.0 {
                manager.place_frame(tree, size, &avoid)
            } else {
                let existing: Vec<Rect> = manager
                    .windows()
                    .into_iter()
                    .filter(|&id| !manager.is_minimized(id))
                    .filter_map(|id| match tree.get::<InnerWindow>(id)?.placement() {
                        WindowPlacement::Frame(r) => Some(r),
                        _ => None,
                    })
                    .collect();
                let frame = WindowManager::place_window(
                    size,
                    Size::new(1280.0, 690.0),
                    &existing,
                    &avoid,
                    self.apps.len(),
                );
                initial_frame = Some(frame);
                frame
            };
            Some(frame)
        };
        let tree = &mut self.tree;
        let (window, state) = match app {
            "Finder" => {
                let frame = at(tree, &self.manager, 520.0, 300.0);
                let window = self.manager.open(tree, "Finder", frame);
                let body = tree.insert(
                    Some(window),
                    Container::new(Style {
                        flex_grow: 1.0,
                        align_items: AlignItems::STRETCH,
                        ..row(0.0)
                    }),
                );
                let sidebar = tree.insert(
                    Some(body),
                    OutlineView::new(sidebar_items(false))
                        .sidebar()
                        .selection_mode(SelectionMode::Single)
                        .width(FINDER_SIDEBAR_WIDTH)
                        .fill_height(),
                );
                tree.set_accessible_label(sidebar, "Sidebar");
                // Item 0 is the "Favorites" group; the folders follow.
                tree.update::<OutlineView, _>(sidebar, |o, cx| {
                    o.select_item(cx, Some(START_FOLDER + 1));
                });
                let content = tree.insert(
                    Some(body),
                    Container::new(Style {
                        align_items: AlignItems::END,
                        min_size: LayoutSize {
                            width: length(0.0),
                            height: length(0.0),
                        },
                        ..column(6.0, 6.0)
                    }),
                );
                let toolbar = tree.insert(
                    Some(content),
                    Container::new(Style {
                        justify_content: JustifyContent::END,
                        size: LayoutSize {
                            width: percent(1.0),
                            height: auto(),
                        },
                        flex_shrink: 0.0,
                        flex_wrap: FlexWrap::Wrap,
                        gap: LayoutSize::length(6.0),
                        ..row(6.0)
                    }),
                );
                let open = tree.insert(Some(toolbar), Button::new("Open"));
                let search = tree.insert(
                    Some(toolbar),
                    SearchField::new("Search this folder", FINDER_SEARCH_WIDTH),
                );
                tree.set_accessible_label(search, "Search files");
                tree.set_inline_style(search, FinderFit::default().search_style());
                let frame = tree.insert(
                    Some(content),
                    Container::new(Style {
                        flex_direction: FlexDirection::Column,
                        position: Position::Relative,
                        size: LayoutSize {
                            width: percent(1.0),
                            height: auto(),
                        },
                        ..grow()
                    }),
                );
                let table = tree.insert(
                    Some(frame),
                    file_table(
                        vec![
                            TableColumn::new("Name", 170.0).hideable(false).flex(1.0),
                            TableColumn::new("Kind", 110.0),
                            TableColumn::new("Size", 70.0),
                            // Shown from the header's menu (right-click a title).
                            TableColumn::new("Date Modified", 110.0).hidden(true),
                        ],
                        START_FOLDER,
                    ),
                );
                tree.set_accessible_label(table, "Files");
                let empty = empty_state(tree, frame, 34.0);
                let how_to_open = tree.insert(
                    Some(content),
                    Container::new(Style {
                        size: LayoutSize {
                            width: percent(1.0),
                            height: auto(),
                        },
                        flex_shrink: 0.0,
                        ..Default::default()
                    }),
                );
                tree.insert(
                    Some(how_to_open),
                    Label::new("Double-click a file, or press Return, to open it.")
                        .font_size(12.0)
                        .color(Role::Muted)
                        .wrap(true),
                );
                (
                    window,
                    App::Finder {
                        sidebar,
                        open,
                        search,
                        table,
                        empty,
                        how_to_open,
                        folder: START_FOLDER,
                        fit: FinderFit::default(),
                    },
                )
            }
            "Notes" => {
                self.notes_opened += 1;
                let title = match self.notes_opened {
                    1 => "Notes".to_owned(),
                    n => format!("Notes {n}"),
                };
                let frame = at(tree, &self.manager, 470.0, 300.0);
                let window = self.manager.open(tree, &title, frame);
                let body = tree.insert(Some(window), Container::new(column(8.0, 8.0)));
                // In reading order, which is also the Tab order: the search and the
                // buttons, then the list, then the note.
                let toolbar = tree.insert(
                    Some(body),
                    Container::new(Style {
                        flex_shrink: 0.0,
                        ..row(6.0)
                    }),
                );
                let search = tree.insert(Some(toolbar), SearchField::new("Search", 140.0));
                tree.set_accessible_label(search, "Search notes");
                tree.insert(
                    Some(toolbar),
                    Container::new(Style {
                        flex_grow: 1.0,
                        ..Default::default()
                    }),
                );
                let new = tree.insert(Some(toolbar), Button::new("New"));
                let delete = tree.insert(Some(toolbar), Button::new("Delete"));
                let main = tree.insert(
                    Some(body),
                    Container::new(Style {
                        align_items: AlignItems::STRETCH,
                        ..Style {
                            gap: row(8.0).gap,
                            ..grow()
                        }
                    }),
                );
                let side = tree.insert(
                    Some(main),
                    Container::new(Style {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::STRETCH,
                        position: Position::Relative,
                        flex_shrink: 0.0,
                        size: LayoutSize {
                            width: length(140.0),
                            height: auto(),
                        },
                        ..Default::default()
                    }),
                );
                let list = tree.insert(
                    Some(side),
                    OutlineView::new(
                        self.notes
                            .iter()
                            .map(|t| OutlineItem::new(note_title(t)))
                            .collect(),
                    )
                    .selection_mode(SelectionMode::Single)
                    .row_height(26.0)
                    .width(140.0)
                    .fill_height(),
                );
                tree.set_accessible_label(list, "Notes");
                let empty = empty_state(tree, side, 10.0);
                // A long note scrolls; a short one still fills the space.
                let scroll = tree.insert(Some(main), ScrollView::new(scrolling()));
                let editor = tree.insert(
                    Some(scroll),
                    Container::new(Style {
                        align_items: AlignItems::STRETCH,
                        flex_shrink: 0.0,
                        size: LayoutSize {
                            width: percent(1.0),
                            height: auto(),
                        },
                        min_size: LayoutSize {
                            width: length(0.0),
                            height: percent(1.0),
                        },
                        ..Default::default()
                    }),
                );
                let area = tree.insert(Some(editor), TextArea::new("Write a note…").min_lines(6));
                tree.set_accessible_label(area, "Note");
                let mut notes = NotesWindow {
                    list,
                    area,
                    search,
                    new,
                    delete,
                    empty,
                    shown: Vec::new(),
                    current: Some(0),
                };
                notes.refresh(tree, &self.notes);
                (window, App::Notes(notes))
            }
            "Calculator" => {
                let frame = at(tree, &self.manager, 230.0, 300.0);
                let window = self.manager.open(tree, "Calculator", frame);
                let body = tree.insert(Some(window), Container::new(column(8.0, 10.0)));
                let screen = tree.insert(
                    Some(body),
                    Container::new(Style {
                        justify_content: JustifyContent::END,
                        align_items: AlignItems::CENTER,
                        flex_shrink: 0.0,
                        min_size: LayoutSize {
                            width: length(0.0),
                            height: length(48.0),
                        },
                        padding: LayoutRect::length(8.0),
                        ..row(0.0)
                    })
                    .background(Role::SurfaceAlt)
                    .radius(6.0),
                );
                let display = tree.insert(Some(screen), Label::new("0").font_size(DISPLAY_FONT));
                let grid = tree.insert(
                    Some(body),
                    Container::new(Style {
                        display: Display::Grid,
                        grid_template_columns: vec![
                            GridTemplateComponent::Single(minmax(
                                length(0.0),
                                fr(1.0)
                            ));
                            4
                        ],
                        grid_template_rows: vec![
                            GridTemplateComponent::Single(minmax(
                                length(0.0),
                                fr(1.0)
                            ));
                            5
                        ],
                        align_items: AlignItems::STRETCH,
                        justify_items: AlignItems::STRETCH,
                        gap: LayoutSize {
                            width: length(6.0),
                            height: length(6.0),
                        },
                        ..grow()
                    }),
                );
                let keys = KEYS
                    .iter()
                    .map(|key| {
                        let button = Button::new(*key).default_button(*key == "=");
                        tree.insert(Some(grid), button)
                    })
                    .collect();
                (
                    window,
                    App::Calculator {
                        display,
                        keys,
                        calc: Calculator::default(),
                    },
                )
            }
            _ => {
                let frame = at(tree, &self.manager, 360.0, 420.0);
                let window = self.manager.open(tree, "Settings", frame);
                // Every choice stays reachable in a window made smaller than its content.
                let scroll = tree.insert(Some(window), ScrollView::new(scrolling()));
                let body = tree.insert(
                    Some(scroll),
                    Container::new(Style {
                        size: LayoutSize {
                            width: percent(1.0),
                            height: auto(),
                        },
                        flex_grow: 0.0,
                        flex_shrink: 0.0,
                        ..column(6.0, 8.0)
                    }),
                );
                let appearance_row = tree.insert(
                    Some(body),
                    Container::new(Style {
                        justify_content: JustifyContent::SPACE_BETWEEN,
                        ..row(8.0)
                    }),
                );
                tree.insert(Some(appearance_row), Label::new("Appearance").weight(600));
                let appearance = tree.insert(
                    Some(appearance_row),
                    SegmentedControl::new(["Light", "Dark"], SegmentMode::SelectOne)
                        .control_size(ControlSize::Small),
                );
                tree.set_accessible_label(appearance, "Appearance");

                tree.insert(Some(body), Separator::horizontal());

                let accent_section = tree.insert(
                    Some(body),
                    Container::new(Style {
                        flex_direction: FlexDirection::Column,
                        gap: LayoutSize {
                            width: length(0.0),
                            height: length(4.0),
                        },
                        ..Default::default()
                    }),
                );
                tree.insert(Some(accent_section), Label::new("Accent color").weight(600));
                let colors = tree.insert(
                    Some(accent_section),
                    Container::new(Style {
                        display: Display::Grid,
                        grid_template_columns: vec![
                            GridTemplateComponent::Single(minmax(
                                length(0.0),
                                fr(1.0)
                            ));
                            3
                        ],
                        gap: LayoutSize {
                            width: length(4.0),
                            height: length(4.0),
                        },
                        ..Default::default()
                    }),
                );
                let own_accent = {
                    let t = tree.theme();
                    Theme::new(t.design, t.appearance).accent
                };
                let mut accents = Vec::with_capacity(ACCENTS.len() + 1);
                let mut default_swatch = None;
                for (index, (name, color)) in std::iter::once(("Default", own_accent))
                    .chain(ACCENTS.iter().map(|&(name, hex)| (name, Color::hex(hex))))
                    .enumerate()
                {
                    let swatch_button = tree.insert(
                        Some(colors),
                        Pressable::new(Style {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::CENTER,
                            gap: LayoutSize {
                                width: length(6.0),
                                height: length(0.0),
                            },
                            padding: LayoutRect {
                                left: length(6.0),
                                right: length(6.0),
                                top: length(4.0),
                                bottom: length(4.0),
                            },
                            ..Default::default()
                        })
                        .label(format!("Accent color: {name}"))
                        .tooltip(name),
                    );
                    let dot = tree.insert(
                        Some(swatch_button),
                        Container::new(Style {
                            size: LayoutSize {
                                width: length(13.0),
                                height: length(13.0),
                            },
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .background(color)
                        .border(1.0, Role::Outline)
                        .radius(6.5),
                    );
                    if index == 0 {
                        default_swatch = Some(dot);
                    }
                    tree.insert(Some(swatch_button), Label::new(name).font_size(12.5));
                    accents.push(swatch_button);
                }

                tree.insert(Some(body), Separator::horizontal());

                let style_section = tree.insert(
                    Some(body),
                    Container::new(Style {
                        flex_direction: FlexDirection::Column,
                        gap: LayoutSize {
                            width: length(0.0),
                            height: length(4.0),
                        },
                        ..Default::default()
                    }),
                );
                tree.insert(Some(style_section), Label::new("Style").weight(600));
                let designs = tree.insert(
                    Some(style_section),
                    RadioGroup::new(Design::ALL.map(Design::name)).control_size(ControlSize::Small),
                );
                tree.set_accessible_label(designs, "Style");

                tree.insert(Some(body), Separator::horizontal());

                let [contrast, motion] = ["Increase contrast", "Reduce motion"].map(|label| {
                    tree.insert(
                        Some(body),
                        Checkbox::new(label).control_size(ControlSize::Small),
                    )
                });
                (
                    window,
                    App::Settings {
                        designs,
                        appearance,
                        accents,
                        default_swatch: default_swatch.expect("Default accent exists"),
                        contrast,
                        motion,
                    },
                )
            }
        };
        // The first window of each app keeps its frame between runs (with --view-state),
        // and the Finder and Notes also keep their column widths and sidebar. Later
        // windows of the same app open where the manager puts them.
        let name = format!("minios.{app}");
        let taken = self
            .apps
            .iter()
            .any(|&(w, _)| self.tree.autosave_name(w) == Some(name.as_str()));
        if !taken {
            self.tree.set_autosave_name(window, name.as_str());
            match &state {
                App::Finder { sidebar, table, .. } => {
                    self.tree
                        .set_autosave_name(*sidebar, format!("{name}.sidebar"));
                    self.tree.set_autosave_name(*table, format!("{name}.files"));
                }
                App::Notes(notes) => {
                    self.tree
                        .set_autosave_name(notes.list, format!("{name}.list"));
                }
                _ => {}
            }
        }
        if let Some(frame) = initial_frame {
            self.pending_placement.push((window, frame));
        }
        self.apps.push((window, state));
        self.sync_settings();
        self.update_status();
    }

    fn open_file(&mut self, table: WidgetId, file: &File) {
        let &(name, kind, size, _) = file;
        match opens(name, kind) {
            Opens::App(app) => self.open_app(app),
            Opens::Text(text) => self.open_text(text),
            Opens::Picture(picture) => {
                self.open_picture(picture, name, format!("{kind} · {size}"));
            }
            Opens::Nothing => {
                self.tree.set_focus(Some(table));
                let alert = Alert::new(format!("No app here opens “{name}”"))
                    .informative_text(
                        "Mini OS opens applications, folders, plain text and pictures. Try \
                         todo.txt or Screenshot 1.png on the Desktop.",
                    )
                    .button("OK")
                    .cancel_button(0);
                self.about = Some(alert.open(&mut self.tree));
            }
        }
    }

    fn open_text(&mut self, text: &str) {
        let title = note_title(text);
        let row = (self.notes.iter())
            .position(|note| note_title(note) == title)
            .unwrap_or_else(|| {
                self.notes.push(text.to_owned());
                self.notes.len() - 1
            });
        self.open_app("Notes");
        let window = self.manager.active().expect("Notes is in front");
        self.show_note(window, row);
    }

    fn open_picture(&mut self, picture: Picture, file_name: &str, kind_and_size: String) {
        let shown = self.apps.iter().find_map(|(window, app)| match app {
            App::Viewer { picture: shown } if *shown == picture => Some(*window),
            _ => None,
        });
        if let Some(window) = shown {
            self.manager.activate(&mut self.tree, window);
            return;
        }
        let avoid = self.kept_clear_of_windows();
        let frame = if self.pictures_opened.contains(&picture) {
            self.manager.place_frame(&self.tree, VIEWER_SIZE, &avoid)
        } else {
            self.pictures_opened.push(picture);
            place_beside_file_names(&self.tree, &self.manager, &self.apps, VIEWER_SIZE, &avoid)
        };
        let window = self.manager.open(&mut self.tree, file_name, Some(frame));
        insert_viewer(&mut self.tree, window, picture, file_name, kind_and_size);
        self.apps.push((window, App::Viewer { picture }));
        self.update_status();
    }

    fn kept_clear_of_windows(&self) -> Vec<Rect> {
        self.notifications
            .desktop_rect(self.desktop_rect())
            .into_iter()
            .collect()
    }

    /// The desktop's rectangle in window coordinates.
    fn desktop_rect(&self) -> Rect {
        self.tree
            .window_rect(self.manager.desktop())
            .unwrap_or_default()
    }

    fn sync_badge(&mut self) {
        let unread = self.notifications.unread();
        if unread != self.unread_shown {
            self.unread_shown = unread;
            self.tree.update::<Badge, _>(self.badge, |b, cx| {
                b.set_count(cx, u32::try_from(unread).unwrap_or(u32::MAX));
            });
        }
    }

    fn notify(&mut self, text: &mut TextStore, app: &str, title: &str, body: &str) {
        self.notifications
            .post(&mut self.tree, Some(text), app, title, body);
        self.place_toasts();
    }

    fn app_color(apps: &[(WidgetId, App)], window: WidgetId) -> Color {
        let app = apps.iter().find(|(w, _)| *w == window);
        color_of(app.map_or("", |(_, a)| a.name()))
    }

    fn chrome_state(&self) -> Chrome {
        Chrome {
            active: self.manager.active().is_some(),
            open: self.apps.len(),
            minimized: (self.apps.iter())
                .filter(|(w, _)| self.manager.is_minimized(*w))
                .count(),
        }
    }

    /// The menus, the dock's count and the shelf of minimized windows follow the
    /// windows.
    fn sync_chrome(&mut self) {
        let chrome = self.chrome_state();
        if self.chrome == Some(chrome) {
            return;
        }
        self.chrome = Some(chrome);
        self.menus = menus(chrome, self.tree.shortcut_glyphs(), self.meter.bench());
        let menus = self.menus.clone();
        self.tree
            .update::<MenuBar, _>(self.menu_bar, |m, cx| m.set_menus(cx, menus));
        let shelf = if chrome.minimized == 0 {
            "Minimized windows appear here"
        } else {
            "Minimized:"
        };
        self.tree
            .update::<Desktop, _>(self.manager.desktop(), |d, cx| {
                d.set_dock_label(cx, Some(shelf.into()));
            });
        self.update_status();
    }

    fn update_status(&mut self) {
        let chrome = self.chrome_state();
        let mut text = match chrome.open {
            1 => "1 window open".to_owned(),
            n => format!("{n} windows open"),
        };
        if chrome.minimized > 0 {
            text.push_str(&format!(" · {} minimized", chrome.minimized));
        }
        self.tree
            .update::<Label, _>(self.status, |l, cx| l.set_text(cx, text));
        for (i, app) in APPS.iter().enumerate() {
            let open = self.apps.iter().filter(|(_, a)| a.name() == *app).count();
            let fill = (open > 0).then(|| Role::Text.into());
            self.tree
                .update::<Container, _>(self.running[i], |c, cx| c.set_background(cx, fill));
            // Said, not only shown.
            let label = match open {
                0 => (*app).to_owned(),
                1 => format!("{app}, 1 window open"),
                n => format!("{app}, {n} windows open"),
            };
            self.tree.set_accessible_label(self.launcher[i], label);
        }
    }

    /// Each Settings control shows the current theme choice.
    fn sync_settings(&mut self) {
        let theme = self.tree.theme().clone();
        let own = Theme::new(theme.design, theme.appearance).accent;
        let design_index = Design::ALL
            .iter()
            .position(|&d| d == theme.design)
            .unwrap_or(0);
        let appearance_index = usize::from(theme.appearance == Appearance::Dark);
        for (_, app) in &self.apps {
            let App::Settings {
                designs,
                appearance,
                accents,
                default_swatch,
                contrast,
                motion,
            } = app
            else {
                continue;
            };
            self.tree
                .update::<RadioGroup, _>(*designs, |r, cx| r.set_selected(cx, design_index));
            self.tree
                .update::<SegmentedControl, _>(*appearance, |s, cx| {
                    s.set_selected(cx, &[appearance_index]);
                });
            self.tree.update::<Container, _>(*default_swatch, |c, cx| {
                c.set_background(cx, Some(own.into()));
            });
            for (checkbox, on) in [
                (*contrast, theme.increased_contrast),
                (*motion, self.tree.reduces_motion()),
            ] {
                let state = if on { CheckState::On } else { CheckState::Off };
                self.tree
                    .update::<Checkbox, _>(checkbox, |c, cx| c.set_state(cx, state));
            }
            let colors =
                std::iter::once(own).chain(ACCENTS.iter().map(|&(_, hex)| Color::hex(hex)));
            for (&swatch, accent) in accents.iter().zip(colors) {
                let selected = accent == theme.accent;
                self.tree
                    .update::<Pressable, _>(swatch, |p, cx| p.set_selected(cx, selected));
            }
        }
    }

    fn about(&mut self) {
        if self.about.is_none() {
            let alert = Alert::new("Mini OS")
                .informative_text(
                    "A desktop inside a window, drawn by noa-gpui: inner windows, a menu bar, \
                     a dock and four small apps.",
                )
                .button("OK");
            self.about = Some(alert.open(&mut self.tree));
        }
    }

    fn menu_chosen(&mut self, menu: usize, item: usize, text: &mut TextStore) {
        let Some(label) = self
            .menus
            .get(menu)
            .and_then(|m| menu_item(&m.items, item))
            .map(|i| i.label().to_owned())
        else {
            return;
        };
        if self.menus[menu].title == "Demos" {
            self.demo_switch = DemoScene::ALL
                .into_iter()
                .find(|demo| demo.name() == label && *demo != DemoScene::MiniOs);
            return;
        }
        let active = self.manager.active();
        match label.as_str() {
            "About This Mini OS" => self.about(),
            "Settings…" => self.open_app("Settings"),
            "Notification Center" => {
                let desktop = self.desktop_rect();
                self.notifications.toggle(&mut self.tree, text, desktop);
            }
            "Send Test Notification" => {
                self.test_notifications_sent += 1;
                let n = self.test_notifications_sent;
                let body = format!("This is test notification number {n}.");
                self.notify(text, "Mini OS", "Test Notification", &body);
            }
            "Switch Windows…" => {
                let apps = &self.apps;
                self.switcher.open(
                    &mut self.tree,
                    &self.manager,
                    |w| Self::app_color(apps, w),
                    noa_gpui_core::Modifiers::default(),
                    false,
                );
            }
            "Minimize" => {
                if let Some(window) = active {
                    self.manager.minimize(&mut self.tree, window);
                }
            }
            "Zoom" => {
                if let Some(window) = active {
                    self.manager.zoom(&mut self.tree, window);
                    self.fit_a_window_back_from_zoom(window);
                }
            }
            "Close" => {
                if let Some(window) = active {
                    self.manager.close(&mut self.tree, text, window);
                    self.closed(window);
                }
            }
            "Minimize All" => {
                while let Some(window) = self.manager.active() {
                    self.manager.minimize(&mut self.tree, window);
                }
            }
            "Focus Menu Bar" => self.focus_menu_bar(),
            "Focus Dock" => self.focus_dock(),
            "Focus Next Area" => self.focus_next_area(),
            "New Finder Window" => self.launch("Finder"),
            "New Notes Window" => self.launch("Notes"),
            app => self.open_app(app),
        }
        self.sync_chrome();
    }

    fn closed(&mut self, window: WidgetId) {
        self.apps.retain(|(w, _)| *w != window);
        self.update_status();
    }

    fn focus_menu_bar(&mut self) {
        self.tree.set_focus(Some(self.menu_bar));
    }

    fn focus_dock(&mut self) {
        self.tree.set_focus(self.launcher.first().copied());
    }

    /// Back into the front window. Returns whether there is one.
    fn focus_window(&mut self) -> bool {
        let Some(window) = self.manager.active() else {
            return false;
        };
        self.manager.activate(&mut self.tree, window);
        true
    }

    fn in_dock(&self, id: WidgetId) -> bool {
        id == self.bell || self.launcher.contains(&id)
    }

    fn in_header(&self, id: WidgetId) -> bool {
        self.tree.ancestors(id).any(|a| a == self.header.bar)
    }

    /// The menu bar, then the dock, then the front window, and around again.
    fn focus_next_area(&mut self) {
        let focused = self.tree.focused();
        if focused == Some(self.menu_bar) {
            self.focus_dock();
        } else if focused.is_some_and(|f| self.in_dock(f)) {
            if !self.focus_window() {
                self.focus_menu_bar();
            }
        } else {
            self.focus_menu_bar();
        }
    }

    fn something_up_front_takes_every_key(&self) -> bool {
        let menu_open = (self.tree.focused()).is_some_and(|f| self.tree.get::<Menu>(f).is_some());
        self.about.is_some() || menu_open || self.notifications.is_open()
    }

    /// Keys the screen takes before the tree: moving between the menu bar, the dock and
    /// the front window, and typing into the Calculator. Returns whether `event` was
    /// taken.
    /// While the About alert, an open menu or the notification panel is up, every key
    /// goes to it.
    fn keyboard(&mut self, event: &Event) -> bool {
        if self.open_the_selected_file_on_return(event) {
            return true;
        }
        if self.something_up_front_takes_every_key() {
            return false;
        }
        if let Event::KeyDown { key, modifiers } = event {
            let (key, modifiers) = (*key, *modifiers);
            if FOCUS_MENU_BAR.matches(key, modifiers) {
                self.focus_menu_bar();
                return true;
            }
            if FOCUS_DOCK.matches(key, modifiers) {
                self.focus_dock();
                return true;
            }
            if NEXT_AREA.matches(key, modifiers) {
                self.focus_next_area();
                return true;
            }
            if Shortcut::key(Key::Escape).matches(key, modifiers) {
                let outside = (self.tree.focused())
                    .is_some_and(|f| f == self.menu_bar || self.in_dock(f) || self.in_header(f));
                if outside && self.focus_window() {
                    return true;
                }
            }
        }
        self.calculator_keys(event)
    }

    fn open_the_selected_file_on_return(&mut self, event: &Event) -> bool {
        if !matches!(
            event,
            Event::KeyDown {
                key: Key::Enter,
                ..
            }
        ) {
            return false;
        }
        let focused = self.tree.focused();
        let Some((table, folder)) = self.apps.iter().find_map(|(_, app)| match app {
            App::Finder { table, folder, .. } if Some(*table) == focused => Some((*table, *folder)),
            _ => None,
        }) else {
            return false;
        };
        if let Some(row) = selected_row_to_open(&self.tree, table) {
            self.open_file(table, &FOLDERS[folder].1[row]);
        }
        true
    }

    /// Digits, operators, Return (=), Backspace (⌫) and Escape (C) work the Calculator
    /// while its window is in front and has the focus.
    fn calculator_keys(&mut self, event: &Event) -> bool {
        let Some(active) = self.manager.active() else {
            return false;
        };
        let inside =
            (self.tree.focused()).is_none_or(|f| self.tree.ancestors(f).any(|a| a == active));
        if !inside {
            return false;
        }
        let Some(App::Calculator { display, calc, .. }) = self
            .apps
            .iter_mut()
            .find_map(|(w, a)| (*w == active).then_some(a))
        else {
            return false;
        };
        let keys: Vec<&str> = match event {
            Event::Text(typed) => {
                match typed
                    .chars()
                    .map(calculator_char)
                    .collect::<Option<Vec<_>>>()
                {
                    Some(keys) => keys,
                    None => return false,
                }
            }
            Event::KeyDown { key, modifiers }
                if !(modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.meta) =>
            {
                match key {
                    Key::Enter => vec!["="],
                    Key::Backspace => vec!["⌫"],
                    Key::Escape => vec!["C"],
                    _ => return false,
                }
            }
            _ => return false,
        };
        for key in keys {
            calc.press(key);
        }
        show_calculator(&mut self.tree, *display, calc);
        true
    }

    fn app_message(&mut self, message: &Message, text: &mut TextStore) {
        let source = message.source;
        let clicked = message.downcast_ref::<ButtonClicked>().is_some();
        let Some(index) = self.apps.iter().position(|(_, a)| a.owns(source)) else {
            return;
        };
        let window = self.apps[index].0;
        let tree = &mut self.tree;
        match &mut self.apps[index].1 {
            App::Finder {
                open,
                search,
                table,
                folder,
                ..
            } => {
                let (table, folder) = (*table, *folder);
                if source == *search
                    && let Some(TextChanged(query)) = message.downcast_ref()
                {
                    tree.update::<TableView, _>(table, |t, cx| t.set_filter_text(cx, query));
                }
                let row = if clicked && source == *open {
                    selected_row_to_open(tree, table)
                } else {
                    let files = tree.get::<TableView>(table);
                    message
                        .downcast_ref()
                        .map(|&RowActivated(row)| row)
                        .filter(|&row| files.is_some_and(|t| t.is_selected(row)))
                };
                self.sync_finders(text);
                if let Some(row) = row {
                    self.open_file(table, &FOLDERS[folder].1[row]);
                }
            }
            App::Notes(notes) => {
                let notes = notes.clone();
                if source == notes.area
                    && let Some(TextChanged(text)) = message.downcast_ref()
                {
                    self.note_edited(index, text);
                } else if source == notes.list
                    && message.downcast_ref::<RowSelectionChanged>().is_some()
                {
                    let row = tree
                        .get::<OutlineView>(notes.list)
                        .and_then(|o| o.selected_items().first().copied())
                        .and_then(|pos| notes.shown.get(pos).copied());
                    if row.is_some() {
                        self.notes_window(index, |w, tree, all| w.show(tree, all, row));
                    } else if notes.current.is_some() {
                        self.notes_window(index, |w, tree, all| w.show(tree, all, w.current));
                    }
                } else if source == notes.search && message.downcast_ref::<TextChanged>().is_some()
                {
                    self.notes_window(index, |w, tree, all| w.refresh(tree, all));
                } else if clicked && source == notes.new {
                    self.notes.push(String::new());
                    let row = self.notes.len() - 1;
                    self.tree
                        .update::<SearchField, _>(notes.search, |f, cx| f.set_text(cx, ""));
                    self.notes_window(index, |w, _, _| w.current = Some(row));
                    self.sync_notes(NotesSync::Rows);
                    self.tree.set_focus(Some(notes.area));
                } else if clicked && source == notes.delete {
                    self.delete_note(window, &notes);
                }
            }
            App::Calculator {
                display,
                keys,
                calc,
            } if clicked => {
                if let Some(key) = keys.iter().position(|&k| k == source) {
                    calc.press(KEYS[key]);
                    show_calculator(tree, *display, calc);
                }
            }
            App::Settings {
                designs,
                appearance,
                accents,
                contrast,
                motion,
                ..
            } => {
                let theme = tree.theme().clone();
                let mut changed = false;
                if source == *designs
                    && let Some(&SelectionChanged(index)) = message.downcast_ref()
                    && let Some(&design) = Design::ALL.get(index)
                {
                    tree.set_theme(theme.with_design(design));
                    changed = true;
                } else if source == *appearance
                    && let Some(&SelectionChanged(index)) = message.downcast_ref()
                {
                    let mode = [Appearance::Light, Appearance::Dark][index.min(1)];
                    tree.set_theme(theme.with_appearance(mode));
                    changed = true;
                } else if clicked && let Some(accent) = accents.iter().position(|&b| b == source) {
                    let color = match accent.checked_sub(1) {
                        Some(i) => Color::hex(ACCENTS[i].1),
                        None => Theme::new(theme.design, theme.appearance).accent,
                    };
                    tree.set_theme(theme.with_accent(color));
                    changed = true;
                } else if let Some(&CheckboxChanged(state)) = message.downcast_ref() {
                    let on = state == CheckState::On;
                    if source == *contrast {
                        tree.set_theme(theme.with_increased_contrast(on));
                    } else if source == *motion {
                        tree.set_reduce_motion(on);
                    }
                    changed = true;
                }
                if changed {
                    self.sync_settings();
                }
            }
            _ => {}
        }
    }

    /// Runs `f` on the Notes window at `index` in [`MiniOs::apps`].
    fn notes_window(
        &mut self,
        index: usize,
        f: impl FnOnce(&mut NotesWindow, &mut UiTree, &[String]),
    ) {
        if let Some((_, App::Notes(window))) = self.apps.get_mut(index) {
            f(window, &mut self.tree, &self.notes);
        }
    }

    /// Every Notes window shows the notes as they are now.
    fn sync_notes(&mut self, sync: NotesSync) {
        for (_, app) in &mut self.apps {
            let App::Notes(window) = app else { continue };
            match sync {
                NotesSync::Rows => window.refresh(&mut self.tree, &self.notes),
                NotesSync::Titles | NotesSync::Text => {
                    if sync == NotesSync::Titles {
                        // The rows stay where the search put them, as when the search
                        // was typed.
                        let updates: Vec<(usize, String)> = window
                            .shown
                            .iter()
                            .enumerate()
                            .map(|(pos, &r)| (pos, note_title(&self.notes[r])))
                            .collect();
                        self.tree.update::<OutlineView, _>(window.list, |o, cx| {
                            for (pos, title) in updates {
                                o.set_title(cx, pos, title);
                            }
                        });
                    }
                    window.show(&mut self.tree, &self.notes, window.current);
                }
            }
        }
    }

    /// Typing with no note shown starts a new note, so nothing typed is lost.
    fn note_edited(&mut self, index: usize, text: &str) {
        let Some((_, App::Notes(window))) = self.apps.get_mut(index) else {
            return;
        };
        let (row, started) = match window.current {
            Some(row) => (row, false),
            None if text.is_empty() => return,
            None => {
                self.notes.push(String::new());
                let row = self.notes.len() - 1;
                window.current = Some(row);
                self.tree
                    .update::<SearchField, _>(window.search, |f, cx| f.set_text(cx, ""));
                (row, true)
            }
        };
        let retitled = note_title(&self.notes[row]) != note_title(text);
        self.notes[row] = text.to_owned();
        self.sync_notes(if started {
            NotesSync::Rows
        } else if retitled {
            NotesSync::Titles
        } else {
            NotesSync::Text
        });
    }

    /// Deletes the note `window` shows and offers to put it back.
    fn delete_note(&mut self, window: WidgetId, notes: &NotesWindow) {
        let Some(row) = notes.current else { return };
        // The next note shown takes its place, or the one before it.
        let next = notes.shown.iter().position(|&r| r == row).and_then(|pos| {
            notes
                .shown
                .get(pos + 1)
                .or_else(|| pos.checked_sub(1).and_then(|p| notes.shown.get(p)))
                .copied()
        });
        let text = self.notes.remove(row);
        for (id, app) in &mut self.apps {
            let App::Notes(other) = app else { continue };
            let current = if *id == window { next } else { other.current };
            other.current = match current {
                Some(r) if r == row => None,
                Some(r) if r > row => Some(r - 1),
                current => current,
            };
        }
        self.sync_notes(NotesSync::Rows);
        self.dismiss_undo();
        let toast = Toast::new(format!("Deleted “{}”", note_title(&text)))
            .action("Undo")
            .show_at(&mut self.tree, WindowCorner::BottomRight);
        self.deleted = Some(Deleted {
            toast,
            row,
            text,
            window,
        });
        self.place_toasts();
    }

    fn dismiss_undo(&mut self) {
        if let Some(deleted) = self.deleted.take() {
            self.tree
                .update::<Toast, _>(deleted.toast, |t, cx| t.dismiss(cx));
        }
    }

    /// Puts the deleted note back where it was, shown in the window it was deleted from,
    /// or with that window closed in the front Notes window (Notes opens if none is).
    fn undo_delete(&mut self) {
        let Some(deleted) = self.deleted.take() else {
            return;
        };
        let row = deleted.row.min(self.notes.len());
        self.notes.insert(row, deleted.text);
        for (_, app) in &mut self.apps {
            if let App::Notes(other) = app {
                other.current = other.current.map(|r| if r >= row { r + 1 } else { r });
            }
        }
        let is_notes = |apps: &[(WidgetId, App)], window| {
            apps.iter()
                .any(|(w, a)| *w == window && matches!(a, App::Notes(_)))
        };
        if !is_notes(&self.apps, deleted.window) {
            self.open_app("Notes");
        }
        let shown_in = if is_notes(&self.apps, deleted.window) {
            deleted.window
        } else {
            self.manager.active().expect("Notes is in front")
        };
        self.show_note(shown_in, row);
    }

    fn show_note(&mut self, shown_in: WidgetId, row: usize) {
        if let Some((_, App::Notes(window))) = self.apps.iter_mut().find(|(w, _)| *w == shown_in) {
            window.current = Some(row);
            if !holds_words(&self.notes[row], &window.query(&self.tree)) {
                self.tree
                    .update::<SearchField, _>(window.search, |f, cx| f.set_text(cx, ""));
            }
        }
        self.sync_notes(NotesSync::Rows);
    }

    /// Each Finder lists the folder its sidebar has selected, keeps a folder selected,
    /// says why its table is empty, and offers to open only a file that is selected.
    fn sync_finders(&mut self, text: &mut TextStore) {
        let tree = &mut self.tree;
        for (_, app) in &mut self.apps {
            let App::Finder {
                sidebar,
                open,
                table,
                empty,
                folder,
                ..
            } = app
            else {
                continue;
            };
            let selected = tree
                .get::<OutlineView>(*sidebar)
                .and_then(|o| o.selected_items().first().copied())
                .and_then(|item| item.checked_sub(1))
                .filter(|&f| f < FOLDERS.len());
            match selected {
                Some(f) if f != *folder => {
                    *folder = f;
                    list_folder_without_the_last_click(tree, text, *table, f);
                }
                Some(_) => {}
                None => {
                    let item = *folder + 1;
                    tree.update::<OutlineView, _>(*sidebar, |o, cx| o.select_item(cx, Some(item)));
                }
            }
            let Some(view) = tree.get::<TableView>(*table) else {
                continue;
            };
            let listed = !view.displayed_rows().is_empty();
            // The message is written only when it shows (this runs every frame).
            if !listed {
                let (name, all) = (FOLDERS[*folder].0, FOLDERS[*folder].1.len());
                let message = if all == 0 {
                    format!("{name} is empty.")
                } else {
                    format!(
                        "No files in {name} match “{}”. Clear the search to see all {all}.",
                        view.filter_text().trim()
                    )
                };
                set_label(tree, *empty, message);
            }
            tree.set_hidden(*empty, listed);
            tree.set_enabled(*open, selected_row_to_open(tree, *table).is_some());
        }
    }

    fn is_compact(&self) -> bool {
        self.fitted.is_some_and(|v| v.width < COMPACT_BELOW)
    }

    fn fit_finders(&mut self) -> bool {
        let compact_screen = self.is_compact();
        let mut changed = false;
        for (window, app) in &mut self.apps {
            let App::Finder {
                sidebar,
                search,
                how_to_open,
                fit,
                ..
            } = app
            else {
                continue;
            };
            let how_to_open = *how_to_open;
            if self.tree.is_hidden(*window) {
                continue;
            }
            let Some(frame) = self.tree.layout(*window).map(|l| l.rect) else {
                continue;
            };
            let too_narrow = frame.width < FINDER_WIDTH_FOR_THE_HINT;
            changed |= self.tree.is_hidden(how_to_open) != too_narrow;
            self.tree.set_hidden(how_to_open, too_narrow);
            let new_fit = FinderFit::new(compact_screen, frame.width);
            let old_fit = std::mem::replace(fit, new_fit);
            if new_fit != old_fit {
                changed = true;
                self.tree.set_inline_style(*search, new_fit.search_style());
            }
            let as_icons = new_fit.folders_as_icons;
            if as_icons != old_fit.folders_as_icons {
                self.tree.update::<OutlineView, _>(*sidebar, |o, cx| {
                    o.set_items(cx, sidebar_items(as_icons));
                });
                let mut width = StylePatch::EMPTY;
                width.width = as_icons.then_some(Length::Px(OUTLINE_RAIL_WIDTH));
                self.tree.set_inline_style(*sidebar, width);
            }
        }
        changed
    }

    fn place_initial_windows(&mut self) -> bool {
        let pending = std::mem::take(&mut self.pending_placement);
        if pending.is_empty() {
            return false;
        }
        let desktop = self.desktop_rect();
        if desktop.width <= 0.0 {
            self.pending_placement = pending;
            return false;
        }
        let area = Size::new(desktop.width, (desktop.height - DESKTOP_DOCK).max(0.0));
        let avoid = self.kept_clear_of_windows();
        let mut placed: Vec<Rect> = self
            .manager
            .windows()
            .into_iter()
            .filter(|&w| !self.manager.is_minimized(w))
            .filter(|&w| {
                !pending.iter().any(|&(p, initial)| {
                    p == w
                        && self.tree.get::<InnerWindow>(w).map(|win| win.placement())
                            == Some(WindowPlacement::Frame(initial))
                })
            })
            .filter_map(|w| match self.tree.get::<InnerWindow>(w)?.placement() {
                WindowPlacement::Frame(r) => Some(r),
                _ => self.tree.layout(w).map(|l| l.rect),
            })
            .collect();
        let first = FirstWindows::in_area(area);
        let both_are_free = placed.is_empty() && avoid.is_empty();
        let mut moved = false;
        for (step, (window, initial)) in pending.into_iter().enumerate() {
            if self.manager.is_minimized(window) {
                continue;
            }
            let Some(WindowPlacement::Frame(current)) =
                self.tree.get::<InnerWindow>(window).map(|w| w.placement())
            else {
                continue;
            };
            if current != initial {
                continue;
            }
            let app = self.apps.iter().find(|(w, _)| *w == window).map(|(_, a)| a);
            let own_place = first.as_ref().and_then(|first| match app {
                Some(App::Finder { .. }) => Some(first.finder),
                Some(App::Notes(_)) => Some(first.notes),
                _ => None,
            });
            let frame = own_place
                .filter(|place| both_are_free && !placed.contains(place))
                .unwrap_or_else(|| {
                    let Rect { width, height, .. } = own_place.unwrap_or(initial);
                    let size = Size::new(width, height);
                    WindowManager::place_window(size, area, &placed, &avoid, step)
                });
            placed.push(frame);
            if let Some(&App::Finder { table, .. }) = app
                && frame.width >= FINDER_WIDTH_FOR_EVERY_COLUMN
            {
                self.tree.update::<TableView, _>(table, |t, cx| {
                    t.set_column_visible(cx, DATE_COLUMN, true);
                });
            }
            if frame != current {
                moved = true;
                self.tree.update::<InnerWindow, _>(window, |w, cx| {
                    w.set_placement(cx, WindowPlacement::Frame(frame));
                });
            }
        }
        moved
    }

    fn fit_header(&mut self, viewport: Size) {
        let compact = viewport.width < COMPACT_BELOW;
        self.header.set_compact(&mut self.tree, compact);
        self.tree.set_hidden(self.header.status, compact);
    }

    fn sync_dock_layout(&mut self, viewport: Size) {
        let narrow = viewport.width < NARROW;
        if self.dock.narrow == Some(narrow) {
            return;
        }
        self.dock.narrow = Some(narrow);
        let dock = self.dock;
        self.tree
            .update::<Container, _>(dock.bar, |c, cx| c.set_style(cx, dock_bar_style(narrow)));
        self.tree
            .update::<Container, _>(dock.launcher_group, |c, cx| {
                c.set_style(cx, dock_launcher_style(narrow))
            });
        self.tree
            .update::<Container, _>(dock.utility_group, |c, cx| {
                c.set_style(cx, dock_utility_style(narrow))
            });
        self.tree.update::<Container, _>(dock.status_wrap, |c, cx| {
            c.set_style(cx, dock_status_wrap_style(narrow))
        });
        self.tree.update::<Container, _>(dock.bell_slot, |c, cx| {
            c.set_style(cx, dock_bell_slot_style(narrow))
        });
        self.tree.set_hidden(dock.row_sep, !narrow);
        self.tree.set_hidden(dock.left_sep, narrow);
        self.tree.set_hidden(dock.right_sep, narrow);
    }

    fn top_of_active_window(&self, height: f32) -> Option<Rect> {
        let r = self.tree.window_rect(self.manager.active()?)?;
        Some(Rect::new(r.x, r.y, r.width, height.min(r.height)))
    }

    fn leave_first_toasts_without_a_clear_place_to_the_panel(
        &mut self,
        text: &mut TextStore,
    ) -> bool {
        let active = self.manager.active();
        let kept_clear: Vec<Rect> = (self.manager.windows().into_iter())
            .filter(|&w| Some(w) != active && !self.manager.is_minimized(w))
            .filter_map(|w| self.tree.window_rect(w))
            .chain(self.top_of_active_window(WINDOW_HEIGHT_FOR_ITS_CONTROLS_AND_ONE_LINE))
            .collect();
        let covering: Vec<WidgetId> = (self.notifications.toasts())
            .filter(|&toast| {
                let rect = self.tree.window_rect(toast);
                rect.is_some_and(|rect| kept_clear.iter().any(|kept| rect.intersects(kept)))
            })
            .collect();
        for &toast in &covering {
            self.tree.remove(toast, text);
        }
        !covering.is_empty()
    }

    /// Keeps toast stacks inside the desktop above the minimized shelf and clear of the
    /// active window's title bar, on a compact screen of its controls and first line too.
    /// Returns whether any stack moved.
    fn place_toasts(&mut self) -> bool {
        let desktop = self.desktop_rect();
        if desktop.width <= 0.0 || desktop.height <= 0.0 {
            return false;
        }
        let mut stacks: Vec<WidgetId> = Vec::new();
        for toast in self
            .notifications
            .toasts()
            .chain(self.deleted.as_ref().map(|d| d.toast))
        {
            if let Some(stack) = self.tree.parent(toast)
                && !stacks.contains(&stack)
            {
                stacks.push(stack);
            }
        }
        if stacks.is_empty() {
            return false;
        }
        let title_bar = self.top_of_active_window(WINDOW_TITLE_BAR);
        let controls_and_first_line = self
            .is_compact()
            .then(|| self.top_of_active_window(WINDOW_HEIGHT_FOR_ITS_CONTROLS_AND_ONE_LINE))
            .flatten();
        let top_limit = desktop.y + 8.0;
        let bottom_limit = (desktop.bottom() - DESKTOP_DOCK - 12.0).max(top_limit);
        let mut moved = false;
        for stack in stacks {
            let Some(rect) = self.tree.window_rect(stack) else {
                continue;
            };
            if rect.width <= 0.0 || rect.height <= 0.0 {
                continue;
            }
            let x = (desktop.right() - 16.0 - rect.width).max(desktop.x);
            let bottom_y = (bottom_limit - rect.height).max(top_limit);
            let top_y = (desktop.y + 12.0).min(bottom_y);
            let hits = |kept_clear: Rect, y: f32| {
                let cand = Rect::new(x, y, rect.width, rect.height);
                cand.intersects(&kept_clear)
            };
            let only_the_top_is_clear = [title_bar, controls_and_first_line]
                .into_iter()
                .flatten()
                .any(|kept_clear| hits(kept_clear, bottom_y) && !hits(kept_clear, top_y));
            let y = if only_the_top_is_clear {
                top_y
            } else {
                bottom_y
            };
            if (rect.x - x).abs() >= 0.5 || (rect.y - y).abs() >= 0.5 {
                self.tree
                    .set_overlay_placement(stack, Placement::At(Point::new(x, y)));
                moved = true;
            }
        }
        moved
    }

    /// Fits the windows inside the desktop after the screen changed size, so none is
    /// out of reach. Returns whether one moved.
    fn fit_windows(&mut self) -> bool {
        if self.desktop_rect().width <= 0.0 {
            return false;
        }
        self.zoomed_before_the_screen_changed.clear();
        let mut moved = false;
        for window in self.manager.windows() {
            if self.has_a_frame(window) {
                moved |= self.fit_window(window);
            } else {
                self.zoomed_before_the_screen_changed.push(window);
            }
        }
        moved
    }

    fn has_a_frame(&self, window: WidgetId) -> bool {
        let window = self.tree.get::<InnerWindow>(window);
        window.is_some_and(|w| matches!(w.placement(), WindowPlacement::Frame(_)))
    }

    fn fit_window(&mut self, window: WidgetId) -> bool {
        let Some(WindowPlacement::Frame(frame)) =
            self.tree.get::<InnerWindow>(window).map(|w| w.placement())
        else {
            return false;
        };
        let desktop = self.desktop_rect();
        let fitted = fit(
            frame,
            Size::new(desktop.width, desktop.height - DESKTOP_DOCK),
        );
        if fitted == frame {
            return false;
        }
        self.tree.update::<InnerWindow, _>(window, |w, cx| {
            w.set_placement(cx, WindowPlacement::Frame(fitted));
        });
        true
    }

    fn fit_a_window_back_from_zoom(&mut self, window: WidgetId) {
        let zoomed = &mut self.zoomed_before_the_screen_changed;
        if let Some(index) = zoomed.iter().position(|&w| w == window)
            && self.has_a_frame(window)
        {
            self.zoomed_before_the_screen_changed.swap_remove(index);
            self.fit_window(window);
        }
    }
}

fn show_calculator(tree: &mut UiTree, display: WidgetId, calc: &Calculator) {
    let text = calc.display();
    let size = if calc.error.is_some() {
        15.0
    } else {
        let characters = text.chars().count() as f32;
        DISPLAY_FONT * (CHARACTERS_AT_DISPLAY_FONT / characters).min(1.0)
    };
    tree.update::<Label, _>(display, |l, cx| {
        l.set_font(cx, None, size, 400, false);
        l.set_text(cx, text);
    });
}

impl MiniOs {
    pub fn metered(mut self, meter: Meter) -> Self {
        self.meter = meter;
        if self.meter.bench() {
            self.chrome = None;
            self.sync_chrome();
        }
        self
    }

    pub fn take_demo_switch(&mut self) -> Option<DemoScene> {
        self.demo_switch.take()
    }
}

impl Default for MiniOs {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen for MiniOs {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }

    fn handle(&mut self, message: Message, text: &mut TextStore) {
        let source = message.source;
        if let Some(&DemoChosen(demo)) = message.downcast_ref() {
            self.demo_switch = Some(demo);
            return;
        }
        if Some(source) == self.switcher.view() {
            if message.downcast_ref::<OverlayDismissed>().is_some() {
                self.switcher.dismissed(source);
            } else if message.downcast_ref::<SwitcherPicked>().is_some() {
                self.switcher
                    .choose(&mut self.tree, text, &mut self.manager);
            }
            return;
        }
        if self.deleted.as_ref().is_some_and(|d| d.toast == source) {
            if message.downcast_ref::<ToastAction>().is_some() {
                self.undo_delete();
            } else if message.downcast_ref::<ToastClosed>().is_some() {
                self.deleted = None;
            }
            return;
        }
        let desktop = self.desktop_rect();
        if self
            .notifications
            .handle(&mut self.tree, text, desktop, &message)
        {
            return;
        }
        if source == self.bell && message.downcast_ref::<ButtonClicked>().is_some() {
            self.notifications.toggle(&mut self.tree, text, desktop);
            return;
        }
        if let Some(event) = self.manager.handle(&mut self.tree, text, &message) {
            if let WindowEvent::Closed(window) = event {
                self.closed(window);
            }
            return;
        }
        if message.downcast_ref() == Some(&WindowGesture::Zoom) {
            self.fit_a_window_back_from_zoom(source);
            return;
        }
        if source == self.menu_bar
            && let Some(&MenuBarChosen { menu, item }) = message.downcast_ref()
        {
            self.menu_chosen(menu, item, text);
            return;
        }
        if Some(source) == self.about {
            // The alert was answered; it removes itself.
            self.about = None;
            return;
        }
        if message.downcast_ref::<ButtonClicked>().is_some()
            && let Some(app) = self.launcher.iter().position(|&b| b == source)
        {
            self.open_app(APPS[app]);
            return;
        }
        self.app_message(&message, text);
    }

    /// The OS appearance is the starting point; Settings changes it afterwards.
    fn set_system_appearance(&mut self, appearance: Appearance) {
        let theme = self.tree.theme().clone().with_appearance(appearance);
        self.tree.set_theme(theme);
        self.sync_settings();
    }

    fn before_frame(&mut self, _text: &mut TextStore) {
        let status = self.meter.status();
        self.tree
            .update::<Label, _>(self.header.status, |l, cx| l.set_text(cx, status));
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

    /// The app switcher sees keys before the tree: Tab would otherwise move the focus.
    fn dispatch(&mut self, event: Event, text: &mut TextStore) {
        let apps = &self.apps;
        let may_open = !self.something_up_front_takes_every_key();
        let step = if may_open || self.switcher.view().is_some() {
            self.switcher.event(
                &mut self.tree,
                text,
                &mut self.manager,
                |w| Self::app_color(apps, w),
                &event,
            )
        } else {
            SwitchStep::Pass
        };
        let released = matches!(event, Event::PointerUp { .. });
        if matches!(event, Event::PointerDown { .. }) {
            self.notifications.pointer(true);
        }
        if step == SwitchStep::Pass && !self.keyboard(&event) {
            self.tree.dispatch(event, text);
        }
        for message in self.tree.take_messages() {
            self.handle(message, text);
        }
        if released {
            self.notifications.pointer(false);
        }
        self.after_input();
    }

    fn after_input(&mut self) {
        self.sync_badge();
        self.sync_chrome();
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        let first_layout = self.fitted.is_none();
        let resized = self.fitted != Some(viewport);
        if resized {
            self.fit_header(viewport);
            self.sync_dock_layout(viewport);
        }
        // A sidebar restored from saved view state chooses the folder listed.
        self.sync_finders(text);
        let changed = self.tree.prepare(viewport, text).is_some();
        // The windows and the panel follow the desktop when the window is resized. The
        // desktop's position is known only after layout, so they are laid out after it.
        if resized {
            self.fitted = Some(viewport);
            let placed = self.place_initial_windows();
            let fitted = self.fit_windows();
            if placed || fitted {
                self.tree.prepare(viewport, text);
            }
        }
        if self.fit_finders() {
            self.tree.prepare(viewport, text);
        }
        let desktop = self.desktop_rect();
        let panel_moved = self.notifications.fit(&mut self.tree, desktop);
        if self.switcher.fit(&mut self.tree, desktop) || panel_moved {
            self.tree.prepare(viewport, text);
        }
        if self.place_toasts() {
            self.tree.prepare(viewport, text);
        }
        if first_layout
            && self.is_compact()
            && self.leave_first_toasts_without_a_clear_place_to_the_panel(text)
        {
            self.tree.prepare(viewport, text);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::center_of;
    use noa_gpui_core::widgets::InnerWindow;
    use noa_gpui_core::{Key, Modifiers, PointerButton};
    use noa_gpui_scene::Point;
    use noa_gpui_text::FontOptions;

    const VIEWPORT: Size = Size::new(1100.0, 720.0);
    const ALT: Modifiers = Modifiers {
        shift: false,
        ctrl: false,
        alt: true,
        meta: false,
        command: false,
        command_is_meta: false,
    };

    fn setup() -> (MiniOs, TextStore) {
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let mut os = MiniOs::new();
        os.prepare(VIEWPORT, &mut text);
        (os, text)
    }

    #[test]
    fn every_control_has_an_accessible_name() {
        use crate::a11y_audit::{describe, unnamed_controls};
        let (os, _text) = setup();
        let unnamed: Vec<String> = unnamed_controls(&os.tree)
            .into_iter()
            .map(|c| describe(&os.tree, c))
            .collect();
        assert!(
            unnamed.is_empty(),
            "controls without a name:\n{}",
            unnamed.join("\n")
        );
    }

    #[test]
    fn the_demos_menu_marks_the_mini_os_and_asks_for_the_demo_chosen() {
        let (mut os, mut text) = setup();
        let demos = os.menus.iter().position(|m| m.title == "Demos").unwrap();
        let items: Vec<(&str, bool)> = os.menus[demos]
            .items
            .iter()
            .map(|i| (i.label(), i.is_checked()))
            .collect();
        assert_eq!(
            items,
            [
                ("Benchmark", false),
                ("UI Catalog", false),
                ("Mini OS", true)
            ]
        );
        assert_eq!(os.take_demo_switch(), None);
        os.menu_chosen(demos, 2, &mut text);
        assert_eq!(os.take_demo_switch(), None, "the mini OS is shown already");
        os.menu_chosen(demos, 1, &mut text);
        assert_eq!(os.take_demo_switch(), Some(DemoScene::Catalog));
        assert_eq!(os.take_demo_switch(), None);
        assert_eq!(os.manager.windows().len(), 2, "no app was opened for it");

        os.prepare(Size::new(320.0, 640.0), &mut text);
        let update = os.tree.accessibility_update(1.0);
        let title = update
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Demos"))
            .and_then(|(_, node)| node.bounds())
            .expect("the menu bar lists Demos");
        assert!(title.x0 >= 0.0 && title.x1 <= 320.0, "{title:?}");
    }

    #[test]
    fn windows_and_the_finder_come_back_as_they_were_left() {
        use noa_gpui_core::ViewState;
        use noa_gpui_core::widgets::{TableView, WindowPlacement};
        let (mut os, mut text) = setup();
        let finder = os.apps[0].0;
        let start = os.tree.window_rect(finder).unwrap();
        let grab = Point::new(start.x + 200.0, start.y + 10.0);
        let to = Point::new(grab.x + 90.0, grab.y + 40.0);
        let button = PointerButton::Primary;
        send(&mut os, &mut text, Event::PointerDown { pos: grab, button });
        send(&mut os, &mut text, Event::PointerMove { pos: to });
        send(&mut os, &mut text, Event::PointerUp { pos: to, button });
        let moved = os.tree.window_rect(finder).unwrap();
        assert_eq!((moved.x, moved.y), (start.x + 90.0, start.y + 40.0));
        let App::Finder { table, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        os.tree
            .update::<TableView, _>(table, |t, cx| t.set_column_width(cx, 0, 210.0));
        let saved = ViewState::parse(&os.tree.view_state().to_text());
        assert!(saved.get("minios.Notes").is_some());

        let (mut next, mut text) = setup();
        next.tree.restore_view_state(saved);
        next.prepare(VIEWPORT, &mut text);
        let finder = next.apps[0].0;
        let WindowPlacement::Frame(frame) =
            next.tree.get::<InnerWindow>(finder).unwrap().placement()
        else {
            panic!("a framed window");
        };
        let desk = next.tree.window_rect(next.manager.desktop()).unwrap();
        assert_eq!(
            (frame.x + desk.x, frame.y + desk.y),
            (moved.x, moved.y),
            "where it was dragged"
        );
        let App::Finder { table, .. } = next.apps[0].1 else {
            panic!("the Finder opens first");
        };
        assert_eq!(
            next.tree.get::<TableView>(table).unwrap().columns()[0].width(),
            210.0
        );
        // A second Finder window has no autosave name, so it opens where the manager
        // puts it.
        next.launch("Finder");
        let second = next.apps.last().unwrap().0;
        assert_eq!(next.tree.autosave_name(second), None);
    }

    fn send(os: &mut MiniOs, text: &mut TextStore, event: Event) {
        os.dispatch(event, text);
        os.prepare(VIEWPORT, text);
    }

    fn key(os: &mut MiniOs, text: &mut TextStore, key: Key, modifiers: Modifiers) {
        send(os, text, Event::KeyDown { key, modifiers });
    }

    fn hold(os: &mut MiniOs, text: &mut TextStore, modifiers: Modifiers) {
        send(os, text, Event::ModifiersChanged(modifiers));
    }

    fn click(os: &mut MiniOs, text: &mut TextStore, id: WidgetId) {
        let pos = center_of(&os.tree, id);
        let button = PointerButton::Primary;
        send(os, text, Event::PointerDown { pos, button });
        send(os, text, Event::PointerUp { pos, button });
    }

    fn title(os: &MiniOs, window: Option<WidgetId>) -> String {
        let window = window.expect("a window");
        os.tree
            .get::<InnerWindow>(window)
            .unwrap()
            .title()
            .to_owned()
    }

    fn chosen(os: &MiniOs) -> String {
        let view = os.switcher.view().expect("switcher open");
        let view = os.tree.get::<SwitcherView>(view).unwrap();
        view.items()[view.selected()].title.clone()
    }

    #[test]
    fn option_tab_shows_the_windows_and_letting_go_switches() {
        let (mut os, mut text) = setup();
        assert_eq!(title(&os, os.manager.active()), "Notes");
        hold(&mut os, &mut text, ALT);
        key(&mut os, &mut text, Key::Tab, ALT);
        assert!(os.switcher.is_open());
        let view = os.switcher.view().unwrap();
        let titles: Vec<String> = (os.tree.get::<SwitcherView>(view).unwrap().items())
            .iter()
            .map(|i| i.title.clone())
            .collect();
        assert_eq!(titles, ["Notes", "Finder"]);
        assert_eq!(chosen(&os), "Finder");
        key(&mut os, &mut text, Key::Tab, ALT);
        assert_eq!(chosen(&os), "Notes");
        let back = Modifiers { shift: true, ..ALT };
        key(&mut os, &mut text, Key::Tab, back);
        assert_eq!(chosen(&os), "Finder");
        assert_eq!(title(&os, os.manager.active()), "Notes");

        hold(&mut os, &mut text, Modifiers::default());
        assert!(!os.switcher.is_open());
        assert!(os.tree.overlays().all(|o| Some(o) != Some(view)));
        assert_eq!(title(&os, os.manager.active()), "Finder");
    }

    #[test]
    fn escape_closes_the_switcher_without_switching() {
        let (mut os, mut text) = setup();
        hold(&mut os, &mut text, ALT);
        key(&mut os, &mut text, Key::Tab, ALT);
        key(&mut os, &mut text, Key::Escape, ALT);
        assert!(!os.switcher.is_open());
        hold(&mut os, &mut text, Modifiers::default());
        assert_eq!(title(&os, os.manager.active()), "Notes");
    }

    #[test]
    fn a_plain_tab_still_moves_the_focus() {
        let (mut os, mut text) = setup();
        key(&mut os, &mut text, Key::Tab, Modifiers::default());
        assert!(!os.switcher.is_open());
    }

    #[test]
    fn the_switcher_brings_back_minimized_windows_and_takes_clicks() {
        let (mut os, mut text) = setup();
        let finder = os.apps[0].0;
        os.manager.minimize(&mut os.tree, finder);
        os.prepare(VIEWPORT, &mut text);
        os.menu_chosen(2, 5, &mut text);
        os.prepare(VIEWPORT, &mut text);
        assert!(os.switcher.is_open());
        assert_eq!(chosen(&os), "Finder");
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        assert!(!os.manager.is_minimized(finder));
        assert_eq!(os.manager.active(), Some(finder));

        os.launch("Calculator");
        os.menu_chosen(2, 5, &mut text);
        os.prepare(VIEWPORT, &mut text);
        let view = os.switcher.view().unwrap();
        let rect = os.tree.window_rect(view).unwrap();
        // The third tile is Notes (Calculator, Finder, Notes from the front).
        let pos = Point::new(rect.x + 14.0 + 2.0 * 110.0 + 50.0, rect.y + 60.0);
        let button = PointerButton::Primary;
        send(&mut os, &mut text, Event::PointerMove { pos });
        send(&mut os, &mut text, Event::PointerDown { pos, button });
        send(&mut os, &mut text, Event::PointerUp { pos, button });
        assert!(!os.switcher.is_open());
        assert_eq!(title(&os, os.manager.active()), "Notes");
    }

    fn unread_badge(os: &MiniOs) -> Option<String> {
        os.tree.get::<Badge>(os.badge).unwrap().label()
    }

    #[test]
    fn notifications_toast_count_as_unread_and_are_read_in_the_panel() {
        let (mut os, mut text) = setup();
        // The welcome notification.
        assert_eq!(os.notifications.unread(), 1);
        assert_eq!(unread_badge(&os).as_deref(), Some("1"));
        let toast = os.notifications.toasts().next().expect("a toast");
        assert!(
            os.tree
                .get::<noa_gpui_core::widgets::Toast>(toast)
                .is_some()
        );

        os.notify(&mut text, "Notes", "Saved", "Shopping list");
        os.after_input();
        assert_eq!(unread_badge(&os).as_deref(), Some("2"));

        let bell = os.bell;
        click(&mut os, &mut text, bell);
        assert!(os.notifications.is_open());
        assert_eq!(os.notifications.unread(), 0);
        assert_eq!(unread_badge(&os), None);
        assert_eq!(os.notifications.toasts().count(), 0);
        let desktop = os.desktop_rect();
        let panel = os
            .tree
            .window_rect(os.notifications.panel().unwrap())
            .unwrap();
        assert!((panel.right() - (desktop.right() - 8.0)).abs() < 0.5);
        // Clear of the shelf of minimized windows at the desktop's bottom.
        assert!((panel.height - (desktop.height - DESKTOP_DOCK - 16.0)).abs() < 0.5);

        os.notify(&mut text, "Calculator", "Result", "42");
        os.prepare(VIEWPORT, &mut text);
        assert_eq!(os.notifications.items().len(), 3);
        assert_eq!(os.notifications.unread(), 0);
        assert_eq!(os.notifications.toasts().count(), 0);
    }

    #[test]
    fn notifications_are_removed_one_by_one_or_all_at_once() {
        let (mut os, mut text) = setup();
        os.notify(&mut text, "Notes", "Saved", "Shopping list");
        os.notify(&mut text, "Finder", "Copied", "3 files");
        let desktop = os.desktop_rect();
        os.notifications.open(&mut os.tree, &mut text, desktop);
        os.prepare(VIEWPORT, &mut text);
        assert_eq!(os.notifications.items().len(), 3);

        let remove = os.notifications.remove_button(1).unwrap();
        click(&mut os, &mut text, remove);
        let titles: Vec<&str> = (os.notifications.items().iter())
            .map(|n| n.title.as_str())
            .collect();
        assert_eq!(titles, ["Welcome", "Copied"]);

        let clear = os.notifications.clear_button().unwrap();
        click(&mut os, &mut text, clear);
        assert!(os.notifications.items().is_empty());
        assert!(os.notifications.is_open());
        assert!(!os.tree.is_enabled(clear));

        let pos = Point::new(desktop.x + 20.0, desktop.y + desktop.height - 20.0);
        let button = PointerButton::Primary;
        send(&mut os, &mut text, Event::PointerDown { pos, button });
        send(&mut os, &mut text, Event::PointerUp { pos, button });
        assert!(!os.notifications.is_open());
    }

    #[test]
    fn the_panel_follows_the_desktop_in_the_frame_that_resizes_it() {
        let (mut os, mut text) = setup();
        let bell = os.bell;
        click(&mut os, &mut text, bell);
        // One frame at the new size, as a resize of the window gives.
        os.prepare(Size::new(800.0, 500.0), &mut text);
        let desktop = os.desktop_rect();
        let panel = os
            .tree
            .window_rect(os.notifications.panel().unwrap())
            .unwrap();
        assert!((panel.right() - (desktop.right() - 8.0)).abs() < 0.5);
        // Clear of the shelf of minimized windows at the desktop's bottom.
        assert!((panel.height - (desktop.height - DESKTOP_DOCK - 16.0)).abs() < 0.5);
    }

    #[test]
    fn the_bell_closes_the_open_panel() {
        let (mut os, mut text) = setup();
        let bell = os.bell;
        click(&mut os, &mut text, bell);
        assert!(os.notifications.is_open());
        // The press dismisses the panel as a press outside it, so the click that
        // follows must not open it again.
        click(&mut os, &mut text, bell);
        assert!(!os.notifications.is_open());
        click(&mut os, &mut text, bell);
        assert!(os.notifications.is_open());
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(!os.notifications.is_open());
        os.tree.set_focus(Some(bell));
        os.prepare(VIEWPORT, &mut text);
        key(&mut os, &mut text, Key::Space, Modifiers::default());
        assert!(os.notifications.is_open());
    }

    #[test]
    fn the_switcher_sets_the_chosen_title_in_bold() {
        let (mut os, mut text) = setup();
        hold(&mut os, &mut text, ALT);
        key(&mut os, &mut text, Key::Tab, ALT);
        let view = os.switcher.view().unwrap();
        let widths = |os: &MiniOs, text: &TextStore| -> Vec<f32> {
            let view = os.tree.get::<SwitcherView>(view).unwrap();
            (0..view.items().len())
                .map(|i| text.size(view.title_layout(i).unwrap()).width)
                .collect()
        };
        let mut width = |title: &str, weight: u16| {
            let style = noa_gpui_text::TextStyle::new(12.0).weight(weight);
            let id = text.create(title, style, None);
            let width = text.size(id).width;
            text.remove(id);
            width
        };
        let (plain, bold) = (
            [width("Notes", 400), width("Finder", 400)],
            [width("Notes", 600), width("Finder", 600)],
        );
        assert!(bold[0] > plain[0]);
        // Finder is chosen first, then Notes.
        assert_eq!(widths(&os, &text), [plain[0], bold[1]]);
        key(&mut os, &mut text, Key::Tab, ALT);
        assert_eq!(widths(&os, &text), [bold[0], plain[1]]);
    }

    fn run(keys: &[&str]) -> String {
        let mut calc = Calculator::default();
        for key in keys {
            calc.press(key);
        }
        calc.display()
    }

    #[test]
    fn the_dock_marks_the_apps_with_a_window_open_and_says_so() {
        let (mut os, mut text) = setup();
        let dot_drawn = |os: &MiniOs, app: usize| {
            let dot = os.tree.window_rect(os.running[app]).unwrap();
            os.tree.display_list().commands().iter().any(|c| {
                matches!(c, noa_gpui_scene::DrawCommand::Quad { rect, .. }
                    if (rect.x - dot.x).abs() < 0.5 && (rect.y - dot.y).abs() < 0.5
                        && (rect.width - dot.width).abs() < 0.5)
            })
        };
        let label = |os: &MiniOs, app: usize| {
            os.tree
                .accessible_label(os.launcher[app])
                .unwrap_or_default()
                .to_owned()
        };
        // Finder and Notes are open at start; Calculator is not.
        assert!(dot_drawn(&os, 0) && dot_drawn(&os, 1));
        assert!(!dot_drawn(&os, 2));
        assert_eq!(label(&os, 1), "Notes, 1 window open");
        assert_eq!(label(&os, 2), "Calculator");

        let calculator = os.launcher[2];
        click(&mut os, &mut text, calculator);
        assert!(dot_drawn(&os, 2));
        assert_eq!(label(&os, 2), "Calculator, 1 window open");
        os.launch("Notes");
        assert_eq!(label(&os, 1), "Notes, 2 windows open");

        let window = os
            .apps
            .iter()
            .find(|(_, a)| a.name() == "Calculator")
            .unwrap()
            .0;
        os.closed(window);
        os.prepare(VIEWPORT, &mut text);
        assert!(!dot_drawn(&os, 2));
        assert_eq!(label(&os, 2), "Calculator");
    }

    #[test]
    fn calculator_and_settings_have_one_window_that_comes_forward() {
        let mut os = MiniOs::new();
        assert_eq!(os.apps.len(), 2, "Finder and Notes at start");
        os.launch("Calculator");
        os.launch("Settings");
        let calculator = os.apps[2].0;
        assert_eq!(os.manager.active(), Some(os.apps[3].0));
        os.launch("Calculator");
        assert_eq!(os.apps.len(), 4, "no second calculator");
        assert_eq!(os.manager.active(), Some(calculator), "it came forward");
        os.launch("Finder");
        assert_eq!(os.apps.len(), 5);
    }

    #[test]
    fn the_calculator_computes() {
        assert_eq!(run(&[]), "0");
        assert_eq!(run(&["1", "2", "+", "3", "="]), "15");
        assert_eq!(run(&["7", "×", "6", "−", "2", "="]), "40");
        assert_eq!(run(&["1", "÷", "4", "="]), "0.25");
        assert_eq!(run(&[".", "5", "+", ".", "2", "5", "="]), "0.75");
        assert_eq!(run(&["9", "±"]), "-9");
        assert_eq!(run(&["5", "0", "%"]), "0.5");
        assert_eq!(run(&["1", "2", "3", "⌫"]), "12");
        assert_eq!(run(&["1", "÷", "0", "="]), DIVIDE_BY_ZERO);
        assert_eq!(run(&["1", "÷", "0", "=", "7"]), "7");
        // The message is no operand: operators wait for a new number.
        assert_eq!(run(&["1", "÷", "0", "=", "+"]), DIVIDE_BY_ZERO);
        assert_eq!(run(&["1", "÷", "0", "=", "×", "3", "="]), "3");
        assert_eq!(run(&["1", "÷", "0", "=", "C"]), "0");
        assert_eq!(run(&["1", "÷", "0", "+", "2", "="]), "2");
        assert_eq!(run(&["8", "+", "1", "=", "C"]), "0");
        assert_eq!(run(&["2", "+", "2", "=", "5"]), "5");
        assert_eq!(run(&["1", ".", ".", "5"]), "1.5");
    }

    #[test]
    fn the_calculator_uses_the_last_operator_pressed() {
        assert_eq!(run(&["1", "+", "−", "2", "="]), "-1");
        assert_eq!(run(&["2", "+", "3", "×", "−", "1", "="]), "4");
        assert_eq!(
            run(&["5", "×", "±", "+", "1", "="]),
            "-24",
            "± is an operand"
        );
        assert_eq!(run(&["5", "+", "="]), "10", "= takes the number shown");
    }

    #[test]
    fn the_calculator_shows_no_leading_zero_and_no_sign_without_a_number() {
        assert_eq!(run(&["0", "0", "5"]), "5");
        assert_eq!(run(&["0", ".", "0", "5"]), "0.05");
        assert_eq!(run(&["0", "±"]), "0");
        assert_eq!(run(&["±", "5"]), "5");
        assert_eq!(run(&["9", "±", "⌫"]), "0");
        assert_eq!(run(&["9", "±", "⌫", "4"]), "4");
        assert_eq!(run(&["0", ".", "5", "±", "⌫", "⌫"]), "0");
        assert_eq!(run(&["0", ".", "5", "±", "⌫", "⌫", "5"]), "5");
        assert_eq!(run(&["0", "×", "3", "±", "="]), "0");
    }

    /// The window, sidebar, search field and table of the Finder window open at start.
    fn finder(os: &MiniOs) -> (WidgetId, WidgetId, WidgetId, WidgetId) {
        os.apps
            .iter()
            .find_map(|(w, a)| match a {
                App::Finder {
                    sidebar,
                    search,
                    table,
                    ..
                } => Some((*w, *sidebar, *search, *table)),
                _ => None,
            })
            .unwrap()
    }

    fn type_into(os: &mut MiniOs, text: &mut TextStore, field: WidgetId, typed: &str) {
        click(os, text, field);
        send(os, text, Event::Text(typed.into()));
    }

    /// The notes, and the note shown and the list, editor, search field, New and Delete
    /// of the first Notes window.
    fn notes(os: &MiniOs) -> (&[String], Option<usize>, [WidgetId; 5]) {
        let window = notes_window(os, 0);
        let ids = [
            window.list,
            window.area,
            window.search,
            window.new,
            window.delete,
        ];
        (&os.notes[..], window.current, ids)
    }

    /// The `n`th Notes window open.
    fn notes_window(os: &MiniOs, n: usize) -> NotesWindow {
        os.apps
            .iter()
            .filter_map(|(_, a)| match a {
                App::Notes(window) => Some(window.clone()),
                _ => None,
            })
            .nth(n)
            .unwrap()
    }

    fn note_list(os: &MiniOs) -> Vec<String> {
        let [list, ..] = notes(os).2;
        let outline = os.tree.get::<OutlineView>(list).unwrap();
        outline
            .visible_items()
            .iter()
            .map(|&id| outline.title(id).to_owned())
            .collect()
    }

    #[test]
    fn the_finder_searches_the_folder_it_shows() {
        let (mut os, mut text) = setup();
        let (window, sidebar, search, table) = finder(&os);
        os.manager.activate(&mut os.tree, window);
        os.prepare(VIEWPORT, &mut text);
        type_into(&mut os, &mut text, search, "pdf");
        let shown = |os: &MiniOs| {
            os.tree
                .get::<TableView>(table)
                .unwrap()
                .displayed_rows()
                .to_vec()
        };
        // Documents: Report.pdf and Resume.pdf.
        assert_eq!(shown(&os), [3, 4]);
        let rect = os.tree.window_rect(sidebar).unwrap();
        let desktop = Point::new(rect.x + 60.0, rect.y + 28.0 + 14.0);
        let button = PointerButton::Primary;
        send(
            &mut os,
            &mut text,
            Event::PointerDown {
                pos: desktop,
                button,
            },
        );
        send(
            &mut os,
            &mut text,
            Event::PointerUp {
                pos: desktop,
                button,
            },
        );
        assert_eq!(shown(&os), [] as [usize; 0]);
        click(&mut os, &mut text, search);
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert_eq!(shown(&os), [0, 1, 2]);
    }

    #[test]
    fn the_finder_shows_the_date_column_from_its_header_menu() {
        let (mut os, mut text) = setup();
        let (window, _, _, table) = finder(&os);
        os.manager.activate(&mut os.tree, window);
        os.prepare(VIEWPORT, &mut text);
        let visible = |os: &MiniOs| (os.tree.get::<TableView>(table).unwrap()).visible_columns();
        assert_eq!(visible(&os), [0, 1, 2], "Date Modified starts hidden");
        let rect = os.tree.window_rect(table).unwrap();
        let header = Point::new(rect.x + 40.0, rect.y + 10.0);
        let button = PointerButton::Secondary;
        send(
            &mut os,
            &mut text,
            Event::PointerDown {
                pos: header,
                button,
            },
        );
        send(
            &mut os,
            &mut text,
            Event::PointerUp {
                pos: header,
                button,
            },
        );
        // Kind, Size, Date Modified: the third.
        for _ in 0..3 {
            key(&mut os, &mut text, Key::ArrowDown, Modifiers::default());
        }
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        assert_eq!(visible(&os), [0, 1, 2, 3]);
        let cell = os
            .tree
            .get::<TableView>(table)
            .unwrap()
            .export_text(noa_gpui_core::widgets::TableText::Csv);
        assert!(
            cell.contains("Report.pdf,PDF document,2.4 MB,\"Nov 10, 2026\""),
            "{cell}"
        );
    }

    #[test]
    fn a_word_is_held_whichever_sigma_it_is_written_with() {
        for (text, query) in [("ΟΔΟΣΑ", "ΟΔΟΣ"), ("οδος", "ΟΔΟΣ"), ("ΟΔΟΣ", "οδοσ")]
        {
            assert!(holds_words(text, query), "{query} in {text}");
        }
    }

    #[test]
    fn notes_are_made_titled_by_their_first_line_searched_and_deleted() {
        let (mut os, mut text) = setup();
        assert_eq!(note_list(&os), ["Welcome", "Groceries", "Ideas"]);
        assert_eq!(notes(&os).1, Some(0));
        let [list, area, search, new, delete] = notes(&os).2;

        click(&mut os, &mut text, new);
        assert_eq!(notes(&os).1, Some(3));
        assert_eq!(os.tree.focused(), Some(area));
        assert_eq!(
            note_list(&os),
            ["Welcome", "Groceries", "Ideas", "New Note"]
        );
        send(
            &mut os,
            &mut text,
            Event::Text("Trip\nPack the tent".into()),
        );
        assert_eq!(note_list(&os)[3], "Trip");
        assert_eq!(notes(&os).0[3], "Trip\nPack the tent");
        let selected = |os: &MiniOs| {
            let outline = os.tree.get::<OutlineView>(list).unwrap();
            let shown = &notes_window(os, 0).shown;
            outline
                .selected_items()
                .into_iter()
                .map(|pos| shown[pos])
                .collect::<Vec<_>>()
        };
        assert_eq!(
            selected(&os),
            [3],
            "the selection stays on the retitled note"
        );

        type_into(&mut os, &mut text, search, "coffee");
        assert_eq!(note_list(&os), ["Groceries"]);
        assert_eq!(notes(&os).1, Some(1));
        let shown = os.tree.get::<TextArea>(area).unwrap().text().to_owned();
        assert!(shown.contains("Coffee beans"), "{shown}");

        click(&mut os, &mut text, search);
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert_eq!(note_list(&os).len(), 4);
        click(&mut os, &mut text, delete);
        assert_eq!(note_list(&os), ["Welcome", "Ideas", "Trip"]);
        assert_eq!(notes(&os).1, Some(1));
        assert_eq!(note_title(&notes(&os).0[1]), "Ideas");
        for _ in 0..3 {
            click(&mut os, &mut text, delete);
        }
        assert!(notes(&os).0.is_empty());
        assert_eq!(notes(&os).1, None);
        assert!(!os.tree.is_enabled(delete), "nothing to delete");
        click(&mut os, &mut text, delete);
        assert_eq!(os.tree.get::<TextArea>(area).unwrap().text(), "");
        let empty = notes_window(&os, 0).empty;
        assert!(!os.tree.is_hidden(empty));
        assert!(empty_text(&os, empty).starts_with("No notes yet."));
    }

    /// The text of an empty-state message.
    fn empty_text(os: &MiniOs, holder: WidgetId) -> String {
        let label = os.tree.children(holder)[0];
        os.tree.get::<Label>(label).unwrap().text().to_owned()
    }

    /// Clicks the action button of `toast` (Undo, Show).
    fn click_toast_action(os: &mut MiniOs, text: &mut TextStore, toast: WidgetId) {
        let rect = os.tree.window_rect(toast).unwrap();
        // Left of the × (20 wide, 10 in from the right) and the 6 between them.
        let pos = Point::new(rect.right() - 46.0, rect.y + rect.height / 2.0);
        let button = PointerButton::Primary;
        send(os, text, Event::PointerMove { pos });
        send(os, text, Event::PointerDown { pos, button });
        send(os, text, Event::PointerUp { pos, button });
    }

    #[test]
    fn a_deleted_note_comes_back_with_undo() {
        let (mut os, mut text) = setup();
        let [_, area, _, _, delete] = notes(&os).2;
        click(&mut os, &mut text, delete);
        assert_eq!(note_list(&os), ["Groceries", "Ideas"]);
        let toast = os.deleted.as_ref().expect("an undo toast").toast;
        let message = os.tree.get::<Toast>(toast).unwrap().message().to_owned();
        assert_eq!(message, "Deleted “Welcome”");

        click_toast_action(&mut os, &mut text, toast);
        assert!(os.deleted.is_none());
        assert_eq!(note_list(&os), ["Welcome", "Groceries", "Ideas"]);
        assert_eq!(notes(&os).1, Some(0), "shown again where it was deleted");
        let shown = os.tree.get::<TextArea>(area).unwrap().text().to_owned();
        assert!(shown.starts_with("Welcome\n"), "{shown}");

        // A second delete replaces the first one's undo.
        click(&mut os, &mut text, delete);
        let first = os.deleted.as_ref().unwrap().toast;
        click(&mut os, &mut text, delete);
        let second = os.deleted.as_ref().unwrap();
        assert_ne!(second.toast, first);
        assert_eq!(note_title(&second.text), "Groceries");
        assert!(os.tree.get::<Toast>(first).unwrap().is_closing());
    }

    #[test]
    fn undo_shows_the_restored_note_past_a_search_or_a_closed_window() {
        let (mut os, mut text) = setup();
        let [_, area, search, _, delete] = notes(&os).2;
        let search_text = |os: &MiniOs| {
            os.tree
                .get::<SearchField>(search)
                .unwrap()
                .text()
                .to_owned()
        };
        type_into(&mut os, &mut text, search, "Welcome");
        click(&mut os, &mut text, delete);
        click(&mut os, &mut text, search);
        for _ in "Welcome".chars() {
            key(&mut os, &mut text, Key::Backspace, Modifiers::default());
        }
        type_into(&mut os, &mut text, search, "Groceries");
        assert_eq!(note_list(&os), ["Groceries"]);
        let toast = os.deleted.as_ref().unwrap().toast;
        click_toast_action(&mut os, &mut text, toast);
        assert_eq!(notes(&os).1, Some(0), "the restored note is shown");
        assert_eq!(search_text(&os), "", "the search that hid it is cleared");
        assert!(note_list(&os).contains(&"Welcome".to_owned()));
        let shown = os.tree.get::<TextArea>(area).unwrap().text().to_owned();
        assert!(shown.starts_with("Welcome\n"), "{shown}");

        // Deleted in a window closed since: another Notes window shows it.
        let first = os.apps.iter().find(|(_, a)| a.name() == "Notes").unwrap().0;
        os.launch("Notes");
        os.prepare(VIEWPORT, &mut text);
        os.manager.activate(&mut os.tree, first);
        click(&mut os, &mut text, delete);
        os.manager.close(&mut os.tree, &mut text, first);
        os.closed(first);
        os.prepare(VIEWPORT, &mut text);
        let toast = os.deleted.as_ref().unwrap().toast;
        click_toast_action(&mut os, &mut text, toast);
        assert_eq!(notes_window(&os, 0).current, Some(0));

        // With no Notes window left, Notes opens again to show it.
        let second = os.apps.iter().find(|(_, a)| a.name() == "Notes").unwrap().0;
        os.manager.activate(&mut os.tree, second);
        let delete = notes_window(&os, 0).delete;
        click(&mut os, &mut text, delete);
        os.manager.close(&mut os.tree, &mut text, second);
        os.closed(second);
        os.prepare(VIEWPORT, &mut text);
        assert!(os.apps.iter().all(|(_, a)| a.name() != "Notes"));
        let toast = os.deleted.as_ref().unwrap().toast;
        click_toast_action(&mut os, &mut text, toast);
        let reopened = notes_window(&os, 0);
        assert_eq!(reopened.current, Some(0));
        let shown = os
            .tree
            .get::<TextArea>(reopened.area)
            .unwrap()
            .text()
            .to_owned();
        assert!(shown.starts_with("Welcome\n"), "{shown}");
    }

    #[test]
    fn typing_with_no_note_shown_starts_one_instead_of_losing_the_text() {
        let (mut os, mut text) = setup();
        let [_, area, search, _, delete] = notes(&os).2;
        type_into(&mut os, &mut text, search, "zzz");
        assert_eq!(note_list(&os), [] as [&str; 0]);
        assert_eq!(notes(&os).1, None);
        assert!(!os.tree.is_enabled(delete));
        let empty = notes_window(&os, 0).empty;
        assert!(!os.tree.is_hidden(empty));
        assert_eq!(
            empty_text(&os, empty),
            "No notes match “zzz”. Clear the search, or press New."
        );

        type_into(&mut os, &mut text, area, "important text");
        assert_eq!(notes(&os).0.len(), 4);
        assert_eq!(notes(&os).0[3], "important text");
        assert_eq!(notes(&os).1, Some(3));
        let field = os
            .tree
            .get::<SearchField>(search)
            .unwrap()
            .text()
            .to_owned();
        assert_eq!(field, "", "the search is cleared to show the new note");
        assert_eq!(note_list(&os)[3], "important text");
        assert!(os.tree.is_enabled(delete));
        assert!(os.tree.is_hidden(empty));
        send(&mut os, &mut text, Event::Text(" kept".into()));
        assert_eq!(notes(&os).0[3], "important text kept");
        assert_eq!(notes(&os).0.len(), 4, "typed into the same note");
    }

    #[test]
    fn the_dock_brings_back_the_open_window_and_notes_windows_share_the_notes() {
        let (mut os, mut text) = setup();
        let first = os.apps[1].0;
        let notes_button = os.launcher[1];
        let finder = os.apps[0].0;
        os.manager.activate(&mut os.tree, finder);
        click(&mut os, &mut text, notes_button);
        assert_eq!(os.apps.len(), 2, "no second Notes window");
        assert_eq!(os.manager.active(), Some(first));
        os.manager.minimize(&mut os.tree, first);
        os.after_input();
        os.prepare(VIEWPORT, &mut text);
        click(&mut os, &mut text, notes_button);
        assert!(!os.manager.is_minimized(first), "restored");
        assert_eq!(os.apps.len(), 2);

        // A second window comes only from the Apps menu.
        os.menu_chosen(1, 6, &mut text);
        os.prepare(VIEWPORT, &mut text);
        assert_eq!(os.apps.len(), 3);
        let second = os.apps[2].0;
        assert_eq!(title(&os, Some(second)), "Notes 2");
        let other = notes_window(&os, 1);
        assert_eq!(other.current, Some(0));
        type_into(&mut os, &mut text, other.area, "Hello ");
        assert!(os.notes[0].contains("Hello "));
        let area = notes_window(&os, 0).area;
        assert_eq!(os.tree.get::<TextArea>(area).unwrap().text(), os.notes[0]);

        let new = other.new;
        click(&mut os, &mut text, new);
        assert_eq!(os.notes.len(), 4);
        assert_eq!(note_list(&os).len(), 4, "the first window lists it too");
        assert_eq!(notes_window(&os, 0).current, Some(0));
    }

    /// The Style, Appearance and Accent choices currently shown in Settings.
    fn chosen_settings(os: &MiniOs) -> Vec<String> {
        let App::Settings {
            designs,
            appearance,
            accents,
            ..
        } = &os
            .apps
            .iter()
            .find(|(_, a)| a.name() == "Settings")
            .unwrap()
            .1
        else {
            unreachable!()
        };
        let design = Design::ALL[os.tree.get::<RadioGroup>(*designs).unwrap().selected()].name();
        let mode = if os
            .tree
            .get::<SegmentedControl>(*appearance)
            .unwrap()
            .selected()[1]
        {
            "Dark"
        } else {
            "Light"
        };
        let mut chosen = vec![design.to_owned(), mode.to_owned()];
        for (i, &swatch) in accents.iter().enumerate() {
            if os.tree.get::<Pressable>(swatch).unwrap().is_selected() {
                let name = if i == 0 { "Default" } else { ACCENTS[i - 1].0 };
                chosen.push(name.to_owned());
            }
        }
        chosen
    }

    #[test]
    fn settings_show_the_current_choices() {
        use crate::a11y_audit::{describe, unnamed_controls};
        let (mut os, mut text) = setup();
        os.set_system_appearance(Appearance::Light);
        os.launch("Settings");
        os.prepare(VIEWPORT, &mut text);
        let unnamed: Vec<String> = unnamed_controls(&os.tree)
            .into_iter()
            .map(|c| describe(&os.tree, c))
            .collect();
        assert!(
            unnamed.is_empty(),
            "Settings controls without a name:\n{}",
            unnamed.join("\n")
        );
        let design = os.tree.theme().design.name().to_owned();
        assert_eq!(chosen_settings(&os), [design.as_str(), "Light", "Default"]);
        let App::Settings {
            designs,
            appearance,
            accents,
            ..
        } = &os.apps.last().unwrap().1
        else {
            panic!("Settings opened last");
        };
        let (designs, appearance, green) = (*designs, *appearance, accents[5]);
        let click_point = |os: &mut MiniOs, text: &mut TextStore, pos: Point| {
            let button = PointerButton::Primary;
            send(os, text, Event::PointerDown { pos, button });
            send(os, text, Event::PointerUp { pos, button });
        };
        // Clicking the Appearance segments switches between Dark and Light.
        let app_rect = os.tree.window_rect(appearance).unwrap();
        let light_pos = Point::new(
            app_rect.x + app_rect.width * 0.25,
            app_rect.y + app_rect.height * 0.5,
        );
        let dark_pos = Point::new(
            app_rect.x + app_rect.width * 0.75,
            app_rect.y + app_rect.height * 0.5,
        );
        click_point(&mut os, &mut text, dark_pos);
        assert_eq!(os.tree.theme().appearance, Appearance::Dark);
        assert_eq!(chosen_settings(&os), [design.as_str(), "Dark", "Default"]);
        click_point(&mut os, &mut text, light_pos);
        assert_eq!(os.tree.theme().appearance, Appearance::Light);
        assert_eq!(chosen_settings(&os), [design.as_str(), "Light", "Default"]);
        // Keyboard toggles Appearance from Light to Dark.
        os.tree.set_focus(Some(appearance));
        key(&mut os, &mut text, Key::ArrowRight, Modifiers::default());
        key(&mut os, &mut text, Key::Space, Modifiers::default());
        assert_eq!(os.tree.theme().appearance, Appearance::Dark);
        // Clicking the Green accent swatch selects it.
        click(&mut os, &mut text, green);
        assert_eq!(os.tree.theme().accent, Color::hex(ACCENTS[4].1));
        // Clicking a named Style row (Aero, distinct from every platform's default) selects it.
        let style_rect = os.tree.window_rect(designs).unwrap();
        let row_h = style_rect.height / Design::ALL.len() as f32;
        let aero_index = Design::ALL
            .iter()
            .position(|&d| d == Design::Aero)
            .expect("Aero in Design::ALL");
        let aero_pos = Point::new(
            style_rect.x + 24.0,
            style_rect.y + (aero_index as f32 + 0.5) * row_h,
        );
        click_point(&mut os, &mut text, aero_pos);
        assert_eq!(os.tree.theme().design, Design::Aero);
        assert_eq!(chosen_settings(&os), [Design::Aero.name(), "Dark", "Green"]);
        // Keyboard ArrowDown advances to the next exact design in the RadioGroup.
        os.tree.set_focus(Some(designs));
        key(&mut os, &mut text, Key::ArrowDown, Modifiers::default());
        let next_design = Design::ALL[aero_index + 1];
        assert_eq!(os.tree.theme().design, next_design);
        assert_eq!(chosen_settings(&os), [next_design.name(), "Dark", "Green"]);
        // External appearance change stays in sync.
        os.set_system_appearance(Appearance::Light);
        assert_eq!(chosen_settings(&os), [next_design.name(), "Light", "Green"]);
        // Every choice is in reach without scrolling: the last style lies inside the window.
        let window = os.apps.last().unwrap().0;
        let frame = os.tree.window_rect(window).unwrap();
        let last_style = os.tree.window_rect(designs).unwrap();
        assert!(
            last_style.bottom() <= frame.bottom(),
            "{last_style:?} in {frame:?}"
        );
    }

    /// Ctrl as a key of its own, as a Mac sends it (Cmd is the command key there).
    const CTRL: Modifiers = Modifiers {
        shift: false,
        ctrl: true,
        alt: false,
        meta: false,
        command: false,
        command_is_meta: true,
    };

    fn focus_in(os: &MiniOs, window: WidgetId) -> bool {
        os.tree
            .focused()
            .is_some_and(|f| os.tree.ancestors(f).any(|a| a == window))
    }

    #[test]
    fn the_keyboard_reaches_the_menu_bar_and_the_dock_and_comes_back() {
        let (mut os, mut text) = setup();
        let notes = os.manager.active().unwrap();
        key(&mut os, &mut text, Key::F2, CTRL);
        assert_eq!(os.tree.focused(), Some(os.menu_bar));
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(focus_in(&os, notes), "back to the front window");

        key(&mut os, &mut text, Key::F3, CTRL);
        assert_eq!(os.tree.focused(), Some(os.launcher[0]));
        key(&mut os, &mut text, Key::Tab, Modifiers::default());
        assert_eq!(os.tree.focused(), Some(os.launcher[1]), "along the dock");
        key(&mut os, &mut text, Key::Space, Modifiers::default());
        assert_eq!(os.apps.len(), 2, "Notes was open already");
        assert!(focus_in(&os, notes));

        key(&mut os, &mut text, Key::F6, Modifiers::default());
        assert_eq!(os.tree.focused(), Some(os.menu_bar));
        key(&mut os, &mut text, Key::F6, Modifiers::default());
        assert_eq!(os.tree.focused(), Some(os.launcher[0]));
        key(&mut os, &mut text, Key::F6, Modifiers::default());
        assert!(focus_in(&os, notes));

        // The menu bar opens from the keyboard, and the Window menu shows the keys.
        key(&mut os, &mut text, Key::F2, CTRL);
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        let bar = os.tree.get::<MenuBar>(os.menu_bar).unwrap();
        assert_eq!(bar.open_menu(), Some(0));
        let glyphs = os.tree.shortcut_glyphs();
        let window = &bar.menus()[2].items;
        let hint = |label: &str| {
            let item = window.iter().find(|i| i.label() == label).unwrap();
            item.shortcut_hint().map(str::to_owned)
        };
        assert_eq!(hint("Focus Menu Bar"), Some(FOCUS_MENU_BAR.label(glyphs)));
        assert_eq!(hint("Focus Dock"), Some(FOCUS_DOCK.label(glyphs)));
        assert_eq!(hint("Focus Next Area"), Some(NEXT_AREA.label(glyphs)));
        assert!(hint("Switch Windows…").is_some());
        assert_eq!(hint("Minimize"), Some(Shortcut::command('m').label(glyphs)));
    }

    #[test]
    fn the_focus_keys_need_their_exact_modifiers_and_wait_while_something_is_up_front() {
        let (mut os, mut text) = setup();
        let notes = os.manager.active().unwrap();
        let start = os.tree.focused();
        // Cmd+Ctrl+F2 on a Mac, Shift+F6 and Alt+F6 are other keys.
        let cmd_ctrl = Modifiers {
            meta: true,
            command: true,
            ..CTRL
        };
        key(&mut os, &mut text, Key::F2, cmd_ctrl);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        key(&mut os, &mut text, Key::F6, shift);
        key(&mut os, &mut text, Key::F6, ALT);
        assert_eq!(os.tree.focused(), start);
        // Elsewhere Ctrl is the command key and arrives as both.
        let ctrl_elsewhere = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::elsewhere()
        };
        key(&mut os, &mut text, Key::F2, ctrl_elsewhere);
        assert_eq!(os.tree.focused(), Some(os.menu_bar));
        key(&mut os, &mut text, Key::Escape, shift);
        assert_eq!(os.tree.focused(), Some(os.menu_bar), "Shift+Escape stays");
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(focus_in(&os, notes));

        // The About alert keeps the focus.
        os.about();
        os.prepare(VIEWPORT, &mut text);
        let about = os.about.unwrap();
        let in_about = |os: &MiniOs| focus_in(os, about);
        assert!(in_about(&os));
        for (k, m) in [
            (Key::F2, CTRL),
            (Key::F3, CTRL),
            (Key::F6, Modifiers::default()),
        ] {
            key(&mut os, &mut text, k, m);
            assert!(in_about(&os), "{k:?} left the alert");
        }
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        assert!(os.about.is_none());
        os.tree.animate(5.0, &mut text);
        os.prepare(VIEWPORT, &mut text);

        // An open menu stays open and keeps the focus.
        key(&mut os, &mut text, Key::F2, CTRL);
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        let open = |os: &MiniOs| os.tree.get::<MenuBar>(os.menu_bar).unwrap().open_menu();
        assert_eq!(open(&os), Some(0));
        for (k, m) in [(Key::F3, CTRL), (Key::F6, Modifiers::default())] {
            key(&mut os, &mut text, k, m);
            assert_eq!(open(&os), Some(0), "{k:?} stranded the menu");
            assert!(!os.tree.focused().is_some_and(|f| os.in_dock(f)));
        }
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert_eq!(open(&os), None);

        // So does the notification panel.
        let desktop = os.desktop_rect();
        os.notifications.open(&mut os.tree, &mut text, desktop);
        os.prepare(VIEWPORT, &mut text);
        let before = os.tree.focused();
        for (k, m) in [
            (Key::F2, CTRL),
            (Key::F3, CTRL),
            (Key::F6, Modifiers::default()),
        ] {
            key(&mut os, &mut text, k, m);
            assert_eq!(os.tree.focused(), before, "{k:?} moved the focus");
            assert!(os.notifications.is_open());
        }
    }

    #[test]
    fn the_window_menu_and_the_dock_follow_the_windows() {
        let (mut os, mut text) = setup();
        let enabled = |os: &MiniOs, label: &str| {
            let bar = os.tree.get::<MenuBar>(os.menu_bar).unwrap();
            (bar.menus()[2].items.iter())
                .find(|i| i.label() == label)
                .unwrap()
                .is_enabled()
        };
        let status = |os: &MiniOs| {
            let label = os.tree.get::<Label>(os.status).unwrap();
            label.text().to_owned()
        };
        let shelf = |os: &MiniOs| {
            let desktop = os.tree.get::<Desktop>(os.manager.desktop()).unwrap();
            desktop.dock_label().unwrap_or_default().to_owned()
        };
        assert!(enabled(&os, "Minimize") && enabled(&os, "Close"));
        assert_eq!(status(&os), "2 windows open");
        assert_eq!(shelf(&os), "Minimized windows appear here");

        os.menu_chosen(2, 4, &mut text);
        os.prepare(VIEWPORT, &mut text);
        for label in ["Minimize", "Zoom", "Close", "Minimize All"] {
            assert!(!enabled(&os, label), "{label} has no window to act on");
        }
        assert!(enabled(&os, "Switch Windows…"));
        assert_eq!(status(&os), "2 windows open · 2 minimized");
        assert_eq!(shelf(&os), "Minimized:");

        os.menu_chosen(1, 0, &mut text);
        assert!(enabled(&os, "Minimize"));
        assert_eq!(status(&os), "2 windows open · 1 minimized");
    }

    #[test]
    fn the_calculator_takes_typed_keys() {
        let (mut os, mut text) = setup();
        os.launch("Calculator");
        os.prepare(VIEWPORT, &mut text);
        let App::Calculator { display, .. } = os.apps.last().unwrap().1 else {
            panic!("the Calculator opened last");
        };
        let shown = |os: &MiniOs| os.tree.get::<Label>(display).unwrap().text().to_owned();
        send(&mut os, &mut text, Event::Text("12+3".into()));
        assert_eq!(shown(&os), "3");
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        assert_eq!(shown(&os), "15");
        send(&mut os, &mut text, Event::Text("*2-1=".into()));
        assert_eq!(shown(&os), "29");
        key(&mut os, &mut text, Key::Backspace, Modifiers::default());
        assert_eq!(shown(&os), "2");
        send(&mut os, &mut text, Event::Text("/0=".into()));
        assert_eq!(shown(&os), DIVIDE_BY_ZERO);
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert_eq!(shown(&os), "0");
        // Not while another window is in front.
        let finder = os.apps[0].0;
        os.manager.activate(&mut os.tree, finder);
        send(&mut os, &mut text, Event::Text("7".into()));
        assert_eq!(shown(&os), "0");
    }

    #[test]
    fn the_calculators_display_holds_every_number_whole() {
        let (mut os, mut text) = setup();
        os.launch("Calculator");
        os.prepare(VIEWPORT, &mut text);
        let App::Calculator { display, .. } = os.apps.last().unwrap().1 else {
            panic!("the Calculator opened last");
        };
        let screen = os.tree.parent(display).unwrap();
        for (typed, shown) in [
            ("C0.123456789", "0.123456789"),
            ("C123456789012345678901234567890", "123456789012345"),
            ("C999999999999999*1000=", "9.99999999999999e17"),
            ("C1234567890.5/7=", "176366841.5"),
            ("C1/3=", "0.3333333333"),
            ("C0-123456789012/7=", "-17636684144.5714"),
        ] {
            send(&mut os, &mut text, Event::Text(typed.into()));
            let label = os.tree.get::<Label>(display).unwrap().text();
            assert_eq!(label, shown, "{typed}");
            let number = os.tree.window_rect(display).unwrap();
            let screen = os.tree.window_rect(screen).unwrap();
            assert!(
                number.x >= screen.x && number.right() <= screen.right(),
                "{shown}: {number:?} in {screen:?}"
            );
        }
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        send(
            &mut os,
            &mut text,
            Event::Text("999999999999999*10=".into()),
        );
        key(&mut os, &mut text, Key::Backspace, Modifiers::default());
        assert_eq!(os.tree.get::<Label>(display).unwrap().text(), "0");
    }

    #[test]
    fn the_finder_shows_its_folder_and_says_when_nothing_matches() {
        let (mut os, mut text) = setup();
        let (window, sidebar, search, table) = finder(&os);
        let selected =
            |os: &MiniOs| (os.tree.get::<OutlineView>(sidebar).unwrap()).selected_items();
        assert_eq!(selected(&os), [START_FOLDER + 1], "Documents is shown");
        let App::Finder { empty, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        assert!(os.tree.is_hidden(empty));
        os.manager.activate(&mut os.tree, window);
        os.prepare(VIEWPORT, &mut text);
        type_into(&mut os, &mut text, search, "zzz");
        assert!(
            os.tree
                .get::<TableView>(table)
                .unwrap()
                .displayed_rows()
                .is_empty()
        );
        assert!(!os.tree.is_hidden(empty));
        assert_eq!(
            empty_text(&os, empty),
            "No files in Documents match “zzz”. Clear the search to see all 5."
        );
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(os.tree.is_hidden(empty));

        // The table fills the window, which keeps a margin below it.
        let frame = os.tree.window_rect(window).unwrap();
        let files = os.tree.window_rect(table).unwrap();
        assert!(
            files.bottom() <= frame.bottom() - 4.0,
            "{files:?} in {frame:?}"
        );
        os.manager.zoom(&mut os.tree, window);
        os.prepare(VIEWPORT, &mut text);
        let zoomed = os.tree.window_rect(table).unwrap();
        assert!(zoomed.width > files.width + 200.0 && zoomed.height > files.height + 200.0);
    }

    #[test]
    fn a_narrow_screen_keeps_the_dock_and_the_windows_in_reach() {
        let (mut os, mut text) = setup();
        let narrow = Size::new(360.0, 700.0);
        os.prepare(narrow, &mut text);
        for &button in os.launcher.iter().chain([&os.bell]) {
            let rect = os.tree.window_rect(button).unwrap();
            assert!(rect.x >= 0.0 && rect.right() <= narrow.width, "{rect:?}");
        }
        assert!(
            !os.tree.is_hidden(os.status),
            "status stays visible on the second dock row at narrow widths"
        );
        let status = os.tree.window_rect(os.status).unwrap();
        assert!(
            status.x >= 0.0 && status.right() <= narrow.width,
            "{status:?}"
        );
        let desktop = os.desktop_rect();
        for (window, _) in &os.apps {
            let rect = os.tree.window_rect(*window).unwrap();
            assert!(
                rect.x >= desktop.x && rect.right() <= desktop.right(),
                "{rect:?}"
            );
            assert!(rect.bottom() <= desktop.bottom() - DESKTOP_DOCK, "{rect:?}");
        }
        os.prepare(VIEWPORT, &mut text);
        assert!(!os.tree.is_hidden(os.status));
    }

    #[test]
    fn at_most_three_notification_toasts_show_and_the_rest_wait_unread() {
        let (mut os, mut text) = setup();
        for n in 0..4 {
            os.notify(&mut text, "Mini OS", "Test", &format!("number {n}"));
        }
        assert_eq!(os.notifications.toasts().count(), 3);
        assert_eq!(os.notifications.unread(), 5);
        let toast = os.notifications.toasts().last().unwrap();
        let message = os.tree.get::<Toast>(toast).unwrap().message().to_owned();
        assert_eq!(message, "Test\nnumber 3", "the title above the body");
    }

    fn overlap_area(a: Rect, b: Rect) -> f32 {
        let x = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0);
        let y = (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
        x * y
    }

    #[test]
    fn finder_and_notes_start_without_overlapping_at_1280x800() {
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let mut os = MiniOs::new();
        os.prepare(Size::new(1280.0, 800.0), &mut text);
        let finder = os.tree.window_rect(os.apps[0].0).unwrap();
        let notes = os.tree.window_rect(os.apps[1].0).unwrap();
        assert_eq!(
            overlap_area(finder, notes),
            0.0,
            "Finder {finder:?} and Notes {notes:?} should not overlap"
        );
    }

    #[test]
    fn new_windows_avoid_open_windows_and_the_notification_panel_and_cascade_when_full() {
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let viewport = Size::new(1280.0, 800.0);
        let mut os = MiniOs::new();
        os.prepare(viewport, &mut text);
        os.launch("Settings");
        os.prepare(viewport, &mut text);
        os.launch("Calculator");
        os.prepare(viewport, &mut text);
        let settings = os.tree.window_rect(os.apps[2].0).unwrap();
        let calc = os.tree.window_rect(os.apps[3].0).unwrap();
        assert_eq!(
            overlap_area(settings, calc),
            0.0,
            "Calculator {calc:?} should not cover Settings {settings:?}"
        );

        let desktop = os.desktop_rect();
        os.notifications.open(&mut os.tree, &mut text, desktop);
        os.prepare(viewport, &mut text);
        let panel = os
            .tree
            .window_rect(os.notifications.panel().unwrap())
            .unwrap();
        os.launch("Finder");
        os.prepare(viewport, &mut text);
        let second_finder = os.tree.window_rect(os.apps.last().unwrap().0).unwrap();
        assert_eq!(
            overlap_area(second_finder, panel),
            0.0,
            "new window {second_finder:?} should stay clear of panel {panel:?}"
        );

        // When a window fills the desktop, new windows cascade diagonally by one step.
        os.notifications.close(&mut os.tree, &mut text);
        os.manager.zoom(&mut os.tree, os.apps[0].0);
        os.prepare(viewport, &mut text);
        os.launch("Notes");
        os.prepare(viewport, &mut text);
        let first = os.tree.window_rect(os.apps.last().unwrap().0).unwrap();
        os.launch("Notes");
        os.prepare(viewport, &mut text);
        let second = os.tree.window_rect(os.apps.last().unwrap().0).unwrap();
        assert_eq!(
            (second.x - first.x, second.y - first.y),
            (28.0, 28.0),
            "cascading windows should step diagonally: {first:?} -> {second:?}"
        );
        assert!(
            second.x >= desktop.x
                && second.right() <= desktop.right()
                && second.y >= desktop.y
                && second.bottom() <= desktop.bottom() - DESKTOP_DOCK,
            "cascaded window {second:?} stays inside desktop {desktop:?}"
        );
    }

    const WIDE_DESKTOPS: [Size; 3] = [LAPTOP, Size::new(1440.0, 900.0), Size::new(1920.0, 1080.0)];
    const OPENED_BY_A_VISITOR: [&str; 3] = ["Settings", "Calculator", "Viewer"];

    fn open_at(os: &mut MiniOs, text: &mut TextStore, viewport: Size, app: &str) -> Rect {
        if app == "Viewer" {
            let picture = Picture::OverlappingWindows;
            os.open_picture(picture, "Screenshot 1.png", String::new());
        } else {
            os.open_app(app);
        }
        os.prepare(viewport, text);
        frame_on_desktop(os, os.apps.last().unwrap().0)
    }

    fn frame_on_desktop(os: &MiniOs, window: WidgetId) -> Rect {
        let desktop = os.desktop_rect();
        let frame = os.tree.window_rect(window).unwrap();
        frame.translate(-desktop.x, -desktop.y)
    }

    fn assert_whole_on_the_desktop(os: &MiniOs, frame: Rect, case: &str) {
        let desktop = os.desktop_rect();
        assert!(
            frame.x >= 0.0
                && frame.y >= 0.0
                && frame.right() <= desktop.width
                && frame.bottom() <= desktop.height - DESKTOP_DOCK,
            "{case}: {frame:?}"
        );
    }

    #[test]
    fn a_window_opened_at_1280x800_leaves_the_file_names_in_sight() {
        for viewport in WIDE_DESKTOPS {
            for app in OPENED_BY_A_VISITOR {
                let (mut os, mut text) = setup_at(viewport);
                let (_, _, _, table) = finder(&os);
                let frame = open_at(&mut os, &mut text, viewport, app);
                let case = format!("{app} at {viewport:?}");
                assert_whole_on_the_desktop(&os, frame, &case);
                let desktop = os.desktop_rect();
                let files = os.tree.window_rect(table).unwrap();
                let view = os.tree.get::<TableView>(table).unwrap();
                let names = Rect::new(
                    files.x - desktop.x,
                    files.y - desktop.y + TABLE_HEADER,
                    view.column_width(0),
                    view.displayed_rows().len() as f32 * TABLE_ROW,
                );
                assert_eq!(overlap_area(frame, names), 0.0, "{case}: {frame:?}");
            }
        }
    }

    #[test]
    fn three_windows_opened_in_any_order_lie_whole_and_hide_none() {
        const ORDERS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for viewport in WIDE_DESKTOPS {
            for order in ORDERS {
                let (mut os, mut text) = setup_at(viewport);
                let case = format!("{order:?} at {viewport:?}");
                for app in order {
                    let app = OPENED_BY_A_VISITOR[app];
                    let frame = open_at(&mut os, &mut text, viewport, app);
                    assert_whole_on_the_desktop(&os, frame, &case);
                }
                let frames: Vec<Rect> = (os.manager.windows().into_iter())
                    .map(|window| frame_on_desktop(&os, window))
                    .collect();
                for (i, frame) in frames.iter().enumerate() {
                    let in_sight = |x: f32, y: f32| {
                        let point = Point::new(frame.x + x + 0.5, frame.y + y + 0.5);
                        !frames[i + 1..].iter().any(|above| above.contains(point))
                    };
                    assert!(
                        (0..frame.height as u32).any(|y| {
                            (0..frame.width as u32).any(|x| in_sight(x as f32, y as f32))
                        }),
                        "{case}: {frame:?} is hidden in {frames:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn windows_opened_again_at_1280x720_open_where_they_did() {
        let viewport = Size::new(1280.0, 720.0);
        let viewer_at_its_default_place = Rect::new(12.0, 193.0, 420.0, 340.0);
        for app in OPENED_BY_A_VISITOR {
            let (mut os, mut text) = setup_at(viewport);
            let first = open_at(&mut os, &mut text, viewport, app);
            for _ in 0..2 {
                let window = os.apps.last().unwrap().0;
                os.manager.close(&mut os.tree, &mut text, window);
                os.closed(window);
                let again = open_at(&mut os, &mut text, viewport, app);
                let expected = if app == "Viewer" {
                    viewer_at_its_default_place
                } else {
                    first
                };
                assert_eq!(again, expected, "{app}");
            }
        }
    }

    #[test]
    fn below_1280_points_windows_open_where_they_did() {
        let frame = |(x, y, width, height)| Rect::new(x, y, width, height);
        for (viewport, alone, in_turn) in [
            (
                Size::new(1040.0, 800.0),
                [
                    (12.0, 193.0, 360.0, 420.0),
                    (12.0, 313.0, 230.0, 300.0),
                    (12.0, 273.0, 420.0, 340.0),
                ],
                [
                    (12.0, 193.0, 360.0, 420.0),
                    (384.0, 313.0, 230.0, 300.0),
                    (608.0, 273.0, 420.0, 340.0),
                ],
            ),
            (
                Size::new(375.0, 700.0),
                [
                    (8.0, 29.0, 359.0, 420.0),
                    (133.0, 12.0, 230.0, 300.0),
                    (8.0, 109.0, 359.0, 340.0),
                ],
                [
                    (8.0, 29.0, 359.0, 420.0),
                    (96.0, 96.0, 230.0, 300.0),
                    (8.0, 54.0, 359.0, 340.0),
                ],
            ),
        ] {
            let opened_alone = OPENED_BY_A_VISITOR.map(|app| {
                let (mut os, mut text) = setup_at(viewport);
                open_at(&mut os, &mut text, viewport, app)
            });
            assert_eq!(opened_alone, alone.map(frame), "alone at {viewport:?}");
            let (mut os, mut text) = setup_at(viewport);
            let opened_in_turn =
                OPENED_BY_A_VISITOR.map(|app| open_at(&mut os, &mut text, viewport, app));
            assert_eq!(
                opened_in_turn,
                in_turn.map(frame),
                "in turn at {viewport:?}"
            );
        }
    }

    #[test]
    fn restored_view_state_wins_over_initial_window_placement() {
        use noa_gpui_core::ViewState;
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let mut os = MiniOs::new();
        let saved = ViewState::from_iter([
            (
                "minios.Finder".into(),
                "placement:frame;frame:210,140,520,300".into(),
            ),
            (
                "minios.Notes".into(),
                "placement:frame;frame:250,180,470,300".into(),
            ),
        ]);
        os.tree.restore_view_state(saved);
        os.prepare(Size::new(1280.0, 800.0), &mut text);
        let desk = os.desktop_rect();
        let finder = os.tree.window_rect(os.apps[0].0).unwrap();
        let notes = os.tree.window_rect(os.apps[1].0).unwrap();
        assert_eq!((finder.x - desk.x, finder.y - desk.y), (210.0, 140.0));
        assert_eq!((notes.x - desk.x, notes.y - desk.y), (250.0, 180.0));
    }

    #[test]
    fn the_dock_groups_launcher_status_and_notifications_at_wide_and_narrow_widths() {
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let mut os = MiniOs::new();

        // Wide (1280x800): launcher on left, status in middle, notifications on right, one row.
        os.prepare(Size::new(1280.0, 800.0), &mut text);
        let apps: Vec<Rect> = os
            .launcher
            .iter()
            .map(|&b| os.tree.window_rect(b).unwrap())
            .collect();
        let status = os.tree.window_rect(os.status).unwrap();
        let bell = os.tree.window_rect(os.bell).unwrap();
        assert!(!os.tree.is_hidden(os.status));
        for a in &apps {
            assert!(
                (a.y - apps[0].y).abs() < 1.0,
                "apps share one row: {apps:?}"
            );
        }
        assert!((bell.y - apps[0].y).abs() < 1.0, "bell aligns with apps");
        assert!(
            apps.last().unwrap().right() < status.x && status.right() < bell.x,
            "launcher ({:?}) | status ({status:?}) | notifications ({bell:?})",
            apps.last().unwrap()
        );
        assert!(
            bell.right() > 1100.0,
            "notifications sits at the right edge of the dock: {bell:?}"
        );

        // Narrow (390x780 and 320x640): all 4 apps on row 1, status + notifications on row 2.
        for viewport in [Size::new(390.0, 780.0), Size::new(320.0, 640.0)] {
            os.prepare(viewport, &mut text);
            assert!(
                !os.tree.is_hidden(os.status),
                "status stays visible at {viewport:?}"
            );
            let apps: Vec<Rect> = os
                .launcher
                .iter()
                .map(|&b| os.tree.window_rect(b).unwrap())
                .collect();
            let status = os.tree.window_rect(os.status).unwrap();
            let bell = os.tree.window_rect(os.bell).unwrap();
            let badge = os.tree.window_rect(os.badge).unwrap();
            for a in &apps {
                assert!(
                    (a.y - apps[0].y).abs() < 1.0,
                    "all 4 apps share row 1 at {viewport:?}: {apps:?}"
                );
                assert!(
                    a.x >= 0.0 && a.right() <= viewport.width,
                    "app fits in {viewport:?}: {a:?}"
                );
            }
            assert!(
                status.y > apps[0].bottom(),
                "status on row 2 at {viewport:?}: {status:?} vs {:?}",
                apps[0]
            );
            assert!(
                bell.y > apps[0].bottom(),
                "bell on row 2 at {viewport:?}: {bell:?} vs {:?}",
                apps[0]
            );
            assert!(
                status.right() < bell.x,
                "status and bell share row 2 without overlap at {viewport:?}: {status:?} vs {bell:?}"
            );
            assert!(
                bell.right() <= viewport.width && badge.right() <= viewport.width,
                "bell {bell:?} and badge {badge:?} stay inside {viewport:?}"
            );
        }
    }

    #[test]
    fn notes_list_is_a_plain_list_with_keyboard_navigation_and_migrates_legacy_view_state() {
        use noa_gpui_core::ViewState;
        let (mut os, mut text) = setup();
        let [list, area, ..] = notes(&os).2;
        assert!(
            os.tree.get::<OutlineView>(list).is_some(),
            "Notes list should be a plain OutlineView, not a TableView"
        );
        assert!(os.tree.get::<TableView>(list).is_none());
        let list_rect = os.tree.window_rect(list).unwrap();
        assert!(
            list_rect.height > 150.0,
            "Notes list should fill the window height so all notes show: {list_rect:?}"
        );

        // Keyboard arrows move selection and update the editor.
        os.tree.set_focus(Some(list));
        key(&mut os, &mut text, Key::ArrowDown, Modifiers::default());
        assert_eq!(notes(&os).1, Some(1));
        assert!(
            os.tree
                .get::<TextArea>(area)
                .unwrap()
                .text()
                .contains("Coffee beans")
        );
        key(&mut os, &mut text, Key::ArrowUp, Modifiers::default());
        assert_eq!(notes(&os).1, Some(0));

        // Restoring a legacy ViewState with TableView data under `minios.Notes.list`
        // ignores the obsolete table entry cleanly while restoring the saved window frame
        // and Finder table state alongside it.
        let notes_win = os.apps[1].0;
        let (_, _, _, files_table) = finder(&os);
        let desk = os.desktop_rect();
        let before_notes = os.tree.window_rect(notes_win).unwrap();
        assert_ne!(
            (
                before_notes.x - desk.x,
                before_notes.y - desk.y,
                before_notes.width,
                before_notes.height
            ),
            (260.0, 150.0, 490.0, 320.0)
        );
        assert_eq!(
            os.tree.get::<TableView>(files_table).unwrap().columns()[0].width(),
            170.0
        );
        let legacy = ViewState::from_iter([
            (
                "minios.Notes.list".into(),
                "columns:1;widths:0=180;sort:0,asc".into(),
            ),
            (
                "minios.Notes".into(),
                "placement:frame;frame:260,150,490,320".into(),
            ),
            (
                "minios.Finder.files".into(),
                "columns:4;widths:0=210".into(),
            ),
        ]);
        os.tree.restore_view_state(legacy);
        os.prepare(VIEWPORT, &mut text);
        assert_eq!(note_list(&os), ["Welcome", "Groceries", "Ideas"]);
        assert_eq!(notes(&os).1, Some(0));
        let restored_notes = os.tree.window_rect(notes_win).unwrap();
        assert_eq!(
            (
                restored_notes.x - desk.x,
                restored_notes.y - desk.y,
                restored_notes.width,
                restored_notes.height
            ),
            (260.0, 150.0, 490.0, 320.0)
        );
        assert_eq!(
            os.tree.get::<TableView>(files_table).unwrap().columns()[0].width(),
            210.0
        );
    }

    #[test]
    fn the_calculator_keys_fill_the_window_at_default_and_resized_sizes() {
        let (mut os, mut text) = setup();
        os.launch("Calculator");
        os.prepare(VIEWPORT, &mut text);
        let (window, last_key) = os
            .apps
            .iter()
            .find_map(|(w, a)| match a {
                App::Calculator { keys, .. } => Some((*w, *keys.last().unwrap())),
                _ => None,
            })
            .unwrap();
        let frame = os.tree.window_rect(window).unwrap();
        let key_rect = os.tree.window_rect(last_key).unwrap();
        let gap = frame.bottom() - key_rect.bottom();
        assert!(
            gap <= 14.0,
            "Calculator leaves a {gap}px band below its keys ({key_rect:?} in {frame:?})"
        );

        let bigger = Rect::new(frame.x, frame.y, 340.0, 440.0);
        os.tree.update::<InnerWindow, _>(window, |w, cx| {
            w.set_placement(cx, WindowPlacement::Frame(bigger));
        });
        os.prepare(VIEWPORT, &mut text);
        let frame_big = os.tree.window_rect(window).unwrap();
        let key_big = os.tree.window_rect(last_key).unwrap();
        let gap_big = frame_big.bottom() - key_big.bottom();
        assert!(
            gap_big <= 14.0 && key_big.height > key_rect.height + 15.0,
            "Calculator keys should expand to fill resized window: {key_big:?} in {frame_big:?}"
        );
    }

    #[test]
    fn welcome_notification_names_only_the_running_platforms_shortcut() {
        assert_eq!(welcome_body(true), "Press ⌥Tab to switch windows.");
        assert_eq!(welcome_body(false), "Press Ctrl+Tab to switch windows.");
        let (os, _text) = setup();
        let expected = welcome_body(os.tree.shortcut_glyphs());
        assert_eq!(os.notifications.items()[0].body, expected);
        let toast = os.notifications.toasts().next().unwrap();
        let message = os.tree.get::<Toast>(toast).unwrap().message();
        assert!(
            message.contains(expected) && !message.contains("elsewhere"),
            "unexpected welcome toast: {message:?}"
        );
    }

    #[test]
    fn toasts_stay_clear_of_the_active_windows_title_bar_on_narrow_screens() {
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        for viewport in [Size::new(390.0, 780.0), Size::new(320.0, 640.0)] {
            let mut os = MiniOs::new();
            os.prepare(viewport, &mut text);
            let desktop = os.desktop_rect();
            let toast = os.notifications.toasts().next().unwrap();
            let toast_rect = os.tree.window_rect(toast).unwrap();
            let active = os.manager.active().unwrap();
            let win = os.tree.window_rect(active).unwrap();
            let title_bar = Rect::new(win.x, win.y, win.width, WINDOW_TITLE_BAR);
            assert_eq!(
                overlap_area(toast_rect, title_bar),
                0.0,
                "toast {toast_rect:?} covers active title bar {title_bar:?} at {viewport:?}"
            );
            assert!(
                toast_rect.x >= desktop.x
                    && toast_rect.right() <= desktop.right()
                    && toast_rect.y >= desktop.y
                    && toast_rect.bottom() <= desktop.bottom() - DESKTOP_DOCK,
                "toast {toast_rect:?} must stay inside desktop above the minimized shelf ({desktop:?})"
            );

            // Moving the active window down so its title bar occupies the bottom toast
            // slot moves the toast up to the top of the desktop, clear of the title bar.
            let low_y = (desktop.height - DESKTOP_DOCK - 84.0).max(0.0);
            let low_frame = Rect::new(8.0, low_y, (desktop.width - 16.0).max(160.0), 80.0);
            os.tree.update::<InnerWindow, _>(active, |w, cx| {
                w.set_placement(cx, WindowPlacement::Frame(low_frame));
            });
            os.prepare(viewport, &mut text);
            let moved_toast = os.tree.window_rect(toast).unwrap();
            let moved_win = os.tree.window_rect(active).unwrap();
            let moved_bar = Rect::new(moved_win.x, moved_win.y, moved_win.width, WINDOW_TITLE_BAR);
            assert_eq!(
                overlap_area(moved_toast, moved_bar),
                0.0,
                "toast {moved_toast:?} should move clear of low title bar {moved_bar:?} at {viewport:?}"
            );
            assert!(
                moved_toast.bottom() <= moved_bar.y && moved_toast.y >= desktop.y,
                "toast {moved_toast:?} should sit above low title bar {moved_bar:?}"
            );
        }
    }

    const DOUBLE_CLICK_IS_OVER: f64 = 1.0;
    const LAPTOP: Size = Size::new(1280.0, 800.0);

    fn setup_at(viewport: Size) -> (MiniOs, TextStore) {
        let (_, mut text) = setup();
        let mut os = MiniOs::new();
        os.prepare(viewport, &mut text);
        (os, text)
    }

    fn file(name: &str) -> (usize, usize) {
        FOLDERS
            .iter()
            .enumerate()
            .find_map(|(folder, (_, files))| {
                let row = files.iter().position(|f| f.0 == name)?;
                Some((folder, row))
            })
            .unwrap()
    }

    fn show_file(os: &mut MiniOs, text: &mut TextStore, name: &str) -> Point {
        let (window, sidebar, _, table) = finder(os);
        let (folder, row) = file(name);
        os.manager.activate(&mut os.tree, window);
        os.tree.update::<OutlineView, _>(sidebar, |o, cx| {
            o.select_item(cx, Some(folder + 1));
        });
        os.tree.set_now(os.tree.now() + 2.0 * DOUBLE_CLICK_IS_OVER);
        os.prepare(VIEWPORT, text);
        let files = os.tree.window_rect(table).unwrap();
        Point::new(
            files.x + 40.0,
            files.y + TABLE_HEADER + (row as f32 + 0.5) * TABLE_ROW,
        )
    }

    fn click_at(os: &mut MiniOs, text: &mut TextStore, pos: Point) {
        let button = PointerButton::Primary;
        send(os, text, Event::PointerDown { pos, button });
        send(os, text, Event::PointerUp { pos, button });
    }

    fn double_click_file(os: &mut MiniOs, text: &mut TextStore, name: &str) {
        let pos = show_file(os, text, name);
        click_at(os, text, pos);
        click_at(os, text, pos);
    }

    fn front_app(os: &MiniOs) -> &'static str {
        let front = os.manager.active().unwrap();
        os.apps.iter().find(|(w, _)| *w == front).unwrap().1.name()
    }

    fn open_button(os: &MiniOs) -> WidgetId {
        let App::Finder { open, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        open
    }

    fn labels_in(tree: &UiTree, root: WidgetId) -> Vec<String> {
        let mut found = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            found.extend(tree.get::<Label>(id).map(|l| l.text().to_owned()));
            stack.extend(tree.children(id));
        }
        found
    }

    #[test]
    fn an_application_opens_from_the_finder() {
        let (mut os, mut text) = setup();
        for (app, windows) in [("Calculator", 3), ("Settings", 4), ("Finder", 4)] {
            double_click_file(&mut os, &mut text, app);
            assert_eq!((front_app(&os), os.apps.len()), (app, windows));
        }
        for (folder, name) in [(1, "the folder"), (3, "the application")] {
            let row = FOLDERS[folder].1.iter().position(|f| f.0 == "Notes");
            let row = row.unwrap();
            let pos = show_file(&mut os, &mut text, FOLDERS[folder].1[0].0);
            let pos = Point::new(pos.x, pos.y + row as f32 * TABLE_ROW);
            click_at(&mut os, &mut text, pos);
            assert_eq!(front_app(&os), "Finder", "one click only selects");
            click_at(&mut os, &mut text, pos);
            assert_eq!((front_app(&os), os.apps.len()), ("Notes", 4), "{name}");
        }
    }

    #[test]
    fn a_text_file_opens_as_a_note_that_can_be_edited() {
        let (mut os, mut text) = setup();
        double_click_file(&mut os, &mut text, "todo.txt");
        assert_eq!((front_app(&os), os.apps.len()), ("Notes", 2));
        assert_eq!(
            note_list(&os),
            ["Welcome", "Groceries", "Ideas", "todo.txt"]
        );
        let [_, area, ..] = notes(&os).2;
        let shown = |os: &MiniOs| os.tree.get::<TextArea>(area).unwrap().text().to_owned();
        assert_eq!(
            shown(&os),
            "todo.txt\nTry the search in the Finder\nOpen a picture\nDelete a note and undo it"
        );
        os.tree.set_focus(Some(area));
        send(&mut os, &mut text, Event::Text("one more thing ".into()));
        assert!(shown(&os).contains("one more thing "));
        assert_eq!(notes(&os).0[3], shown(&os));
    }

    #[test]
    fn opening_a_text_file_twice_shows_the_same_note() {
        let (mut os, mut text) = setup();
        double_click_file(&mut os, &mut text, "todo.txt");
        let [_, _, search, ..] = notes(&os).2;
        let search_text = |os: &MiniOs| {
            let field = os.tree.get::<SearchField>(search).unwrap();
            field.text().to_owned()
        };
        for (query, listed, kept) in [("picture", 1, "picture"), ("coffee", 4, "")] {
            os.tree
                .update::<SearchField, _>(search, |f, cx| f.set_text(cx, ""));
            type_into(&mut os, &mut text, search, query);
            assert_eq!(note_list(&os).len(), 1, "{query}");
            double_click_file(&mut os, &mut text, "todo.txt");
            assert_eq!(front_app(&os), "Notes");
            assert_eq!(notes(&os).0.len(), 4, "no second note");
            assert_eq!(notes(&os).1, Some(3));
            assert_eq!(search_text(&os), kept);
            assert_eq!(note_list(&os).len(), listed);
        }

        os.launch("Notes");
        os.prepare(VIEWPORT, &mut text);
        double_click_file(&mut os, &mut text, "todo.txt");
        assert_eq!(title(&os, os.manager.active()), "Notes 2");
        assert_eq!(notes_window(&os, 1).current, Some(3));
        assert_eq!(os.notes.len(), 4);
    }

    #[test]
    fn a_picture_opens_in_a_viewer_once() {
        use noa_gpui_core::accesskit;
        let (mut os, mut text) = setup();
        double_click_file(&mut os, &mut text, "Screenshot 1.png");
        let viewer = os.manager.active().unwrap();
        assert_eq!(title(&os, Some(viewer)), "Screenshot 1.png");
        let frame = os.tree.window_rect(viewer).unwrap();
        assert_eq!(Size::new(frame.width, frame.height), VIEWER_SIZE);
        let status = |os: &MiniOs| os.tree.get::<Label>(os.status).unwrap().text().to_owned();
        assert_eq!(status(&os), "3 windows open");
        assert_eq!(os.launcher.len(), 4);
        let update = os.tree.accessibility_update(1.0);
        let picture = (update.nodes.iter())
            .find(|(_, node)| node.role() == accesskit::Role::Image)
            .and_then(|(_, node)| node.label())
            .unwrap();
        assert!(picture.starts_with("Screenshot 1.png: ") && picture.contains("two"));

        double_click_file(&mut os, &mut text, "Screenshot 1.png");
        assert_eq!(os.manager.active(), Some(viewer), "it came forward");
        assert_eq!(os.apps.len(), 3);
        double_click_file(&mut os, &mut text, "photo.jpg");
        assert_eq!(title(&os, os.manager.active()), "photo.jpg");
        assert_eq!(status(&os), "4 windows open");
        let photo = os.manager.active().unwrap();
        os.manager.close(&mut os.tree, &mut text, photo);
        os.closed(photo);
        double_click_file(&mut os, &mut text, "photo.jpg");
        assert_eq!(title(&os, os.manager.active()), "photo.jpg");
    }

    #[test]
    fn the_viewer_shows_the_kind_and_size_of_the_row_it_was_opened_from() {
        for (name, kind_and_size) in [
            ("Screenshot 1.png", "PNG image · 1.2 MB"),
            ("Screenshot 2.png", "PNG image · 840 KB"),
            ("photo.jpg", "JPEG image · 3.1 MB"),
        ] {
            let (mut os, mut text) = setup();
            double_click_file(&mut os, &mut text, name);
            let (_, _, _, table) = finder(&os);
            let table = os.tree.get::<TableView>(table).unwrap();
            let rows = table.export_text(noa_gpui_core::widgets::TableText::Csv);
            let row = rows.lines().find(|r| r.starts_with(name)).unwrap();
            let cells: Vec<&str> = row.split(',').collect();
            let viewer = os.manager.active().unwrap();
            assert_eq!(labels_in(&os.tree, viewer), [kind_and_size]);
            assert_eq!(format!("{} · {}", cells[1], cells[2]), kind_and_size);
        }
    }

    #[test]
    fn a_file_no_app_opens_says_so_and_gives_the_focus_back() {
        let (mut os, mut text) = setup();
        let (_, _, _, table) = finder(&os);
        for (answer, from_the_button) in [
            (Key::Enter, false),
            (Key::Escape, false),
            (Key::Space, true),
        ] {
            let pos = show_file(&mut os, &mut text, "Resume.pdf");
            if from_the_button {
                click_at(&mut os, &mut text, pos);
                let open = open_button(&os);
                click(&mut os, &mut text, open);
            } else {
                double_click_file(&mut os, &mut text, "Resume.pdf");
            }
            let alert = os.about.expect("an alert");
            assert!(focus_in(&os, alert));
            let shown = os.tree.get::<Alert>(alert).unwrap();
            assert_eq!(shown.message(), "No app here opens “Resume.pdf”");
            assert_eq!(shown.buttons(), ["OK"]);
            let update = os.tree.accessibility_update(1.0);
            let explained = update.nodes.iter().any(|(_, node)| {
                node.description().is_some_and(|text| {
                    text == "Mini OS opens applications, folders, plain text and pictures. \
                             Try todo.txt or Screenshot 1.png on the Desktop."
                })
            });
            assert!(explained);
            key(&mut os, &mut text, Key::F6, Modifiers::default());
            assert!(focus_in(&os, alert), "the alert keeps the focus");
            key(&mut os, &mut text, answer, Modifiers::default());
            assert_eq!(os.about, None, "{answer:?} answers it");
            os.tree.animate(os.tree.now() + 5.0, &mut text);
            os.prepare(VIEWPORT, &mut text);
            assert!(!os.tree.contains(alert));
            assert_eq!(os.tree.focused(), Some(table), "{answer:?}");
            let files = os.tree.get::<TableView>(table).unwrap();
            assert_eq!(files.selected_rows(), [4]);
            assert_eq!(os.apps.len(), 2);
        }
    }

    #[test]
    fn open_is_disabled_until_a_file_is_selected() {
        let (mut os, mut text) = setup();
        let (_, _, search, _) = finder(&os);
        let open = open_button(&os);
        assert!(!os.tree.is_enabled(open));
        let pos = show_file(&mut os, &mut text, "Resume.pdf");
        assert!(!os.tree.is_enabled(open));
        click_at(&mut os, &mut text, pos);
        assert!(os.tree.is_enabled(open));
        show_file(&mut os, &mut text, "photo.jpg");
        assert!(!os.tree.is_enabled(open), "nothing is selected there");
        let pos = show_file(&mut os, &mut text, "Resume.pdf");
        click_at(&mut os, &mut text, pos);
        assert!(os.tree.is_enabled(open));
        type_into(&mut os, &mut text, search, "budget");
        assert!(!os.tree.is_enabled(open), "the search hides the selection");
    }

    #[test]
    fn return_and_the_open_button_do_what_a_double_click_does() {
        #[derive(Debug, Clone, Copy)]
        enum By {
            DoubleClick,
            Return,
            OpenButton,
        }
        let outcome = |name: &str, by: By| {
            let (mut os, mut text) = setup();
            let pos = show_file(&mut os, &mut text, name);
            click_at(&mut os, &mut text, pos);
            assert_eq!((front_app(&os), os.apps.len()), ("Finder", 2));
            match by {
                By::DoubleClick => click_at(&mut os, &mut text, pos),
                By::Return => key(&mut os, &mut text, Key::Enter, Modifiers::default()),
                By::OpenButton => {
                    let open = open_button(&os);
                    click(&mut os, &mut text, open);
                }
            }
            let alert = os.about.and_then(|a| os.tree.get::<Alert>(a));
            (
                title(&os, os.manager.active()),
                os.apps.len(),
                os.notes.len(),
                alert.map(|a| a.message().to_owned()),
            )
        };
        for (name, front, windows, notes, refused) in [
            ("Calculator", "Calculator", 3, 3, false),
            ("todo.txt", "Notes", 2, 4, false),
            ("photo.jpg", "photo.jpg", 3, 3, false),
            ("Budget.numbers", "Finder", 2, 3, true),
        ] {
            let double_click = outcome(name, By::DoubleClick);
            let (shown, open, kept, alert) = &double_click;
            assert_eq!((shown.as_str(), *open, *kept), (front, windows, notes));
            assert_eq!(alert.is_some(), refused);
            for by in [By::Return, By::OpenButton] {
                assert_eq!(outcome(name, by), double_click, "{name} by {by:?}");
            }
        }
    }

    #[test]
    fn return_and_the_open_button_open_a_file_that_is_still_selected() {
        let command = Modifiers {
            command: true,
            meta: true,
            command_is_meta: true,
            ..Default::default()
        };
        for searched in [false, true] {
            for with_return in [false, true] {
                let (mut os, mut text) = setup();
                let (_, _, search, table) = finder(&os);
                let kept = show_file(&mut os, &mut text, "Budget.numbers");
                click_at(&mut os, &mut text, kept);
                let dropped = show_file(&mut os, &mut text, "Resume.pdf");
                hold(&mut os, &mut text, command);
                click_at(&mut os, &mut text, dropped);
                let view = os.tree.get::<TableView>(table).unwrap();
                assert_eq!(view.selected_rows(), [0, 4]);
                if !searched {
                    click_at(&mut os, &mut text, dropped);
                }
                hold(&mut os, &mut text, Modifiers::default());
                assert_eq!(os.about, None, "a file just deselected does not open");
                if searched {
                    type_into(&mut os, &mut text, search, "budget");
                }
                let open = open_button(&os);
                assert!(os.tree.is_enabled(open));
                if with_return {
                    os.tree.set_focus(Some(table));
                    key(&mut os, &mut text, Key::Enter, Modifiers::default());
                } else {
                    click(&mut os, &mut text, open);
                }
                let alert = os.about.expect("an alert");
                assert_eq!(
                    os.tree.get::<Alert>(alert).unwrap().message(),
                    "No app here opens “Budget.numbers”",
                    "searched {searched}, with Return {with_return}"
                );
                key(&mut os, &mut text, Key::Enter, Modifiers::default());
                assert_eq!(os.about, None);
                let view = os.tree.get::<TableView>(table).unwrap();
                assert_eq!(view.selected_rows(), [0]);
            }
        }
    }

    #[test]
    fn a_double_click_does_not_span_two_folders() {
        let (mut os, mut text) = setup();
        let (_, sidebar, _, _) = finder(&os);
        let first_row = show_file(&mut os, &mut text, "Budget.numbers");
        let folders = os.tree.window_rect(sidebar).unwrap();
        let applications = Point::new(folders.x + 60.0, folders.y + 28.0 * 4.5);
        let start = os.tree.now();
        click_at(&mut os, &mut text, first_row);
        os.tree.set_now(start + 0.15);
        click_at(&mut os, &mut text, applications);
        os.tree.set_now(start + 0.30);
        click_at(&mut os, &mut text, first_row);
        let App::Finder { table, folder, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        assert_eq!(FOLDERS[folder].0, "Applications");
        let view = os.tree.get::<TableView>(table).unwrap();
        assert_eq!(view.selected_rows(), [0]);
        assert_eq!((front_app(&os), os.apps.len()), ("Finder", 2));
        os.tree.set_now(start + 0.45);
        click_at(&mut os, &mut text, first_row);
        assert_eq!((front_app(&os), os.apps.len()), ("Calculator", 3));
    }

    #[test]
    fn another_folder_keeps_the_columns_and_the_search() {
        let (mut os, mut text) = setup();
        let (_, _, search, table) = finder(&os);
        os.tree.update::<TableView, _>(table, |t, cx| {
            t.set_column_width(cx, 1, 140.0);
            t.set_column_visible(cx, DATE_COLUMN, true);
        });
        show_file(&mut os, &mut text, "Resume.pdf");
        type_into(&mut os, &mut text, search, "installer");
        show_file(&mut os, &mut text, "installer.dmg");
        let view = os.tree.get::<TableView>(table).unwrap();
        assert_eq!(view.displayed_rows(), [0]);
        assert_eq!(view.filter_text(), "installer");
        assert_eq!(view.visible_columns(), [0, 1, 2, 3]);
        assert_eq!(view.column_width(1), 140.0);
        let saved = os.tree.view_state().to_text();
        assert!(saved.contains("140"), "{saved}");
    }

    #[test]
    fn switching_folders_releases_the_text_of_the_files_left_behind() {
        let layouts_after = |round_trips: usize| {
            let (mut os, mut text) = setup();
            show_file(&mut os, &mut text, "Budget.numbers");
            for _ in 0..round_trips {
                show_file(&mut os, &mut text, "Calculator");
                show_file(&mut os, &mut text, "Budget.numbers");
            }
            let shown = text.layouts().len();
            let root = os.tree.root().unwrap();
            os.tree.remove(root, &mut text);
            (shown, text.layouts().len())
        };
        assert_eq!(layouts_after(20), layouts_after(0));
    }

    fn quads(os: &MiniOs) -> impl Iterator<Item = (Rect, Color)> + '_ {
        (os.tree.display_list().commands().iter()).filter_map(|c| match c {
            noa_gpui_scene::DrawCommand::Quad { rect, color, .. } => Some((*rect, *color)),
            _ => None,
        })
    }

    #[test]
    fn the_shelf_is_painted_only_while_a_window_is_minimized() {
        let (mut os, mut text) = setup();
        let desktop = os.desktop_rect();
        let shelves = |os: &MiniOs| {
            quads(os)
                .filter(|(r, _)| (r.width, r.height) == (desktop.width, DESKTOP_DOCK))
                .count()
        };
        assert_eq!(shelves(&os), 0);
        let notes = os.manager.active().unwrap();
        os.manager.minimize(&mut os.tree, notes);
        os.prepare(VIEWPORT, &mut text);
        assert_eq!(shelves(&os), 1);
        assert_eq!(os.desktop_rect(), desktop);
    }

    #[test]
    fn the_dock_shows_each_app_as_a_tile_in_its_colour() {
        let (os, _text) = setup();
        let tiles: Vec<Color> = quads(&os)
            .filter(|(r, _)| (r.width, r.height) == (DOCK_TILE, DOCK_TILE))
            .map(|(_, color)| color)
            .collect();
        let bell = os.tree.theme().surface_alt;
        assert_eq!(tiles[..4], APPS.map(color_of));
        assert_eq!(tiles[4..], [bell]);
        for (&button, name) in os
            .launcher
            .iter()
            .chain([&os.bell])
            .zip((APPS.into_iter()).chain(["Notifications"]))
        {
            assert_eq!(labels_in(&os.tree, button), [name]);
        }
    }

    #[test]
    fn a_narrow_finder_keeps_the_open_button_without_the_hint() {
        let (mut os, mut text) = setup();
        let (window, sidebar, search, _) = finder(&os);
        let App::Finder { how_to_open, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        let open = open_button(&os);
        for (width, hint) in [
            (400.0, true),
            (399.0, false),
            (304.0, false),
            (180.0, false),
            (WINDOW_MIN_SIZE.width, false),
            (520.0, true),
        ] {
            os.tree.update::<InnerWindow, _>(window, |w, cx| {
                let frame = Rect::new(20.0, 20.0, width, 300.0);
                w.set_placement(cx, WindowPlacement::Frame(frame));
            });
            os.prepare(VIEWPORT, &mut text);
            assert_eq!(!os.tree.is_hidden(how_to_open), hint, "at {width}");
            let frame = os.tree.window_rect(window).unwrap();
            let sidebar = os.tree.window_rect(sidebar).unwrap();
            let shown = [open, search]
                .into_iter()
                .chain(hint.then_some(how_to_open));
            for id in shown {
                let rect = os.tree.window_rect(id).unwrap();
                let inside = rect.x >= sidebar.right() && rect.right() <= frame.right();
                assert!(inside && rect.width > 50.0, "{rect:?} in {frame:?}");
                assert!(rect.bottom() <= frame.bottom());
            }
        }
    }

    #[test]
    fn a_finder_too_narrow_for_the_folder_names_shows_their_icons() {
        let (mut os, mut text) = setup();
        let (window, sidebar, _, table) = finder(&os);
        let open = open_button(&os);
        let titles_shown = |os: &MiniOs| os.tree.get::<OutlineView>(sidebar).unwrap().title_fade();
        let resize = |os: &mut MiniOs, text: &mut TextStore, width: f32| {
            os.tree.update::<InnerWindow, _>(window, |w, cx| {
                let frame = Rect::new(20.0, 20.0, width, 300.0);
                w.set_placement(cx, WindowPlacement::Frame(frame));
            });
            os.prepare(VIEWPORT, text);
        };
        show_file(&mut os, &mut text, "photo.jpg");
        for design in Design::ALL {
            let theme = os.tree.theme().clone().with_design(design);
            os.tree.set_theme(theme);
            for width in [299.0, 180.0, WINDOW_MIN_SIZE.width] {
                resize(&mut os, &mut text, width);
                assert_eq!(titles_shown(&os), 0.0, "{design:?} at {width}");
                let [folders, files, open] =
                    [sidebar, table, open].map(|id| os.tree.window_rect(id).unwrap());
                assert!(files.width > 80.0, "{files:?} in {design:?} at {width}");
                for beside in [files, open] {
                    assert!(beside.x >= folders.right(), "{beside:?} in {design:?}");
                }
            }
            resize(&mut os, &mut text, 300.0);
            assert_eq!(titles_shown(&os), 1.0, "{design:?}");
        }
        resize(&mut os, &mut text, WINDOW_MIN_SIZE.width);
        let App::Finder { folder, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        assert_eq!(FOLDERS[folder].0, "Downloads", "the folder stays selected");
        let folders = os.tree.window_rect(sidebar).unwrap();
        let applications = Point::new(folders.x + 26.0, folders.y + 28.0 * 4.5);
        click_at(&mut os, &mut text, applications);
        let App::Finder { folder, .. } = os.apps[0].1 else {
            panic!("the Finder opens first");
        };
        assert_eq!(FOLDERS[folder].0, "Applications");
    }

    fn first_two(os: &MiniOs) -> (Rect, Rect) {
        let rect = |i: usize| os.tree.window_rect(os.apps[i].0).unwrap();
        (rect(0), rect(1))
    }

    fn assert_the_finder_shows_every_column(os: &MiniOs) {
        let (_, _, _, table) = finder(os);
        let view = os.tree.get::<TableView>(table).unwrap();
        assert_eq!(view.visible_columns(), [0, 1, 2, 3]);
        let columns: f32 = (0..4).map(|c| view.column_width(c)).sum();
        let room = os.tree.window_rect(table).unwrap().width - 2.0;
        assert!((columns - room).abs() < 0.5, "{columns} in {room}");
    }

    fn assert_the_first_note_shows_whole(os: &MiniOs) {
        let area = notes_window(os, 0).area;
        let scroll = os.tree.parent(os.tree.parent(area).unwrap()).unwrap();
        assert!(os.tree.get::<ScrollView>(scroll).is_some());
        let layout = os.tree.layout(scroll).unwrap();
        assert!(layout.content_size.height <= layout.rect.height + 0.5);
    }

    #[test]
    fn at_1280x800_the_first_windows_show_every_column_and_the_whole_note() {
        let (os, _text) = setup_at(LAPTOP);
        let desktop = os.desktop_rect();
        let (finder, notes) = first_two(&os);
        let top = desktop.y + 95.0;
        assert_eq!(finder, Rect::new(12.0, top, 634.0, 388.0));
        assert_eq!(notes, Rect::new(658.0, top, 610.0, 388.0));
        assert_the_finder_shows_every_column(&os);
        assert_the_first_note_shows_whole(&os);
    }

    #[test]
    fn at_1920x1080_the_first_windows_cover_half_the_desktop_and_stand_centred() {
        let (os, _text) = setup_at(Size::new(1920.0, 1080.0));
        let desktop = os.desktop_rect();
        let usable = desktop.height - DESKTOP_DOCK;
        let (finder, notes) = first_two(&os);
        let covered = finder.width * finder.height + notes.width * notes.height;
        assert!(covered >= 0.5 * desktop.width * usable, "{covered}");
        let (left, right) = (finder.x - desktop.x, desktop.right() - notes.right());
        assert!((left - right).abs() <= 1.0, "{left} and {right}");
        let above = finder.y - desktop.y;
        let below = desktop.y + usable - finder.bottom();
        assert!(above >= 12.0 && below > above, "{above} and {below}");
        assert_eq!((finder.y, finder.height), (notes.y, notes.height));
        let toast = os.notifications.toasts().next().unwrap();
        let toast = os.tree.window_rect(toast).unwrap();
        for (a, b) in [(finder, notes), (finder, toast), (notes, toast)] {
            assert_eq!(overlap_area(a, b), 0.0, "{a:?} and {b:?}");
        }
        assert_the_finder_shows_every_column(&os);
        assert_the_first_note_shows_whole(&os);
    }

    const PHONES: [(Size, usize); 3] = [
        (Size::new(320.0, 640.0), 3),
        (Size::new(375.0, 700.0), 5),
        (Size::new(390.0, 844.0), 5),
    ];

    fn file_rows_in_sight(os: &MiniOs) -> usize {
        let (_, _, _, table) = finder(os);
        let table_rect = os.tree.window_rect(table).unwrap();
        let (_, notes) = first_two(os);
        let rows = os.tree.get::<TableView>(table).unwrap().displayed_rows();
        (0..rows.len())
            .filter(|&row| {
                let top = table_rect.y + TABLE_HEADER + row as f32 * TABLE_ROW;
                top + TABLE_ROW <= (table_rect.bottom() - 1.0).min(notes.y)
            })
            .count()
    }

    #[test]
    fn a_narrow_desktop_opens_with_files_in_sight() {
        for (viewport, rows) in PHONES.into_iter().chain([
            (Size::new(375.0, 553.0), 3),
            (Size::new(430.0, 740.0), 5),
            (Size::new(599.0, 800.0), 5),
        ]) {
            let (os, _text) = setup_at(viewport);
            let in_sight = file_rows_in_sight(&os);
            assert!(in_sight >= rows, "{in_sight} rows at {viewport:?}");

            let desktop = os.desktop_rect();
            let (finder, notes) = first_two(&os);
            assert_eq!(overlap_area(finder, notes), 0.0, "{finder:?} {notes:?}");
            for window in [finder, notes] {
                assert!(window.x >= desktop.x && window.right() <= desktop.right());
                assert!(window.y >= desktop.y);
                assert!(window.bottom() <= desktop.bottom() - DESKTOP_DOCK);
            }
            let NotesWindow {
                new, delete, area, ..
            } = notes_window(&os, 0);
            for button in [new, delete] {
                let button = os.tree.window_rect(button).unwrap();
                assert!(button.width >= 24.0 && button.height >= 24.0, "{button:?}");
                assert_eq!(overlap_area(button, notes), button.width * button.height);
            }
            let first_line = os.tree.window_rect(area).unwrap().y + 24.0;
            assert!(first_line <= notes.bottom(), "{first_line} in {notes:?}");
        }
    }

    #[test]
    fn the_first_toast_leaves_the_files_and_the_beginning_of_the_note_free_on_phones() {
        for viewport in PHONES.map(|(viewport, _)| viewport).into_iter().chain([
            Size::new(320.0, 568.0),
            Size::new(375.0, 553.0),
            Size::new(430.0, 600.0),
            Size::new(599.0, 800.0),
        ]) {
            let (os, _text) = setup_at(viewport);
            let toast = os.notifications.toasts().next().unwrap();
            let toast = os.tree.window_rect(toast);
            assert_eq!(toast.is_some(), viewport.height >= 640.0, "{viewport:?}");
            let toast = toast.unwrap_or_default();
            let (_, _, _, table) = finder(&os);
            let table = os.tree.window_rect(table).unwrap();
            let rows = Rect::new(
                table.x,
                table.y + TABLE_HEADER,
                table.width,
                table.height - TABLE_HEADER,
            );
            let NotesWindow {
                new, delete, area, ..
            } = notes_window(&os, 0);
            let area = os.tree.window_rect(area).unwrap();
            let first_line = Rect::new(area.x, area.y, area.width, 24.0);
            for free in [rows, first_line] {
                assert_eq!(overlap_area(toast, free), 0.0, "{toast:?} at {viewport:?}");
            }
            for button in [new, delete] {
                let rect = os.tree.window_rect(button).unwrap();
                assert_eq!(overlap_area(toast, rect), 0.0, "{toast:?} at {viewport:?}");
                let hit = os.tree.hit_test(center_of(&os.tree, button));
                assert_eq!(hit, Some(button), "at {viewport:?}");
            }
        }
    }

    #[test]
    fn the_first_toast_never_takes_a_click_meant_for_a_compact_windows_controls() {
        let (_, mut text) = setup();
        let mut shown_or_not = [false; 2];
        for (width, height) in [320, 375, 430, 480, 500, 599]
            .into_iter()
            .flat_map(|width| (576..=860).step_by(16).map(move |height| (width, height)))
            .chain([(480, 632), (480, 635), (500, 634), (375, 553)])
        {
            let viewport = Size::new(width as f32, height as f32);
            let mut os = MiniOs::new();
            os.prepare(viewport, &mut text);
            let (_, _, search, _) = finder(&os);
            let NotesWindow { new, delete, .. } = notes_window(&os, 0);
            for control in [search, new, delete] {
                let hit = os.tree.hit_test(center_of(&os.tree, control));
                assert_eq!(hit, Some(control), "at {viewport:?}");
            }
            let toast = (os.notifications.toasts()).find_map(|t| os.tree.window_rect(t));
            shown_or_not[usize::from(toast.is_some())] = true;
            if let Some(toast) = toast {
                let (finder, notes) = first_two(&os);
                assert_eq!(overlap_area(toast, finder), 0.0, "at {viewport:?}");
                let first_line = os.tree.window_rect(notes_window(&os, 0).area).unwrap().y + 24.0;
                assert!(toast.y >= first_line.max(notes.y), "at {viewport:?}");
            }
            assert_eq!(os.notifications.items()[0].title, "Welcome");
            assert_eq!(os.notifications.unread(), 1);
        }
        assert_eq!(shown_or_not, [true, true]);
    }

    #[test]
    fn from_600_a_narrowed_finder_keeps_its_search_field_whole_below_open() {
        let narrow = |os: &mut MiniOs, text: &mut TextStore, viewport: Size, width: f32| {
            let (window, ..) = finder(os);
            os.prepare(viewport, text);
            os.tree.update::<InnerWindow, _>(window, |w, cx| {
                let frame = Rect::new(20.0, 20.0, width, 300.0);
                w.set_placement(cx, WindowPlacement::Frame(frame));
            });
            os.prepare(viewport, text);
        };
        let toolbar = |os: &MiniOs| {
            let (_, _, search, table) = finder(os);
            let [open, search, table] =
                [open_button(os), search, table].map(|id| os.tree.window_rect(id).unwrap());
            (open, search, table.y)
        };
        let (compact, tablet) = (Size::new(599.0, 800.0), Size::new(600.0, 800.0));
        for viewport in [tablet, LAPTOP] {
            let (mut os, mut text) = setup_at(viewport);
            narrow(&mut os, &mut text, viewport, 375.0);
            let (open, search, table) = toolbar(&os);
            assert_eq!(search.width, FINDER_SEARCH_WIDTH, "at {viewport:?}");
            assert!(search.y >= open.bottom() && table >= search.bottom());
        }
        for width in [290.0, 375.0, 480.0] {
            let (mut os, mut text) = setup_at(tablet);
            narrow(&mut os, &mut text, tablet, width);
            let from_600 = toolbar(&os);
            narrow(&mut os, &mut text, compact, width);
            let below_600 = toolbar(&os);
            os.prepare(tablet, &mut text);
            assert_eq!(toolbar(&os), from_600, "{width} after 599 pt");
            os.prepare(compact, &mut text);
            assert_eq!(toolbar(&os), below_600, "{width} after 600 pt");
        }
    }

    #[test]
    fn open_and_search_share_a_line_in_a_narrow_finder() {
        for (viewport, _) in PHONES {
            let (os, _text) = setup_at(viewport);
            let (_, sidebar, search, table) = finder(&os);
            let [sidebar, open, search, table] = [sidebar, open_button(&os), search, table]
                .map(|id| os.tree.window_rect(id).unwrap());
            let middle = |r: Rect| r.y + r.height / 2.0;
            assert!((middle(open) - middle(search)).abs() <= 0.5, "{viewport:?}");
            assert!(open.x >= sidebar.right() && open.right() < search.x);
            assert!(search.right() <= table.right(), "{search:?} {table:?}");
            let (wide, _text) = setup();
            let whole_button = wide.tree.window_rect(open_button(&wide)).unwrap();
            assert_eq!(
                (open.width, open.height),
                (whole_button.width, whole_button.height)
            );
            for control in [open, search] {
                assert!(control.width >= 24.0 && control.height >= 24.0);
            }
            assert!(search.width >= FINDER_SEARCH_MIN_WIDTH, "{search:?}");
        }
    }

    #[test]
    fn a_window_left_elsewhere_keeps_its_frame_and_the_other_avoids_it() {
        use noa_gpui_core::ViewState;
        let restored = |window: &str, frame: &str| {
            let (_, mut text) = setup();
            let mut os = MiniOs::new();
            os.tree.restore_view_state(ViewState::from_iter([(
                format!("minios.{window}"),
                format!("placement:frame;frame:{frame}"),
            )]));
            os.prepare(LAPTOP, &mut text);
            os
        };
        let os = restored("Finder", "700,60,520,300");
        let desktop = os.desktop_rect();
        let (left, other) = first_two(&os);
        assert_eq!(left, Rect::new(700.0, desktop.y + 60.0, 520.0, 300.0));
        let (_, _, _, table) = finder(&os);
        let columns = os.tree.get::<TableView>(table).unwrap().visible_columns();
        assert_eq!(columns, [0, 1, 2], "its columns are left alone");
        assert_eq!((other.width, other.height), (610.0, 388.0));
        assert_eq!(overlap_area(left, other), 0.0, "{left:?} {other:?}");

        let os = restored("Notes", "20,200,470,300");
        let (other, left) = first_two(&os);
        assert_eq!(left, Rect::new(20.0, desktop.y + 200.0, 470.0, 300.0));
        assert_eq!((other.width, other.height), (634.0, 388.0));
        assert_eq!(overlap_area(left, other), 0.0, "{left:?} {other:?}");
        assert_the_finder_shows_every_column(&os);
    }

    #[test]
    fn the_first_windows_leave_an_open_notification_panel_clear() {
        let (_, mut text) = setup();
        let mut os = MiniOs::new();
        os.notifications
            .open(&mut os.tree, &mut text, Rect::default());
        os.prepare(Size::new(1920.0, 1080.0), &mut text);
        let panel = os.notifications.panel().unwrap();
        let panel = os.tree.window_rect(panel).unwrap();
        let (finder, notes) = first_two(&os);
        assert_eq!((finder.width, notes.width), (880.0, 760.0));
        for window in [finder, notes] {
            assert_eq!(overlap_area(window, panel), 0.0, "{window:?} {panel:?}");
        }
    }

    #[test]
    fn below_1040_points_the_first_windows_keep_their_smaller_sizes() {
        for (width, finder_size, notes_size) in [
            (1039.0, (520.0, 300.0), (470.0, 300.0)),
            (1040.0, (520.0, 338.0), (484.0, 338.0)),
        ] {
            let (os, _text) = setup_at(Size::new(width, 720.0));
            let (finder, notes) = first_two(&os);
            assert_eq!((finder.width, finder.height), finder_size, "{width}");
            assert_eq!((notes.width, notes.height), notes_size, "{width}");
        }
    }

    #[test]
    fn the_header_leads_to_the_other_demos_and_escape_returns_to_the_window() {
        use crate::a11y_audit::control_named;
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let (mut os, mut text) = setup();
        let notes = os.manager.active().unwrap();
        for (name, demo) in [
            ("Benchmark demo", DemoScene::Benchmark),
            ("UI Catalog demo", DemoScene::Catalog),
        ] {
            let button = control_named(&os.tree, name);
            click(&mut os, &mut text, button);
            assert_eq!(os.take_demo_switch(), Some(demo));
        }
        assert!(os.tree.is_hidden(os.header.tools));
        assert!(!os.tree.is_hidden(os.header.status));

        key(&mut os, &mut text, Key::F2, CTRL);
        key(&mut os, &mut text, Key::Tab, shift);
        let shown = control_named(&os.tree, "Mini OS demo");
        assert_eq!(os.tree.focused(), Some(shown));
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(focus_in(&os, notes));
        os.tree.set_focus(Some(shown));
        key(&mut os, &mut text, Key::F6, Modifiers::default());
        assert_eq!(os.tree.focused(), Some(os.menu_bar));

        let phone = Size::new(320.0, 640.0);
        os.prepare(phone, &mut text);
        assert!(os.tree.is_hidden(os.header.status));
        let key = |os: &mut MiniOs, text: &mut TextStore, key, modifiers| {
            os.dispatch(Event::KeyDown { key, modifiers }, text);
            os.prepare(phone, text);
        };
        key(&mut os, &mut text, Key::Tab, shift);
        let button = control_named(&os.tree, "Demo: Mini OS");
        assert_eq!(os.tree.focused(), Some(button));
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        let menu = os.tree.focused().unwrap();
        assert!(os.tree.get::<Menu>(menu).is_some());
        for (k, modifiers) in [
            (Key::F2, CTRL),
            (Key::F3, CTRL),
            (Key::F6, Modifiers::default()),
        ] {
            key(&mut os, &mut text, k, modifiers);
            assert_eq!(os.tree.focused(), Some(menu), "{k:?} stranded the menu");
        }
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(!os.tree.contains(menu));
        assert_eq!(os.tree.focused(), Some(button));
        key(&mut os, &mut text, Key::Escape, Modifiers::default());
        assert!(focus_in(&os, notes));

        os.tree.set_focus(Some(button));
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        key(&mut os, &mut text, Key::ArrowUp, Modifiers::default());
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        assert_eq!(os.take_demo_switch(), Some(DemoScene::Catalog));
    }

    #[test]
    fn the_header_shows_what_draws_the_screen() {
        let (mut os, mut text) = setup();
        os.frame_presented(&FrameReport {
            backend: "Metal",
            viewport: noa_gpui_platform::noa_gpui_render_wgpu::Viewport {
                width: 1100,
                height: 720,
                scale_factor: 1.0,
            },
            stats: Default::default(),
            cpu: std::time::Duration::from_millis(1),
        });
        os.before_frame(&mut text);
        let status = os.tree.get::<Label>(os.header.status).unwrap().text();
        assert!(status.starts_with("Metal · "), "{status}");
    }

    #[test]
    fn settings_change_contrast_and_motion() {
        let (mut os, mut text) = setup();
        let boxes = |os: &MiniOs| {
            let App::Settings {
                contrast, motion, ..
            } = os.apps.last().unwrap().1
            else {
                panic!("Settings opened last");
            };
            [contrast, motion]
        };
        let checked = |os: &MiniOs| {
            boxes(os).map(|id| os.tree.get::<Checkbox>(id).unwrap().state() == CheckState::On)
        };
        let set = |os: &MiniOs| [os.tree.theme().increased_contrast, os.tree.reduces_motion()];
        os.launch("Settings");
        os.prepare(VIEWPORT, &mut text);
        let window = os.apps.last().unwrap().0;
        let frame = os.tree.window_rect(window).unwrap();
        assert_eq!((frame.width, frame.height), (360.0, 420.0));
        for id in boxes(&os) {
            assert!(os.tree.window_rect(id).unwrap().bottom() <= frame.bottom());
        }
        assert_eq!(set(&os), [false, false]);
        let [contrast, motion] = boxes(&os);
        click(&mut os, &mut text, contrast);
        assert_eq!((set(&os), checked(&os)), ([true, false], [true, false]));
        click(&mut os, &mut text, motion);
        assert_eq!((set(&os), checked(&os)), ([true, true], [true, true]));
        click(&mut os, &mut text, contrast);
        assert_eq!((set(&os), checked(&os)), ([false, true], [false, true]));

        os.manager.close(&mut os.tree, &mut text, window);
        os.closed(window);
        os.launch("Settings");
        assert_eq!(checked(&os), [false, true], "opened again");

        let window = os.apps.last().unwrap().0;
        os.tree.update::<InnerWindow, _>(window, |w, cx| {
            let small = Rect::new(20.0, 20.0, 360.0, 200.0);
            w.set_placement(cx, WindowPlacement::Frame(small));
        });
        os.prepare(VIEWPORT, &mut text);
        let scroll = os.tree.children(window)[0];
        let layout = os.tree.layout(scroll).unwrap();
        assert!(layout.content_size.height > layout.rect.height + 100.0);
    }

    #[test]
    fn the_switcher_does_not_take_the_focus_from_an_alert_or_a_menu() {
        let (mut os, mut text) = setup();
        let notes = os.manager.active();
        os.about();
        os.prepare(VIEWPORT, &mut text);
        let about = os.about.unwrap();
        hold(&mut os, &mut text, ALT);
        key(&mut os, &mut text, Key::Tab, ALT);
        assert!(!os.switcher.is_open());
        hold(&mut os, &mut text, Modifiers::default());
        assert!(focus_in(&os, about), "the alert keeps the focus");
        assert_eq!(os.manager.active(), notes);
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        os.tree.animate(5.0, &mut text);
        os.prepare(VIEWPORT, &mut text);

        key(&mut os, &mut text, Key::F2, CTRL);
        key(&mut os, &mut text, Key::Enter, Modifiers::default());
        let open = |os: &MiniOs| os.tree.get::<MenuBar>(os.menu_bar).unwrap().open_menu();
        assert_eq!(open(&os), Some(0));
        key(&mut os, &mut text, Key::Tab, ALT);
        assert!(!os.switcher.is_open(), "over an open menu");
        key(&mut os, &mut text, Key::Escape, Modifiers::default());

        let bell = os.bell;
        click(&mut os, &mut text, bell);
        key(&mut os, &mut text, Key::Tab, ALT);
        assert!(!os.switcher.is_open(), "over the notification panel");
        assert!(os.notifications.is_open());
        assert_eq!(os.manager.active(), notes);
    }

    #[test]
    fn the_switcher_shows_every_window_whole_on_a_phone_and_after_a_resize() {
        let phone = Size::new(320.0, 640.0);
        let (mut os, mut text) = setup_at(LAPTOP);
        for app in ["Calculator", "Settings", "Notes"] {
            os.launch(app);
        }
        os.prepare(LAPTOP, &mut text);
        let tab = Event::KeyDown {
            key: Key::Tab,
            modifiers: ALT,
        };
        os.dispatch(tab, &mut text);
        for viewport in [LAPTOP, phone, LAPTOP] {
            os.prepare(viewport, &mut text);
            let desktop = os.desktop_rect();
            let view = os.switcher.view().unwrap();
            let shown = os.tree.window_rect(view).unwrap();
            assert!(
                shown.x >= desktop.x && shown.right() <= desktop.right(),
                "{shown:?} at {viewport:?}"
            );
            assert!(
                shown.y >= desktop.y && shown.bottom() <= desktop.bottom(),
                "{shown:?} at {viewport:?}"
            );
        }
        os.prepare(phone, &mut text);
        let view = os.switcher.view().unwrap();
        let shown = os.tree.window_rect(view).unwrap();
        let items = os.tree.get::<SwitcherView>(view).unwrap().items();
        let (last, last_window) = (items.len() - 1, items.last().unwrap().window);
        assert_eq!(last, 4);
        let pos = Point::new(shown.x + 60.0, shown.bottom() - 60.0);
        let button = PointerButton::Primary;
        os.dispatch(Event::PointerMove { pos }, &mut text);
        assert_eq!(
            os.tree.get::<SwitcherView>(view).unwrap().selected(),
            last,
            "the first tile of the third row"
        );
        os.dispatch(Event::PointerDown { pos, button }, &mut text);
        assert_eq!(os.manager.active(), Some(last_window));
    }

    #[test]
    fn the_switcher_reaches_every_window_where_not_all_rows_fit() {
        let phone = Size::new(320.0, 480.0);
        let (mut os, mut text) = setup_at(phone);
        for _ in 0..12 {
            os.launch("Notes");
        }
        os.prepare(phone, &mut text);
        let press = |os: &mut MiniOs, text: &mut TextStore, key, modifiers| {
            os.dispatch(Event::KeyDown { key, modifiers }, text);
            os.prepare(phone, text);
        };
        press(&mut os, &mut text, Key::Tab, ALT);
        let view = os.switcher.view().unwrap();
        let n = os.tree.get::<SwitcherView>(view).unwrap().items().len();
        let (desktop, shown) = (os.desktop_rect(), os.tree.window_rect(view).unwrap());
        assert!(n > 8, "{n}");
        assert!(
            shown.y >= desktop.y && shown.bottom() <= desktop.bottom(),
            "{shown:?} in {desktop:?}"
        );
        let selected = |os: &MiniOs| os.tree.get::<SwitcherView>(view).unwrap().selected();
        assert_eq!(selected(&os), 1);
        for (arrow, chosen) in [
            (Key::ArrowUp, 1),
            (Key::ArrowDown, 3),
            (Key::ArrowDown, 5),
            (Key::ArrowUp, 3),
        ] {
            press(&mut os, &mut text, arrow, ALT);
            assert_eq!(selected(&os), chosen, "{arrow:?}");
        }
        for _ in 0..n {
            press(&mut os, &mut text, Key::ArrowDown, ALT);
        }
        assert_eq!(selected(&os), n - 1);
        os.prepare(phone, &mut text);
        let v = os.tree.get::<SwitcherView>(view).unwrap();
        assert!(v.title_layout(n - 1).is_some(), "the last window is drawn");
        let last_window = v.items()[n - 1].window;
        let pos = Point::new(shown.right() - 60.0, shown.y + 60.0);
        let delta = Point::new(0.0, 10_000.0);
        let glide = false;
        os.dispatch(Event::Wheel { pos, delta, glide }, &mut text);
        os.dispatch(Event::PointerMove { pos }, &mut text);
        assert_eq!(selected(&os), 1, "the wheel went back to the first row");
        let backwards = Modifiers { shift: true, ..ALT };
        press(&mut os, &mut text, Key::Tab, backwards);
        press(&mut os, &mut text, Key::Tab, backwards);
        assert_eq!(selected(&os), n - 1);
        press(&mut os, &mut text, Key::Enter, ALT);
        assert_eq!(os.manager.active(), Some(last_window));
    }

    #[test]
    fn a_window_zoomed_before_the_screen_shrank_comes_back_within_reach() {
        let phone = Size::new(390.0, 844.0);
        for from_the_menu in [true, false] {
            let (mut os, mut text) = setup_at(LAPTOP);
            let window = os.manager.active().unwrap();
            os.manager.zoom(&mut os.tree, window);
            os.prepare(LAPTOP, &mut text);
            os.prepare(phone, &mut text);
            if from_the_menu {
                os.menu_chosen(2, 1, &mut text);
            } else {
                let title_bar = os.tree.window_rect(window).unwrap();
                let pos = Point::new(title_bar.x + 200.0, title_bar.y + 10.0);
                let button = PointerButton::Primary;
                for _ in 0..2 {
                    os.dispatch(Event::PointerDown { pos, button }, &mut text);
                    os.dispatch(Event::PointerUp { pos, button }, &mut text);
                }
            }
            os.prepare(phone, &mut text);
            let placement = os.tree.get::<InnerWindow>(window).unwrap().placement();
            assert!(matches!(placement, WindowPlacement::Frame(_)));
            let frame = frame_on_desktop(&os, window);
            let case = format!("from the menu: {from_the_menu}");
            assert_whole_on_the_desktop(&os, frame, &case);
        }
    }

    #[test]
    fn removing_notifications_from_the_keyboard_goes_on_to_the_next_one() {
        let (mut os, mut text) = setup();
        os.notify(&mut text, "Notes", "Saved", "Shopping list");
        os.notify(&mut text, "Finder", "Copied", "3 files");
        let desktop = os.desktop_rect();
        os.notifications.open(&mut os.tree, &mut text, desktop);
        os.prepare(VIEWPORT, &mut text);
        let middle = os.notifications.remove_button(1);
        os.tree.set_focus(middle);
        for (left, next_below_or_last) in [(["Welcome", "Copied"].as_slice(), 0), (&["Copied"], 0)]
        {
            key(&mut os, &mut text, Key::Space, Modifiers::default());
            let titles: Vec<&str> = (os.notifications.items().iter())
                .map(|n| n.title.as_str())
                .collect();
            assert_eq!(titles, left);
            let next = os.notifications.remove_button(next_below_or_last);
            assert_eq!(os.tree.focused(), next, "{left:?}");
        }
    }

    #[test]
    fn test_notifications_are_numbered_by_how_many_were_sent() {
        let (mut os, mut text) = setup();
        let send_test = |os: &mut MiniOs, text: &mut TextStore| {
            os.menu_chosen(0, 5, text);
            os.notifications.items().last().unwrap().body.clone()
        };
        let numbered = |n: u32| format!("This is test notification number {n}.");
        assert_eq!(send_test(&mut os, &mut text), numbered(1));
        assert_eq!(send_test(&mut os, &mut text), numbered(2));
        os.notifications.clear(&mut os.tree, &mut text);
        assert_eq!(send_test(&mut os, &mut text), numbered(3));
    }
}
