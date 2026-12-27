use std::sync::LazyLock;

use noa_gpui_core::style::{
    AlignItems, Display, FlexDirection, FlexWrap, GridTemplateComponent, LengthPercentage,
    Rect as LayoutRect, RepetitionCount, Size as LayoutSize, auto, fr, length, minmax, percent,
    repeat,
};
use noa_gpui_core::widgets::{
    Container, DisclosureGroup, GroupBox, Kbd, Label, ScrollView, ScrollerStyle, Separator,
};
use noa_gpui_core::{
    Corner, Event, EventCx, Key, Length, MeasureCx, MeasureInput, PaintCx, PointerButton, Role,
    Shortcut, ShortcutPressed, Style, StylePatch, UiTree, Widget, WidgetId,
};
use noa_gpui_scene::{Border, Color, Rect, Size, TextLayoutId, VectorIcon};
use noa_gpui_text::{TextStore, TextStyle};

use crate::assets::Assets;
use crate::header::{HEADER_BUTTON, HEADER_FOCUS, HEADER_PAD, ON_HEADER, ON_HEADER_MUTED};

pub const DIVIDER: Role = Role::Separator;

pub type NominalWidth = f32;

pub struct Kit<'a> {
    pub tree: &'a mut UiTree,
    pub assets: &'a Assets,
    pub grid: WidgetId,
    /// Wakes the event loop, for sections that load in the background (`None` when
    /// drawing without a window).
    pub waker: Option<noa_gpui_platform::Waker>,
    /// The cards' captions, which name the API they show: the command palette finds
    /// the section by them.
    pub captions: Vec<String>,
    pub cards: Vec<(WidgetId, NominalWidth)>,
}

impl Kit<'_> {
    pub fn written(&self, shortcut: Shortcut) -> String {
        shortcut.label(self.tree.shortcut_glyphs())
    }

    /// Returns the content box.
    pub fn card(&mut self, caption: &str) -> WidgetId {
        self.wide_card(caption, CARD_WIDTH)
    }

    pub fn wide_card(&mut self, caption: &str, nominal: NominalWidth) -> WidgetId {
        self.captions.push(caption.to_owned());
        let content = card_sized(self.tree, self.grid, caption, nominal);
        let card = self.tree.parent(content).expect("a card holds its content");
        self.cards.push((card, nominal));
        content
    }
}

impl Kit<'_> {
    /// A [`wide_card`](Self::wide_card) whose content is as wide as it is made and no
    /// less: in a window narrower than that, the content scrolls sideways inside the
    /// card instead of pushing the card (and the page) wider than the window.
    pub fn scrolling_card(&mut self, caption: &str, width: f32) -> WidgetId {
        let card = self.wide_card(caption, width);
        self.scrolling_box(card)
    }

    /// A horizontal scroll strip inside an existing card: wide content scrolls sideways
    /// with a visible bar when the card narrows, while siblings (such as a result line)
    /// stay pinned to the card's width below it.
    pub fn scrolling_box(&mut self, card: WidgetId) -> WidgetId {
        // A flex basis of nothing, grown to the row, keeps the scrolling content from
        // setting the card's least width.
        let row = self.tree.insert(
            Some(card),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::STRETCH,
                size: LayoutSize {
                    width: percent(1.0),
                    height: auto(),
                },
                ..Default::default()
            }),
        );
        let scroll = self.tree.insert(
            Some(row),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                flex_basis: length(0.0),
                flex_grow: 1.0,
                min_size: LayoutSize {
                    width: length(0.0),
                    height: auto(),
                },
                ..Default::default()
            })
            .horizontal(true)
            .vertical(false)
            .scroller_style(ScrollerStyle::Legacy),
        );
        self.tree.insert(
            Some(scroll),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::START,
                gap: gap(0.0, 8.0),
                ..Default::default()
            }),
        )
    }

    pub fn widen_into_the_padding(&mut self, scrolling_box: WidgetId, by: f32) {
        let scroll = self.tree.parent(scrolling_box);
        let row = scroll.and_then(|scroll| self.tree.parent(scroll));
        let mut wider = StylePatch::EMPTY;
        wider.width = Some(Length::Auto);
        wider.align_self = Some(AlignItems::STRETCH);
        wider.margin[1] = Some(Length::Px(-by));
        self.tree
            .set_inline_style(row.expect("a scrolling box stands in a row"), wider);
    }
}

/// A muted, wrapping line reporting an example's latest event or state (`label: value`).
pub fn result_label(tree: &mut UiTree, parent: WidgetId, label: &str, value: &str) -> WidgetId {
    tree.insert(
        Some(parent),
        Label::new(format!("{label}: {value}"))
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    )
}

/// Updates a [`result_label`] keeping its `label:` prefix.
pub fn set_result(tree: &mut UiTree, id: WidgetId, label: &str, value: impl std::fmt::Display) {
    let text = format!("{label}: {value}");
    tree.update::<Label, _>(id, |l, cx| l.set_text(cx, text));
}

/// Makes `widget`'s width a maximum of `max` points: it is as wide as its row, up to
/// that, so a field sized for a wide window shrinks with a narrow card.
pub fn fluid_width(tree: &mut UiTree, max: f32, widget: WidgetId) {
    let mut style = StylePatch::EMPTY;
    style.width = Some(Length::Percent(1.0));
    style.max_width = Some(Length::Px(max));
    tree.set_inline_style(widget, style);
}

pub const CARD_WIDTH: f32 = 300.0;
/// The space between cards, across and down.
pub const CARD_GAP: f32 = 16.0;

pub fn fit_card(tree: &mut UiTree, card: WidgetId, width: f32) {
    let mut style = StylePatch::EMPTY;
    style.width = Some(Length::Auto);
    style.flex_basis = Some(Length::Percent(1.0));
    style.max_width = Some(Length::Px(width));
    tree.set_inline_style(card, style);
}

const WIDEST_ONE_COLUMN_CARD: NominalWidth = 360.0;
const WIDEST_TWO_COLUMN_CARD: NominalWidth = 600.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardColumns {
    page_width: f32,
    pub count: usize,
}

impl CardColumns {
    pub fn on_page(page_width: f32, compact: bool) -> Self {
        let fitting = columns_fitting(page_width, CARD_WIDTH);
        Self {
            page_width,
            count: if compact { 1 } else { fitting },
        }
    }

    fn spanned(nominal: NominalWidth) -> usize {
        if nominal <= WIDEST_ONE_COLUMN_CARD {
            1
        } else if nominal <= WIDEST_TWO_COLUMN_CARD {
            2
        } else {
            3
        }
    }

    pub fn card_width(self, nominal: NominalWidth) -> f32 {
        let column = share_of(self.page_width, self.count);
        let spanned = if nominal <= column {
            1
        } else {
            Self::spanned(nominal)
        };
        if spanned >= self.count {
            return self.page_width;
        }
        spanned as f32 * (column + CARD_GAP) - CARD_GAP
    }

    pub fn half_width(self) -> f32 {
        share_of(self.page_width, 2)
    }

    pub fn halves_suit(self, cards: &[(WidgetId, NominalWidth)]) -> bool {
        let mut nominals = cards.iter().map(|(_, nominal)| *nominal);
        self.count == 3 && cards.len() >= 2 && nominals.all(|n| Self::spanned(n) == 2)
    }
}

fn columns_fitting(page_width: f32, least_column: f32) -> usize {
    let fitting = (page_width + CARD_GAP) / (least_column + CARD_GAP);
    (fitting as usize).max(1)
}

fn share_of(page_width: f32, columns: usize) -> f32 {
    const STEPS_THAT_ADD_UP_WITHOUT_ROUNDING: f32 = 64.0;
    let share = (page_width - CARD_GAP * (columns - 1) as f32) / columns as f32;
    (share * STEPS_THAT_ADD_UP_WITHOUT_ROUNDING).floor() / STEPS_THAT_ADD_UP_WITHOUT_ROUNDING
}

pub type GuideEntry = (&'static str, &'static str);

pub const LEAD_WIDTH: f32 = 500.0;
const GUIDE_ROWS_SHOWN_UNFOLDED: usize = 3;
const GUIDE_ROWS_SHOWN_UNFOLDED_IN_A_NARROW_COLUMN: usize = 2;
const NARROW_GUIDE_COLUMN: f32 = 320.0;

pub struct Section {
    pub section: WidgetId,
    pub grid: WidgetId,
    pub guide: Option<FoldingGuide>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuideColumns {
    One,
    Halves,
    LikeCards(CardColumns),
}

impl GuideColumns {
    fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Halves => 2,
            Self::LikeCards(columns) => columns.count,
        }
    }

    fn grid_style(self) -> Style {
        let equal_shares = |count| vec![repeat(count, vec![minmax(length(0.0), fr(1.0))])];
        let columns = match self {
            Self::One => equal_shares(1),
            Self::Halves => equal_shares(2),
            Self::LikeCards(columns) => columns_filling(columns.page_width, CARD_WIDTH),
        };
        Style {
            display: Display::Grid,
            grid_template_columns: columns,
            align_items: AlignItems::START,
            gap: gap(CARD_GAP, 12.0),
            ..Default::default()
        }
    }
}

pub fn columns_filling(page_width: f32, least_column: f32) -> Vec<GridTemplateComponent<String>> {
    let share = share_of(page_width, columns_fitting(page_width, least_column));
    let column = minmax(length(least_column.min(share)), length(share));
    vec![repeat(RepetitionCount::AutoFill, vec![column])]
}

pub struct FoldingGuide {
    unfolded_in: WidgetId,
    pub fold: WidgetId,
    pub entries: WidgetId,
    entry_count: usize,
    columns: GuideColumns,
    folded: bool,
}

impl FoldingGuide {
    pub fn set_columns(&mut self, tree: &mut UiTree, columns: GuideColumns) {
        if columns != self.columns {
            self.columns = columns;
            tree.update::<Container, _>(self.entries, |c, cx| {
                c.set_style(cx, columns.grid_style());
            });
        }
    }

    pub fn folds_in(&self, page_width: f32) -> bool {
        let rows = if page_width < NARROW_GUIDE_COLUMN {
            GUIDE_ROWS_SHOWN_UNFOLDED_IN_A_NARROW_COLUMN
        } else {
            GUIDE_ROWS_SHOWN_UNFOLDED
        };
        self.entry_count > self.columns.count() * rows
    }

    pub fn is_folded(&self) -> bool {
        self.folded
    }
}

pub fn section(
    tree: &mut UiTree,
    parent: WidgetId,
    title: &str,
    lead: &str,
    guide: &[GuideEntry],
) -> Section {
    let section = tree.insert(
        Some(parent),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            flex_shrink: 0.0,
            ..Default::default()
        }),
    );
    tree.insert(
        Some(section),
        Label::new(title).font_size(24.0).weight(700).wrap(true),
    );
    let text_box = tree.insert(
        Some(section),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 12.0),
            padding: LayoutRect {
                left: zero(),
                right: zero(),
                top: zero(),
                bottom: length(8.0),
            },
            ..Default::default()
        }),
    );
    let lead = tree.insert(Some(text_box), Label::new(lead).wrap(true));
    fluid_width(tree, LEAD_WIDTH, lead);
    let guide = (!guide.is_empty()).then(|| guide_in(tree, text_box, guide));
    let grid = tree.insert(
        Some(section),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::STRETCH,
            gap: gap(CARD_GAP, CARD_GAP),
            ..Default::default()
        }),
    );
    Section {
        section,
        grid,
        guide,
    }
}

fn guide_in(tree: &mut UiTree, parent: WidgetId, guide: &[GuideEntry]) -> FoldingGuide {
    let glyphs = tree.shortcut_glyphs();
    let unfolded_in = tree.insert(
        Some(parent),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        }),
    );
    let title = match guide.len() {
        1 => "Guide · 1 entry".to_owned(),
        entries => format!("Guide · {entries} entries"),
    };
    let fold = tree.insert(Some(unfolded_in), DisclosureGroup::new(title));
    let mut in_line_with_the_cards = StylePatch::EMPTY;
    in_line_with_the_cards.padding[3] = Some(Length::Px(0.0));
    tree.set_inline_style(fold, in_line_with_the_cards);
    tree.set_hidden(fold, true);
    let columns = GuideColumns::One;
    let entries = tree.insert(
        Some(unfolded_in),
        Container::new(columns.grid_style()).clip(true),
    );
    for &(action, effect) in guide {
        let entry = tree.insert(
            Some(entries),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                gap: gap(0.0, 2.0),
                min_size: LayoutSize {
                    width: length(0.0),
                    height: auto(),
                },
                ..Default::default()
            }),
        );
        let keys_and_words = tree.insert(Some(entry), Container::new(row_style(4.0)));
        for (index, piece) in action.split(['[', ']']).enumerate() {
            if index % 2 == 1 {
                let shortcut = shortcut_written(piece, glyphs)
                    .expect("a guide writes keys as `shortcut_written` reads them");
                let keys = guide_keycaps(shortcut, glyphs);
                let names: Vec<&str> = keys.iter().map(|key| key.name.as_str()).collect();
                let keycaps = Kbd::new(keys.iter().map(|key| key.keycap.as_str()));
                let keycaps = tree.insert(Some(keys_and_words), keycaps);
                tree.set_accessible_label(keycaps, names.join("+"));
            } else if !piece.trim().is_empty() {
                tree.insert(
                    Some(keys_and_words),
                    Label::new(piece.trim())
                        .font_size(13.0)
                        .weight(600)
                        .wrap(true),
                );
            }
        }
        tree.insert(
            Some(entry),
            Label::new(effect)
                .font_size(13.0)
                .color(Role::Muted)
                .wrap(true),
        );
    }
    FoldingGuide {
        unfolded_in,
        fold,
        entries,
        entry_count: guide.len(),
        columns,
        folded: false,
    }
}

pub fn fold_guide(tree: &mut UiTree, guide: &mut FoldingGuide, folded: bool) {
    if folded == guide.folded {
        return;
    }
    let entries = tree
        .take_subtree(guide.entries)
        .expect("a guide keeps its entries");
    let home = if folded {
        guide.fold
    } else {
        guide.unfolded_in
    };
    guide.entries = tree.insert_subtree(Some(home), entries);
    tree.set_hidden(guide.fold, !folded);
    guide.folded = folded;
}

pub fn words_of_action(action: &str) -> String {
    let words: Vec<&str> = action.split(['[', ']']).step_by(2).collect();
    words.join(" ")
}

pub fn shortcut_written(keys: &str, glyphs: bool) -> Option<Shortcut> {
    let keys = match keys.split_once('|') {
        Some((on_apple, _)) if glyphs => on_apple,
        Some((_, elsewhere)) => elsewhere,
        None => keys,
    };
    let mut shortcut = Shortcut::key(Key::Other);
    for name in keys.split('+') {
        match name {
            "Cmd" => shortcut.command = true,
            "Ctrl" => shortcut.ctrl = true,
            "Shift" => shortcut.shift = true,
            "Option" => shortcut.alt = true,
            key => shortcut.key = key_named(key)?,
        }
    }
    Some(shortcut)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideKeycap {
    pub keycap: String,
    pub name: String,
}

pub fn guide_keycaps(shortcut: Shortcut, apple: bool) -> Vec<GuideKeycap> {
    let keycap = |keycap: &str, name: &str| GuideKeycap {
        keycap: keycap.to_owned(),
        name: name.to_owned(),
    };
    let named = |name: &str| keycap(name, name);
    let modifiers = Shortcut {
        key: Key::Other,
        ..shortcut
    };
    let mut keys: Vec<GuideKeycap> = modifiers
        .keys(apple)
        .iter()
        .map(|modifier| match modifier.as_str() {
            "⌃" => keycap("⌃", "Control"),
            "⌥" => keycap("⌥", "Option"),
            "⇧" => keycap("⇧", "Shift"),
            "⌘" => keycap("⌘", "Command"),
            name => named(name),
        })
        .collect();
    keys.extend(match shortcut.key {
        Key::ArrowLeft => Some(keycap("←", "Left Arrow")),
        Key::ArrowRight => Some(keycap("→", "Right Arrow")),
        Key::ArrowUp => Some(keycap("↑", "Up Arrow")),
        Key::ArrowDown => Some(keycap("↓", "Down Arrow")),
        Key::Enter if apple => Some(named("Return")),
        Key::Enter => Some(named("Enter")),
        Key::Backspace if apple => Some(named("Delete")),
        Key::Backspace => Some(named("Backspace")),
        Key::Delete if apple => Some(named("Forward Delete")),
        Key::Delete => Some(named("Delete")),
        Key::Escape => Some(keycap("Esc", "Escape")),
        Key::Tab => Some(named("Tab")),
        Key::Space => Some(named("Space")),
        Key::Home => Some(named("Home")),
        Key::End => Some(named("End")),
        Key::PageUp => Some(named("Page Up")),
        Key::PageDown => Some(named("Page Down")),
        Key::Char(character) => Some(named(&character.to_uppercase().to_string())),
        Key::ContextMenu | Key::Other => None,
        function => function
            .function_number()
            .map(|number| named(&format!("F{number}"))),
    });
    keys
}

fn key_named(name: &str) -> Option<Key> {
    let named = match name {
        "Return" => Key::Enter,
        "Escape" => Key::Escape,
        "Space" => Key::Space,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Up" => Key::ArrowUp,
        "Down" => Key::ArrowDown,
        "Left" => Key::ArrowLeft,
        "Right" => Key::ArrowRight,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        _ => {
            let function = name.strip_prefix('F').and_then(|n| n.parse().ok());
            if let Some(key) = function.and_then(Key::function) {
                return Some(key);
            }
            let mut characters = name.chars();
            return match (characters.next(), characters.next()) {
                (Some(character), None) => Some(Key::Char(character.to_ascii_lowercase())),
                _ => None,
            };
        }
    };
    Some(named)
}

fn card_sized(tree: &mut UiTree, grid: WidgetId, caption: &str, width: f32) -> WidgetId {
    let card = tree.insert(Some(grid), GroupBox::card("").width(width));
    fit_card(tree, card, width);
    let content = tree.insert(
        Some(card),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::START,
            gap: gap(0.0, 8.0),
            ..Default::default()
        }),
    );
    let Caption { code, prose } = Caption::read(caption);
    if code.is_empty() {
        tree.insert(Some(card), Separator::horizontal());
    } else {
        let plain: Vec<String> = code.iter().map(|c| on_one_line(c)).collect();
        let plain = plain.join("\n");
        divider_with_copy(tree, card, plain.clone());
        let lines = code.iter().flat_map(|c| c.split('\n'));
        let shown: Vec<String> = lines.map(with_tokens_kept_whole).collect();
        let label = tree.insert(
            Some(card),
            Label::new(shown.join("\n"))
                .font_family("monospace")
                .font_size(12.0)
                .color(Role::Text)
                .wrap(true),
        );
        tree.set_accessible_label(label, plain);
    }
    if !prose.is_empty() {
        tree.insert(
            Some(card),
            Label::new(prose)
                .font_size(12.0)
                .color(Role::Muted)
                .wrap(true),
        );
    }
    content
}

const DIVIDER_THICKNESS: f32 = 1.0;
const COPY_ABOVE_THE_DIVIDER: f32 = 12.0;
const COPY_BELOW_THE_DIVIDER: f32 = COPY_HEIGHT - COPY_ABOVE_THE_DIVIDER - DIVIDER_THICKNESS;
const DIVIDER_ENDS_BEFORE_COPY: f32 = 8.0;

fn divider_with_copy(tree: &mut UiTree, card: WidgetId, code: String) {
    let line = tree.insert(
        Some(card),
        Container::new(Style {
            align_items: AlignItems::START,
            gap: gap(DIVIDER_ENDS_BEFORE_COPY, 0.0),
            margin: LayoutRect {
                left: length(0.0),
                right: length(0.0),
                top: length(-COPY_ABOVE_THE_DIVIDER),
                bottom: length(-COPY_BELOW_THE_DIVIDER),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }),
    );
    let divider = tree.insert(Some(line), Separator::horizontal());
    let mut up_to_copy = StylePatch::EMPTY;
    up_to_copy.width = Some(Length::Auto);
    up_to_copy.flex_grow = Some(1.0);
    up_to_copy.margin[0] = Some(Length::Px(COPY_ABOVE_THE_DIVIDER));
    tree.set_inline_style(divider, up_to_copy);
    tree.insert(Some(line), CopyButton::new(code));
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Caption {
    code: Vec<String>,
    prose: String,
}

impl Caption {
    fn read(caption: &str) -> Self {
        if !caption.contains('`') {
            return Self {
                code: Vec::new(),
                prose: caption.to_owned(),
            };
        }
        let mut code = Vec::new();
        let mut prose = Vec::new();
        for (index, piece) in caption.split('`').enumerate() {
            if index % 2 == 1 {
                code.push(piece.to_owned());
            } else {
                let without_separators = piece.trim_matches([' ', '·']);
                if !without_separators.is_empty() {
                    prose.push(without_separators);
                }
            }
        }
        Self {
            code,
            prose: prose.join(" "),
        }
    }
}

fn on_one_line(code: &str) -> String {
    code.replace(",\n", ", ").replace('\n', "")
}

const WORD_JOINER: char = '\u{2060}';
const ZERO_WIDTH_SPACE: char = '\u{200B}';
const LONGEST_RUN_THAT_FITS_A_CARD: usize = 35;

fn with_tokens_kept_whole(code: &str) -> String {
    let breaks_a_token = |c: char| matches!(c, '…' | '-' | '–' | '/' | '"');
    let runs = code.split(' ').map(|run| {
        let long = run.chars().count() > LONGEST_RUN_THAT_FITS_A_CARD;
        let mut whole = String::with_capacity(run.len());
        let mut rest = run.chars().peekable();
        while let Some(c) = rest.next() {
            whole.push(c);
            let Some(&next) = rest.peek() else {
                break;
            };
            let between_calls = c == ')' && next == '.';
            let before_arguments = long && c == '(' && next != ')';
            if between_calls || before_arguments {
                whole.push(ZERO_WIDTH_SPACE);
            }
            if breaks_a_token(c) || breaks_a_token(next) {
                whole.push(WORD_JOINER);
            }
        }
        let tokens = whole
            .split(ZERO_WIDTH_SPACE)
            .map(with_a_break_in_a_long_path);
        tokens
            .collect::<Vec<_>>()
            .join(&ZERO_WIDTH_SPACE.to_string())
    });
    runs.collect::<Vec<_>>().join(" ")
}

fn with_a_break_in_a_long_path(token: &str) -> String {
    let shown = token.chars().filter(|&c| c != WORD_JOINER).count();
    match token.rsplit_once("::") {
        Some((path, name)) if shown > LONGEST_RUN_THAT_FITS_A_CARD => {
            format!("{path}::{ZERO_WIDTH_SPACE}{name}")
        }
        _ => token.to_owned(),
    }
}

const TWO_SHEETS: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/></svg>"#;
static COPY_ICON: LazyLock<VectorIcon> =
    LazyLock::new(|| VectorIcon::from_svg(TWO_SHEETS).expect("valid SVG"));

const COPY_HEIGHT: f32 = 24.0;
const COPY_PAD: f32 = 6.0;
const COPY_MARK: f32 = 14.0;
const COPY_MARK_GAP: f32 = 5.0;
const COPIED_SHOWS_FOR_SECONDS: f64 = 1.5;

pub struct CopyButton {
    code: String,
    copied: bool,
    pressed: bool,
    label: Option<(TextLayoutId, Size)>,
}

impl CopyButton {
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            copied: false,
            pressed: false,
            label: None,
        }
    }

    fn copy(&mut self, cx: &mut EventCx) {
        cx.clipboard().write_text(&self.code);
        cx.request_timer(COPIED_SHOWS_FOR_SECONDS);
        self.show_copied(cx, true);
        cx.set_handled();
    }

    fn show_copied(&mut self, cx: &mut EventCx, copied: bool) {
        if self.copied != copied {
            self.copied = copied;
            cx.request_layout();
            cx.request_paint();
        }
    }
}

impl Widget for CopyButton {
    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: auto(),
                height: length(COPY_HEIGHT),
            },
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
        let shown = if self.copied { "Copied" } else { "Copy" };
        let id = cx
            .text
            .create(shown, TextStyle::new(12.0).weight(500), None);
        let size = cx.text.size(id);
        self.label = Some((id, size));
        let width = 2.0 * COPY_PAD + COPY_MARK + COPY_MARK_GAP + size.width;
        Size::new(width, COPY_HEIGHT)
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let radius = cx.corner(Corner::Control, 6.0, bounds.height);
        if self.pressed || cx.is_hovered() {
            let fill = cx.color(Role::SurfaceAlt);
            cx.rounded_rect(bounds, radius, fill, Border::default());
        }
        let ink = cx.color(if self.pressed || self.copied {
            Role::Text
        } else {
            Role::Muted
        });
        let mark = Rect::new(
            COPY_PAD,
            (bounds.height - COPY_MARK) / 2.0,
            COPY_MARK,
            COPY_MARK,
        );
        if self.copied {
            cx.checkmark(mark, 1.8, ink);
        } else {
            cx.icon(mark, &COPY_ICON, ink);
        }
        if let Some((id, size)) = self.label {
            let y = (bounds.height - size.height) / 2.0;
            let x = mark.right() + COPY_MARK_GAP;
            cx.text(Rect::new(x, y, size.width, size.height), id, ink);
        }
        if cx.is_focused() {
            focus_ring(cx, radius);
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
            } => {
                self.pressed = true;
                cx.capture_pointer();
                cx.request_paint();
                cx.set_handled();
            }
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed => {
                self.pressed = false;
                cx.release_pointer();
                cx.request_paint();
                if cx.contains(*pos) {
                    self.copy(cx);
                }
                cx.set_handled();
            }
            Event::KeyDown {
                key: Key::Space | Key::Enter,
                ..
            }
            | Event::Activate => self.copy(cx),
            Event::Timer { .. } => self.show_copied(cx, false),
            _ => {}
        }
    }

    fn focusable(&self) -> bool {
        true
    }

    fn accessibility_role(&self) -> Option<noa_gpui_core::accesskit::Role> {
        Some(noa_gpui_core::accesskit::Role::Button)
    }

    fn accessibility(&self, node: &mut noa_gpui_core::accesskit::Node) {
        let first_line = self.code.lines().next().unwrap_or_default();
        node.set_label(if self.copied {
            "Copied".to_owned()
        } else {
            format!("Copy {first_line}")
        });
        node.add_action(noa_gpui_core::accesskit::Action::Click);
    }

    fn removed(&mut self, text: &mut TextStore) {
        if let Some((id, _)) = self.label.take() {
            text.remove(id);
        }
    }
}

fn focus_ring(cx: &mut PaintCx, radius: f32) {
    let bounds = cx.bounds();
    let color = cx.color(Role::FocusRing);
    cx.rounded_rect(
        Rect::new(-3.0, -3.0, bounds.width + 6.0, bounds.height + 6.0),
        radius + 3.0,
        Color::TRANSPARENT,
        Border { width: 3.0, color },
    );
}

/// `id`'s rectangle in window coordinates, for anchoring overlays.
pub fn window_rect(tree: &UiTree, id: WidgetId) -> Rect {
    let origin = tree.window_origin(id).unwrap_or_default();
    let size = tree.layout(id).map(|l| l.rect).unwrap_or_default();
    Rect::new(origin.x, origin.y, size.width, size.height)
}

pub fn overlay_panel(padding: f32) -> Container {
    Container::new(Style {
        flex_direction: FlexDirection::Column,
        gap: gap(0.0, 6.0),
        padding: LayoutRect::length(padding),
        ..Default::default()
    })
    .background(Role::Surface)
    .border(1.0, Role::Outline)
    .radius(8.0)
}

pub fn swatch(width: f32, height: f32) -> Container {
    Container::new(Style {
        size: LayoutSize {
            width: length(width),
            height: length(height),
        },
        flex_shrink: 0.0,
        ..Default::default()
    })
}

pub fn row_style(gap_x: f32) -> Style {
    Style {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::CENTER,
        align_self: Some(AlignItems::STRETCH),
        flex_wrap: FlexWrap::Wrap,
        gap: gap(gap_x, gap_x),
        ..Default::default()
    }
}

pub fn gap(x: f32, y: f32) -> LayoutSize<LengthPercentage> {
    LayoutSize {
        width: length(x),
        height: length(y),
    }
}

pub fn zero() -> LengthPercentage {
    length(0.0)
}

pub struct NavSelected;

/// Defined here rather than in `noa-gpui-core` to show that apps can implement [`Widget`].
pub struct NavItem {
    label: String,
    link: bool,
    shortcut: Option<Shortcut>,
    selected: bool,
    pressed: bool,
    layout: Option<TextLayoutId>,
    text_size: Size,
}

impl NavItem {
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            link: false,
            shortcut: None,
            selected: false,
            pressed: false,
            layout: None,
            text_size: Size::default(),
        }
    }

    pub fn link(mut self) -> Self {
        self.link = true;
        self
    }

    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }

    pub fn set_selected(&mut self, cx: &mut noa_gpui_core::UpdateCx, selected: bool) {
        if self.selected != selected {
            self.selected = selected;
            cx.request_layout();
            cx.request_paint();
        }
    }
}

impl Widget for NavItem {
    fn style(&self) -> Style {
        Style {
            padding: LayoutRect {
                left: length(12.0),
                right: length(12.0),
                top: length(6.0),
                bottom: length(6.0),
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
        if let Some(old) = self.layout.take() {
            cx.text.remove(old);
        }
        let weight = if self.selected { 700 } else { 500 };
        let id = cx
            .text
            .create(&self.label, TextStyle::new(14.0).weight(weight), None);
        self.text_size = cx.text.size(id);
        self.layout = Some(id);
        self.text_size
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let mut color = cx.color(Role::Text);
        if self.selected {
            let wash = cx.theme().accent_wash(0.14);
            color = cx.color(wash.ink);
            cx.rounded_rect(bounds, 6.0, wash.fill, Border::default());
            let bar = Rect::new(0.0, 6.0, 3.0, bounds.height - 12.0);
            let accent = cx.color(Role::Accent);
            cx.rounded_rect(bar, 1.5, accent, Border::default());
        } else if cx.is_hovered() {
            let fill = cx.color(Role::SurfaceAlt);
            cx.rounded_rect(bounds, 6.0, fill, Border::default());
        }
        if let Some(layout) = self.layout {
            let y = (bounds.height - self.text_size.height) / 2.0;
            cx.text(
                Rect::new(12.0, y, self.text_size.width, self.text_size.height),
                layout,
                color,
            );
        }
        if cx.is_focused() {
            focus_ring(cx, 6.0);
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        match event {
            // Hidden or disabled mid-press: its release is no click.
            Event::CaptureLost => self.pressed = false,
            Event::PointerDown {
                button: PointerButton::Primary,
                ..
            } => {
                self.pressed = true;
                cx.capture_pointer();
                cx.set_handled();
            }
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed => {
                self.pressed = false;
                cx.release_pointer();
                if cx.contains(*pos) {
                    cx.emit(NavSelected);
                }
                cx.set_handled();
            }
            Event::KeyDown {
                key: Key::Space | Key::Enter,
                ..
            } if self.link => {
                cx.emit(NavSelected);
                cx.set_handled();
            }
            Event::Activate => {
                cx.emit(NavSelected);
                cx.set_handled();
            }
            Event::KeyEquivalent(shortcut) => cx.emit(ShortcutPressed(*shortcut)),
            _ => {}
        }
    }

    fn focusable(&self) -> bool {
        self.link
    }

    fn key_equivalents(&self) -> &[Shortcut] {
        self.shortcut.as_slice()
    }

    fn accessibility_role(&self) -> Option<noa_gpui_core::accesskit::Role> {
        Some(noa_gpui_core::accesskit::Role::Link)
    }

    fn accessibility(&self, node: &mut noa_gpui_core::accesskit::Node) {
        node.set_label(self.label.clone());
        if self.selected {
            node.set_selected(true);
        }
        node.add_action(noa_gpui_core::accesskit::Action::Click);
    }

    fn removed(&mut self, text: &mut TextStore) {
        if let Some(id) = self.layout.take() {
            text.remove(id);
        }
    }
}

/// Emitted by a [`HeaderButton`] when it is clicked or activated from the keyboard.
pub struct HeaderButtonClicked;

/// What a [`HeaderButton`] looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderButtonKind {
    /// A square button with only its icon.
    Icon,
    /// A search box that opens a search when clicked: icon, placeholder and the
    /// shortcut as a keycap. It narrows with the window, down to its icon.
    Search,
}

const HEADER_ICON: f32 = 16.0;
const SEARCH_FILL: Color = Color::hex(0x12151f);
const SEARCH_BORDER: Color = Color::hex(0x7b86a6);
const SEARCH_BORDER_HOVERED: Color = Color::hex(0xb8c0d8);
const ICON_TOGGLED: Color = Color::hex(0x3a4157);
const ICON_HOVERED: Color = Color::hex(0x2f3547);

/// A button for the catalog's dark header: an icon button or a search box that opens
/// the command palette. Defined here, as [`NavItem`] is, because the standard controls
/// are drawn for the theme's surfaces, not for a fixed dark bar.
pub struct HeaderButton {
    kind: HeaderButtonKind,
    icon: VectorIcon,
    label: String,
    /// Shown instead of `label` when that does not fit.
    short_label: String,
    hint: String,
    name: String,
    tooltip: String,
    /// For a toggle, whether it is on.
    toggled: Option<bool>,
    pressed: bool,
    label_layout: Option<(TextLayoutId, Size)>,
    short_layout: Option<(TextLayoutId, Size)>,
    hint_layout: Option<(TextLayoutId, Size)>,
}

impl HeaderButton {
    /// `name` is what assistive technology reads.
    pub fn new(kind: HeaderButtonKind, icon: VectorIcon, name: &str) -> Self {
        Self {
            kind,
            icon,
            label: String::new(),
            short_label: String::new(),
            hint: String::new(),
            name: name.to_owned(),
            tooltip: name.to_owned(),
            toggled: None,
            pressed: false,
            label_layout: None,
            short_layout: None,
            hint_layout: None,
        }
    }

    /// The placeholder of a search box.
    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }

    /// A shorter placeholder for when the window leaves no room for the full one.
    pub fn short_label(mut self, label: &str) -> Self {
        self.short_label = label.to_owned();
        self
    }

    /// The shortcut shown as a keycap in a search box, and named in the tooltip.
    pub fn hint(mut self, hint: &str) -> Self {
        self.hint = hint.to_owned();
        if !hint.is_empty() {
            self.tooltip = format!("{} ({hint})", self.name);
        }
        self
    }

    pub fn set_toggled(&mut self, cx: &mut noa_gpui_core::UpdateCx, toggled: Option<bool>) {
        if self.toggled != toggled {
            self.toggled = toggled;
            cx.request_paint();
        }
    }

    /// Change the name, and the tooltip, which says what a click will do (assistive
    /// technology reads it as the description). A toggle keeps one name and tells its
    /// state with [`HeaderButton::set_toggled`].
    pub fn set_name(&mut self, cx: &mut noa_gpui_core::UpdateCx, name: &str, tooltip: &str) {
        self.name = name.to_owned();
        self.tooltip = tooltip.to_owned();
        cx.request_paint();
    }

    fn release(&mut self, text: &mut TextStore) {
        for (id, _) in [
            self.label_layout.take(),
            self.short_layout.take(),
            self.hint_layout.take(),
        ]
        .into_iter()
        .flatten()
        {
            text.remove(id);
        }
    }
}

impl Widget for HeaderButton {
    fn style(&self) -> Style {
        match self.kind {
            HeaderButtonKind::Icon => Style {
                size: LayoutSize {
                    width: length(HEADER_BUTTON),
                    height: length(HEADER_BUTTON),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            HeaderButtonKind::Search => Style {
                size: LayoutSize {
                    width: length(320.0),
                    height: length(HEADER_BUTTON),
                },
                min_size: LayoutSize {
                    width: length(HEADER_BUTTON + 4.0),
                    height: auto(),
                },
                flex_shrink: 1.0,
                ..Default::default()
            },
        }
    }

    fn measures(&self) -> bool {
        self.kind == HeaderButtonKind::Search
    }

    fn measure(&mut self, cx: &mut MeasureCx, _input: MeasureInput) -> Size {
        self.release(cx.text);
        let mut shape = |text: &str, size: f32| {
            (!text.is_empty()).then(|| {
                let id = cx.text.create(text, TextStyle::new(size), None);
                (id, cx.text.size(id))
            })
        };
        self.label_layout = shape(&self.label, 14.0);
        self.short_layout = shape(&self.short_label, 14.0);
        self.hint_layout = shape(&self.hint, 12.0);
        Size::new(320.0, HEADER_BUTTON)
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let radius = 8.0;
        let (fill, border) = match self.kind {
            HeaderButtonKind::Search => {
                let color = if self.pressed || cx.is_hovered() {
                    SEARCH_BORDER_HOVERED
                } else {
                    SEARCH_BORDER
                };
                (SEARCH_FILL, Border { width: 1.0, color })
            }
            HeaderButtonKind::Icon => {
                let fill = if self.pressed || self.toggled == Some(true) {
                    ICON_TOGGLED
                } else if cx.is_hovered() {
                    ICON_HOVERED
                } else {
                    Color::TRANSPARENT
                };
                (fill, Border::default())
            }
        };
        cx.rounded_rect(bounds, radius, fill, border);
        let icon_x = match self.kind {
            HeaderButtonKind::Icon => (bounds.width - HEADER_ICON) / 2.0,
            HeaderButtonKind::Search => {
                if bounds.width < HEADER_BUTTON + 24.0 {
                    (bounds.width - HEADER_ICON) / 2.0
                } else {
                    HEADER_PAD
                }
            }
        };
        let icon_y = (bounds.height - HEADER_ICON) / 2.0;
        cx.icon(
            Rect::new(icon_x, icon_y, HEADER_ICON, HEADER_ICON),
            &self.icon,
            ON_HEADER,
        );
        if self.kind == HeaderButtonKind::Search {
            let x = icon_x + HEADER_ICON + 8.0;
            let end = bounds.width - HEADER_PAD;
            let hint_width = self.hint_layout.map_or(0.0, |(_, s)| s.width + 12.0);
            // The full placeholder with its keycap, the full one alone, or the short
            // one alone.
            let fits = |layout: Option<(TextLayoutId, Size)>, extra: f32| {
                layout.filter(|(_, size)| x + size.width + extra <= end)
            };
            let full = fits(self.label_layout, 8.0 + hint_width);
            let label = full
                .or_else(|| fits(self.label_layout, 0.0))
                .or_else(|| fits(self.short_layout, 0.0));
            if let Some((id, size)) = label {
                cx.text(
                    Rect::new(
                        x,
                        (bounds.height - size.height) / 2.0,
                        size.width,
                        size.height,
                    ),
                    id,
                    ON_HEADER_MUTED,
                );
                if let Some((id, size)) = self.hint_layout
                    && full.is_some()
                {
                    let cap = Rect::new(end - hint_width, 6.0, hint_width, bounds.height - 12.0);
                    cx.rounded_rect(
                        cap,
                        4.0,
                        Color::TRANSPARENT,
                        Border {
                            width: 1.0,
                            color: Color::WHITE.with_alpha(0.3),
                        },
                    );
                    cx.text(
                        Rect::new(
                            cap.x + 6.0,
                            cap.y + (cap.height - size.height) / 2.0,
                            size.width,
                            size.height,
                        ),
                        id,
                        ON_HEADER_MUTED,
                    );
                }
            }
        }
        if cx.is_focused() {
            cx.rounded_rect(
                Rect::new(-3.0, -3.0, bounds.width + 6.0, bounds.height + 6.0),
                radius + 3.0,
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
            } => {
                self.pressed = true;
                cx.capture_pointer();
                cx.request_paint();
                cx.set_handled();
            }
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed => {
                self.pressed = false;
                cx.release_pointer();
                cx.request_paint();
                if cx.contains(*pos) {
                    cx.emit(HeaderButtonClicked);
                }
                cx.set_handled();
            }
            Event::KeyDown {
                key: Key::Space | Key::Enter,
                ..
            }
            | Event::Activate => {
                cx.emit(HeaderButtonClicked);
                cx.set_handled();
            }
            _ => {}
        }
    }

    fn cursor(&self, _local: noa_gpui_scene::Point, _size: Size) -> Option<noa_gpui_core::Cursor> {
        Some(noa_gpui_core::Cursor::Pointer)
    }

    fn tooltip(&self, _local: noa_gpui_scene::Point) -> Option<String> {
        Some(self.tooltip.clone())
    }

    fn focusable(&self) -> bool {
        true
    }

    fn accessibility_role(&self) -> Option<noa_gpui_core::accesskit::Role> {
        Some(noa_gpui_core::accesskit::Role::Button)
    }

    fn accessibility(&self, node: &mut noa_gpui_core::accesskit::Node) {
        node.set_label(self.name.clone());
        if !self.hint.is_empty() {
            node.set_keyboard_shortcut(self.hint.clone());
        }
        if let Some(on) = self.toggled {
            node.set_toggled(if on {
                noa_gpui_core::accesskit::Toggled::True
            } else {
                noa_gpui_core::accesskit::Toggled::False
            });
        }
        node.add_action(noa_gpui_core::accesskit::Action::Click);
    }

    fn removed(&mut self, text: &mut TextStore) {
        self.release(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noa_gpui_core::accesskit;
    use noa_gpui_text::FontOptions;

    fn text_store() -> TextStore {
        TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        })
    }

    fn name_of(tree: &UiTree, id: WidgetId) -> String {
        let update = tree.accessibility_update(1.0);
        let mut nodes = update.nodes.iter();
        let (_, node) = nodes
            .find(|(node, _)| *node == noa_gpui_core::access_id(id))
            .unwrap();
        node.label().unwrap().to_owned()
    }

    #[test]
    fn a_caption_splits_into_code_and_prose() {
        for (caption, code, prose) in [
            ("Unicode", &[][..], "Unicode"),
            ("Flexbox: grow 1 / 2 / 1", &[], "Flexbox: grow 1 / 2 / 1"),
            ("Chart · ChartSeries", &[], "Chart · ChartSeries"),
            (
                "`Disclosure::triangle(label)` · `Disclosure::button()`",
                &["Disclosure::triangle(label)", "Disclosure::button()"],
                "",
            ),
            (
                "`.aspect_ratio(16 / 9 …)` Only the width is set.",
                &[".aspect_ratio(16 / 9 …)"],
                "Only the width is set.",
            ),
            (
                "Drag a row. · `Table::new()` · Then drop it.",
                &["Table::new()"],
                "Drag a row. Then drop it.",
            ),
        ] {
            let read = Caption::read(caption);
            assert_eq!(
                (&read.code[..], &read.prose[..]),
                (
                    &code.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>()[..],
                    prose,
                ),
                "{caption}"
            );
        }
    }

    #[test]
    fn code_breaks_only_between_calls_and_arguments() {
        let shown = with_tokens_kept_whole;
        assert_eq!(
            shown("Container::wrapping_row(column_gap, row_gap)"),
            "Container::wrapping_row(column_gap, row_gap)"
        );
        assert_eq!(shown("Kbd::new(…)"), "Kbd::new(\u{2060}…\u{2060})");
        assert_eq!(shown("16 / 9"), "16 / 9");
        assert_eq!(shown("a/b"), "a\u{2060}/\u{2060}b");
        assert_eq!(shown("a().b()"), "a()\u{200B}.b()");
        assert_eq!(
            shown("message.downcast_ref::<AlertResponse>()"),
            "message.downcast_ref::\u{200B}<AlertResponse>()"
        );
        assert_eq!(shown("ControlSize::Regular"), "ControlSize::Regular");

        let code = "Button::new(\"12-pack\").detail(\"a/b\").detail_font_family(\"monospace\") \
                    KeyValue::new(first–last, …).selected(true)";
        let allowed_starts = [
            "Button::new(",
            "\"12-pack\")",
            ".detail(",
            "\"a/b\")",
            ".detail_font_family(",
            "\"monospace\")",
            "KeyValue::new(",
            "…)",
            ".selected(",
        ];
        let mut store = text_store();
        let style = TextStyle::new(12.0).family(store.font_family("monospace"));
        for width in (140..=600).step_by(20) {
            let layout = store.create(&with_tokens_kept_whole(code), style, Some(width as f32));
            let mut lines = 0;
            for run in store.layouts().buffer(layout).layout_runs() {
                lines += 1;
                let start = run.glyphs.first().map_or(0, |glyph| glyph.start);
                let line: String = (run.text[start..].chars())
                    .filter(|c| ![WORD_JOINER, ZERO_WIDTH_SPACE].contains(c))
                    .collect();
                let line = line.trim_start();
                assert!(
                    allowed_starts.iter().any(|start| line.starts_with(start)),
                    "{width} wide, a line starts with {line:?}"
                );
            }
            assert!(lines > 1 || width > 400, "{width} wide: nothing wrapped");
            store.remove(layout);
        }
    }

    #[test]
    fn a_card_shows_its_code_then_its_prose_then_copy_and_nothing_absent() {
        let mut tree = UiTree::new();
        let grid = tree.insert(None, Container::column());
        let caption = "`Kbd::new(…)` · `Kbd::shortcut(key)` Keys as keycaps.";
        let content = card_sized(&mut tree, grid, caption, CARD_WIDTH);
        let card = tree.parent(content).unwrap();
        let [_, line, code, prose] = *tree.children(card) else {
            panic!("an example, a line that divides, code and prose");
        };
        let [divider, copy] = *tree.children(line) else {
            panic!("a divider and Copy");
        };
        assert!(tree.get::<Separator>(divider).is_some());
        let plain = "Kbd::new(…)\nKbd::shortcut(key)";
        assert_eq!(tree.accessible_label(code), Some(plain));
        let prose = tree.get::<Label>(prose).unwrap();
        assert_eq!(prose.text(), "Keys as keycaps.");
        assert_eq!(tree.get::<CopyButton>(copy).unwrap().code, plain);

        for (caption, parts) in [("Unicode", 3), ("`Kbd::new(…)`", 3), ("", 2)] {
            let content = card_sized(&mut tree, grid, caption, CARD_WIDTH);
            let card = tree.parent(content).unwrap();
            assert_eq!(tree.children(card).len(), parts, "{caption:?}");
            let line = tree.children(card)[1];
            let copies = (tree.children(line).iter())
                .filter(|&&part| tree.get::<CopyButton>(part).is_some());
            assert_eq!(
                copies.count(),
                usize::from(caption.contains('`')),
                "{caption:?}"
            );
        }
    }

    #[test]
    fn a_line_chosen_for_the_card_is_no_line_of_what_is_copied() {
        let mut tree = UiTree::new();
        let grid = tree.insert(None, Container::column());
        let caption = "`GridView::new(items,\nstyle)\n.fill_width(true)` · `Kbd::new(keys)`";
        let content = card_sized(&mut tree, grid, caption, CARD_WIDTH);
        let card = tree.parent(content).unwrap();
        let [_, line, code] = *tree.children(card) else {
            panic!("an example, a line that divides and code");
        };
        let plain = "GridView::new(items, style).fill_width(true)\nKbd::new(keys)";
        let copy = tree.children(line)[1];
        assert_eq!(tree.get::<CopyButton>(copy).unwrap().code, plain);
        assert_eq!(tree.accessible_label(code), Some(plain));
        let shown = tree.get::<Label>(code).unwrap().text().lines().count();
        assert_eq!(shown, 4);
    }

    #[test]
    fn copy_shares_the_line_of_the_divider() {
        use noa_gpui_core::widgets::{Button, TextField};
        const ABOVE_AND_BELOW_A_DIVIDER: f32 = 14.0;
        const INSIDE_A_CARD: f32 = 18.0;
        for width in [288.0, CARD_WIDTH, 410.0, 672.0] {
            for caption in [
                "`Kbd::new(keys)`",
                "`Kbd::new(keys)` · `Kbd::shortcut(key)` Keys as keycaps.",
            ] {
                let mut text = text_store();
                let mut tree = UiTree::new();
                let grid = tree.insert(None, Container::column().width(width));
                let content = card_sized(&mut tree, grid, caption, width);
                let field = tree.insert(Some(content), TextField::new("Name", 120.0));
                let button = tree.insert(Some(content), Button::new("Save"));
                let card = tree.parent(content).unwrap();
                let viewport = Size::new(900.0, 700.0);
                tree.prepare(viewport, &mut text);

                let parts = tree.children(card).to_vec();
                let [divider, copy] = *tree.children(parts[1]) else {
                    panic!("a divider and Copy");
                };
                let at = |tree: &UiTree, id| tree.window_rect(id).unwrap();
                let heights: f32 = [&[content, divider][..], &parts[2..]]
                    .concat()
                    .iter()
                    .map(|&part| at(&tree, part).height)
                    .sum();
                let gaps = parts.len() as f32 - 1.0;
                let needed = 2.0 * INSIDE_A_CARD + heights + gaps * ABOVE_AND_BELOW_A_DIVIDER;
                let as_it_is = at(&tree, card);
                assert!(
                    (as_it_is.height - needed).abs() < 0.1,
                    "{as_it_is:?}: {needed}"
                );

                for state in ["Copy", "Copied"] {
                    let (copy_at, divider_at) = (at(&tree, copy), at(&tree, divider));
                    assert!(
                        copy_at.width >= 24.0 && copy_at.height >= 24.0,
                        "{copy_at:?}"
                    );
                    assert!(copy_at.y >= at(&tree, content).bottom(), "{state}");
                    assert!(copy_at.bottom() <= at(&tree, parts[2]).y, "{state}");
                    assert_eq!(copy_at.right(), as_it_is.right() - INSIDE_A_CARD);
                    assert!(divider_at.right() < copy_at.x, "{state}");
                    assert!(divider_at.y > copy_at.y && divider_at.bottom() < copy_at.bottom());
                    assert_eq!(divider_at.x, as_it_is.x + INSIDE_A_CARD);
                    assert_eq!(
                        divider_at.y,
                        at(&tree, content).bottom() + ABOVE_AND_BELOW_A_DIVIDER
                    );
                    assert_eq!(at(&tree, card).height, as_it_is.height, "{state}");
                    for corner in [
                        noa_gpui_scene::Point::new(copy_at.x + 0.5, copy_at.y + 0.5),
                        noa_gpui_scene::Point::new(copy_at.right() - 0.5, copy_at.bottom() - 0.5),
                    ] {
                        assert_eq!(tree.hit_test(corner), Some(copy), "{state}");
                    }
                    tree.set_focus(Some(copy));
                    let key = Key::Space;
                    let modifiers = Default::default();
                    tree.dispatch(Event::KeyDown { key, modifiers }, &mut text);
                    tree.prepare(viewport, &mut text);
                    assert_eq!(name_of(&tree, copy), "Copied");
                }

                tree.set_focus(None);
                let reached: Vec<WidgetId> = (0..3)
                    .map(|_| {
                        let key = Key::Tab;
                        let modifiers = Default::default();
                        tree.dispatch(Event::KeyDown { key, modifiers }, &mut text);
                        tree.focused().unwrap()
                    })
                    .collect();
                assert_eq!(reached, [field, button, copy]);
            }
        }
    }

    #[test]
    fn a_card_takes_one_column_where_the_column_holds_it() {
        let page = |width| CardColumns::on_page(width, false);
        assert_eq!(page(836.0).card_width(410.0), 410.0);
        assert_eq!(page(836.0).card_width(411.0), 836.0);
        assert_eq!(page(1016.0).card_width(410.0), 672.0);
        assert_eq!(page(1016.0).card_width(CARD_WIDTH), 328.0);
    }

    #[test]
    fn copying_writes_the_plain_code_and_says_so() {
        let code = "Kbd::new(…)\nKbd::shortcut(key)";
        let viewport = Size::new(200.0, 100.0);
        let press = |tree: &mut UiTree, text: &mut TextStore, id: WidgetId, way: usize| {
            let r = tree.window_rect(id).unwrap();
            let pos = noa_gpui_scene::Point::new(r.x + 10.0, r.y + 10.0);
            let button = PointerButton::Primary;
            let key = |key| Event::KeyDown {
                key,
                modifiers: Default::default(),
            };
            match way {
                0 => {
                    tree.dispatch(Event::PointerDown { pos, button }, text);
                    tree.dispatch(Event::PointerUp { pos, button }, text);
                }
                1 => tree.dispatch(key(Key::Space), text),
                2 => tree.dispatch(key(Key::Enter), text),
                _ => {
                    let request = accesskit::ActionRequest {
                        action: accesskit::Action::Click,
                        target_tree: accesskit::TreeId::ROOT,
                        target_node: noa_gpui_core::access_id(id),
                        data: None,
                    };
                    tree.accessibility_action(&request, text);
                }
            }
        };
        for way in 0..4 {
            let mut text = text_store();
            let mut tree = UiTree::new();
            let root = tree.insert(None, Container::column().padding(20.0));
            let copy = tree.insert(Some(root), CopyButton::new(code));
            tree.prepare(viewport, &mut text);
            assert_eq!(tree.window_rect(copy).unwrap().height, 24.0);
            assert_eq!(name_of(&tree, copy), "Copy Kbd::new(…)");
            tree.set_focus(Some(copy));

            press(&mut tree, &mut text, copy, way);
            assert_eq!(tree.clipboard().read_text().as_deref(), Some(code), "{way}");
            tree.prepare(viewport, &mut text);
            assert_eq!(name_of(&tree, copy), "Copied", "{way}");

            tree.animate(1.4, &mut text);
            assert_eq!(name_of(&tree, copy), "Copied", "{way}");
            tree.animate(1.5, &mut text);
            assert_eq!(name_of(&tree, copy), "Copy Kbd::new(…)", "{way}");
        }
    }
}
