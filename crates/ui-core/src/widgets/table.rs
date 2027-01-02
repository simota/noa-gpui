use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::Hash;
use std::ops::Range;

use noa_gpui_layout::Style;
use noa_gpui_layout::style::{Dimension, Size as LayoutSize, length, percent};
use noa_gpui_scene::{Border, Color, Direction, Point, Rect, Size};
use noa_gpui_text::{FontFamily, TextStore, TextStyle};

use super::find::{FOUND, FOUND_CURRENT, FindAction, FindError, FindOptions, FindStatus};
use super::find::{compile, regex_found, regex_matches, regex_replace};
use super::inline_label::{RenameStep, Renamer};
use super::rows::{
    Selection, SelectionMode, TextCache, TextQuery, contains_ignoring_case, fold_case, lay_out,
    pinned_group, reveal_rect, step,
};
use super::scroller::Scroller;
use super::toggles::{CheckState, paint_check_box};
use super::tone::without_gloss_on_dark;
use super::tsv::TableText;
use super::value_filter::{
    ColumnValue, PanelRequest, PanelValues, VALUE_LIST_LIMIT, ValueFilterChanged, ValueFilterPanel,
    count_values, decode_values, encode_values, sort_values,
};
use super::{CachedText, Icon, MenuItem, Tone, Truncation, focus_ring, view_height};
use crate::event::{Cursor, Event, Key, Modifiers, PointerButton};
use crate::overlay::Placement;
use crate::theme::{
    AccentWash, Corner, Grounds, Paint, Role, TEXT_CONTRAST, Theme, contrast, mix, over,
    over_linear,
};
use crate::view_state;
use crate::widget::{EventCx, PaintCx, UpdateCx, Widget};

pub const TABLE_HEADER: f32 = 28.0;
/// Default row height.
pub const TABLE_ROW: f32 = 24.0;
/// Default space between a cell's edge and its text (see [`TableView::cell_padding`]).
pub const TABLE_CELL_PADDING: f32 = 8.0;
pub const TABLE_CHECK_COLUMN: f32 = 32.0;
const CHECK_BOX: f32 = 16.0;
const BADGE_PAD: f32 = 6.0;
const BUTTON_PAD: f32 = 8.0;
/// Size of the icon in a [`CellButton`], the space between it and the button's label,
/// and the space between the buttons of a cell.
const BUTTON_ICON: f32 = 14.0;
const BUTTON_ICON_GAP: f32 = 4.0;
const BUTTON_GAP: f32 = 4.0;
const MEMBER_RULE: f32 = 2.0;
/// Half the width of the area around a column edge that resizes the column.
const RESIZE_GRAB: f32 = 4.0;
/// The width a header gives its filter button ([`TableView::value_filters`]).
const FILTER_BUTTON: f32 = 16.0;
/// Pointer travel that turns a press on a row into a drag.
const DRAG_START: f32 = 4.0;
/// How close to the top or bottom of the rows a drag starts scrolling them.
const AUTOSCROLL_EDGE: f32 = 24.0;
/// How fast a drag at (or past) the edge scrolls, in pixels per second.
const AUTOSCROLL_SPEED: f32 = 900.0;
/// Seconds within which a second press counts as a double click.
const DOUBLE_CLICK: f64 = 0.4;
/// Seconds of not typing after which typing starts a new search for a row.
const TYPE_SELECT_PAUSE: f64 = 1.0;
const DETAIL_GAP: f32 = 1.0;
/// The text cache's part for a cell's second line (0 is its text, 1 + i a button's
/// label).
const DETAIL_PART: usize = usize::MAX;
/// The text cache's part for a cell's note ([`TableData::cell_note`]).
const NOTE_PART: usize = usize::MAX - 1;
const NOTE_GAP: f32 = 6.0;
/// Diameter of a cell's dot ([`TableData::cell_dot`]) and the space after it.
const DOT: f32 = 8.0;
const DOT_GAP: f32 = 6.0;
/// The text cache's column for a group row's own buttons.
const GROUP_BUTTONS: usize = usize::MAX;
/// Length of a dash and of the gap after it in a [`RowSeparator::Dashed`] line.
const DASH: f32 = 4.0;
const DASH_GAP: f32 = 3.0;
/// The displayed position of a data row the filter hides.
const HIDDEN: usize = usize::MAX;
/// How many changes to a data grid's cells Cmd+Z can take back.
const UNDO_LIMIT: usize = 100;
/// The cache part of a row number (keyed by its displayed position).
const NUMBER_PART: usize = usize::MAX - 2;
/// The narrowest the row number column gets.
const NUMBER_COLUMN_MIN: f32 = 32.0;
/// Room per digit of a row number (12-point digits are at most this wide).
const NUMBER_DIGIT: f32 = 7.5;

/// The rows a [`TableView`] shows. Only the cells on screen are asked for, so a source
/// can compute or load them lazily.
pub trait TableData {
    fn row_count(&self) -> usize;
    fn cell(&self, row: usize, column: usize) -> Cow<'_, str>;

    /// Whether `row` is a group row (`NSTableView` group rows), heading the rows up to the
    /// next group row. Asked once per row when the data is set.
    fn is_group_row(&self, _row: usize) -> bool {
        false
    }

    /// Store `text` as the cell's new content after it was edited in the table (see
    /// [`TableColumn::editable`]). Return whether it was stored; sources that keep
    /// their data elsewhere leave it to the app, which gets [`CellEdited`] either way.
    fn set_cell(&mut self, _row: usize, _column: usize, _text: &str) -> bool {
        false
    }

    /// Plain text by default. Asked for the cells on screen each time they are drawn.
    fn cell_look(&self, _row: usize, _column: usize) -> CellLook {
        CellLook::Text
    }

    /// In the order shown. Asked for the cells on screen each time they are drawn, so
    /// the set can follow the row's state.
    fn cell_buttons(&self, _row: usize, _column: usize) -> Vec<CellButton> {
        Vec::new()
    }

    /// A second, smaller line under the cell's text, or `None` for a one-line cell (the
    /// default). Shown for [`CellLook::Text`] and [`CellLook::Colored`] cells; give the
    /// table a [`TableView::row_height`] that fits both lines (about 36). Asked for the
    /// cells on screen each time they are drawn.
    fn cell_detail(&self, _row: usize, _column: usize) -> Option<Cow<'_, str>> {
        None
    }

    /// Smaller text right after the cell's text on the same line, or `None` (the
    /// default). Shown for [`CellLook::Text`] and [`CellLook::Colored`] cells and for a
    /// group row's heading; it takes what room the text leaves and is shortened first.
    /// Asked for the cells on screen each time they are drawn.
    fn cell_note(&self, _row: usize, _column: usize) -> Option<Cow<'_, str>> {
        None
    }

    /// A dot before the cell's content in the tone's color, or `None` (the default).
    /// Also drawn before a group row's heading. Asked for the cells on screen each time
    /// they are drawn.
    fn cell_dot(&self, _row: usize, _column: usize) -> Option<Tone> {
        None
    }

    /// The buttons of group row `row` itself, at the trailing edge of the view whatever
    /// the columns are (none by default). Asked for the group rows on screen each time
    /// they are drawn.
    fn group_row_buttons(&self, _row: usize) -> Vec<CellButton> {
        Vec::new()
    }

    /// The line under `row` when the table draws [`TableView::row_separators`]: a
    /// solid line by default, a dashed one to set a row apart (a stopped group), or
    /// none.
    fn row_separator(&self, _row: usize) -> RowSeparator {
        RowSeparator::Line
    }

    /// The number a [`ColumnSort::Number`] column sorts the cell by, or `None` to put
    /// the row last. By default the number the cell's text starts with; give the
    /// value itself when the text does not sort by it ("900 KB" against "1.2 GB", "2
    /// hours ago"). Asked for every row when the table sorts.
    fn sort_number(&self, row: usize, column: usize) -> Option<f64> {
        leading_number(&self.cell(row, column))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowSeparator {
    #[default]
    Line,
    Dashed,
    None,
}

/// Emitted when a group row was clicked anywhere but on a button, with its data row:
/// the place to expand or collapse the group (the table leaves its rows as they are).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupRowClicked(pub usize);

/// Emitted when a button of [`TableData::group_row_buttons`] was clicked: the group's
/// data row and the button's [`CellButton::new`] action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupActionClicked {
    pub row: usize,
    pub action: Cow<'static, str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellLook {
    #[default]
    Text,
    /// Text in the tone's color (on a selected row, the selection's text color).
    Colored(Tone),
    Badge(Tone),
    OutlinedBadge(Tone),
    /// Like [`CellLook::OutlinedBadge`], with the frame in the color of the text: the
    /// tone, pulled toward the text color where it must be to read at 4.5:1. A status
    /// color the application chose itself ([`crate::Theme::with_status_colors`]) is
    /// drawn as it is.
    StrongOutlinedBadge(Tone),
    /// A button showing the text. A click on it emits [`CellButtonClicked`] and leaves
    /// the selection as it is.
    Button,
    /// A row of buttons from [`TableData::cell_buttons`] instead of the text. A click on
    /// one emits [`CellActionClicked`] and leaves the selection as it is; a click beside
    /// them selects the row as usual.
    Buttons,
    /// A placeholder bar instead of the text, for a row that is still being loaded
    /// (see [`super::RemoteRows`]). Read as "Loading" by assistive technology.
    Loading,
}

/// Emitted when a [`CellLook::Button`] cell was clicked: the data row and column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellButtonClicked {
    pub row: usize,
    pub column: usize,
}

/// One button of a [`CellLook::Buttons`] cell: an icon, a label or both.
#[derive(Debug, Clone, PartialEq)]
pub struct CellButton {
    action: Cow<'static, str>,
    label: Option<String>,
    icon: Option<Icon>,
    tone: Tone,
    enabled: bool,
    height: Option<f32>,
    tooltip: Option<String>,
}

impl CellButton {
    /// Reports `action` in [`CellActionClicked`] when clicked.
    pub fn new(action: impl Into<Cow<'static, str>>) -> Self {
        Self {
            action: action.into(),
            label: None,
            icon: None,
            tone: Tone::Neutral,
            enabled: true,
            height: None,
            tooltip: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// The text color by default.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Centered in the row; the row's height less 4 by default, and never more. An
    /// icon-only button is as wide as it is high.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(0.0));
        self
    }

    /// A disabled button is drawn dimmed and ignores clicks (enabled by default).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Assistive technology reads the tooltip as the name of a button without a label,
    /// so give every icon-only button one.
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn action(&self) -> &str {
        &self.action
    }

    /// The name assistive technology reads: the label, or else the tooltip.
    fn name(&self) -> Option<&str> {
        self.label.as_deref().or(self.tooltip.as_deref())
    }
}

/// Emitted when a button of a [`CellLook::Buttons`] cell was clicked: the data row,
/// the column and the button's [`CellButton::new`] action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellActionClicked {
    pub row: usize,
    pub column: usize,
    pub action: Cow<'static, str>,
}

/// Where a button of a [`CellLook::Buttons`] cell was drawn by the last paint.
#[derive(Debug, Clone)]
struct ButtonHit {
    row: usize,
    /// `None` for a button of [`TableData::group_row_buttons`].
    column: Option<usize>,
    index: usize,
    /// The part of the button that showed (widget coordinates).
    rect: Rect,
    action: Cow<'static, str>,
}

impl TableData for Vec<Vec<String>> {
    fn row_count(&self) -> usize {
        self.len()
    }

    fn cell(&self, row: usize, column: usize) -> Cow<'_, str> {
        self.get(row)
            .and_then(|r| r.get(column))
            .map_or(Cow::Borrowed(""), |s| Cow::Borrowed(s.as_str()))
    }

    fn set_cell(&mut self, row: usize, column: usize, text: &str) -> bool {
        match self.get_mut(row).and_then(|r| r.get_mut(column)) {
            Some(cell) => {
                text.clone_into(cell);
                true
            }
            None => false,
        }
    }
}

/// What the pointer tints: a displayed row, a button (its data row, column and index) and
/// a header's filter button.
type HoverTarget = (
    Option<usize>,
    Option<(usize, Option<usize>, usize)>,
    Option<usize>,
);

type RowCondition = Box<dyn Fn(&dyn TableData, usize) -> bool>;

/// Builds a [`TableView::cell_menu`] for (data row, column).
type CellMenu = Box<dyn Fn(usize, usize) -> Vec<MenuItem>>;

/// The state of [`TableView::find`].
#[derive(Default)]
struct CellFind {
    search: Option<(regex::Regex, FindOptions)>,
    /// Why the query is not a regular expression.
    error: Option<String>,
    /// The cell of the current match, as (data row, column).
    current: Option<(usize, usize)>,
    /// The matching cells as last counted ([`TableView::found_cells`]).
    found: Vec<(usize, usize)>,
    /// The rows, columns or cells changed since `found` was counted.
    stale: bool,
    /// Edits made by replacing, for [`TableView::take_find_edits`].
    edits: Vec<CellEdited>,
}

#[derive(Default)]
struct RowFilter {
    /// A row is shown when each word of the query is in one of its cells.
    query: TextQuery,
    /// The columns searched (every column when `None`).
    columns: Option<Vec<usize>>,
    keep: Option<RowCondition>,
    unmarked: bool,
    /// The texts hidden in each value-filtered column ([`TableView::value_filters`]);
    /// a column with none is not in the map.
    values: BTreeMap<usize, BTreeSet<String>>,
}

impl RowFilter {
    fn is_active(&self) -> bool {
        !self.query.is_empty() || self.keep.is_some() || !self.values.is_empty()
    }

    fn searched(&self, columns: usize) -> Vec<usize> {
        match &self.columns {
            Some(list) => list.iter().copied().filter(|&c| c < columns).collect(),
            None => (0..columns).collect(),
        }
    }

    /// Whether data row `row` (not a group row) is shown, leaving out the value
    /// filter of column `skip` if given. `searched` is [`RowFilter::searched`]; `texts`
    /// is scratch space, reused from row to row.
    fn matches<'a>(
        &self,
        data: &'a dyn TableData,
        row: usize,
        searched: &[usize],
        texts: &mut Vec<Option<Option<Cow<'a, str>>>>,
        skip: Option<usize>,
    ) -> bool {
        for (&column, hidden) in &self.values {
            if Some(column) != skip && hidden.contains(data.cell(row, column).as_ref()) {
                return false;
            }
        }
        if self.keep.as_ref().is_some_and(|keep| !keep(data, row)) {
            return false;
        }
        if self.query.is_empty() {
            return true;
        }
        // Cells are read as the words need them: a word found in the first column
        // does not read the others.
        texts.clear();
        texts.resize(2 * searched.len(), None);
        self.query.words().iter().all(|word| {
            (0..texts.len()).any(|i| {
                let (c, detail) = (searched[i / 2], i % 2 == 1);
                texts[i]
                    .get_or_insert_with(|| match detail {
                        false => Some(data.cell(row, c)),
                        true => data.cell_detail(row, c),
                    })
                    .as_deref()
                    .is_some_and(|text| contains_ignoring_case(text, word))
            })
        })
    }

    fn marks(&self, column: usize) -> bool {
        !self.unmarked
            && !self.query.is_empty()
            && self
                .columns
                .as_ref()
                .is_none_or(|list| list.contains(&column))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnAlign {
    #[default]
    Leading,
    Center,
    Trailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnSort {
    #[default]
    None,
    /// Case-insensitive text order.
    Text,
    /// Numeric order of the number a cell starts with ("12 KB", "1,024"), or of
    /// [`TableData::sort_number`]; cells without a number go last.
    Number,
}

#[derive(Debug, Clone)]
pub struct TableColumn {
    title: String,
    width: f32,
    min_width: f32,
    /// Share of the width the columns leave in the view (0: a fixed width).
    flex: f32,
    /// How narrow the column may get when the view is too narrow for the columns
    /// ([`TableColumn::shrink_to`]); `None` keeps its width.
    shrink: Option<f32>,
    family: Option<String>,
    detail_family: Option<String>,
    align: ColumnAlign,
    sort: ColumnSort,
    resizable: bool,
    editable: bool,
    truncation: Truncation,
    /// The width was set by dragging the column's edge or with
    /// [`TableView::set_column_width`]: it is part of the table's saved state.
    resized: bool,
    hidden: bool,
    /// Whether the app made the column hidden: the saved state records the columns
    /// only when one differs.
    hidden_at_start: bool,
    hideable: bool,
    filterable: bool,
}

impl TableColumn {
    pub fn new(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width,
            min_width: 40.0,
            flex: 0.0,
            shrink: None,
            family: None,
            detail_family: None,
            align: ColumnAlign::Leading,
            sort: ColumnSort::None,
            resizable: true,
            editable: false,
            truncation: Truncation::Tail,
            resized: false,
            hidden: false,
            hidden_at_start: false,
            hideable: true,
            filterable: true,
        }
    }

    /// Let the column grow into the width the columns leave in the view, taking
    /// `weight` shares of it (as CSS `minmax(width, <weight>fr)`): the column is never
    /// narrower than its width (unless it can [`TableColumn::shrink_to`] less), and
    /// when the view is narrower than all the columns they scroll sideways. Dragging the
    /// column's edge gives it a fixed width again.
    pub fn flex(mut self, weight: f32) -> Self {
        self.flex = weight.max(0.0);
        self
    }

    /// Let the column get narrower than its width, down to `min`, when the view is
    /// too narrow for all the columns, before the table scrolls sideways (as CSS
    /// `minmax(min, width)`): the columns that can shrink give up width in proportion
    /// to how much each can lose, and their text is shortened with an ellipsis
    /// ([`TableColumn::truncation`]). Independent of [`TableColumn::min_width`],
    /// which only limits a drag. Dragging the column's edge gives it a fixed width
    /// again.
    pub fn shrink_to(mut self, min: f32) -> Self {
        self.shrink = Some(min.max(0.0));
        self
    }

    /// The column's [`TableColumn::flex`] weight (0 for a fixed width).
    pub fn flex_weight(&self) -> f32 {
        self.flex
    }

    /// By name (see [`noa_gpui_text::TextStore::font_family`]); the default sans-serif when
    /// not set.
    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// By name; the column's [`TableColumn::font_family`] when not set.
    pub fn detail_font_family(mut self, family: impl Into<String>) -> Self {
        self.detail_family = Some(family.into());
        self
    }

    /// The narrowest a drag can make the column (40 by default).
    pub fn min_width(mut self, min: f32) -> Self {
        self.min_width = min;
        self.width = self.width.max(min);
        self
    }

    pub fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    pub fn sort(mut self, sort: ColumnSort) -> Self {
        self.sort = sort;
        self
    }

    /// Whether dragging the header's right edge resizes the column (on by default).
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Only in a table with [`TableView::cell_selection`]; off by default. See
    /// [`CellEdited`].
    pub fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// At the end by default. The pointer resting on a shortened cell shows the whole
    /// text in a tooltip.
    pub fn truncation(mut self, truncation: Truncation) -> Self {
        self.truncation = truncation;
        self
    }

    pub fn is_editable(&self) -> bool {
        self.editable
    }

    /// The person can show it from the header's menu ([`TableView::column_chooser`]).
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self.hidden_at_start = hidden;
        self
    }

    /// On by default. The app can still hide it with [`TableView::set_column_visible`].
    pub fn hideable(mut self, hideable: bool) -> Self {
        self.hideable = hideable;
        self
    }

    pub fn is_visible(&self) -> bool {
        !self.hidden
    }

    /// Whether the person can filter the column by its values in a table with
    /// [`TableView::value_filters`] (on by default; turn it off for columns of buttons
    /// or of values that are all different).
    pub fn filterable(mut self, filterable: bool) -> Self {
        self.filterable = filterable;
        self
    }

    pub fn is_filterable(&self) -> bool {
        self.filterable
    }

    /// The width given to the column, or the width a drag left it at. A
    /// [`TableColumn::flex`] column can be wider on screen: see
    /// [`TableView::column_width`].
    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn title(&self) -> &str {
        &self.title
    }
}

/// Figures for a set of cells, as a spreadsheet's status bar shows them for its
/// selection ([`TableView::cell_summary`], [`TableView::rows_summary`]). Numbers are
/// those cells start with ([`TableData::sort_number`]): "12 KB" counts as 12, and a
/// cell without one is counted but not summed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CellSummary {
    /// Cells that are not empty.
    pub count: usize,
    /// Cells with a number.
    pub numbers: usize,
    pub sum: f64,
    /// `f64::INFINITY` with no number.
    pub min: f64,
    /// `f64::NEG_INFINITY` with no number.
    pub max: f64,
}

impl CellSummary {
    fn add(&mut self, text: &str, number: Option<f64>) {
        if text.trim().is_empty() {
            return;
        }
        self.count += 1;
        if let Some(n) = number.filter(|n| n.is_finite()) {
            self.numbers += 1;
            self.sum += n;
            self.min = self.min.min(n);
            self.max = self.max.max(n);
        }
    }

    fn empty() -> Self {
        Self {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            ..Default::default()
        }
    }

    /// The figure `aggregate` asks for: `Count` counts the cells that are not empty,
    /// the others go over the numbers and are `None` without any.
    pub fn get(&self, aggregate: super::Aggregate) -> Option<f64> {
        use super::Aggregate;
        if aggregate == Aggregate::Count {
            return Some(self.count as f64);
        }
        if self.numbers == 0 {
            return None;
        }
        Some(match aggregate {
            Aggregate::Count => unreachable!("handled above"),
            Aggregate::Sum => self.sum,
            Aggregate::Average => self.sum / self.numbers as f64,
            Aggregate::Min => self.min,
            Aggregate::Max => self.max,
        })
    }

    /// "Sum 1,700 · Average 283.33 · Count 6", or "Count 2" when no cell has a
    /// number, with thousands separators and two decimals at most, as group rows
    /// write their figures. In English: an app in another language builds its own
    /// from [`CellSummary::get`].
    pub fn describe(&self) -> String {
        use super::Aggregate;
        let mut parts = Vec::new();
        for (name, aggregate) in [("Sum", Aggregate::Sum), ("Average", Aggregate::Average)] {
            if let Some(value) = self.get(aggregate) {
                parts.push(format!("{name} {}", super::grouped::format_number(value)));
            }
        }
        parts.push(format!("Count {}", self.count));
        parts.join(" · ")
    }
}

/// Emitted when a header click sorts the rows (the table has already reordered them):
/// the column clicked and its order. A Shift+click adds the column to the sort keys
/// (or reverses it there) instead of sorting by it alone; [`TableView::sort_keys`]
/// gives every key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortChanged {
    pub column: usize,
    pub ascending: bool,
}

/// Emitted when a column was resized by dragging its header edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnResized {
    pub column: usize,
    pub width: f32,
}

/// Emitted when the person showed or hid a column from the header's menu (see
/// [`TableView::column_chooser`]). The table has already changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnVisibilityChanged {
    pub column: usize,
    pub visible: bool,
}

/// Emitted when the person moved a column by dragging its header or from the
/// header's menu (see [`TableView::reorderable_columns`]); the table has already
/// moved it. `column` is the column's index (as the [`TableData`] knows it, which a
/// move never changes); `from` and `to` are its places among all the columns, shown
/// or hidden, before and after the move (see [`TableView::column_order`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnMoved {
    pub column: usize,
    pub from: usize,
    pub to: usize,
}

/// Emitted after rows were dragged to a new place (see [`TableView::reorderable`]):
/// `rows` (data rows, in their new order) now start at displayed position `to`.
///
/// A [`super::CollectionView`] emits it too ([`super::CollectionView::reorderable`]):
/// there `rows` are the items' numbers from before the move, and `to` is where the
/// first of them is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowsMoved {
    pub rows: Vec<usize>,
    pub to: usize,
}

/// Emitted on a double click on a row, or Return, with the data row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowActivated(pub usize);

/// A rectangle of cells: displayed row positions and displayed column places. A
/// column's place is its index until columns are moved (see
/// [`TableView::column_order`], [`TableView::column_place`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellRange {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
}

impl CellRange {
    /// Whether the cell at displayed position `pos` and column place `column` is
    /// inside.
    pub fn contains(&self, pos: usize, column: usize) -> bool {
        self.rows.contains(&pos) && self.columns.contains(&column)
    }

    pub fn len(&self) -> usize {
        self.rows.len() * self.columns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Emitted when the focused cell or the selected range of cells changes (in a table
/// with [`TableView::cell_selection`]). `focus` is the data row and column of the
/// focused cell; `range` spans from the range's anchor to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellSelectionChanged {
    pub focus: (usize, usize),
    pub range: CellRange,
}

/// Emitted when an item of a [`TableView::cell_menu`] is chosen: the data row and
/// column of the cell, and the chosen item's depth-first index (see
/// [`MenuItem::submenu`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellMenuChosen {
    pub row: usize,
    pub column: usize,
    pub index: usize,
}

/// Emitted when a cell was edited in place and its text changed (see
/// [`TableColumn::editable`]). `stored` tells whether [`TableData::set_cell`] took
/// the text; if not, the app updates its data and gives it to the table with
/// [`TableView::update_data`], which keeps the selection and the undo history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellEdited {
    /// The data row.
    pub row: usize,
    pub column: usize,
    pub text: String,
    pub stored: bool,
}

#[derive(Debug, Clone)]
struct CellChange {
    row: usize,
    column: usize,
    before: String,
    after: String,
}

/// The changes to a data grid's cells that can be undone and redone. Each entry is
/// what one action changed (an edit, a paste, a cut, a clear), undone as a whole.
#[derive(Debug, Default)]
struct GridHistory {
    undo: Vec<Vec<CellChange>>,
    redo: Vec<Vec<CellChange>>,
    /// What the action under way has changed so far.
    pending: Vec<CellChange>,
}

impl GridHistory {
    /// Close the action under way: what it changed becomes the next thing to undo,
    /// and what was undone can no longer be redone.
    fn commit(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        self.undo.push(std::mem::take(&mut self.pending));
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.pending.clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Press {
    None,
    /// Pressing a column's header, at widget `x`: a click sorts, a drag (with
    /// [`TableView::reorderable_columns`]) moves the column.
    Header(usize, f32),
    /// Dragging `column`'s header sideways: the pointer is at widget `x`, and the
    /// column would be dropped before place `drop` (see [`TableView::column_order`];
    /// the number of columns for after the last).
    MoveColumn {
        column: usize,
        x: f32,
        drop: usize,
    },
    Resize {
        column: usize,
        x: f32,
        width: f32,
    },
    Row {
        /// The data row pressed.
        row: usize,
        at: Point,
        /// The press kept a multiple selection; without a drag the click applies on
        /// release.
        click: bool,
        dragging: bool,
        /// Displayed position the rows would be dropped before.
        drop: usize,
    },
    Cells,
    Button {
        row: usize,
        column: usize,
    },
    /// Pressing button `index` of a [`CellLook::Buttons`] cell, or of a group row's
    /// own buttons (no column).
    Action {
        row: usize,
        column: Option<usize>,
        index: usize,
    },
    Group(usize),
    /// Pressing the header of the row number column.
    Numbers,
    /// Pressing the checkbox of a data row, or the header's (`None`).
    Check(Option<usize>),
    /// Pressing a column's filter button in the header.
    FilterButton(usize),
}

impl Press {
    /// The data row pressed.
    fn row(self) -> Option<usize> {
        match self {
            Press::Row { row, .. } | Press::Button { row, .. } | Press::Action { row, .. } => {
                Some(row)
            }
            Press::Check(row) => row,
            _ => None,
        }
    }

    /// The same press on data row `to`.
    fn on_row(mut self, to: usize) -> Self {
        match &mut self {
            Press::Row { row, .. }
            | Press::Button { row, .. }
            | Press::Action { row, .. }
            | Press::Check(Some(row)) => *row = to,
            _ => {}
        }
        self
    }
}

/// Rows of cells under column headers (`NSTableView`).
///
/// Only the rows inside the view are drawn and only their cells' text is shaped, so
/// scrolling and selecting cost the same with 100 or 100,000 rows. The data stays in
/// the [`TableData`]; the table keeps the displayed order and a selection mark per row.
pub struct TableView {
    data: Box<dyn TableData>,
    columns: Vec<TableColumn>,
    /// Each column's width on screen: its own, plus its share of the room left over
    /// for a flexible column ([`TableView::layout_columns`]).
    widths: Vec<f32>,
    /// Each column's font, resolved by the first paint.
    families: Option<Vec<Option<FontFamily>>>,
    /// Each column's font for the second line of its cells, resolved with `families`.
    detail_families: Vec<Option<FontFamily>>,
    /// Where the pointer is over the table (widget coordinates), if it is.
    hover: Option<Point>,
    hover_rows: bool,
    group_cells: bool,
    member_indent: f32,
    member_indent_column: usize,
    header_uppercase: bool,
    header_family: Option<String>,
    header_family_id: Option<FontFamily>,
    header_fill: Option<Paint>,
    bordered: bool,
    /// The table's background (the surface color when `None`).
    fill: Option<Paint>,
    row_separators: bool,
    content_inset: f32,
    cell_pad: f32,
    /// The buttons of [`CellLook::Buttons`] cells the last paint drew.
    hits: Vec<ButtonHit>,
    /// Data rows in displayed order: those of `all` that the filter lets through.
    order: Vec<usize>,
    /// Every data row in sorted (or dragged) order, shown or not.
    all: Vec<usize>,
    filter: RowFilter,
    groups: Vec<bool>,
    /// Displayed positions of the group rows, ascending.
    group_at: Vec<usize>,
    floats_group_rows: bool,
    /// The sort keys, most significant first: (column, ascending).
    sort: Vec<(usize, bool)>,
    /// Whether the table orders the rows itself when sorted (see
    /// [`TableView::sorts_rows`]).
    sorts_rows: bool,
    selection: Selection,
    checkboxes: bool,
    row_numbers: bool,
    number_mark: CachedText,
    scroller: Scroller,
    row_height: f32,
    alternating: bool,
    header: bool,
    reorderable: bool,
    /// Whether the person may move columns by dragging their headers.
    reorderable_columns: bool,
    /// Where in its header a dragged column was taken (from its left edge).
    column_grab: f32,
    /// The columns in the order shown: `column_order[place]` is a column's index.
    column_order: Vec<usize>,
    /// Each column's place (the inverse of `column_order`).
    column_places: Vec<usize>,
    /// The column whose header menu is asked for next (set by the context menu key),
    /// and the column whose header menu is open.
    header_menu_column: Cell<Option<usize>>,
    width: Dimension,
    /// `None` fills the parent ([`TableView::fill_height`]).
    height: Option<f32>,
    /// Keyed by data row, column and part: 0 for the text, 1 + i for button i's label.
    cells: TextCache<(usize, usize, usize)>,
    /// Cells (data row, column) drawn shortened by the last paint: their tooltip is the
    /// whole text.
    shortened: HashSet<(usize, usize)>,
    /// While rows are dragged, or cells selected by dragging, near the top or bottom:
    /// the pointer (widget coordinates) and the time of the last scroll step.
    autoscroll: Option<(Point, f64)>,
    titles: Vec<CachedText>,
    /// Each column's place among several sort keys ("2"), drawn by its arrow.
    sort_ranks: Vec<CachedText>,
    /// What a [`super::FindBar`] looks for in the cells ([`TableView::find`]).
    find: CellFind,
    press: Press,
    last_click: Option<(f64, usize)>,
    size: Size,
    /// A data row (and column, for a cell) to scroll to once the table has a size.
    pending_reveal: Option<(usize, Option<usize>)>,
    /// Displayed position of each data row (the inverse of `order`).
    position: Vec<usize>,
    cell_mode: bool,
    /// The focused cell and the anchor of the selected range, as (data row, column).
    cell_focus: Option<(usize, usize)>,
    cell_anchor: Option<(usize, usize)>,
    frozen: usize,
    frozen_trailing: usize,
    /// Edits a cell in place: the item is the data row, `edit_column` the column.
    editor: Renamer,
    edit_column: usize,
    /// What was typed to select a row by its text, and when the last of it was typed.
    typed: String,
    typed_at: f64,
    history: GridHistory,
    column_chooser: bool,
    cell_menu: Option<CellMenu>,
    /// The cell (data row, column) whose [`TableView::cell_menu`] is open (set when it
    /// is asked for).
    menu_cell: Cell<Option<(usize, usize)>>,
    /// The cell (data row, column) the [`Event::ContextPress`] being dispatched chose,
    /// so the menu asked for next is that cell's even if choosing it scrolled.
    pressed_cell: Cell<Option<(usize, usize)>>,
    /// Whether the person can filter columns by their values.
    value_filters: bool,
    /// What each item of the open header menu does, by depth-first index.
    header_actions: RefCell<Vec<HeaderAction>>,
    /// The header menu asked for next comes from the keyboard with no cell focused, so
    /// it names no column.
    header_menu_keys: Cell<bool>,
    /// The key that asks for a menu is being handled: the header's menu then opens in a
    /// table that shows no header too.
    menu_key: Cell<bool>,
    /// The column whose value filter panel is open.
    filter_panel: Option<usize>,
}

/// What an item of a table's header menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderAction {
    /// A separator, or an item that opens a submenu.
    Nothing,
    Move(usize, bool),
    ToggleVisible(usize),
    FilterValues(usize),
    ClearFilter(usize),
    ClearFilters,
}

impl std::fmt::Debug for TableView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableView")
            .field("rows", &self.order.len())
            .field("columns", &self.columns.len())
            .field("sort", &self.sort)
            .finish_non_exhaustive()
    }
}

impl TableView {
    pub fn new(columns: Vec<TableColumn>, data: impl TableData + 'static) -> Self {
        let rows = data.row_count();
        let mut scroller = Scroller::new();
        scroller.horizontal = true;
        let groups = (0..rows).map(|r| data.is_group_row(r)).collect();
        // Every row in the data's order. A copy is much cheaper than counting again
        // where a table has a million rows.
        let order: Vec<usize> = (0..rows).collect();
        let mut table = Self {
            data: Box::new(data),
            titles: (0..columns.len()).map(|_| CachedText::default()).collect(),
            sort_ranks: (0..columns.len()).map(|_| CachedText::default()).collect(),
            find: CellFind::default(),
            widths: columns.iter().map(|c| c.width).collect(),
            columns,
            families: None,
            detail_families: Vec::new(),
            hover: None,
            hover_rows: false,
            group_cells: false,
            member_indent: 0.0,
            member_indent_column: 0,
            header_uppercase: false,
            header_family: None,
            header_family_id: None,
            header_fill: None,
            bordered: true,
            fill: None,
            row_separators: false,
            content_inset: 0.0,
            cell_pad: TABLE_CELL_PADDING,
            hits: Vec::new(),
            all: order.clone(),
            position: order.clone(),
            order,
            filter: RowFilter::default(),
            groups,
            group_at: Vec::new(),
            floats_group_rows: true,
            sort: Vec::new(),
            sorts_rows: true,
            selection: Selection::new(SelectionMode::Multiple, rows),
            checkboxes: false,
            row_numbers: false,
            number_mark: CachedText::default(),
            scroller,
            row_height: TABLE_ROW,
            alternating: true,
            header: true,
            reorderable: false,
            reorderable_columns: false,
            column_grab: 0.0,
            column_order: Vec::new(),
            column_places: Vec::new(),
            header_menu_column: Cell::new(None),
            width: percent(1.0),
            height: Some(320.0),
            cells: TextCache::default(),
            shortened: HashSet::new(),
            autoscroll: None,
            press: Press::None,
            last_click: None,
            size: Size::default(),
            pending_reveal: None,
            cell_mode: false,
            cell_focus: None,
            cell_anchor: None,
            frozen: 0,
            frozen_trailing: 0,
            editor: Renamer::default(),
            edit_column: 0,
            typed: String::new(),
            typed_at: f64::NEG_INFINITY,
            history: GridHistory::default(),
            column_chooser: false,
            cell_menu: None,
            menu_cell: Cell::new(None),
            pressed_cell: Cell::new(None),
            value_filters: false,
            header_actions: RefCell::new(Vec::new()),
            header_menu_keys: Cell::new(false),
            menu_key: Cell::new(false),
            filter_panel: None,
        };
        table.column_order = (0..table.columns.len()).collect();
        table.column_places = table.column_order.clone();
        table.find_group_rows();
        table
    }

    /// Keep the group row being scrolled through pinned to the top of the view (on by
    /// default; see [`TableData::is_group_row`]).
    pub fn floats_group_rows(mut self, floats: bool) -> Self {
        self.floats_group_rows = floats;
        self
    }

    pub fn is_group_row(&self, row: usize) -> bool {
        self.groups.get(row).copied().unwrap_or(false)
    }

    /// Draw group rows like other rows, with every column's cell and its
    /// [`TableData::cell_look`] (buttons included), in bold on the group's band,
    /// instead of only the first cell's text across the columns (off by default).
    pub fn group_row_cells(mut self, cells: bool) -> Self {
        self.group_cells = cells;
        self
    }

    /// Indent the first cell of the rows under a group row by `indent`, with a rule in
    /// the indent that runs down the group (0, no indent, by default). See
    /// [`TableView::group_member_indent_column`] to indent another column.
    pub fn group_member_indent(mut self, indent: f32) -> Self {
        self.member_indent = indent.max(0.0);
        self
    }

    /// The first column (0) by default.
    pub fn group_member_indent_column(mut self, column: usize) -> Self {
        self.member_indent_column = column;
        self
    }

    /// Tint the row under the pointer (off by default).
    pub fn highlights_hovered_row(mut self, highlights: bool) -> Self {
        self.hover_rows = highlights;
        self
    }

    /// The data row under the pointer, if the pointer is over a row that is not a
    /// group row.
    pub fn hovered_row(&self) -> Option<usize> {
        let pos = self.position_at(self.hover?)?;
        let id = self.order[pos];
        (!self.groups[id]).then_some(id)
    }

    /// Show the column titles in uppercase (off by default).
    pub fn header_uppercase(mut self, uppercase: bool) -> Self {
        self.header_uppercase = uppercase;
        self
    }

    pub fn header_font_family(mut self, family: impl Into<String>) -> Self {
        self.header_family = Some(family.into());
        self
    }

    /// The header's background (the table's [`TableView::background`] by default).
    pub fn header_background(mut self, fill: impl Into<Paint>) -> Self {
        self.header_fill = Some(fill.into());
        self
    }

    /// On by default.
    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// The table's background under the rows and the header (the surface color by
    /// default).
    pub fn background(mut self, fill: impl Into<Paint>) -> Self {
        self.fill = Some(fill.into());
        self
    }

    /// Draw a thin line under each row, as [`TableData::row_separator`] says (off by
    /// default).
    pub fn row_separators(mut self, separators: bool) -> Self {
        self.row_separators = separators;
        self
    }

    /// 0 by default. Row backgrounds, the selection and the lines under rows still run
    /// from side to side.
    pub fn content_inset(mut self, inset: f32) -> Self {
        self.content_inset = inset.max(0.0);
        self
    }

    /// Also applies to the header's titles. [`TABLE_CELL_PADDING`] (8) by default.
    pub fn cell_padding(mut self, padding: f32) -> Self {
        self.cell_pad = padding.max(0.0);
        self
    }

    /// The width column `column` takes on screen after the last layout: its
    /// [`TableColumn::width`] plus, for a [`TableColumn::flex`] column, its share of
    /// the room left in the view.
    pub fn column_width(&self, column: usize) -> f32 {
        self.widths[column]
    }

    /// Give column `column` a fixed `width` (at least its
    /// [`TableColumn::min_width`]), as dragging its edge does: a flexible or shrinking
    /// column stops being one. The width is part of the table's saved state (see
    /// [`crate::UiTree::set_autosave_name`]). Nothing is emitted.
    pub fn set_column_width(&mut self, cx: &mut UpdateCx, column: usize, width: f32) {
        let Some(col) = self.columns.get_mut(column) else {
            return;
        };
        if !width.is_finite() {
            return;
        }
        col.width = width.max(col.min_width);
        col.flex = 0.0;
        col.shrink = None;
        col.resized = true;
        self.sync(self.size);
        cx.request_paint();
    }

    /// The displayed position of the group row pinned to the top of the view, if one
    /// is (after the last layout).
    pub fn floating_group_row(&self) -> Option<usize> {
        self.floating_group().map(|(pos, _)| pos)
    }

    /// Focus and select cells instead of rows (a data grid; off by default). Row
    /// selection is not used then.
    pub fn cell_selection(mut self, cells: bool) -> Self {
        self.cell_mode = cells;
        self
    }

    pub fn frozen_columns(mut self, count: usize) -> Self {
        self.frozen = count;
        self
    }

    pub fn frozen_column_count(&self) -> usize {
        self.frozen.min(self.columns.len())
    }

    /// Keep the last `count` columns (actions, status) at the view's right edge while
    /// the others scroll sideways under them, as CSS `position: sticky; right: 0`:
    /// they sit after the other columns when everything fits, and stay in view when
    /// the columns are wider than the view. Columns already frozen at the start
    /// ([`TableView::frozen_columns`]) do not count.
    pub fn frozen_trailing_columns(mut self, count: usize) -> Self {
        self.frozen_trailing = count;
        self
    }

    pub fn frozen_trailing_column_count(&self) -> usize {
        (self.frozen_trailing).min(self.columns.len() - self.frozen_column_count())
    }

    /// Let the person show and hide columns from the header's context menu
    /// (right-click, Ctrl-click on a Mac, or the context menu key), as `NSTableView`
    /// does. Off by default. Choosing one emits [`ColumnVisibilityChanged`]; the last
    /// column shown cannot be hidden.
    pub fn column_chooser(mut self, chooser: bool) -> Self {
        self.column_chooser = chooser;
        self
    }

    /// A context menu for each cell: `menu(row, column)` (data row, column index) gives
    /// its items (none: no menu). A right click on a data cell (not a group row, the
    /// row numbers or the checkboxes), Ctrl-click on a Mac, or the context menu key
    /// opens it. A right click first selects the cell (or its row) unless it is part of
    /// a selection of several; the context menu key opens the focused cell's menu (in
    /// row selection, the lead row's first visible column), so it no longer reaches
    /// [`TableView::column_chooser`]. A choice emits [`CellMenuChosen`].
    pub fn cell_menu(mut self, menu: impl Fn(usize, usize) -> Vec<MenuItem> + 'static) -> Self {
        self.cell_menu = Some(Box::new(menu));
        self
    }

    /// The cell whose menu is open, as (data row, column).
    pub fn menu_cell(&self) -> Option<(usize, usize)> {
        self.menu_cell.get()
    }

    /// Whether `column` is shown (`false` for a column that does not exist).
    pub fn is_column_visible(&self, column: usize) -> bool {
        self.columns.get(column).is_some_and(|c| !c.hidden)
    }

    /// The columns shown, in the order shown.
    pub fn visible_columns(&self) -> Vec<usize> {
        (self.column_order.iter().copied())
            .filter(|&c| !self.columns[c].hidden)
            .collect()
    }

    /// Let the person move columns by dragging their headers sideways, as
    /// `NSTableView` does with `allowsColumnReordering`, and from the header's menu
    /// (right-click, or the context menu key for the focused cell's column, or the
    /// first column shown without one; with a [`TableView::cell_menu`] the key opens
    /// that instead): "Move Column Left" and "Move Column Right". Off by default. A column moves
    /// among its neighbours of the same part of the table: the columns frozen at the
    /// start ([`TableView::frozen_columns`]), those that scroll, or those frozen at
    /// the end. A drag that does not move far enough, or Escape during it, leaves the
    /// order as it was, and a click without a drag still sorts. A move emits
    /// [`ColumnMoved`]. The order is part of the table's saved state (see
    /// [`crate::UiTree::set_autosave_name`]).
    pub fn reorderable_columns(mut self, reorderable: bool) -> Self {
        self.reorderable_columns = reorderable;
        self
    }

    /// Every column's index, shown or hidden, in the order shown: `column_order()[place]`.
    /// Columns are moved by the person ([`TableView::reorderable_columns`]) or with
    /// [`TableView::move_column`]; until then this is `0, 1, 2, …`. A column's index
    /// never changes: [`TableData`], events and the other methods name columns by
    /// it. Copying, exporting, finding, the arrow keys and the accessibility tree
    /// follow the order shown.
    pub fn column_order(&self) -> &[usize] {
        &self.column_order
    }

    /// The place of `column` in [`TableView::column_order`] (`None` for a column that
    /// does not exist). [`CellRange::columns`] counts places.
    pub fn column_place(&self, column: usize) -> Option<usize> {
        self.column_places.get(column).copied()
    }

    /// Move `column` to place `to` (clamped to the last place) of
    /// [`TableView::column_order`], shifting the columns between. Unlike a drag, it may
    /// move a column into or out of the frozen parts: the first
    /// [`TableView::frozen_columns`] places stay frozen, whichever columns are in
    /// them. Works whether or not the table is [`TableView::reorderable_columns`].
    /// Returns whether the order changed; nothing is emitted.
    pub fn move_column(&mut self, cx: &mut UpdateCx, column: usize, to: usize) -> bool {
        let changed = self.place_column(column, to).is_some();
        if changed {
            cx.request_paint();
        }
        changed
    }

    /// Set the whole order (every column's index once). Returns whether it changed;
    /// an order that is not a permutation of the columns changes nothing.
    fn set_column_order(&mut self, order: Vec<usize>) -> bool {
        let n = self.columns.len();
        let mut seen = vec![false; n];
        let valid = order.len() == n
            && order
                .iter()
                .all(|&c| c < n && !std::mem::replace(&mut seen[c], true));
        if !valid || order == self.column_order {
            return false;
        }
        self.column_order = order;
        self.order_changed();
        true
    }

    /// Move `column` to place `to`; the place it left, or `None` when nothing moved.
    fn place_column(&mut self, column: usize, to: usize) -> Option<usize> {
        let from = self.column_place(column)?;
        let to = to.min(self.columns.len() - 1);
        if from == to {
            return None;
        }
        let c = self.column_order.remove(from);
        self.column_order.insert(to, c);
        self.order_changed();
        Some(from)
    }

    fn order_changed(&mut self) {
        for (place, &c) in self.column_order.iter().enumerate() {
            self.column_places[c] = place;
        }
        // The order of the matches goes with the order of the columns.
        self.find.stale = true;
        self.sync(self.size);
    }

    /// The part of the table a place is in: those frozen at the start, those that
    /// scroll, or those frozen at the end, as a range of places.
    fn part_of(&self, place: usize) -> Range<usize> {
        let (frozen, trailing) = (self.frozen_column_count(), self.trailing_start());
        if place < frozen {
            0..frozen
        } else if place >= trailing {
            trailing..self.columns.len()
        } else {
            frozen..trailing
        }
    }

    /// The columns at `places`, in order.
    fn columns_at(&self, places: Range<usize>) -> Vec<usize> {
        self.column_order[places].to_vec()
    }

    /// The place `column` would go to when moved one shown column back (`forward`
    /// false) or on, within its part of the table; `None` at the end of the part.
    fn step_place(&self, column: usize, forward: bool) -> Option<usize> {
        let place = self.column_place(column)?;
        let part = self.part_of(place);
        let mut places = (part.start..part.end).filter(|&p| p != place);
        if forward {
            places.find(|&p| p > place && !self.columns[self.column_order[p]].hidden)
        } else {
            places
                .rev()
                .find(|&p| p < place && !self.columns[self.column_order[p]].hidden)
        }
    }

    /// Move `column` past its shown neighbour (see [`TableView::step_place`]),
    /// emitting [`ColumnMoved`].
    fn step_column(&mut self, cx: &mut EventCx, column: usize, forward: bool) {
        if let Some(to) = self.step_place(column, forward) {
            self.column_moved(cx, column, to);
        }
    }

    /// Whether `column` can be dragged: another column is shown in its part of the
    /// table.
    fn movable(&self, column: usize) -> bool {
        self.step_place(column, false).is_some() || self.step_place(column, true).is_some()
    }

    /// The place a dragged `column` would be dropped before for a pointer at widget
    /// `x`: the shown column of its part whose middle is right of `x`, or the end of
    /// the part.
    fn column_drop(&self, column: usize, x: f32) -> usize {
        let part = self.part_of(self.column_places[column]);
        let spans = self.column_spans();
        (part.clone())
            .find(|&p| {
                let c = self.column_order[p];
                !self.columns[c].hidden && x < (spans[c].0 + spans[c].1) / 2.0
            })
            .unwrap_or(part.end)
    }

    /// The place `column` goes to when dropped before place `drop`, if that moves it.
    fn drop_target(&self, column: usize, drop: usize) -> Option<usize> {
        let from = self.column_places[column];
        let to = if drop > from { drop - 1 } else { drop };
        // Hidden columns between the column and the drop do not count.
        let between = if to > from {
            from + 1..to + 1
        } else {
            to..from
        };
        (between.clone())
            .any(|p| !self.columns[self.column_order[p]].hidden)
            .then_some(to)
    }

    /// The dragged header following the pointer, and the line where the column would
    /// go. `colors` are the header's tint, the ink and the accent.
    fn paint_column_move(
        &mut self,
        cx: &mut PaintCx,
        (column, x, drop): (usize, f32, usize),
        (tint, ink, accent): (Color, Color, Color),
        title_style: TextStyle,
    ) {
        let v = self.viewport();
        let spans = self.column_spans();
        if self.drop_target(column, drop).is_some() {
            let part = self.part_of(self.column_places[column]);
            let edge = if drop < part.end {
                spans[self.column_order[drop]].0
            } else {
                (part.rev())
                    .map(|p| self.column_order[p])
                    .find(|&c| !self.columns[c].hidden)
                    .map_or(v.right(), |c| spans[c].1)
            };
            let edge = edge.clamp(v.x + 1.0, (v.right() - 1.0).max(v.x + 1.0));
            cx.fill_rect(Rect::new(edge - 1.0, 0.0, 2.0, v.bottom()), accent);
        }
        let (left, right) = spans[column];
        let width = right - left;
        let ghost_x = (x - self.column_grab).clamp(v.x, (v.right() - width).max(v.x));
        let ghost = Rect::new(ghost_x, 2.0, width, TABLE_HEADER - 4.0);
        cx.rounded_rect(
            ghost,
            4.0,
            tint,
            Border {
                width: 1.0,
                color: accent,
            },
        );
        let title = &self.columns[column].title;
        let title = if self.header_uppercase {
            Cow::Owned(title.to_uppercase())
        } else {
            Cow::Borrowed(title.as_str())
        };
        let size = self.titles[column].shape(cx.text_store(), &title, title_style, None);
        if let Some(layout) = self.titles[column].layout() {
            let room = (width - 2.0 * self.cell_pad).max(0.0);
            cx.push_clip(Rect::new(ghost.x + self.cell_pad, 0.0, room, TABLE_HEADER));
            // Where the header draws its title.
            let x = match self.columns[column].align {
                ColumnAlign::Leading => ghost.x + self.cell_pad,
                ColumnAlign::Center => ghost.x + self.cell_pad + (room - size.width) / 2.0,
                ColumnAlign::Trailing => ghost.right() - self.cell_pad - size.width,
            };
            let at = Rect::new(
                x,
                (TABLE_HEADER - size.height) / 2.0,
                size.width,
                size.height,
            );
            cx.text(at, layout, ink);
            cx.pop_clip();
        }
    }

    /// Move `column` to place `to` for the person, emitting [`ColumnMoved`] and the
    /// changes to the selected range of cells.
    fn column_moved(&mut self, cx: &mut EventCx, column: usize, to: usize) {
        let cells = self.selected_cells();
        let Some(from) = self.place_column(column, to) else {
            return;
        };
        if let Some((id, c)) = self.cell_focus {
            self.reveal_cell(id, c);
        }
        if self.selected_cells() != cells {
            self.cells_changed(cx);
        }
        cx.emit(ColumnMoved {
            column,
            from,
            to: self.column_places[column],
        });
        cx.request_paint();
    }

    /// Show or hide `column`. A hidden column keeps its place, width and data: it
    /// takes no room, is not drawn, focused, copied or exported, and the words of
    /// [`TableView::set_filter_text`] are not looked for in it. A focused cell in it
    /// moves to the nearest column shown, and an edit in it is cancelled. The last
    /// column shown cannot be hidden. Part of the table's saved state (see
    /// [`crate::UiTree::set_autosave_name`]). Returns whether anything changed; nothing
    /// is emitted.
    pub fn set_column_visible(&mut self, cx: &mut UpdateCx, column: usize, visible: bool) -> bool {
        let changed = self.change_visibility(column, visible);
        if changed {
            cx.request_paint();
        }
        changed
    }

    /// The header's menu for `column` (the one under the pointer): with
    /// [`TableView::reorderable_columns`], moving it left and right; with
    /// [`TableView::column_chooser`], one item per hideable column in the order
    /// shown, checked when it is shown (the item of the only column shown is
    /// disabled).
    /// The header's menu for `column`, and what each item (depth first) does. With
    /// `any_column` (asked from the keyboard with no cell focused) the filter items
    /// name the columns instead.
    fn column_menu(
        &self,
        column: Option<usize>,
        any_column: bool,
    ) -> (Vec<MenuItem>, Vec<HeaderAction>) {
        let mut items = Vec::new();
        let mut actions = Vec::new();
        let separate = |items: &mut Vec<MenuItem>, actions: &mut Vec<HeaderAction>| {
            if !items.is_empty() {
                items.push(MenuItem::separator());
                actions.push(HeaderAction::Nothing);
            }
        };
        if let Some(column) = column.filter(|_| self.reorderable_columns) {
            items.push(
                MenuItem::new("Move Column Left").enabled(self.step_place(column, false).is_some()),
            );
            items.push(
                MenuItem::new("Move Column Right").enabled(self.step_place(column, true).is_some()),
            );
            actions.push(HeaderAction::Move(column, false));
            actions.push(HeaderAction::Move(column, true));
        }
        if self.value_filters {
            if any_column {
                let columns: Vec<usize> = (self.column_order.iter().copied())
                    .filter(|&c| !self.columns[c].hidden && self.columns[c].filterable)
                    .collect();
                if !columns.is_empty() {
                    separate(&mut items, &mut actions);
                    let submenu = columns
                        .iter()
                        .map(|&c| {
                            MenuItem::new(format!("{}\u{2026}", self.columns[c].title))
                                .checked(self.filter.values.contains_key(&c))
                        })
                        .collect();
                    items.push(MenuItem::new("Filter by Values").submenu(submenu));
                    actions.push(HeaderAction::Nothing);
                    actions.extend(columns.iter().map(|&c| HeaderAction::FilterValues(c)));
                    items.push(
                        MenuItem::new("Clear All Filters").enabled(!self.filter.values.is_empty()),
                    );
                    actions.push(HeaderAction::ClearFilters);
                }
            } else if let Some(column) = column.filter(|&c| self.columns[c].filterable) {
                separate(&mut items, &mut actions);
                items.push(MenuItem::new("Filter by Values\u{2026}"));
                actions.push(HeaderAction::FilterValues(column));
                items.push(
                    MenuItem::new("Clear Filter").enabled(self.filter.values.contains_key(&column)),
                );
                actions.push(HeaderAction::ClearFilter(column));
            }
        }
        if self.column_chooser {
            separate(&mut items, &mut actions);
            let shown = self.columns.iter().filter(|c| !c.hidden).count();
            for c in self.chooser_columns() {
                let col = &self.columns[c];
                items.push(
                    MenuItem::new(col.title.clone())
                        .checked(!col.hidden)
                        .enabled(col.hidden || shown > 1),
                );
                actions.push(HeaderAction::ToggleVisible(c));
            }
        }
        (items, actions)
    }

    fn has_header_menu(&self) -> bool {
        self.column_chooser || self.reorderable_columns || self.value_filters
    }

    /// The hideable columns, in the order shown: the column chooser's items.
    fn chooser_columns(&self) -> impl Iterator<Item = usize> + '_ {
        (self.column_order.iter().copied()).filter(|&c| self.columns[c].hideable)
    }

    fn change_visibility(&mut self, column: usize, visible: bool) -> bool {
        self.find.stale = true;
        let Some(col) = self.columns.get(column) else {
            return false;
        };
        if col.hidden != visible {
            return false;
        }
        if !visible && self.columns.iter().filter(|c| !c.hidden).count() <= 1 {
            return false;
        }
        self.columns[column].hidden = !visible;
        if !visible {
            if self.editor.item().is_some() && self.edit_column == column {
                self.editor.cancel();
            }
            let nearest = self.nearest_visible(column);
            for cell in [&mut self.cell_focus, &mut self.cell_anchor] {
                if let Some((_, c)) = cell
                    && *c == column
                {
                    *c = nearest;
                }
            }
        }
        if self.filter.is_active() {
            let shown = std::mem::take(&mut self.order);
            self.refilter();
            if self.order != shown {
                self.cells_reordered();
            }
        }
        self.sync(self.size);
        true
    }

    /// The column shown nearest `column` in the order shown: itself, else the next
    /// one shown, else the one before.
    fn nearest_visible(&self, column: usize) -> usize {
        let Some(place) = self.column_place(column) else {
            return column;
        };
        (place..self.columns.len())
            .chain((0..place).rev())
            .map(|p| self.column_order[p])
            .find(|&c| !self.columns[c].hidden)
            .unwrap_or(column)
    }

    /// The first column shown, if any.
    fn first_visible(&self) -> Option<usize> {
        self.visible_from(0, true)
    }

    /// The first column shown from place `place` on in the direction of `forward`
    /// (the column at `place` itself if shown), if there is one.
    fn visible_from(&self, place: usize, forward: bool) -> Option<usize> {
        let shown = |&c: &usize| !self.columns[c].hidden;
        if forward {
            (self.column_order.get(place..)?.iter().copied()).find(shown)
        } else {
            let end = (place + 1).min(self.columns.len());
            (self.column_order[..end].iter().rev().copied()).find(shown)
        }
    }

    /// The columns shown at `places`, in the order shown.
    fn shown_in(&self, places: Range<usize>) -> Vec<usize> {
        let places = places.start.min(self.columns.len())..places.end.min(self.columns.len());
        (self.column_order[places].iter().copied())
            .filter(|&c| !self.columns[c].hidden)
            .collect()
    }

    /// The focused cell as (data row, column), with [`TableView::cell_selection`].
    pub fn focused_cell(&self) -> Option<(usize, usize)> {
        self.cell_focus
    }

    /// The selected rectangle of cells, from the anchor to the focused cell.
    pub fn selected_cells(&self) -> Option<CellRange> {
        let (focus, anchor) = (self.cell_focus?, self.cell_anchor.or(self.cell_focus)?);
        let (a, b) = (self.position[focus.0], self.position[anchor.0]);
        let (c, d) = (self.column_places[focus.1], self.column_places[anchor.1]);
        Some(CellRange {
            rows: a.min(b)..a.max(b) + 1,
            columns: c.min(d)..c.max(d) + 1,
        })
    }

    /// Figures for the selected cells of a data grid (see [`CellSummary`]), over the
    /// columns shown and the rows that are not group rows. `None` with no cell
    /// selected or without [`TableView::cell_selection`]. Every selected cell is read.
    pub fn cell_summary(&self) -> Option<CellSummary> {
        if !self.cell_mode {
            return None;
        }
        let range = self.selected_cells()?;
        let columns = self.shown_in(range.columns.clone());
        let mut summary = CellSummary::empty();
        for pos in range.rows {
            let id = self.order[pos];
            if self.groups[id] {
                continue;
            }
            for &c in &columns {
                summary.add(&self.data.cell(id, c), self.data.sort_number(id, c));
            }
        }
        Some(summary)
    }

    /// Figures for `column` over the selected rows that are shown (see
    /// [`CellSummary`]): the total size of the files selected, say. `None` when no row
    /// is selected or the column is out of range.
    pub fn rows_summary(&self, column: usize) -> Option<CellSummary> {
        if column >= self.columns.len() {
            return None;
        }
        let rows: Vec<usize> = self
            .selection
            .ids()
            .into_iter()
            .filter(|&id| self.shown_at(id).is_some() && !self.groups[id])
            .collect();
        if rows.is_empty() {
            return None;
        }
        let mut summary = CellSummary::empty();
        for id in rows {
            summary.add(
                &self.data.cell(id, column),
                self.data.sort_number(id, column),
            );
        }
        Some(summary)
    }

    /// The selection as tab-separated text, as Cmd+C copies it: in a data grid the
    /// selected cells, otherwise every column of the selected rows, in displayed
    /// order. Group rows are left out. `None` when nothing is selected.
    pub fn copy_text(&self) -> Option<String> {
        let all = self.visible_columns();
        let rows: Vec<Vec<String>> = if self.cell_mode {
            let range = self.selected_cells()?;
            let columns = self.shown_in(range.columns.clone());
            range
                .rows
                .clone()
                .filter(|&pos| !self.is_group_at(pos))
                .map(|pos| self.row_text(self.order[pos], columns.iter().copied()))
                .collect()
        } else {
            (self.order.iter().copied())
                .filter(|&id| self.selection.is_selected(id) && !self.groups[id])
                .map(|id| self.row_text(id, all.iter().copied()))
                .collect()
        };
        (!rows.is_empty()).then(|| super::tsv::write(&rows))
    }

    /// The whole table as text in `format`, as an "Export…" command saves it: a first
    /// row of the titles of the columns shown, in the order shown (see
    /// [`TableView::column_order`]), then every row as shown (sorted, and only those
    /// the filter lets through), group rows left out. An app that reads such a file
    /// back into its columns goes by the titles of the first row.
    /// Spreadsheets open it; [`TableText::read`] reads it back.
    pub fn export_text(&self, format: TableText) -> String {
        let all = self.visible_columns();
        let mut rows = vec![all.iter().map(|&c| self.columns[c].title.clone()).collect()];
        rows.extend(
            self.order
                .iter()
                .filter(|&&id| !self.groups[id])
                .map(|&id| self.row_text(id, all.iter().copied())),
        );
        format.write(&rows)
    }

    fn row_text(&self, id: usize, columns: impl Iterator<Item = usize>) -> Vec<String> {
        columns
            .map(|c| self.data.cell(id, c).into_owned())
            .collect()
    }

    /// Whether the cell of data row `row` and `column` is in the selected range.
    pub fn is_cell_selected(&self, row: usize, column: usize) -> bool {
        self.selected_cells().is_some_and(|r| {
            self.position.get(row).is_some_and(|&pos| {
                self.column_place(column)
                    .is_some_and(|place| r.contains(pos, place))
                    && !self.groups[row]
            })
        })
    }

    /// Focus the cell of data row `row` and `column` (selecting only it) and scroll it
    /// into view. Nothing is emitted.
    pub fn select_cell(&mut self, cx: &mut UpdateCx, row: usize, column: usize) {
        if self.shown_at(row).is_some() && self.is_column_visible(column) && !self.groups[row] {
            self.cell_focus = Some((row, column));
            self.cell_anchor = Some((row, column));
            self.reveal_cell(row, column);
            cx.request_paint();
        }
    }

    /// Start editing the cell of data row `row` and `column` in place, if its column
    /// is editable (it is focused first). Returns whether editing started.
    pub fn edit_cell(&mut self, cx: &mut UpdateCx, row: usize, column: usize) -> bool {
        if self.shown_at(row).is_none() || !self.is_column_visible(column) || self.groups[row] {
            return false;
        }
        self.cell_focus = Some((row, column));
        self.cell_anchor = Some((row, column));
        let started = self.start_edit(row, column);
        cx.request_paint();
        started
    }

    /// The cell being edited as (data row, column), if any.
    pub fn editing_cell(&self) -> Option<(usize, usize)> {
        self.editor.item().map(|row| (row, self.edit_column))
    }

    pub fn edit_text(&self) -> Option<&str> {
        self.editor.text()
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Take back the last change to the cells, as Cmd+Z does in a data grid (for an
    /// Edit menu's Undo). A cell being edited is cancelled first. The changed cells are
    /// selected. Nothing is emitted: the cells the undo changed are returned as the
    /// [`CellEdited`] the key would have emitted, for an app that keeps its own copy of
    /// the data. Empty when there was nothing to undo.
    pub fn undo(&mut self, cx: &mut UpdateCx) -> Vec<CellEdited> {
        let editing = self.editor.item().is_some();
        self.editor.cancel();
        let edits = self.step_history(false);
        if editing || !edits.is_empty() {
            cx.request_paint();
        }
        edits
    }

    /// As Shift+Cmd+Z does; see [`TableView::undo`].
    pub fn redo(&mut self, cx: &mut UpdateCx) -> Vec<CellEdited> {
        let editing = self.editor.item().is_some();
        self.editor.cancel();
        let edits = self.step_history(true);
        if editing || !edits.is_empty() {
            cx.request_paint();
        }
        edits
    }

    /// [`TableView::set_data`] also clears it.
    pub fn clear_undo_history(&mut self) {
        self.history.clear();
    }

    /// Carry out what a [`super::FindBar`] asks (see [`super::drive_find`]): look for
    /// the query in the text of the cells shown, row by row in the order shown and
    /// across the columns shown, and go to a match by focusing its cell (selecting its
    /// row without [`TableView::cell_selection`]) and scrolling it into view. Every
    /// match is marked in the cells, the current one more strongly. A search starts at
    /// the focused cell or the lead row; Next and Previous wrap around.
    ///
    /// Replace changes every match in the current cell and moves on; Replace All
    /// changes every match in the cells shown, as one step of [`TableView::undo`]. Only
    /// cells of [`TableColumn::editable`] columns change (others are only gone to), a
    /// cell being edited in place is left as it was before, and the edits are kept for
    /// [`TableView::take_find_edits`]. The status counts matching cells; `replaced`
    /// counts the matches replaced.
    pub fn find(&mut self, cx: &mut UpdateCx, action: &FindAction) -> FindStatus {
        let mut replaced = None;
        match action {
            FindAction::Search { query, options } => {
                self.find.search = None;
                self.find.error = None;
                self.find.current = None;
                if !query.is_empty() {
                    match compile(query, *options) {
                        Ok(re) => self.find.search = Some((re, *options)),
                        Err(FindError(message)) => self.find.error = Some(message),
                    }
                }
                self.find.found = self.found_cells();
                let found = &self.find.found;
                let start = match (self.cell_mode, self.cell_focus) {
                    // Compared with the matches by displayed place, not column index.
                    (true, Some(cell)) => self.shown_cell(cell),
                    _ => self
                        .selection
                        .lead_position(&self.order)
                        .map(|pos| (pos, 0)),
                };
                let first = start
                    .and_then(|start| {
                        found
                            .iter()
                            .find(|&&cell| self.shown_cell(cell) >= Some(start))
                    })
                    .or(found.first())
                    .copied();
                self.go_to_found(first);
            }
            FindAction::Next => self.step_found(true),
            FindAction::Previous => self.step_found(false),
            FindAction::Replace(replacement) => {
                // Only a cell still shown: its row may have been filtered out or its
                // column hidden since the search went to it.
                if let Some((id, c)) = self.find.current
                    && let Some((re, options)) = &self.find.search
                    && self.shown_at(id).is_some()
                    && !self.columns[c].hidden
                {
                    let (text, count) =
                        regex_replace(&self.data.cell(id, c), re, *options, replacement);
                    if count > 0 {
                        self.editor.cancel();
                        if let Some(edit) = self.change_cell(id, c, &text) {
                            self.find.edits.push(edit);
                        }
                        self.history.commit();
                    }
                }
                self.step_found(true);
            }
            FindAction::ReplaceAll(replacement) => {
                let mut count = 0;
                if let Some((re, options)) = self.find.search.clone() {
                    self.editor.cancel();
                    for (id, c) in self.found_cells() {
                        let (text, n) =
                            regex_replace(&self.data.cell(id, c), &re, options, replacement);
                        if let Some(edit) = self.change_cell(id, c, &text) {
                            self.find.edits.push(edit);
                            count += n;
                        }
                    }
                    self.history.commit();
                }
                replaced = Some(count);
                // Stay on the current cell if it still matches.
                self.find.found = self.found_cells();
                let found = &self.find.found;
                self.find.current = self.find.current.filter(|cell| found.contains(cell));
            }
            FindAction::Close => {
                self.find.search = None;
                self.find.error = None;
                self.find.current = None;
                self.find.found.clear();
            }
        }
        cx.request_paint();
        let found = &self.find.found;
        FindStatus {
            total: found.len(),
            current: self
                .find
                .current
                .and_then(|cell| found.iter().position(|&f| f == cell)),
            error: self.find.error.clone(),
            replaced,
        }
    }

    /// The cell of the current match of [`TableView::find`], as (data row, column).
    pub fn found_cell(&self) -> Option<(usize, usize)> {
        self.find.current
    }

    /// The cells [`TableView::find`] has changed since this was last called, in the
    /// order changed: for an app that keeps its own copy of the data, as
    /// [`TableView::undo`] returns the edits it made.
    pub fn take_find_edits(&mut self) -> Vec<CellEdited> {
        std::mem::take(&mut self.find.edits)
    }

    /// The cells shown that the find query matches, in the order shown. Clears
    /// [`CellFind::stale`] as the list it gives is current.
    fn found_cells(&mut self) -> Vec<(usize, usize)> {
        self.find.stale = false;
        let Some((re, _)) = &self.find.search else {
            return Vec::new();
        };
        let columns = self.visible_columns();
        let mut found = Vec::new();
        for &id in &self.order {
            if self.groups[id] {
                continue;
            }
            for &c in &columns {
                if self.cell_found(re, id, c) {
                    found.push((id, c));
                }
            }
        }
        found
    }

    /// Whether the find query matches the text of a cell that shows text.
    fn cell_found(&self, re: &regex::Regex, id: usize, column: usize) -> bool {
        let look = self.data.cell_look(id, column);
        if matches!(look, CellLook::Buttons | CellLook::Loading) {
            return false;
        }
        regex_found(&self.data.cell(id, column), re)
    }

    /// Where a cell is shown, as (displayed position, column), to compare cells in the
    /// order a search goes through them; `None` for a cell of a hidden row.
    fn shown_cell(&self, (id, column): (usize, usize)) -> Option<(usize, usize)> {
        self.shown_at(id)
            .map(|pos| (pos, self.column_places[column]))
    }

    /// Go to the next (or previous) match after the current one, wrapping around. When
    /// the current cell no longer matches, the match after where it is.
    fn step_found(&mut self, forward: bool) {
        // Counted again only when something changed since: walking stays quick in a
        // table of many rows.
        if self.find.stale {
            self.find.found = self.found_cells();
        }
        let found = std::mem::take(&mut self.find.found);
        self.step_in(&found, forward);
        self.find.found = found;
    }

    fn step_in(&mut self, found: &[(usize, usize)], forward: bool) {
        if found.is_empty() {
            self.find.current = None;
            return;
        }
        let n = found.len();
        let at = self.find.current.and_then(|cell| {
            let key = self.shown_cell(cell)?;
            Some(match found.iter().position(|&f| f == cell) {
                Some(i) if forward => (i + 1) % n,
                Some(i) => (i + n - 1) % n,
                None if forward => found
                    .iter()
                    .position(|&f| self.shown_cell(f) > Some(key))
                    .unwrap_or(0),
                None => found
                    .iter()
                    .rposition(|&f| self.shown_cell(f) < Some(key))
                    .unwrap_or(n - 1),
            })
        });
        let at = at.unwrap_or(if forward { 0 } else { n - 1 });
        self.go_to_found(Some(found[at]));
    }

    fn go_to_found(&mut self, cell: Option<(usize, usize)>) {
        self.find.current = cell;
        let Some((id, column)) = cell else {
            return;
        };
        if self.cell_mode {
            self.cell_focus = Some((id, column));
            self.cell_anchor = Some((id, column));
        } else {
            self.selection.set(Some(id));
        }
        if let Some(pos) = self.shown_at(id) {
            self.reveal(pos);
        }
        self.reveal_cell(id, column);
    }

    fn step_history(&mut self, redo: bool) -> Vec<CellEdited> {
        self.find.stale = true;
        let entry = if redo {
            self.history.redo.pop()
        } else {
            self.history.undo.pop()
        };
        let Some(changes) = entry else {
            return Vec::new();
        };
        let rows = self.data.row_count();
        let mut edits = Vec::new();
        // Undo in the reverse order of the changes, so a cell changed twice ends with
        // its first text.
        let ordered: Vec<&CellChange> = if redo {
            changes.iter().collect()
        } else {
            changes.iter().rev().collect()
        };
        for change in ordered {
            if change.row >= rows || change.column >= self.columns.len() {
                continue;
            }
            let text = if redo { &change.after } else { &change.before };
            let stored = self.data.set_cell(change.row, change.column, text);
            edits.push(CellEdited {
                row: change.row,
                column: change.column,
                text: text.clone(),
                stored,
            });
        }
        self.select_changed(&changes);
        if redo {
            self.history.undo.push(changes);
        } else {
            self.history.redo.push(changes);
        }
        edits
    }

    fn select_changed(&mut self, changes: &[CellChange]) -> bool {
        if !self.cell_mode {
            return false;
        }
        // Only cells that are shown: neither rows the filter hides nor hidden columns
        // can be focused.
        let shown = changes.iter().filter_map(|c| {
            let pos = *self.position.get(c.row)?;
            (pos != HIDDEN && self.is_column_visible(c.column))
                .then_some((pos, self.column_places[c.column]))
        });
        let Some((top, bottom, left, right)) = shown.fold(None, |acc, (pos, c)| {
            Some(match acc {
                None => (pos, pos, c, c),
                Some((t, b, l, r)) => (pos.min(t), pos.max(b), c.min(l), c.max(r)),
            })
        }) else {
            return false;
        };
        // Corners of the rectangle in the order shown.
        let (left, right) = (self.column_order[left], self.column_order[right]);
        let anchor = Some((self.order[top], left));
        let focus = Some((self.order[bottom], right));
        if (self.cell_anchor, self.cell_focus) == (anchor, focus) {
            return false;
        }
        self.cell_anchor = anchor;
        self.cell_focus = focus;
        self.reveal_cell(self.order[bottom], right);
        true
    }

    fn history_key(&mut self, cx: &mut EventCx, redo: bool) {
        let before = (self.cell_anchor, self.cell_focus);
        let edits = self.step_history(redo);
        if edits.is_empty() && before == (self.cell_anchor, self.cell_focus) {
            return;
        }
        for edit in edits {
            cx.emit(edit);
        }
        if before != (self.cell_anchor, self.cell_focus) {
            self.scroller.flash(cx);
            self.cells_changed(cx);
        } else {
            cx.request_paint();
        }
    }

    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.selection.mode = mode;
        self
    }

    /// Draw a checkbox before the first column of every row, and one in the header.
    /// Group rows have none. Each change emits [`super::RowSelectionChanged`].
    ///
    /// The checkboxes are not a column of the data: column numbers, the copied and
    /// exported text, sorting and type to select are as without them. A data grid
    /// ([`TableView::cell_selection`]) and [`SelectionMode::None`] have no row
    /// selection, so no checkboxes either.
    pub fn selection_checkboxes(mut self, checkboxes: bool) -> Self {
        self.checkboxes = checkboxes;
        self
    }

    /// Number the rows, 1 up in displayed order, in a column before the first one (and
    /// before the [`TableView::selection_checkboxes`]) that stays in place when the
    /// columns scroll. Clicking its header, `#`, selects everything (every cell of a
    /// data grid, every row otherwise); clicking it again selects nothing.
    ///
    /// The numbers are not a column of the data: column numbers, the copied and
    /// exported text, sorting and type to select are as without them.
    pub fn row_numbers(mut self, numbers: bool) -> Self {
        self.row_numbers = numbers;
        self
    }

    /// Alternate the row background (on by default).
    pub fn alternating(mut self, alternating: bool) -> Self {
        self.alternating = alternating;
        self
    }

    /// Show the column header (on by default).
    pub fn header(mut self, header: bool) -> Self {
        self.header = header;
        self
    }

    /// Let rows be dragged to a new place; emits [`RowsMoved`].
    pub fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
        self
    }

    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = height;
        self
    }

    /// A fixed width instead of filling the parent.
    pub fn width(mut self, width: f32) -> Self {
        self.width = length(width);
        self
    }

    /// A fixed height (320 by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Fill the height the parent has left: the rest of a column, or the height of a
    /// row. The table follows the parent as it resizes.
    pub fn fill_height(mut self) -> Self {
        self.height = None;
        self
    }

    /// Change the height after the table was created: `Some` fixes it, `None` fills the
    /// parent as [`TableView::fill_height`] does.
    pub fn set_height(&mut self, cx: &mut UpdateCx, height: Option<f32>) {
        if self.height != height {
            self.height = height;
            cx.request_layout();
        }
    }

    pub fn columns(&self) -> &[TableColumn] {
        &self.columns
    }

    pub fn row_count(&self) -> usize {
        self.order.len()
    }

    pub fn displayed_rows(&self) -> &[usize] {
        &self.order
    }

    /// The sorted column and whether it is ascending: the first of
    /// [`TableView::sort_keys`].
    pub fn sort_column(&self) -> Option<(usize, bool)> {
        self.sort.first().copied()
    }

    /// The columns the rows are sorted by, most significant first, each with whether it
    /// is ascending. Rows equal in the first are ordered by the second, and so on. A
    /// header click sorts by one column; a Shift+click adds one (see [`SortChanged`]).
    pub fn sort_keys(&self) -> &[(usize, bool)] {
        &self.sort
    }

    /// Selected data rows, ascending.
    pub fn selected_rows(&self) -> Vec<usize> {
        self.selection.ids()
    }

    pub fn is_selected(&self, row: usize) -> bool {
        self.selection.is_selected(row)
    }

    pub fn selected_count(&self) -> usize {
        self.selection.count()
    }

    /// The data row acted on last.
    pub fn lead_row(&self) -> Option<usize> {
        self.selection.lead
    }

    /// The vertical scroll position.
    pub fn scroll_offset(&self) -> f32 {
        self.scroller.offset.y
    }

    /// Displayed positions inside the view after the last layout.
    pub fn visible_rows(&self) -> Range<usize> {
        let v = self.viewport();
        let first = (self.scroller.offset.y.max(0.0) / self.row_height) as usize;
        let last = ((self.scroller.offset.y + v.height) / self.row_height).ceil() as usize;
        first.min(self.order.len())..last.min(self.order.len())
    }

    /// Select `rows` (data rows) and scroll the first into view.
    pub fn select_rows(&mut self, cx: &mut UpdateCx, rows: impl IntoIterator<Item = usize>) {
        let (groups, position) = (&self.groups, &self.position);
        self.selection.set_many(
            rows.into_iter()
                .filter(|&r| !groups.get(r).copied().unwrap_or(true) && position[r] != HIDDEN),
        );
        if let Some(pos) = self.selection.ids().first().map(|&id| self.position[id]) {
            self.reveal(pos);
        }
        cx.request_paint();
    }

    /// Replace the rows (keeping the sort column and the filter; the selection is
    /// cleared).
    pub fn set_data(&mut self, cx: &mut UpdateCx, data: impl TableData + 'static) {
        self.data = Box::new(data);
        let rows = self.data.row_count();
        self.all = (0..rows).collect();
        self.groups = (0..rows).map(|r| self.data.is_group_row(r)).collect();
        self.selection.resize(rows);
        self.selection.set(None);
        self.editor.cancel();
        self.cell_focus = None;
        self.cell_anchor = None;
        self.pending_reveal = None;
        self.history.clear();
        self.apply_sort();
        self.refilter();
        cx.request_paint();
    }

    /// Replace the data with the same rows after some of their cells changed: what an
    /// app whose [`TableData`] does not store edits does on [`CellEdited`] (with
    /// `stored` false). Unlike [`TableView::set_data`], it keeps the selection, the
    /// focused cell, a cell being edited, the scroll position, the rows' order and the
    /// undo history, as an edit the data stored itself does. When the row count or the
    /// group rows differ, the rows are not the same and it is [`TableView::set_data`].
    pub fn update_data(&mut self, cx: &mut UpdateCx, data: impl TableData + 'static) {
        self.find.stale = true;
        let rows = data.row_count();
        let same =
            rows == self.groups.len() && (0..rows).all(|r| data.is_group_row(r) == self.groups[r]);
        if !same {
            self.set_data(cx, data);
            return;
        }
        self.data = Box::new(data);
        cx.request_paint();
    }

    /// Replace the rows like [`TableView::set_data`] but keep the selection: a row of the
    /// new data stays selected (and the lead stays the lead, and a Shift range goes on from
    /// where it started) when `key` gives it the same key as a row selected before. A press
    /// or an open [`TableView::cell_menu`] stays with its row, or ends when the row is
    /// gone. The scroll position is kept.
    pub fn set_data_keeping_selection<K: Eq + Hash>(
        &mut self,
        cx: &mut UpdateCx,
        data: impl TableData + 'static,
        key: impl Fn(&dyn TableData, usize) -> K,
    ) {
        let selected: HashSet<K> = self
            .selection
            .ids()
            .into_iter()
            .map(|row| key(&*self.data, row))
            .collect();
        let lead = self.selection.lead.map(|row| key(&*self.data, row));
        let anchor = (self.selection.anchor()).map(|row| key(&*self.data, row));
        let pressed = (self.press.row())
            .filter(|&row| self.groups.get(row) == Some(&false))
            .map(|row| key(&*self.data, row));
        let menu = (self.menu_cell.get()).map(|(row, column)| (key(&*self.data, row), column));
        self.set_data(cx, data);
        let row_of = |wanted: K| {
            (0..self.groups.len()).find(|&row| !self.groups[row] && key(&*self.data, row) == wanted)
        };
        let menu = menu.and_then(|(key, column)| Some((row_of(key)?, column)));
        if let Some(key) = pressed {
            self.press = row_of(key).map_or(Press::None, |row| self.press.on_row(row));
        }
        self.menu_cell.set(menu);
        if selected.is_empty() {
            return;
        }
        let rows = self.data.row_count();
        let kept: Vec<usize> = (0..rows)
            .filter(|&row| {
                !self.groups[row]
                    && self.position[row] != HIDDEN
                    && selected.contains(&key(&*self.data, row))
            })
            .collect();
        self.selection.set_many(kept);
        let selected_row = |table: &Self, wanted: K| {
            (0..rows)
                .find(|&row| table.selection.is_selected(row) && key(&*table.data, row) == wanted)
        };
        if let Some(row) = lead.and_then(|key| selected_row(self, key)) {
            self.selection.lead = Some(row);
        }
        if let Some(row) = anchor.and_then(|key| selected_row(self, key)) {
            self.selection.set_anchor(row);
        }
    }

    /// Scroll so that data row `row` is inside the view (once the table has a size, if it
    /// has none yet). The selection does not change.
    pub fn scroll_to_row(&mut self, cx: &mut UpdateCx, row: usize) {
        if let Some(pos) = self.shown_at(row) {
            self.reveal(pos);
            cx.request_paint();
        }
    }

    /// Whether a click on a sortable header orders the rows (the default). Off, the
    /// header still shows the sort and [`SortChanged`] is emitted, but the rows stay in
    /// the data's order: for data sorted elsewhere, such as rows a server returns in
    /// the order asked for (see [`super::RemoteRows`]), where sorting here would read
    /// every row.
    pub fn sorts_rows(mut self, sorts: bool) -> Self {
        self.sorts_rows = sorts;
        self
    }

    /// The data changed behind the table's back, through state it shares with the app
    /// (see [`super::RemoteRows`]): draw the cells again. When the row count or the
    /// group rows changed, the rows are taken again as by [`TableView::set_data`],
    /// keeping the scroll position as far as the rows allow.
    pub fn data_changed(&mut self, cx: &mut UpdateCx) {
        self.find.stale = true;
        let rows = self.data.row_count();
        let same = rows == self.groups.len()
            && (0..rows).all(|r| self.data.is_group_row(r) == self.groups[r]);
        if !same {
            self.all = (0..rows).collect();
            self.groups = (0..rows).map(|r| self.data.is_group_row(r)).collect();
            self.selection.resize(rows);
            self.selection.set(None);
            self.editor.cancel();
            self.cell_focus = None;
            self.cell_anchor = None;
            self.pending_reveal = None;
            self.history.clear();
            self.apply_sort();
            self.refilter();
            cx.request_layout();
        }
        cx.request_paint();
    }

    /// Sort by `column` alone as a header click would, without emitting
    /// [`SortChanged`].
    pub fn sort_by(&mut self, cx: &mut UpdateCx, column: usize, ascending: bool) {
        if column < self.columns.len() {
            self.sort = vec![(column, ascending)];
            self.resort();
            cx.request_paint();
        }
    }

    /// Sort by several columns, most significant first, each with whether it is
    /// ascending, without emitting [`SortChanged`]. Columns out of range or that do not
    /// sort ([`ColumnSort::None`]), and a column given again, are left out. With no key
    /// left the table is no longer sorted and the rows go back to the data's order.
    pub fn sort_by_keys(
        &mut self,
        cx: &mut UpdateCx,
        keys: impl IntoIterator<Item = (usize, bool)>,
    ) {
        let mut sort: Vec<(usize, bool)> = Vec::new();
        for (column, ascending) in keys {
            let sortable = self
                .columns
                .get(column)
                .is_some_and(|c| c.sort != ColumnSort::None);
            if sortable && sort.iter().all(|&(c, _)| c != column) {
                sort.push((column, ascending));
            }
        }
        if sort.is_empty() {
            if self.sort.is_empty() {
                return;
            }
            self.sort.clear();
            if self.sorts_rows {
                self.all = (0..self.data.row_count()).collect();
            }
        } else {
            self.sort = sort;
        }
        self.resort();
        cx.request_paint();
    }

    /// Order the rows by the sort keys again and show them as the filter allows.
    fn resort(&mut self) {
        self.apply_sort();
        self.refilter();
        self.cells_reordered();
    }

    /// Show only the rows that contain each word of `query` (separated by spaces), in
    /// any letter case, in the text or second line of one of their cells: in every
    /// column, or in those given to [`TableView::filter_columns`]. An empty query
    /// shows every row again. Group rows stay while a row under them is shown, the
    /// sort and the scroll position are kept, and rows that are hidden are unselected
    /// (nothing is emitted, as with [`TableView::set_data`]). The matched letters are
    /// marked in the cells (see [`TableView::marks_filter_matches`]).
    ///
    /// The rows are matched when the query is set and when the data is replaced, not
    /// as cells are edited: a row edited so it no longer matches stays until then.
    pub fn set_filter_text(&mut self, cx: &mut UpdateCx, query: &str) {
        if self.filter.query.set(query) {
            self.filter_changed(cx);
        }
    }

    /// The columns [`TableView::set_filter_text`] searches (every column by default).
    pub fn filter_columns(mut self, columns: impl IntoIterator<Item = usize>) -> Self {
        self.filter.columns = Some(columns.into_iter().collect());
        self
    }

    /// Mark the letters [`TableView::set_filter_text`] matched in the cells (on by
    /// default). Cells shortened to fit their column are not marked.
    pub fn marks_filter_matches(mut self, marks: bool) -> Self {
        self.filter.unmarked = !marks;
        self
    }

    /// Show only the rows `keep` accepts, in addition to [`TableView::set_filter_text`].
    /// It is asked only for rows that are not group rows, by data row.
    pub fn set_filter(
        &mut self,
        cx: &mut UpdateCx,
        keep: impl Fn(&dyn TableData, usize) -> bool + 'static,
    ) {
        self.filter.keep = Some(Box::new(keep));
        self.filter_changed(cx);
    }

    /// Clear the filter text and the condition. Value filters stay (see
    /// [`TableView::clear_value_filters`]): they are the person's, and a search box
    /// emptied by the app should not undo them.
    pub fn clear_filter(&mut self, cx: &mut UpdateCx) {
        if !self.filter.query.is_empty() || self.filter.keep.is_some() {
            self.filter.query.set("");
            self.filter.keep = None;
            self.filter_changed(cx);
        }
    }

    pub fn filter_text(&self) -> &str {
        self.filter.query.text()
    }

    /// Whether a filter text, condition or value filter is set (even if every row
    /// matches it).
    pub fn is_filtered(&self) -> bool {
        self.filter.is_active()
    }

    /// Let the person filter columns by their values, as a spreadsheet's filter does
    /// (off by default). The header's menu (right click, or the Menu key or Shift+F10
    /// on the focused table) gets **Filter by Values…** and **Clear Filter**, and a
    /// filter button shows in a header under the pointer and stays in a filtered one.
    /// Both open a panel listing the column's texts with the number of rows of each,
    /// for rows the other filters show; the values unchecked there are hidden (see
    /// [`TableView::set_hidden_values`]) and [`ValueFilterChanged`] is emitted.
    /// Columns made [`TableColumn::filterable`]`(false)` have none.
    ///
    /// The value filters are saved with the table's view state. Choosing values reads
    /// the cell of every row, so it is not for [`super::RemoteRows`] tables.
    pub fn value_filters(mut self, filters: bool) -> Self {
        self.value_filters = filters;
        self
    }

    /// Hide the rows whose cell in `column` has one of `values` as its text (exactly),
    /// in addition to the other filters; no values shows every row again. Values
    /// that are not hidden stay shown, including those the data gains later. Like
    /// [`TableView::set_filter_text`], it keeps the sort and the scroll position,
    /// unselects the rows it hides and emits nothing. Works with or without
    /// [`TableView::value_filters`]; a column out of range is passed over.
    pub fn set_hidden_values<S: Into<String>>(
        &mut self,
        cx: &mut UpdateCx,
        column: usize,
        values: impl IntoIterator<Item = S>,
    ) {
        let values = values.into_iter().map(Into::into).collect();
        if self.change_value_filter(column, values) {
            cx.request_paint();
        }
    }

    /// The texts hidden in `column`, or `None` when it is not filtered by value.
    pub fn hidden_values(&self, column: usize) -> Option<&BTreeSet<String>> {
        self.filter.values.get(&column)
    }

    /// The columns filtered by value, in index order.
    pub fn value_filtered_columns(&self) -> Vec<usize> {
        self.filter.values.keys().copied().collect()
    }

    pub fn clear_value_filter(&mut self, cx: &mut UpdateCx, column: usize) {
        if self.change_value_filter(column, BTreeSet::new()) {
            cx.request_paint();
        }
    }

    pub fn clear_value_filters(&mut self, cx: &mut UpdateCx) {
        if !self.filter.values.is_empty() {
            self.filter.values.clear();
            self.value_filter_changed();
            cx.request_paint();
        }
    }

    /// The distinct texts of `column` with the number of rows that have each, over
    /// the rows every other filter shows (those hidden only by this column's value
    /// filter included), in the order the filter panel lists them: by number for a
    /// [`ColumnSort::Number`] column, else in letter order, blanks last. Group rows
    /// are left out.
    pub fn column_values(&self, column: usize) -> Vec<ColumnValue> {
        self.collect_values(column, "", usize::MAX).0
    }

    /// [`TableView::column_values`] containing `query`, up to `limit` of them, and
    /// whether every one was listed.
    fn collect_values(&self, column: usize, query: &str, limit: usize) -> (Vec<ColumnValue>, bool) {
        if column >= self.columns.len() {
            return (Vec::new(), true);
        }
        let data = &*self.data;
        let mut searched = self.filter.searched(self.columns.len());
        searched.retain(|&c| !self.columns[c].hidden);
        let mut texts = Vec::new();
        let rows = self.all.iter().copied().filter(|&id| {
            !self.groups[id]
                && self
                    .filter
                    .matches(data, id, &searched, &mut texts, Some(column))
        });
        let (mut values, complete) =
            count_values(rows.map(|id| data.cell(id, column)), query, limit);
        sort_values(&mut values, self.columns[column].sort == ColumnSort::Number);
        (values, complete)
    }

    /// Set the texts hidden in `column` (none: no value filter); whether that changed
    /// the filter.
    fn change_value_filter(&mut self, column: usize, hidden: BTreeSet<String>) -> bool {
        if column >= self.columns.len() || self.filter.values.get(&column) == Some(&hidden) {
            return false;
        }
        if hidden.is_empty() {
            if self.filter.values.remove(&column).is_none() {
                return false;
            }
        } else {
            self.filter.values.insert(column, hidden);
        }
        self.value_filter_changed();
        true
    }

    /// As [`TableView::filter_changed`], for callers with no [`UpdateCx`].
    fn value_filter_changed(&mut self) {
        self.refilter();
        self.cells_reordered();
        match self.selection.lead_position(&self.order) {
            Some(pos) => {
                self.reveal(pos);
            }
            None => self.scroller.offset.y = 0.0,
        }
    }

    /// Open the value filter panel under `column`'s header.
    fn open_filter_panel(&mut self, cx: &mut EventCx, column: usize) {
        if self.filter_panel.is_some() || !self.value_filters || column >= self.columns.len() {
            return;
        }
        let (values, complete) = self.collect_values(column, "", VALUE_LIST_LIMIT);
        let col = &self.columns[column];
        let panel = ValueFilterPanel::new(
            &col.title,
            values,
            complete,
            col.sort == ColumnSort::Number,
            self.filter.values.get(&column).cloned().unwrap_or_default(),
        );
        let window = cx.window_rect();
        let v = self.viewport();
        let (left, right) = if col.hidden {
            (v.x, v.x)
        } else {
            let (l, r) = self.column_spans()[column];
            let l = l.clamp(v.x, v.right());
            (l, r.clamp(l, v.right()))
        };
        let anchor = Rect::new(window.x + left, window.y, right - left, TABLE_HEADER);
        self.filter_panel = Some(column);
        cx.open_popover(panel, Placement::Below(anchor));
        cx.request_paint();
    }

    /// Rows shown that are not group rows: those that match the filter.
    pub fn matching_row_count(&self) -> usize {
        self.order.len() - self.group_at.len()
    }

    /// Rows of the data that are not group rows, shown or not.
    pub fn total_row_count(&self) -> usize {
        self.groups.iter().filter(|&&g| !g).count()
    }

    pub fn is_row_shown(&self, row: usize) -> bool {
        self.shown_at(row).is_some()
    }

    /// The displayed position of data row `id`, unless it is hidden or out of range.
    fn shown_at(&self, id: usize) -> Option<usize> {
        self.position.get(id).copied().filter(|&pos| pos != HIDDEN)
    }

    fn filter_changed(&mut self, cx: &mut UpdateCx) {
        self.refilter();
        self.cells_reordered();
        match self.selection.lead_position(&self.order) {
            Some(pos) => {
                self.reveal(pos);
            }
            None => self.scroller.offset.y = 0.0,
        }
        cx.request_paint();
    }

    /// Show the rows of `all` that the filter lets through, with the group rows over
    /// them, and forget the selection, focused cell and edit of rows now hidden.
    fn refilter(&mut self) {
        self.find.stale = true;
        if self.filter.is_active() {
            let (data, groups) = (&*self.data, &self.groups);
            let mut searched = self.filter.searched(self.columns.len());
            searched.retain(|&c| !self.columns[c].hidden);
            let mut texts = Vec::new();
            let mut order = Vec::new();
            let mut group = None;
            for (at, &id) in self.all.iter().enumerate() {
                if groups[id] {
                    // A group row with no rows under it (a folded group) stays, so it
                    // can be unfolded while the filter is on.
                    let empty = self.all.get(at + 1).is_none_or(|&next| groups[next]);
                    group = (!empty).then_some(id);
                    if empty {
                        order.push(id);
                    }
                } else if self.filter.matches(data, id, &searched, &mut texts, None) {
                    order.extend(group.take());
                    order.push(id);
                }
            }
            self.order = order;
        } else {
            self.order.clone_from(&self.all);
        }
        self.index_groups();
        let position = &self.position;
        self.selection.retain(|id| position[id] != HIDDEN);
        let hidden =
            |cell: Option<(usize, usize)>| cell.is_some_and(|(id, _)| position[id] == HIDDEN);
        if hidden(self.cell_focus) || hidden(self.cell_anchor) {
            self.cell_focus = None;
            self.cell_anchor = None;
        }
        if self.editor.item().is_some_and(|id| position[id] == HIDDEN) {
            self.editor.cancel();
        }
        if self
            .pending_reveal
            .is_some_and(|(id, _)| position[id] == HIDDEN)
        {
            self.pending_reveal = None;
        }
    }

    /// The rows were put in another order. A range of cells is a rectangle of
    /// displayed positions between two data rows: those are now elsewhere, with other
    /// rows between them, so only the focused cell stays selected.
    fn cells_reordered(&mut self) {
        self.cell_anchor = self.cell_focus;
    }

    fn index_groups(&mut self) {
        // The buttons drawn last are of rows that may be elsewhere or gone now.
        self.hits.clear();
        if (self.menu_cell.get()).is_some_and(|(row, _)| self.groups.get(row) != Some(&false)) {
            self.menu_cell.set(None);
        }
        self.position.clear();
        self.position.resize(self.groups.len(), HIDDEN);
        for (pos, &id) in self.order.iter().enumerate() {
            self.position[id] = pos;
        }
        self.find_group_rows();
    }

    fn find_group_rows(&mut self) {
        self.group_at.clear();
        if self.groups.contains(&true) {
            let groups = &self.groups;
            self.group_at.extend(
                self.order
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, &id)| groups[id].then_some(pos)),
            );
        }
    }

    fn is_group_at(&self, pos: usize) -> bool {
        self.group_at.binary_search(&pos).is_ok()
    }

    /// The group row pinned to the top of the view and where it is drawn (widget `y`):
    /// the last group row above the top, pushed up by the next one as it arrives.
    fn floating_group(&self) -> Option<(usize, f32)> {
        if !self.floats_group_rows {
            return None;
        }
        let v = self.viewport();
        pinned_group(&self.group_at, self.scroller.offset.y, self.row_height, v.y)
    }

    fn drop_group_rows(&mut self) {
        for &pos in &self.group_at {
            self.selection.unselect(self.order[pos]);
        }
    }

    fn skip_groups(&self, mut pos: usize, down: bool) -> Option<usize> {
        while self.is_group_at(pos) {
            match down {
                true if pos + 1 < self.order.len() => pos += 1,
                false if pos > 0 => pos -= 1,
                _ => return None,
            }
        }
        Some(pos)
    }

    fn header_height(&self) -> f32 {
        if self.header { TABLE_HEADER } else { 0.0 }
    }

    /// The width of the frame around the table.
    fn inset(&self) -> f32 {
        if self.bordered { 1.0 } else { 0.0 }
    }

    fn viewport(&self) -> Rect {
        let h = self.header_height();
        let i = self.inset();
        Rect::new(
            i,
            h,
            (self.size.width - 2.0 * i).max(0.0),
            (self.size.height - h - i).max(0.0),
        )
    }

    fn total_width(&self) -> f32 {
        self.widths.iter().sum()
    }

    /// Width of the column of checkboxes before the first column (0 without it).
    fn check_width(&self) -> f32 {
        if self.checkboxes && !self.cell_mode && self.selection.mode != SelectionMode::None {
            TABLE_CHECK_COLUMN
        } else {
            0.0
        }
    }

    /// Width of the row number column (0 without it): room for the largest number.
    fn numbers_width(&self) -> f32 {
        if !self.row_numbers {
            return 0.0;
        }
        let digits = self.order.len().max(1).ilog10() + 1;
        (digits as f32 * NUMBER_DIGIT + 2.0 * TABLE_CELL_PADDING).max(NUMBER_COLUMN_MIN)
    }

    /// What comes before the first column and stays in place: the row numbers and the
    /// checkboxes.
    fn lead_width(&self) -> f32 {
        self.numbers_width() + self.check_width()
    }

    fn in_number_column(&self, x: f32) -> bool {
        let v = self.viewport();
        self.row_numbers && x >= v.x && x < v.x + self.content_inset + self.numbers_width()
    }

    fn in_check_column(&self, x: f32) -> bool {
        let v = self.viewport();
        let start = v.x + self.content_inset + self.numbers_width();
        x >= if self.row_numbers { start } else { v.x } && x < start + self.check_width()
    }

    /// The checkbox of a row (or the header) from widget `top` down `height`.
    fn check_box(&self, top: f32, height: f32) -> Rect {
        Rect::new(
            self.viewport().x
                + self.content_inset
                + self.numbers_width()
                + (TABLE_CHECK_COLUMN - CHECK_BOX) / 2.0,
            top + (height - CHECK_BOX) / 2.0,
            CHECK_BOX,
            CHECK_BOX,
        )
    }

    fn has_header_check(&self) -> bool {
        self.header && self.check_width() > 0.0 && self.selection.mode == SelectionMode::Multiple
    }

    fn header_check_state(&self) -> CheckState {
        match self.selection.count() {
            0 => CheckState::Off,
            n if n == self.order.len() - self.group_at.len() => CheckState::On,
            _ => CheckState::Mixed,
        }
    }

    /// What the checkboxes on screen stand for, in the order assistive technology
    /// lists them: the header's (`None`), then the displayed position of each row.
    fn check_items(&self) -> Vec<Option<usize>> {
        if self.check_width() == 0.0 {
            return Vec::new();
        }
        let rows = self.visible_rows().filter(|&pos| !self.is_group_at(pos));
        (self.has_header_check().then_some(None).into_iter())
            .chain(rows.map(Some))
            .collect()
    }

    /// Select every row shown (Cmd+A). Returns whether anything changed.
    fn select_all_rows(&mut self) -> bool {
        if self.group_at.is_empty() {
            self.selection.select_all(&self.order)
        } else {
            let rows: Vec<usize> = (self.order.iter().copied())
                .filter(|&id| !self.groups[id])
                .collect();
            self.selection.select_all(&rows)
        }
    }

    /// The anchor and focus of a selection of every cell shown (group rows and hidden
    /// columns left out), if there is a cell.
    fn all_cells(&self) -> Option<((usize, usize), (usize, usize))> {
        let n = self.order.len();
        let first = self.skip_groups(0, true)?;
        let last = self.skip_groups(n.checked_sub(1)?, false)?;
        let left = self.visible_from(0, true)?;
        let right = self.visible_from(self.columns.len().checked_sub(1)?, false)?;
        Some(((self.order[first], left), (self.order[last], right)))
    }

    /// The row number header's click: everything selected, or nothing when it was.
    fn toggle_everything(&mut self, cx: &mut EventCx) {
        if !self.cell_mode {
            if self.selection.mode == SelectionMode::Multiple {
                self.toggle_all(cx);
            }
            return;
        }
        let Some((anchor, focus)) = self.all_cells() else {
            return;
        };
        if (self.cell_anchor, self.cell_focus) == (Some(anchor), Some(focus)) {
            self.cell_anchor = None;
            self.cell_focus = None;
            cx.request_paint();
        } else {
            self.cell_anchor = Some(anchor);
            self.cell_focus = Some(focus);
            self.cells_changed(cx);
        }
    }

    /// The row numbers of the rows `rows` (displayed positions) over the scrolling
    /// columns, on `background`.
    fn paint_numbers(&mut self, cx: &mut PaintCx, rows: Range<usize>, background: Color) {
        let v = self.viewport();
        let (rh, off) = (self.row_height, self.scroller.offset.y);
        let width = self.content_inset + self.numbers_width();
        let ink = cx.color(Role::Muted);
        let column = Rect::new(v.x, v.y, width, v.height);
        cx.fill_rect(column, background);
        let style = TextStyle::new(11.0);
        for pos in rows {
            if self.groups[self.order[pos]] {
                continue;
            }
            let y = v.y + pos as f32 * rh - off;
            let text = (pos + 1).to_string();
            let key = (pos, HIDDEN, NUMBER_PART);
            let (layout, size) = self.cells.get(cx.text_store(), key, &text, style);
            if let Some(layout) = layout {
                let x = column.right() - TABLE_CELL_PADDING - size.width;
                let r = Rect::new(x, y + (rh - size.height) / 2.0, size.width, size.height);
                cx.text(r, layout, ink);
            }
        }
        let line = cx.color(Role::Separator);
        cx.fill_rect(Rect::new(column.right() - 0.5, v.y, 1.0, v.height), line);
    }

    fn toggle_all(&mut self, cx: &mut EventCx) {
        if self.header_check_state() == CheckState::On {
            self.selection.set(None);
            self.changed(cx);
        } else if self.select_all_rows() {
            self.changed(cx);
        }
    }

    fn toggle_row(&mut self, cx: &mut EventCx, pos: usize) {
        let id = self.order[pos];
        if self.selection.mode == SelectionMode::Single && self.selection.is_selected(id) {
            self.selection.set(None);
            self.changed(cx);
            return;
        }
        let command = Modifiers {
            command: true,
            ..Default::default()
        };
        if self.selection.click(&self.order, pos, command) {
            self.changed(cx);
        }
    }

    /// When the room is less than the columns' widths, the columns with a
    /// [`TableColumn::shrink_to`] floor give up the difference, each in
    /// proportion to how much it can lose, and the table scrolls only once they are
    /// all at their floors.
    /// Hidden columns take no width: they stay in place, between their neighbors,
    /// at zero width.
    fn layout_columns(&mut self) {
        let room = self.viewport().width - 2.0 * self.content_inset - self.lead_width();
        let width = |c: &TableColumn| if c.hidden { 0.0 } else { c.width };
        let flex = |c: &TableColumn| if c.hidden { 0.0 } else { c.flex };
        let fixed: f32 = self.columns.iter().map(width).sum();
        self.widths.clear();
        if room < fixed {
            let slack = |c: &TableColumn| {
                c.shrink
                    .filter(|_| !c.hidden)
                    .map_or(0.0, |min| (c.width - min).max(0.0))
            };
            let capacity: f32 = self.columns.iter().map(slack).sum();
            let scale = if capacity > 0.0 {
                ((fixed - room) / capacity).min(1.0)
            } else {
                0.0
            };
            self.widths
                .extend(self.columns.iter().map(|c| width(c) - slack(c) * scale));
            return;
        }
        let weights: f32 = self.columns.iter().map(flex).sum();
        let share = if weights > 0.0 {
            (room - fixed) / weights
        } else {
            0.0
        };
        self.widths
            .extend(self.columns.iter().map(|c| width(c) + share * flex(c)));
    }

    fn sync(&mut self, size: Size) {
        self.size = size;
        self.layout_columns();
        let content = Size::new(
            self.total_width() + 2.0 * self.content_inset + self.lead_width(),
            self.order.len() as f32 * self.row_height,
        );
        let viewport = self.viewport();
        lay_out(&mut self.scroller, viewport, content);
        if let Some((id, column)) = self.pending_reveal.take()
            && self.shown_at(id).is_some()
        {
            match column {
                Some(c) if c < self.columns.len() => self.reveal_cell(id, c),
                _ => self.reveal(self.position[id]),
            };
        }
    }

    /// Bring the scroller up to date with the rows and columns before scrolling to
    /// one of them: a row may be selected right after the data was replaced, before
    /// the next paint. Without a size yet (before the first layout) there is nothing
    /// to scroll in, so `target` (a data row and maybe a column) is kept for
    /// [`TableView::sync`]. Returns whether the geometry is known.
    fn ready_to_reveal(&mut self, target: (usize, Option<usize>)) -> bool {
        if self.size.width <= 0.0 || self.size.height <= 0.0 {
            self.pending_reveal = Some(target);
            return false;
        }
        self.sync(self.size);
        true
    }

    fn apply_sort(&mut self) {
        if self.sort.is_empty() || !self.sorts_rows {
            return;
        }
        let data = &*self.data;
        let groups = &self.groups;
        let rows = data.row_count();
        // Each key's values, read once per row.
        let keys: Vec<(SortValues, bool)> = self
            .sort
            .iter()
            .filter_map(|&(column, ascending)| {
                let values = match self.columns[column].sort {
                    ColumnSort::None => return None,
                    ColumnSort::Text => SortValues::Text(
                        (0..rows)
                            .map(|r| data.cell(r, column).to_lowercase())
                            .collect(),
                    ),
                    ColumnSort::Number => SortValues::Number(
                        (0..rows)
                            .map(|r| data.sort_number(r, column).unwrap_or(f64::NAN))
                            .collect(),
                    ),
                };
                Some((values, ascending))
            })
            .collect();
        if keys.is_empty() {
            return;
        }
        sort_runs(&mut self.all, groups, &keys);
    }

    /// The resizable column whose header's right edge is under `p` (widget
    /// coordinates), if any.
    fn resize_edge_at(&self, p: Point) -> Option<usize> {
        if !self.header || p.y >= TABLE_HEADER {
            return None;
        }
        let spans = self.column_spans();
        let frozen = self.frozen_column_count();
        let trailing = self.trailing_start();
        let hidden_before = self.viewport().x + self.frozen_edge();
        let hidden_after = self.trailing_edge() + 0.5;
        // Edges of scrolling columns under the frozen ones are not there.
        (0..spans.len())
            .map(|place| (place, self.column_order[place]))
            .find(|&(place, c)| {
                !self.columns[c].hidden
                    && (p.x - spans[c].1).abs() <= RESIZE_GRAB
                    && (place < frozen
                        || place >= trailing
                        || (spans[c].1 > hidden_before + RESIZE_GRAB && spans[c].1 <= hidden_after))
            })
            .map(|(_, c)| c)
            .filter(|&c| self.columns[c].resizable && !self.columns[c].hidden)
    }

    /// Column edges in widget coordinates, as `(left, right)`, by column index:
    /// frozen columns in place, the others scrolled (and possibly under the frozen
    /// ones).
    fn column_spans(&self) -> Vec<(f32, f32)> {
        let shift = self.trailing_shift();
        let mut prefix = 0.0;
        let mut spans = vec![(0.0, 0.0); self.widths.len()];
        for (place, &c) in self.column_order.iter().enumerate() {
            let width = self.widths[c];
            let left = self.column_left(place, prefix, shift);
            prefix += width;
            spans[c] = (left, left + width);
        }
        spans
    }

    /// The total width of the columns at `places`.
    fn width_of(&self, places: Range<usize>) -> f32 {
        self.column_order[places]
            .iter()
            .map(|&c| self.widths[c])
            .sum()
    }

    /// The left edge (widget coordinates) of the column at `place`, which starts
    /// `start` into the columns, given the [`TableView::trailing_shift`].
    fn column_left(&self, place: usize, start: f32, shift: f32) -> f32 {
        let first = self.viewport().x + self.content_inset + self.lead_width();
        if place < self.frozen_column_count() {
            first + start
        } else if place >= self.trailing_start() {
            first - self.scroller.offset.x + start - shift
        } else {
            first - self.scroller.offset.x + start
        }
    }

    fn trailing_start(&self) -> usize {
        self.columns.len() - self.frozen_trailing_column_count()
    }

    /// How far the frozen part at the end reaches in from the viewport's right edge
    /// when it is pinned there: those columns and the [`TableView::content_inset`]
    /// after them, or nothing without them.
    fn trailing_reach(&self) -> f32 {
        let start = self.trailing_start();
        if start == self.columns.len() {
            0.0
        } else {
            self.content_inset + self.width_of(start..self.columns.len())
        }
    }

    /// How far left of where they would scroll to the columns frozen at the end are
    /// pulled to stay in view (0 when they are where they would be).
    fn trailing_shift(&self) -> f32 {
        let start = self.trailing_start();
        if start == self.columns.len() {
            return 0.0;
        }
        let v = self.viewport();
        let natural = v.x + self.content_inset + self.lead_width() - self.scroller.offset.x
            + self.width_of(0..start);
        (natural - (v.right() - self.trailing_reach())).max(0.0)
    }

    /// Where the columns frozen at the end start (widget coordinates): the
    /// viewport's right edge without them.
    fn trailing_edge(&self) -> f32 {
        let v = self.viewport();
        let start = self.trailing_start();
        if start == self.columns.len() {
            v.right()
        } else {
            (self.column_span(self.column_order[start]).0).clamp(v.x, v.right())
        }
    }

    fn frozen_width(&self) -> f32 {
        self.width_of(0..self.frozen_column_count())
    }

    /// How far the part that stays in place reaches from the viewport's left edge: the
    /// checkboxes and the frozen columns after the [`TableView::content_inset`], or
    /// nothing without them.
    fn frozen_edge(&self) -> f32 {
        let checks = self.lead_width();
        if self.frozen_column_count() == 0 && checks == 0.0 {
            0.0
        } else {
            self.content_inset + checks + self.frozen_width()
        }
    }

    /// The part of the viewport where the scrolling columns show, between the columns
    /// frozen at either end (from `top` down `height`).
    fn scrolling_area(&self, top: f32, height: f32) -> Rect {
        let v = self.viewport();
        let left = (v.x + self.frozen_edge()).min(v.right());
        let right = self.trailing_edge().max(left);
        Rect::new(left, top, right - left, height)
    }

    fn trailing_area(&self, top: f32, height: f32) -> Rect {
        let v = self.viewport();
        let left = self.trailing_edge();
        Rect::new(left, top, v.right() - left, height)
    }

    /// The column under widget `x`, among those on screen.
    fn column_at(&self, x: f32) -> Option<usize> {
        let v = self.viewport();
        if x < v.x || x >= v.right() {
            return None;
        }
        let frozen = self.frozen_column_count();
        let edge = v.x + self.frozen_edge();
        let spans = self.column_spans();
        let trailing = self.trailing_start();
        let places = if x < edge {
            0..frozen
        } else if x >= self.trailing_edge() {
            trailing..spans.len()
        } else {
            frozen..trailing
        };
        self.column_order[places]
            .iter()
            .copied()
            .find(|&c| x >= spans[c].0 && x < spans[c].1)
    }

    /// The [`CellLook::Button`] cell under widget point `p`, as (data row, column).
    fn button_at(&self, p: Point) -> Option<(usize, usize)> {
        let (pos, column) = self.cell_at(p)?;
        let row = self.order[pos];
        ((!self.groups[row] || self.group_cells)
            && self.data.cell_look(row, column) == CellLook::Button)
            .then_some((row, column))
    }

    /// The button of a [`CellLook::Buttons`] cell under widget point `p`, as the last
    /// paint drew it. A button hidden under the pinned group row is not there.
    fn action_at(&self, p: Point) -> Option<&ButtonHit> {
        let pos = self.position_at(p)?;
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(p) && self.position[hit.row] == pos)
    }

    /// A funnel in `column`'s header: in the accent color while the column is
    /// filtered, else only under the pointer or while its panel is open.
    fn paint_filter_button(&self, cx: &mut PaintCx, column: usize, muted: Color) {
        let Some(b) = self.filter_button(column) else {
            return;
        };
        let filtered = self.filter.values.contains_key(&column);
        let hovered = self.hover.and_then(|p| self.hovered_header(p));
        let open = self.filter_panel == Some(column);
        if !filtered && !open && hovered.is_none_or(|(c, _)| c != column) {
            return;
        }
        if open
            || matches!(self.press, Press::FilterButton(c) if c == column)
            || hovered == Some((column, true))
        {
            let tint = cx.color(Role::Text).with_alpha(0.1);
            cx.rounded_rect(b, 4.0, tint, Border::default());
        }
        let ink = if filtered {
            cx.color(Role::Accent)
        } else {
            muted
        };
        let cx_ = b.x + b.width / 2.0;
        let top = b.y + (b.height - 10.0) / 2.0;
        cx.triangle(Rect::new(cx_ - 5.0, top, 10.0, 6.0), Direction::Down, ink);
        cx.fill_rect(
            Rect::new(cx_ - 1.0, top + 5.0, 2.0, if filtered { 5.0 } else { 4.0 }),
            ink,
        );
    }

    fn hover_target(&self, p: Option<Point>) -> HoverTarget {
        let Some(p) = p else {
            return (None, None, None);
        };
        let row = self.position_at(p).filter(|_| self.hover_rows);
        let button = (self.action_at(p)).map(|hit| (hit.row, hit.column, hit.index));
        (
            row,
            button,
            self.hovered_header(p)
                .map(|(c, on)| 2 * c + usize::from(on)),
        )
    }

    /// The header under widget point `p` of a column that can be filtered by value,
    /// and whether `p` is on its filter button.
    fn hovered_header(&self, p: Point) -> Option<(usize, bool)> {
        if !self.value_filters || !self.header || p.y >= TABLE_HEADER {
            return None;
        }
        let c = self
            .column_at(p.x)
            .filter(|&c| self.columns[c].filterable)?;
        let on = self.filter_button(c).is_some_and(|b| b.contains(p));
        Some((c, on))
    }

    /// Where `column`'s filter button is in the header (widget coordinates).
    fn filter_button(&self, column: usize) -> Option<Rect> {
        let col = self.columns.get(column)?;
        if !self.value_filters || !col.filterable || col.hidden || !self.header {
            return None;
        }
        let (left, right) = self.column_spans()[column];
        let x = right - self.cell_pad.min(RESIZE_GRAB + 2.0) - FILTER_BUTTON;
        (x > left).then(|| Rect::new(x, 5.0, FILTER_BUTTON, TABLE_HEADER - 10.0))
    }

    /// Room the header keeps for `column`'s filter button.
    fn filter_room(&self, column: usize) -> f32 {
        if self.value_filters && self.columns[column].filterable {
            FILTER_BUTTON
        } else {
            0.0
        }
    }

    fn is_member(&self, pos: usize) -> bool {
        self.group_at.first().is_some_and(|&g| g < pos) && !self.is_group_at(pos)
    }

    fn indent_at(&self, pos: usize, column: usize) -> f32 {
        if column == self.member_indent_column && self.member_indent > 0.0 && self.is_member(pos) {
            self.member_indent
        } else {
            0.0
        }
    }

    fn cell_style(&self, column: usize, group: bool) -> TextStyle {
        let mut style = TextStyle::new(13.0);
        if let Some(family) = self.families.as_ref().and_then(|f| f[column]) {
            style = style.family(family);
        }
        if group { style.weight(700) } else { style }
    }

    fn detail_style(&self, column: usize) -> TextStyle {
        let style = TextStyle::new(11.0);
        let own = self.detail_families.get(column).copied().flatten();
        match own.or_else(|| self.families.as_ref().and_then(|f| f[column])) {
            Some(family) => style.family(family),
            None => style,
        }
    }

    /// All the text of a cell: its text and note, then its second line after
    /// `line_break`.
    fn cell_text(&self, row: usize, column: usize, line_break: &str) -> String {
        let mut text = self.data.cell(row, column).into_owned();
        if let Some(note) = self.data.cell_note(row, column) {
            text.push(' ');
            text.push_str(&note);
        }
        if let Some(detail) = self.data.cell_detail(row, column) {
            text.push_str(line_break);
            text.push_str(&detail);
        }
        text
    }

    fn accessible_cell_text(&self, row: usize, column: usize) -> String {
        match self.data.cell_look(row, column) {
            CellLook::Buttons => {}
            CellLook::Loading => return "Loading".to_owned(),
            _ => return self.cell_text(row, column, " "),
        }
        let buttons = self.data.cell_buttons(row, column);
        let names: Vec<&str> = buttons.iter().filter_map(CellButton::name).collect();
        names.join(", ")
    }

    /// The cell under widget point `p`, as (displayed position, column).
    fn cell_at(&self, p: Point) -> Option<(usize, usize)> {
        Some((self.position_at(p)?, self.column_at(p.x)?))
    }

    /// The data cell under widget point `p` that can have a [`TableView::cell_menu`],
    /// as (displayed position, column): not a group row, a row number or a checkbox.
    fn menu_cell_at(&self, p: Point) -> Option<(usize, usize)> {
        self.cell_at(p).filter(|&(pos, _)| !self.is_group_at(pos))
    }

    /// A secondary press on a data cell: commit an edit in progress (a press in the
    /// edited cell's editor is left to it), then select the cell (or its row) unless
    /// it is one of several selected.
    fn context_press(&mut self, cx: &mut EventCx, pos: Point) {
        let local = cx.local(pos);
        let Some((at, column)) = self.menu_cell_at(local) else {
            return;
        };
        if let Some(edited) = self.editing_cell() {
            if (self.order[at], column) == edited
                && self
                    .editor
                    .editor_for(edited.0)
                    .is_some_and(|editor| editor.rect().contains(local))
            {
                return;
            }
            // Not a PointerDown: the editor keeps a press its box overhangs into
            // a neighbouring cell.
            self.edit_event(cx, &Event::FocusChanged(false));
        }
        let row = self.order[at];
        self.pressed_cell.set(Some((row, column)));
        if self.cell_mode {
            let keep = self.selected_cells().is_some_and(|range| {
                range.len() > 1 && range.contains(at, self.column_places[column])
            });
            if !keep {
                self.focus_cell(cx, at, column, false);
            }
        } else {
            let keep = self.selection.count() > 1 && self.selection.is_selected(row);
            if !keep && self.selection.click(&self.order, at, Modifiers::default()) {
                self.drop_group_rows();
                self.changed(cx);
            }
        }
        cx.set_handled();
    }

    /// The context menu key: open the [`TableView::cell_menu`] of the focused cell, or
    /// of the lead row's first visible column, focusing the first data cell when there
    /// is neither.
    fn open_cell_menu(&mut self, cx: &mut EventCx) {
        let Some(first_column) = self.visible_from(0, true) else {
            return;
        };
        let first = (0..self.order.len()).find(|&pos| !self.is_group_at(pos));
        let (row, column) = if self.cell_mode {
            if self.cell_focus.is_none()
                && let Some(pos) = first
            {
                self.focus_cell(cx, pos, first_column, false);
            }
            let Some(cell) = self.cell_focus else { return };
            cell
        } else {
            let lead = self
                .selection
                .lead_position(&self.order)
                .filter(|&pos| !self.is_group_at(pos));
            let Some(pos) = lead.or(first) else { return };
            if lead.is_none() && self.selection.click(&self.order, pos, Modifiers::default()) {
                self.changed(cx);
            }
            (self.order[pos], first_column)
        };
        let Some(menu) = &self.cell_menu else { return };
        let items = menu(row, column);
        if self.reveal_cell(row, column) {
            self.scroller.flash(cx);
        }
        if items.is_empty() {
            return;
        }
        let v = self.viewport();
        let bottom =
            v.y + (self.position[row] + 1) as f32 * self.row_height - self.scroller.offset.y;
        let origin = cx.window_rect();
        let at = Point::new(origin.x + self.column_spans()[column].0, origin.y + bottom);
        self.menu_cell.set(Some((row, column)));
        cx.open_menu(items, Placement::At(at), 0.0, None);
        cx.request_paint();
    }

    /// Scroll the cell of data row `id` and `column` into view, clear of a pinned
    /// group row and of the frozen columns.
    fn reveal_cell(&mut self, id: usize, column: usize) -> bool {
        if self.shown_at(id).is_none() || !self.ready_to_reveal((id, Some(column))) {
            return false;
        }
        let pos = self.position[id];
        let rows = reveal_rect(
            &self.group_at,
            self.floats_group_rows,
            pos,
            self.row_height,
            self.scroller.offset.x,
            1.0,
        );
        let place = self.column_places[column];
        let (x, width) = if place < self.frozen_column_count() || place >= self.trailing_start() {
            (self.scroller.offset.x, 1.0)
        } else {
            let start = self.content_inset + self.lead_width() + self.width_of(0..place);
            let frozen = self.frozen_edge();
            (
                start - frozen,
                self.widths[column] + frozen + self.trailing_reach(),
            )
        };
        self.scroller
            .reveal(Rect::new(x, rows.y, width, rows.height))
    }

    /// Where a cell's text starts (widget coordinates) for the editor.
    fn cell_text_origin(&self, pos: usize, column: usize, text_height: f32) -> Point {
        let v = self.viewport();
        let (left, _) = self.column_spans()[column];
        let y = v.y + pos as f32 * self.row_height - self.scroller.offset.y;
        Point::new(
            left + self.cell_pad + self.indent_at(pos, column),
            y + (self.row_height - text_height) / 2.0,
        )
    }

    fn start_edit(&mut self, id: usize, column: usize) -> bool {
        if !self.columns[column].editable || self.groups[id] {
            return false;
        }
        self.reveal_cell(id, column);
        let text = self.data.cell(id, column).into_owned();
        let style = self.cell_style(column, false);
        self.editor.start(id, &text, style);
        self.edit_column = column;
        let pos = self.position[id];
        let origin = self.cell_text_origin(pos, column, style.line_height);
        let (left, right) = self.column_spans()[column];
        let indent = self.indent_at(pos, column);
        if let Some(editor) = self.editor.editor_for(id) {
            editor.at = origin;
            editor.max_width = (right - left - self.cell_pad - indent).max(0.0);
        }
        true
    }

    fn edit_event(&mut self, cx: &mut EventCx, event: &Event) -> bool {
        match self.editor.event(cx, event) {
            RenameStep::Ignored => false,
            RenameStep::Handled => true,
            RenameStep::Done {
                item,
                name,
                pass_on,
            } => {
                let column = self.edit_column;
                if let Some(text) = name
                    && text != self.data.cell(item, column)
                {
                    self.history.pending.push(CellChange {
                        row: item,
                        column,
                        before: self.data.cell(item, column).into_owned(),
                        after: text.clone(),
                    });
                    self.history.commit();
                    self.find.stale = true;
                    let stored = self.data.set_cell(item, column, &text);
                    cx.emit(CellEdited {
                        row: item,
                        column,
                        text,
                        stored,
                    });
                }
                !pass_on
            }
        }
    }

    fn cells_changed(&mut self, cx: &mut EventCx) {
        if let (Some(focus), Some(range)) = (self.cell_focus, self.selected_cells()) {
            cx.emit(CellSelectionChanged { focus, range });
        }
        cx.request_paint();
    }

    fn focus_cell(&mut self, cx: &mut EventCx, pos: usize, column: usize, extend: bool) {
        let cell = (self.order[pos], column);
        let anchor = if extend {
            self.cell_anchor.or(self.cell_focus).unwrap_or(cell)
        } else {
            cell
        };
        if self.cell_focus == Some(cell) && self.cell_anchor == Some(anchor) {
            return;
        }
        self.cell_focus = Some(cell);
        self.cell_anchor = Some(anchor);
        if self.reveal_cell(cell.0, column) {
            self.scroller.flash(cx);
        }
        self.cells_changed(cx);
    }

    fn cell_press(&mut self, cx: &mut EventCx, p: Point) {
        let Some((pos, c)) = self.cell_at(p).filter(|&(pos, _)| !self.is_group_at(pos)) else {
            return;
        };
        let id = self.order[pos];
        let now = cx.now();
        let key = id * self.columns.len() + c;
        let double = self
            .last_click
            .is_some_and(|(t, last)| last == key && now - t <= DOUBLE_CLICK);
        self.last_click = Some((now, key));
        self.focus_cell(cx, pos, c, cx.modifiers().shift);
        if double {
            self.last_click = None;
            if self.start_edit(id, c) {
                cx.request_paint();
            } else {
                cx.emit(RowActivated(id));
            }
            return;
        }
        self.press = Press::Cells;
        cx.capture_pointer();
    }

    /// Store `text` in the cell of data row `id` and `column` if its column is
    /// editable and the text differs, emitting [`CellEdited`]. Returns whether it
    /// changed.
    fn replace_cell(&mut self, cx: &mut EventCx, id: usize, column: usize, text: &str) -> bool {
        match self.change_cell(id, column, text) {
            Some(edit) => {
                cx.emit(edit);
                true
            }
            None => false,
        }
    }

    /// As [`TableView::replace_cell`], returning the edit instead of emitting it. The
    /// change joins the pending undo step.
    fn change_cell(&mut self, id: usize, column: usize, text: &str) -> Option<CellEdited> {
        if !self.columns[column].editable || self.groups[id] || self.data.cell(id, column) == text {
            return None;
        }
        self.history.pending.push(CellChange {
            row: id,
            column,
            before: self.data.cell(id, column).into_owned(),
            after: text.to_owned(),
        });
        self.find.stale = true;
        let stored = self.data.set_cell(id, column, text);
        Some(CellEdited {
            row: id,
            column,
            text: text.to_owned(),
            stored,
        })
    }

    fn clear_cells(&mut self, cx: &mut EventCx) {
        let Some(range) = self.selected_cells() else {
            return;
        };
        let columns = self.shown_in(range.columns.clone());
        let mut changed = false;
        for pos in range.rows {
            for &c in &columns {
                changed |= self.replace_cell(cx, self.order[pos], c, "");
            }
        }
        self.history.commit();
        if changed {
            cx.request_paint();
        }
    }

    /// Paste tab-separated text from the clipboard into the data grid: one value fills
    /// the selected range; more are laid out from its top left cell, over the rows
    /// that are not group rows, as far as the table reaches. The cells pasted over
    /// become the selection.
    fn paste_cells(&mut self, cx: &mut EventCx) {
        let Some(range) = self.selected_cells() else {
            return;
        };
        let Some(text) = cx.clipboard().read_text() else {
            return;
        };
        let values = super::tsv::read(&text);
        if values.is_empty() {
            return;
        }
        let columns = self.columns.len();
        let single = values.len() == 1 && values[0].len() == 1;
        // Displayed positions to paste into, and the columns (only those shown: the
        // values go to the columns the person sees, side by side).
        let (positions, targets): (Vec<usize>, Vec<usize>) = if single {
            let rows = range.rows.clone().filter(|&p| !self.is_group_at(p));
            (rows.collect(), self.shown_in(range.columns.clone()))
        } else {
            let width = values.iter().map(Vec::len).max().unwrap_or(0);
            let rows = (range.rows.start..self.order.len())
                .filter(|&p| !self.is_group_at(p))
                .take(values.len());
            let targets = self.shown_in(range.columns.start..columns);
            (rows.collect(), targets.into_iter().take(width).collect())
        };
        let (Some(&first), Some(&last)) = (positions.first(), positions.last()) else {
            return;
        };
        let (Some(&left), Some(&right)) = (targets.first(), targets.last()) else {
            return;
        };
        let mut changed = false;
        for (i, &pos) in positions.iter().enumerate() {
            let id = self.order[pos];
            for (j, &c) in targets.iter().enumerate() {
                let value = if single {
                    values[0][0].as_str()
                } else {
                    match values[i].get(j) {
                        Some(v) => v.as_str(),
                        None => continue,
                    }
                };
                changed |= self.replace_cell(cx, id, c, value);
            }
        }
        self.history.commit();
        let anchor = Some((self.order[first], left));
        let focus = Some((self.order[last], right));
        if (self.cell_anchor, self.cell_focus) != (anchor, focus) {
            self.cell_anchor = anchor;
            self.cell_focus = focus;
            self.cells_changed(cx);
        } else if changed {
            cx.request_paint();
        }
    }

    /// Fill the selected range from its first row down (`down`) or from its first
    /// column to the right, as spreadsheets do with Cmd+D and Cmd+R. A range one row
    /// (or column) wide is filled from the row above (the column to the left) instead.
    /// Group rows are passed over and only editable cells change; the range ends up
    /// selected, and the fill is undone as a whole.
    fn fill_cells(&mut self, cx: &mut EventCx, down: bool) {
        let Some(range) = self.selected_cells() else {
            return;
        };
        let rows: Vec<usize> = range
            .rows
            .clone()
            .filter(|&p| !self.is_group_at(p))
            .collect();
        let Some(&first) = rows.first() else {
            return;
        };
        let mut changed = false;
        if down {
            let (source, targets) = if rows.len() > 1 {
                (first, &rows[1..])
            } else {
                let Some(above) = (0..first).rev().find(|&p| !self.is_group_at(p)) else {
                    return;
                };
                (above, &rows[..])
            };
            let source = self.order[source];
            for c in self.shown_in(range.columns.clone()) {
                let value = self.data.cell(source, c).into_owned();
                for &pos in targets {
                    changed |= self.replace_cell(cx, self.order[pos], c, &value);
                }
            }
        } else {
            // Hidden columns are neither filled nor filled from.
            let shown = self.shown_in(range.columns.clone());
            let (source, targets) = if shown.len() > 1 {
                (shown[0], shown[1..].to_vec())
            } else {
                let before = range
                    .columns
                    .start
                    .checked_sub(1)
                    .and_then(|c| self.visible_from(c, false));
                match before {
                    Some(before) => (before, shown),
                    None => return,
                }
            };
            for &pos in &rows {
                let id = self.order[pos];
                let value = self.data.cell(id, source).into_owned();
                for &c in &targets {
                    changed |= self.replace_cell(cx, id, c, &value);
                }
            }
        }
        self.history.commit();
        if changed {
            cx.request_paint();
        }
    }

    fn copy(&mut self, cx: &mut EventCx) -> bool {
        match self.copy_text() {
            Some(text) => {
                cx.clipboard().write_text(&text);
                true
            }
            None => false,
        }
    }

    /// Select the next row whose text in the sorted column (or the first) starts with
    /// what was typed: typing within [`TYPE_SELECT_PAUSE`] of the last key adds to the
    /// search and may keep the current row; after a pause the search starts over from
    /// the row after it.
    fn type_select(&mut self, cx: &mut EventCx, text: &str) -> bool {
        let now = cx.input_time();
        let fresh = now - self.typed_at > TYPE_SELECT_PAUSE;
        if fresh {
            self.typed.clear();
            // A space alone is not a search (it may be a key of its own).
            if text.trim().is_empty() {
                return false;
            }
        }
        self.typed.push_str(&fold_case(text));
        self.typed_at = now;
        let n = self.order.len();
        if n == 0 || self.columns.is_empty() {
            return true;
        }
        let column = match self.sort.first() {
            Some(&(c, _)) => self.nearest_visible(c),
            None => self.first_visible().unwrap_or(0),
        };
        let current = self.selection.lead_position(&self.order);
        // A refined search may stay on the current row; a new one moves past it.
        let start = match current {
            Some(pos) if fresh || self.typed.chars().count() == 1 => pos + 1,
            Some(pos) => pos,
            None => 0,
        };
        let found = (0..n).map(|i| (start + i) % n).find(|&pos| {
            let id = self.order[pos];
            !self.groups[id]
                && fold_case(self.data.cell(id, column).trim_start()).starts_with(&self.typed)
        });
        if let Some(pos) = found {
            if self.selection.step_to(&self.order, pos, false) {
                self.changed(cx);
            }
            if self.reveal(pos) {
                self.scroller.flash(cx);
                cx.request_paint();
            }
        }
        true
    }

    fn cell_key(&mut self, cx: &mut EventCx, key: Key, shift: bool, command: bool) -> bool {
        // Undo needs no shown cell: the filter may hide every row it would change.
        match key {
            Key::Char('z') if command => {
                self.history_key(cx, shift);
                return true;
            }
            // Ctrl+Y redoes off Apple platforms (Cmd+Y does not on Apple platforms).
            Key::Char('y') if command && !cx.modifiers().command_is_meta => {
                self.history_key(cx, true);
                return true;
            }
            _ => {}
        }
        let n = self.order.len();
        let columns = self.columns.len();
        let Some(first_column) = self.first_visible().filter(|_| n > 0) else {
            return false;
        };
        let current = self.cell_focus.map(|(id, c)| (self.position[id], c));
        match key {
            Key::Char('c') if command => self.copy(cx),
            Key::Char('x') if command => {
                if self.copy(cx) {
                    self.clear_cells(cx);
                }
                true
            }
            Key::Char('v') if command => {
                self.paste_cells(cx);
                true
            }
            Key::Char('d') if command && !shift => {
                self.fill_cells(cx, true);
                true
            }
            Key::Char('r') if command && !shift => {
                self.fill_cells(cx, false);
                true
            }
            Key::Delete | Key::Backspace if !command => {
                self.clear_cells(cx);
                true
            }
            Key::Char('a') if command => {
                if let Some((anchor, focus)) = self.all_cells()
                    && (self.cell_anchor, self.cell_focus) != (Some(anchor), Some(focus))
                {
                    self.cell_anchor = Some(anchor);
                    self.cell_focus = Some(focus);
                    self.cells_changed(cx);
                }
                true
            }
            Key::Enter => {
                if let Some((id, c)) = self.cell_focus {
                    if self.start_edit(id, c) {
                        cx.request_paint();
                    } else {
                        cx.emit(RowActivated(id));
                    }
                }
                true
            }
            Key::ArrowLeft | Key::ArrowRight => {
                let (pos, c) = match current {
                    Some((pos, c)) if key == Key::ArrowLeft => (
                        pos,
                        (self.column_places[c].checked_sub(1))
                            .and_then(|place| self.visible_from(place, false))
                            .unwrap_or(c),
                    ),
                    Some((pos, c)) => (
                        pos,
                        (self.visible_from(self.column_places[c] + 1, true)).unwrap_or(c),
                    ),
                    // Nothing is focused yet: either key starts at the first cell.
                    None => match self.skip_groups(0, true) {
                        Some(pos) => (pos, first_column),
                        None => return true,
                    },
                };
                self.focus_cell(cx, pos, c, shift);
                true
            }
            Key::Home | Key::End if !command => {
                let Some((pos, _)) = current else {
                    return true;
                };
                let c = if key == Key::Home {
                    first_column
                } else {
                    (self.visible_from(columns - 1, false))
                        .unwrap_or(self.column_order[columns - 1])
                };
                self.focus_cell(cx, pos, c, shift);
                true
            }
            Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                let page = (self.viewport().height / self.row_height) as usize;
                let column = current.map_or(first_column, |(_, c)| c);
                let down = matches!(key, Key::ArrowDown | Key::PageDown | Key::Home);
                let target = step(key, current.map(|(pos, _)| pos), n, page).and_then(|pos| {
                    self.skip_groups(pos, down)
                        .or_else(|| self.skip_groups(pos, !down))
                });
                if let Some(pos) = target {
                    self.focus_cell(cx, pos, column, shift);
                }
                true
            }
            _ => false,
        }
    }

    /// The displayed position under widget point `p`, if it is on a row (or on the
    /// pinned group row).
    fn position_at(&self, p: Point) -> Option<usize> {
        let v = self.viewport();
        if !v.contains(p) {
            return None;
        }
        if let Some((pos, y)) = self.floating_group()
            && p.y >= y
            && p.y < y + self.row_height
        {
            return Some(pos);
        }
        let pos = ((p.y - v.y + self.scroller.offset.y) / self.row_height).floor();
        (pos >= 0.0 && (pos as usize) < self.order.len()).then_some(pos as usize)
    }

    /// How fast (-1 up to 1 down, of [`AUTOSCROLL_SPEED`]) a drag at `p` scrolls the
    /// rows: only while rows are dragged or cells selected, and near or past an edge.
    fn autoscroll_rate(&self, p: Point) -> f32 {
        if let Press::MoveColumn { column, .. } = self.press {
            return self.column_autoscroll_rate(column, p.x);
        }
        let drags = matches!(self.press, Press::Row { dragging: true, .. } | Press::Cells);
        if !drags {
            return 0.0;
        }
        let v = self.viewport();
        let edge = AUTOSCROLL_EDGE.min(v.height / 4.0);
        if edge <= 0.0 {
            return 0.0;
        }
        let up = (v.y + edge - p.y) / edge;
        let down = (p.y - (v.bottom() - edge)) / edge;
        if up > 0.0 && self.scroller.offset.y > 0.0 {
            -up.min(1.0)
        } else if down > 0.0 && self.scroller.offset.y < self.scroller.max().y {
            down.min(1.0)
        } else {
            0.0
        }
    }

    fn track_autoscroll(&mut self, cx: &mut EventCx, p: Point) {
        if self.autoscroll_rate(p) == 0.0 {
            self.autoscroll = None;
            return;
        }
        let since = self.autoscroll.map_or(cx.now(), |(_, t)| t);
        if self.autoscroll.is_none() {
            cx.request_animation_frame();
        }
        self.autoscroll = Some((p, since));
    }

    /// One frame of scrolling at an edge during a drag; the drop position or the range
    /// of cells follows the rows moving under the pointer.
    fn autoscroll_step(&mut self, cx: &mut EventCx, now: f64) {
        let Some((p, last)) = self.autoscroll else {
            return;
        };
        let rate = self.autoscroll_rate(p);
        // Long frames (or the first one) move at most a 30th of a second's worth.
        let dt = (now - last).clamp(0.0, 1.0 / 30.0) as f32;
        let offset = self.scroller.offset;
        let step = rate * AUTOSCROLL_SPEED * dt.max(1.0 / 120.0);
        // A dragged column scrolls the columns sideways; anything else, the rows.
        let target = if matches!(self.press, Press::MoveColumn { .. }) {
            Point::new(offset.x + step, offset.y)
        } else {
            Point::new(offset.x, offset.y + step)
        };
        if rate == 0.0 || !self.scroller.set_offset(target) {
            self.autoscroll = None;
            return;
        }
        match self.press {
            Press::Row {
                row,
                at,
                click,
                dragging,
                ..
            } => {
                self.press = Press::Row {
                    row,
                    at,
                    click,
                    dragging,
                    drop: self.drop_position(p.y),
                };
            }
            Press::Cells => {
                let v = self.viewport();
                let inside = Point::new(
                    p.x.clamp(v.x, (v.right() - 1.0).max(v.x)),
                    p.y.clamp(v.y, (v.bottom() - 1.0).max(v.y)),
                );
                if let Some((pos, c)) = self.cell_at(inside)
                    && !self.is_group_at(pos)
                {
                    self.focus_cell(cx, pos, c, true);
                }
            }
            Press::MoveColumn { column, x, .. } => {
                self.press = Press::MoveColumn {
                    column,
                    x,
                    drop: self.column_drop(column, x),
                };
            }
            _ => {}
        }
        self.autoscroll = Some((p, now));
        cx.request_paint();
        cx.request_animation_frame();
    }

    /// How fast (-1 left to 1 right) a column dragged with the pointer at widget `x`
    /// scrolls the columns: only a column that scrolls, near or past an edge of the
    /// part of the view where the scrolling columns show.
    fn column_autoscroll_rate(&self, column: usize, x: f32) -> f32 {
        let place = self.column_places[column];
        if place < self.frozen_column_count() || place >= self.trailing_start() {
            return 0.0;
        }
        let area = self.scrolling_area(0.0, 1.0);
        let edge = AUTOSCROLL_EDGE.min(area.width / 4.0);
        if edge <= 0.0 {
            return 0.0;
        }
        let left = (area.x + edge - x) / edge;
        let right = (x - (area.right() - edge)) / edge;
        if left > 0.0 && self.scroller.offset.x > 0.0 {
            -left.min(1.0)
        } else if right > 0.0 && self.scroller.offset.x < self.scroller.max().x {
            right.min(1.0)
        } else {
            0.0
        }
    }

    /// Where dropped rows would go for a pointer at widget `y`.
    fn drop_position(&self, y: f32) -> usize {
        let v = self.viewport();
        let pos = ((y - v.y + self.scroller.offset.y) / self.row_height).round();
        (pos.max(0.0) as usize).min(self.order.len())
    }

    /// Scroll the row at `pos` into view, clear of a group row pinned over it.
    fn reveal(&mut self, pos: usize) -> bool {
        if !self.ready_to_reveal((self.order[pos], None)) {
            return false;
        }
        let rect = reveal_rect(
            &self.group_at,
            self.floats_group_rows,
            pos,
            self.row_height,
            self.scroller.offset.x,
            1.0,
        );
        self.scroller.reveal(rect)
    }

    fn changed(&mut self, cx: &mut EventCx) {
        cx.emit(self.selection.message());
        cx.request_paint();
    }

    fn hover_to(&mut self, cx: &mut EventCx, p: Option<Point>) {
        let before = self.hover_target(self.hover);
        self.hover = p;
        if self.hover_target(p) != before {
            cx.request_paint();
        }
    }

    /// Move the selected rows (in displayed order) to before position `to`.
    fn move_selected(&mut self, cx: &mut EventCx, to: usize) {
        let moving: Vec<usize> = self
            .order
            .iter()
            .copied()
            .filter(|&id| self.selection.is_selected(id))
            .collect();
        if moving.is_empty() {
            return;
        }
        let before = self.order[..to]
            .iter()
            .filter(|&&id| self.selection.is_selected(id))
            .count();
        let at = to - before;
        let unchanged = self.order[at..at + moving.len()] == moving[..];
        if unchanged {
            return;
        }
        // The rows go before the first shown row after the drop that is not moving, or
        // after the last shown row when there is none: rows a filter hides keep their
        // places around them.
        let next = self.order[to..]
            .iter()
            .copied()
            .find(|&id| !self.selection.is_selected(id));
        let mut rest: Vec<usize> = self
            .all
            .iter()
            .copied()
            .filter(|&id| !self.selection.is_selected(id))
            .collect();
        let insert = match next {
            Some(next) => rest.iter().position(|&id| id == next).unwrap_or(rest.len()),
            None => self.order[..to]
                .iter()
                .rev()
                .find(|&&id| !self.selection.is_selected(id))
                .and_then(|&last| rest.iter().position(|&id| id == last))
                .map_or(rest.len(), |p| p + 1),
        };
        rest.splice(insert..insert, moving.iter().copied());
        self.all = rest;
        self.refilter();
        // A dragged order is no longer sorted by a column.
        self.sort.clear();
        cx.emit(RowsMoved {
            rows: moving,
            to: at,
        });
        cx.request_paint();
    }

    fn header_click(&mut self, cx: &mut EventCx, column: usize) {
        if self.columns[column].sort == ColumnSort::None {
            return;
        }
        let ascending = if cx.modifiers().shift {
            // Add the column as the least significant key, or reverse it where it is.
            match self.sort.iter_mut().find(|(c, _)| *c == column) {
                Some(key) => {
                    key.1 = !key.1;
                    key.1
                }
                None => {
                    self.sort.push((column, true));
                    true
                }
            }
        } else {
            let ascending = match self.sort.as_slice() {
                [(c, asc)] if *c == column => !asc,
                _ => true,
            };
            self.sort = vec![(column, ascending)];
            ascending
        };
        let cells = self.selected_cells();
        self.apply_sort();
        self.refilter();
        if let Some(pos) = self.selection.lead_position(&self.order) {
            self.reveal(pos);
        }
        self.cells_reordered();
        if let Some((id, c)) = self.cell_focus {
            self.reveal_cell(id, c);
        }
        if self.selected_cells() != cells {
            self.cells_changed(cx);
        }
        cx.emit(SortChanged { column, ascending });
        cx.request_paint();
    }

    fn paint_group_row(&mut self, cx: &mut PaintCx, id: usize, y: f32, look: &GroupLook) {
        let v = self.viewport();
        let rh = self.row_height;
        cx.fill_rect(Rect::new(v.x, y, v.width, rh), look.fill);
        if self.group_cells {
            return;
        }
        let text = self.data.cell(id, 0);
        let mut style = TextStyle::new(12.0).weight(700);
        if let Some(family) = self.families.as_ref().and_then(|f| f[0]) {
            style = style.family(family);
        }
        let (layout, size) = self.cells.get(cx.text_store(), (id, 0, 0), &text, style);
        let Some(layout) = layout else { return };
        let muted = look.muted;
        let mut x = v.x + self.content_inset + self.lead_width() + self.cell_pad;
        let text_y = y + (rh - size.height) / 2.0;
        if let Some(dot) = self.data.cell_dot(id, 0) {
            let color = dot.color(cx);
            paint_dot(cx, Point::new(x, text_y + size.height / 2.0), color);
            x += DOT + DOT_GAP;
        }
        cx.text(Rect::new(x, text_y, size.width, size.height), layout, muted);
        if let Some(note) = self.data.cell_note(id, 0) {
            let style = self.detail_style(0);
            let (layout, note_size) =
                self.cells
                    .get(cx.text_store(), (id, 0, NOTE_PART), &note, style);
            if let Some(layout) = layout {
                let rect = Rect::new(
                    x + size.width + NOTE_GAP,
                    text_y + (size.height - note_size.height) / 2.0,
                    note_size.width,
                    note_size.height,
                );
                cx.text(rect, layout, muted);
            }
        }
    }

    fn paint_row_cells(
        &mut self,
        cx: &mut PaintCx,
        (pos, id, y): (usize, usize, f32),
        (area, columns): (Rect, Vec<usize>),
        range: Option<&CellRange>,
        colors: &CellColors,
    ) {
        let group = self.groups[id];
        for c in columns {
            if self.columns[c].hidden {
                continue;
            }
            let (left, right) = self.column_span(c);
            if right < area.x || left > area.right() {
                continue;
            }
            let spot = CellSpot {
                pos,
                id,
                column: c,
                left,
                right,
                y,
                area,
                group,
                in_range: !group && range.is_some_and(|r| r.contains(pos, self.column_places[c])),
            };
            let style = self.cell_style(c, group);
            self.paint_cell(cx, &spot, colors, style);
        }
    }

    /// Left and right edge of `column` in widget coordinates.
    fn column_span(&self, column: usize) -> (f32, f32) {
        let place = self.column_places[column];
        let start = self.width_of(0..place);
        let left = self.column_left(place, start, self.trailing_shift());
        (left, left + self.widths[column])
    }

    fn paint_cell(
        &mut self,
        cx: &mut PaintCx,
        spot: &CellSpot,
        colors: &CellColors,
        style: TextStyle,
    ) {
        let (id, c) = (spot.id, spot.column);
        let (left, right, y) = (spot.left, spot.right, spot.y);
        let rh = self.row_height;
        let cell = Rect::new(left, y, right - left, rh);
        if spot.in_range {
            cx.fill_rect(cell, colors.range_fill);
        }
        if self.cell_mode && self.cell_focus == Some((id, c)) {
            cx.rounded_rect(
                Rect::new(
                    cell.x + 1.0,
                    cell.y + 1.0,
                    cell.width - 2.0,
                    cell.height - 2.0,
                ),
                2.0,
                noa_gpui_scene::Color::TRANSPARENT,
                Border {
                    width: 2.0,
                    color: colors.focus,
                },
            );
        }
        let indent = self.indent_at(spot.pos, c);
        if indent > 0.0 {
            let x = left + self.cell_pad + (indent - MEMBER_RULE) / 2.0;
            cx.fill_rect(Rect::new(x, y, MEMBER_RULE, rh), colors.rule);
        }
        if self.editor.item() == Some(id) && self.edit_column == c {
            let at = self.cell_text_origin(spot.pos, c, style.line_height);
            // What the cell is clipped to: scrolling columns slide under the frozen ones.
            if let Some(editor) = self.editor.editor_in(id, spot.area) {
                let size = editor.shape(cx.text_store());
                editor.at = Point::new(at.x, y + (rh - size.height) / 2.0);
                editor.max_width = (right - left - self.cell_pad - indent).max(0.0);
                editor.paint(cx);
            }
            return;
        }
        let selected = !self.cell_mode && self.selection.is_selected(id);
        let look = self.data.cell_look(id, c);
        let left = left + indent;
        if look == CellLook::Buttons {
            self.paint_buttons(cx, spot, left, selected, colors, style);
            return;
        }
        if look == CellLook::Loading {
            let room = (right - left - 2.0 * self.cell_pad).max(0.0);
            let height = (rh * 0.3).round().max(4.0);
            let bar = Rect::new(
                left + self.cell_pad,
                y + (rh - height) / 2.0,
                (room * 0.6).round(),
                height,
            );
            let fill = colors.ink.with_alpha(0.12);
            cx.rounded_rect(bar, height / 2.0, fill, Border::default());
            return;
        }
        let text = self.data.cell(id, c);
        let inset = match look {
            CellLook::Badge(_) | CellLook::OutlinedBadge(_) | CellLook::StrongOutlinedBadge(_) => {
                BADGE_PAD
            }
            CellLook::Button => BUTTON_PAD,
            _ => 0.0,
        };
        let room = right - left - 2.0 * self.cell_pad;
        let dot = self.data.cell_dot(id, c);
        let lead = if dot.is_some() { DOT + DOT_GAP } else { 0.0 };
        let fit = (room - lead - 2.0 * inset, self.columns[c].truncation);
        let (layout, size, shortened) =
            self.cells
                .get_fitted(cx.text_store(), (id, c, 0), &text, style, Some(fit));
        if shortened {
            self.shortened.insert((id, c));
        }
        let Some(layout) = layout else { return };
        let width = (size.width + 2.0 * inset).min((room - lead).max(0.0));
        let plain = matches!(look, CellLook::Text | CellLook::Colored(_));
        let mut note = None;
        if plain && let Some(text) = self.data.cell_note(id, c) {
            let avail = (room - lead - width - NOTE_GAP).floor();
            let fit = Some((avail.max(0.0), Truncation::Tail));
            let (layout, size, cut) = self.cells.get_fitted(
                cx.text_store(),
                (id, c, NOTE_PART),
                &text,
                self.detail_style(c),
                fit,
            );
            if cut {
                self.shortened.insert((id, c));
            }
            if avail > 0.0 {
                note = layout.map(|layout| (layout, size));
            }
        }
        let content = width + note.map_or(0.0, |(_, size)| NOTE_GAP + size.width);
        let align = self.columns[c].align;
        let x = aligned(align, (left, right), self.cell_pad, room, lead + content) + lead;
        let mut text_y = y + (rh - size.height) / 2.0;
        let on = if selected {
            &colors.selected
        } else if spot.in_range {
            &colors.range
        } else if spot.group {
            &colors.heading
        } else {
            &colors.plain
        };
        let muted = on.muted;
        if plain && let Some(detail) = self.data.cell_detail(id, c) {
            let detail_style = self.detail_style(c);
            let fit = Some((room - lead, self.columns[c].truncation));
            let (detail_layout, detail_size, cut) = self.cells.get_fitted(
                cx.text_store(),
                (id, c, DETAIL_PART),
                &detail,
                detail_style,
                fit,
            );
            if cut {
                self.shortened.insert((id, c));
            }
            text_y = y + (rh - size.height - DETAIL_GAP - detail_size.height) / 2.0;
            if let Some(detail_layout) = detail_layout {
                let detail_width = detail_size.width.min((room - lead).max(0.0));
                let rect = Rect::new(
                    aligned(
                        align,
                        (left, right),
                        self.cell_pad,
                        room,
                        lead + detail_width,
                    ) + lead,
                    text_y + size.height + DETAIL_GAP,
                    detail_size.width,
                    detail_size.height,
                );
                cx.text(rect, detail_layout, muted);
            }
        }
        if let Some(dot) = dot {
            let color = dot.color(cx);
            paint_dot(cx, Point::new(x - lead, text_y + size.height / 2.0), color);
        }
        if let Some((layout, note_size)) = note {
            let rect = Rect::new(
                x + width + NOTE_GAP,
                text_y + (size.height - note_size.height) / 2.0,
                note_size.width,
                note_size.height,
            );
            cx.text(rect, layout, muted);
        }
        let color = match look {
            _ if selected
                && !matches!(
                    look,
                    CellLook::Badge(_)
                        | CellLook::OutlinedBadge(_)
                        | CellLook::StrongOutlinedBadge(_)
                        | CellLook::Button
                ) =>
            {
                colors.selected_ink
            }
            CellLook::Text | CellLook::Buttons | CellLook::Loading => colors.ink,
            CellLook::Colored(tone) => tone.ink_on(cx, &on.text_grounds),
            CellLook::Badge(tone) => {
                let h = (size.height + 2.0).min(rh - 4.0);
                let pill = Rect::new(x, y + (rh - h) / 2.0, width, h);
                let fill = tone.color(cx);
                cx.rounded_rect(pill, h / 2.0, fill, Border::default());
                tone.on_solid(cx)
            }
            CellLook::OutlinedBadge(tone) | CellLook::StrongOutlinedBadge(tone) => {
                let strong = matches!(look, CellLook::StrongOutlinedBadge(_));
                let h = (size.height + 2.0).min(rh - 4.0);
                let tag = Rect::new(x, y + (rh - h) / 2.0, width, h);
                let radius = cx.theme().corner(Corner::Inner, 4.0, h);
                let edge = tone.color(cx);
                let grounds = if spot.group {
                    &colors.heading_grounds
                } else {
                    &colors.grounds
                };
                let AccentWash { fill, ink } = if strong {
                    tone.chosen_or_strong_wash_on(cx, grounds, 0.14)
                } else {
                    tone.wash_on(cx, grounds, 0.14)
                };
                // On a selected row or cell the wash would vanish into the selection: put
                // the table's ground under it.
                if selected || spot.in_range {
                    cx.rounded_rect(tag, radius, colors.plate, Border::default());
                }
                cx.rounded_rect(
                    tag,
                    radius,
                    fill,
                    Border {
                        width: 1.0,
                        color: if strong {
                            ink
                        } else {
                            edge.with_alpha(edge.a * 0.6)
                        },
                    },
                );
                ink
            }
            CellLook::Button => {
                let h = rh - 4.0;
                let button = Rect::new(x, y + 2.0, width, h);
                let fill = if self.press == (Press::Button { row: id, column: c }) {
                    super::pressed_tint(cx, colors.plate)
                } else {
                    colors.plate
                };
                let border = Border {
                    width: 1.0,
                    color: cx.color(Role::Outline),
                };
                without_gloss_on_dark(cx, |cx| cx.bezel(button, 5.0, fill, border));
                cx.color(Role::Text)
            }
        };
        let rect = Rect::new(x + inset, text_y, size.width, size.height);
        if plain && !shortened && self.filter.marks(c) {
            for range in self.filter.query.ranges(&text) {
                let spans = cx
                    .text_store()
                    .selection_rects(layout, range.start, range.end);
                for r in spans {
                    let r = Rect::new(rect.x + r.x, rect.y + r.y + 1.0, r.width, r.height - 2.0);
                    cx.rounded_rect(r, 3.0, on.mark, Border::default());
                }
            }
        }
        if plain && let Some((re, _)) = &self.find.search {
            let current = self.find.current == Some((id, c));
            let mark = if current { FOUND_CURRENT } else { FOUND };
            let ranges = regex_matches(&text, re);
            if shortened && !ranges.is_empty() {
                // The match may be in the part cut off: mark the whole cell.
                cx.rounded_rect(
                    Rect::new(
                        cell.x + 2.0,
                        cell.y + 2.0,
                        cell.width - 4.0,
                        cell.height - 4.0,
                    ),
                    3.0,
                    mark.with_alpha(mark.a * 0.6),
                    Border::default(),
                );
            } else {
                for range in ranges {
                    let spans = cx
                        .text_store()
                        .selection_rects(layout, range.start, range.end);
                    for r in spans {
                        let r =
                            Rect::new(rect.x + r.x, rect.y + r.y + 1.0, r.width, r.height - 2.0);
                        cx.rounded_rect(r, 3.0, mark, Border::default());
                    }
                }
            }
        }
        let clip = width - 2.0 * inset < size.width;
        if clip {
            let shown = (width - 2.0 * inset).max(0.0);
            cx.push_clip(Rect::new(x + inset, y, shown, rh));
        }
        cx.text(rect, layout, color);
        if clip {
            cx.pop_clip();
        }
    }

    fn paint_buttons(
        &mut self,
        cx: &mut PaintCx,
        spot: &CellSpot,
        left: f32,
        selected: bool,
        colors: &CellColors,
        style: TextStyle,
    ) {
        let (id, c) = (spot.id, spot.column);
        let buttons = self.data.cell_buttons(id, c);
        let cell = Rect::new(left, spot.y, spot.right - left, self.row_height);
        let place = ButtonPlace {
            pos: spot.pos,
            id,
            column: Some(c),
            align: self.columns[c].align,
            cell,
            shown: cell.intersect(&spot.area),
            selected,
        };
        self.paint_button_row(cx, &buttons, &place, colors, style);
    }

    fn paint_group_buttons(
        &mut self,
        cx: &mut PaintCx,
        (pos, id, y): (usize, usize, f32),
        colors: &CellColors,
    ) {
        let buttons = self.data.group_row_buttons(id);
        let v = self.viewport();
        let i = self.content_inset;
        let row = Rect::new(v.x + i, y, (v.width - 2.0 * i).max(0.0), self.row_height);
        let place = ButtonPlace {
            pos,
            id,
            column: None,
            align: ColumnAlign::Trailing,
            cell: row,
            shown: row.intersect(&v),
            selected: false,
        };
        self.paint_button_row(cx, &buttons, &place, colors, TextStyle::new(12.0));
    }

    /// Records where each enabled one is for clicks.
    fn paint_button_row(
        &mut self,
        cx: &mut PaintCx,
        buttons: &[CellButton],
        place: &ButtonPlace,
        colors: &CellColors,
        style: TextStyle,
    ) {
        if buttons.is_empty() {
            return;
        }
        let (id, cell) = (place.id, place.cell);
        let y = cell.y;
        let key = place.column.unwrap_or(GROUP_BUTTONS);
        let rh = self.row_height;
        let full = (rh - 4.0).max(0.0);
        let heights: Vec<f32> = (buttons.iter())
            .map(|b| b.height.map_or(full, |h| h.min(full)))
            .collect();
        let labels: Vec<_> = buttons
            .iter()
            .enumerate()
            .map(|(i, b)| {
                b.label.as_deref().map(|label| {
                    self.cells
                        .get(cx.text_store(), (id, key, i + 1), label, style)
                })
            })
            .collect();
        let widths: Vec<f32> = buttons
            .iter()
            .zip(labels.iter().zip(&heights))
            .map(|(b, (label, &h))| match label {
                Some((_, size)) => {
                    let icon = if b.icon.is_some() {
                        BUTTON_ICON + BUTTON_ICON_GAP
                    } else {
                        0.0
                    };
                    size.width + icon + 2.0 * BUTTON_PAD
                }
                None => h,
            })
            .collect();
        let total = widths.iter().sum::<f32>() + BUTTON_GAP * (widths.len() - 1) as f32;
        let (left, right) = (cell.x, cell.right());
        let mut x = match place.align {
            ColumnAlign::Leading => left + self.cell_pad,
            ColumnAlign::Center => left + (right - left - total) / 2.0,
            ColumnAlign::Trailing => right - self.cell_pad - total,
        };
        cx.push_clip(cell);
        let outline = cx.color(Role::Outline);
        let dim = cx.theme().disabled_opacity;
        let hover = self
            .hover
            .filter(|&p| self.position_at(p) == Some(place.pos));
        for (i, ((button, &h), (label, width))) in (buttons.iter().zip(&heights))
            .zip(labels.iter().zip(&widths))
            .enumerate()
        {
            let rect = Rect::new(x, y + (rh - h) / 2.0, *width, h);
            x += width + BUTTON_GAP;
            let pressed = self.press
                == (Press::Action {
                    row: id,
                    column: place.column,
                    index: i,
                });
            let hovered = button.enabled && hover.is_some_and(|p| rect.contains(p));
            let radius = cx.theme().corner(Corner::Control, 5.0, h);
            let mut ink = if label.is_some() {
                // On the bezel, which is the same on a selected row.
                let fill = if pressed && button.enabled {
                    super::pressed_tint(cx, colors.plate)
                } else {
                    colors.plate
                };
                let border = Border {
                    width: 1.0,
                    color: outline,
                };
                without_gloss_on_dark(cx, |cx| cx.bezel(rect, radius, fill, border));
                button.tone.ink_on(cx, &cx.theme().grounds(&[fill]))
            } else {
                let ink = if place.selected {
                    colors.selected_ink
                } else {
                    button.tone.ink(cx)
                };
                if pressed || hovered {
                    let tint = ink.with_alpha(ink.a * if pressed { 0.2 } else { 0.1 });
                    cx.rounded_rect(rect, radius, tint, Border::default());
                }
                ink
            };
            if !button.enabled {
                ink = ink.with_alpha(ink.a * dim);
            }
            let mut content = rect.x + BUTTON_PAD;
            if let Some(icon) = &button.icon {
                let at = if label.is_some() {
                    content
                } else {
                    rect.x + (rect.width - BUTTON_ICON) / 2.0
                };
                let r = Rect::new(at, y + (rh - BUTTON_ICON) / 2.0, BUTTON_ICON, BUTTON_ICON);
                icon.paint(cx, r, ink);
                content += BUTTON_ICON + BUTTON_ICON_GAP;
            }
            if let Some((Some(layout), size)) = label {
                let r = Rect::new(
                    content,
                    y + (rh - size.height) / 2.0,
                    size.width,
                    size.height,
                );
                cx.text(r, *layout, ink);
            }
            if button.enabled
                && let Some(rect) = place.shown.and_then(|s| s.intersect(&rect))
            {
                self.hits.push(ButtonHit {
                    row: id,
                    column: place.column,
                    index: i,
                    rect,
                    action: button.action.clone(),
                });
            }
        }
        cx.pop_clip();
    }

    fn paint_separators(&self, cx: &mut PaintCx, rows: Range<usize>) {
        let v = self.viewport();
        let rh = self.row_height;
        let line = cx.color(Role::Separator);
        for pos in rows {
            let y = v.y + (pos + 1) as f32 * rh - self.scroller.offset.y - 1.0;
            match self.data.row_separator(self.order[pos]) {
                RowSeparator::Line => cx.fill_rect(Rect::new(v.x, y, v.width, 1.0), line),
                RowSeparator::Dashed => {
                    let mut x = v.x;
                    while x < v.right() {
                        let dash = DASH.min(v.right() - x);
                        cx.fill_rect(Rect::new(x, y, dash, 1.0), line);
                        x += DASH + DASH_GAP;
                    }
                }
                RowSeparator::None => {}
            }
        }
    }

    fn key(&mut self, cx: &mut EventCx, key: Key, shift: bool, command: bool) -> bool {
        let n = self.order.len();
        match key {
            Key::Char('c') if command => self.copy(cx),
            Key::Char('a') if command => {
                if self.select_all_rows() {
                    self.changed(cx);
                }
                true
            }
            Key::Enter => {
                if let Some(id) = self.selection.lead {
                    cx.emit(RowActivated(id));
                }
                true
            }
            Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                let page = (self.viewport().height / self.row_height) as usize;
                let current = self.selection.lead_position(&self.order);
                let down = matches!(key, Key::ArrowDown | Key::PageDown | Key::Home);
                let target = step(key, current, n, page).and_then(|pos| {
                    self.skip_groups(pos, down)
                        .or_else(|| self.skip_groups(pos, !down))
                });
                if let Some(pos) = target {
                    if self.selection.step_to(&self.order, pos, shift) {
                        self.drop_group_rows();
                        self.changed(cx);
                    }
                    if self.reveal(pos) {
                        self.scroller.flash(cx);
                        cx.request_paint();
                    }
                }
                true
            }
            _ => false,
        }
    }
}

/// Where something `width` wide starts in a cell from `left` to `right` with `room`
/// inside its padding `pad`.
fn aligned(align: ColumnAlign, (left, right): (f32, f32), pad: f32, room: f32, width: f32) -> f32 {
    match align {
        ColumnAlign::Leading => left + pad,
        ColumnAlign::Center => left + pad + (room - width) / 2.0,
        ColumnAlign::Trailing => right - pad - width,
    }
}

/// A [`TableData::cell_dot`] with its left edge at `at.x`, centered on `at.y`.
fn paint_dot(cx: &mut PaintCx, at: Point, color: Color) {
    let rect = Rect::new(at.x, at.y - DOT / 2.0, DOT, DOT);
    cx.rounded_rect(rect, DOT / 2.0, color, Border::default());
}

/// The number `text` starts with, ignoring thousands separators and a unit after a
/// space ("1,024 KB" → 1024).
pub(crate) fn leading_number(text: &str) -> Option<f64> {
    let word = text.split_whitespace().next()?;
    // Asked for every row when a table sorts: copy the word only to drop separators.
    if word.contains(',') {
        word.replace(',', "").parse().ok()
    } else {
        word.parse().ok()
    }
}

/// Sort the ids in `all` by `keys` (most significant first, each with whether it is
/// ascending; at least one) within the runs between group rows, which stay where they
/// are. The sort is stable: rows equal in every key keep their order.
fn sort_runs(all: &mut [usize], groups: &[bool], keys: &[(SortValues, bool)]) {
    let compare = |keys: &[(SortValues, bool)], a: usize, b: usize| {
        keys.iter()
            .map(|(values, ascending)| values.compare(a, b, *ascending))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal)
    };
    let (first, ascending) = (&keys[0].0, keys[0].1);
    // An id with its first key's class (`SortValues::prefix`) in the top byte.
    let tag = |id: usize, class: u8| u64::from(class) << 56 | id as u64;
    let id = |tag: u64| (tag & ((1 << 56) - 1)) as usize;
    let mut pairs: Vec<(u64, u64)> = Vec::new();
    for run in all.split_mut(|&id| groups[id]) {
        // Each row with its first key's prefix beside it, so the sort compares
        // neighbours in memory and reads the keys only when the prefix and class leave
        // a tie: going to every row's key in turn misses the cache once the keys
        // outgrow it (10,000,000 rows by number: 4 s that way, under 0.5 s this way).
        pairs.clear();
        pairs.extend(run.iter().map(|&row| {
            let (prefix, class) = first.prefix(row, ascending);
            (prefix, tag(row, class))
        }));
        if keys.len() == 1 && matches!(first, SortValues::Number(_)) {
            pairs.sort_by_key(|&(prefix, _)| prefix);
        } else {
            pairs.sort_by(|&(p, s), &(q, t)| {
                p.cmp(&q).then_with(|| {
                    let (c, d) = ((s >> 56) as u8, (t >> 56) as u8);
                    if c == SortValues::UNDECIDED && d == SortValues::UNDECIDED {
                        compare(keys, id(s), id(t))
                    } else {
                        directed(c.cmp(&d), ascending)
                            .then_with(|| compare(&keys[1..], id(s), id(t)))
                    }
                })
            });
        }
        for (slot, &(_, tag)) in run.iter_mut().zip(&pairs) {
            *slot = id(tag);
        }
    }
}

fn directed(order: Ordering, ascending: bool) -> Ordering {
    if ascending { order } else { order.reverse() }
}

/// One sort key's values for every data row.
enum SortValues {
    /// Lowercased cell texts.
    Text(Vec<String>),
    /// [`TableData::sort_number`]s, NaN for cells without one.
    Number(Vec<f64>),
}

impl SortValues {
    /// The class of a row whose prefix does not tell its key.
    const UNDECIDED: u8 = 9;

    /// Row `row`'s key as a number and a class that, between them, order rows as
    /// [`SortValues::compare`] does. Rows whose prefixes differ compare as their
    /// prefixes do. Rows with equal prefixes compare by class (in the direction of the
    /// sort), unless both are [`SortValues::UNDECIDED`]: then only their keys tell.
    ///
    /// A number's prefix is the whole key (class 0). A text's is its first 8 bytes,
    /// zero after the end, and its class its length up to 8: two texts of at most 8
    /// bytes with the same zero-padded bytes differ only in how many trailing zeros
    /// they have, and the shorter comes first; a text of at most 8 bytes with the same
    /// first 8 bytes as a longer one starts it, and comes before it.
    fn prefix(&self, row: usize, ascending: bool) -> (u64, u8) {
        let directed = |key: u64| if ascending { key } else { !key };
        match self {
            SortValues::Text(keys) => {
                let mut start = [0; 8];
                let bytes = keys[row].as_bytes();
                let n = bytes.len().min(8);
                start[..n].copy_from_slice(&bytes[..n]);
                let class = match bytes.len() {
                    len @ 0..=8 => len as u8,
                    _ => Self::UNDECIDED,
                };
                (directed(u64::from_be_bytes(start)), class)
            }
            SortValues::Number(keys) => {
                let x = keys[row];
                if x.is_nan() {
                    // Last, and the same for every NaN, in either direction.
                    return (u64::MAX, 0);
                }
                // `f64::total_cmp` as unsigned integers: negative numbers flipped
                // whole, the sign bit set on the others. `u64::MAX` is a NaN's.
                let bits = x.to_bits();
                (
                    directed(if bits >> 63 == 1 {
                        !bits
                    } else {
                        bits | 1 << 63
                    }),
                    0,
                )
            }
        }
    }

    /// The order of data rows `a` and `b`. Cells without a number go last whichever way
    /// the column is sorted.
    fn compare(&self, a: usize, b: usize, ascending: bool) -> Ordering {
        match self {
            SortValues::Text(keys) => directed(keys[a].cmp(&keys[b]), ascending),
            SortValues::Number(keys) => {
                let (x, y) = (keys[a], keys[b]);
                match (x.is_nan(), y.is_nan()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    _ => directed(x.total_cmp(&y), ascending),
                }
            }
        }
    }
}

/// Background of a selected row: the accent while the view has focus, gray otherwise.
pub(crate) fn selection_fill(cx: &PaintCx, focused: bool) -> (noa_gpui_scene::Color, Role) {
    selection_fill_over(cx, cx.color(Role::Surface), focused)
}

pub(super) fn selection_fill_over(cx: &PaintCx, surface: Color, focused: bool) -> (Color, Role) {
    if focused {
        (cx.color(Role::Accent), Role::OnAccent)
    } else {
        (mix(surface, cx.color(Role::Text), 0.12), Role::Text)
    }
}

pub(super) fn stripe_over(cx: &PaintCx, surface: Color) -> Color {
    mix(surface, cx.color(Role::Text), 0.035)
}

const PRESSED_TITLE_TINT: f32 = 0.08;

const RANGE_WASH: f32 = 0.16;

const FILTER_MARK: f32 = 0.28;

const SELECTED_FILTER_MARK: f32 = 0.3;

fn table_fill(cx: &PaintCx, fill: Paint) -> Color {
    match fill {
        Paint::Fixed(_) => cx.color(fill),
        Paint::Role(role) => {
            let theme = cx.theme();
            cx.color(theme.reading_ground(theme.color(role), PRESSED_TITLE_TINT))
        }
    }
}

pub(super) fn table_surface(cx: &PaintCx) -> Color {
    table_fill(cx, Role::Surface.into())
}

fn opaque_on_a_card(cx: &PaintCx, fill: Color) -> Color {
    let theme = cx.theme();
    let card = over_linear(theme.surface, theme.background);
    cx.color(over_linear(fill, card))
}

fn range_wash(theme: &Theme, rows: &Grounds) -> Color {
    let accent = theme.accent.with_alpha(1.0);
    theme
        .wash_on(rows, accent, theme.text, RANGE_WASH)
        .map_or(accent.with_alpha(RANGE_WASH), |wash| wash.fill)
}

fn secondary_ink(cx: &PaintCx, ink: Role, rows: &[Color], fill: Color) -> Color {
    let ink = cx.theme().color(ink);
    let opacity = (15..20)
        .map(|step| step as f32 / 20.0)
        .find(|&opacity| {
            let ink = ink.with_alpha(ink.a * opacity);
            let blends: [fn(Color, Color) -> Color; 2] = [over, over_linear];
            blends.iter().all(|over| {
                rows.iter().all(|&row| {
                    let ground = over(fill, over(row, cx.theme().background));
                    contrast(over(ink, ground), ground) >= TEXT_CONTRAST
                })
            })
        })
        .unwrap_or(1.0);
    cx.color(ink.with_alpha(ink.a * opacity))
}

struct CellSpot {
    pos: usize,
    id: usize,
    column: usize,
    left: f32,
    right: f32,
    y: f32,
    area: Rect,
    group: bool,
    in_range: bool,
}

struct ButtonPlace {
    pos: usize,
    id: usize,
    column: Option<usize>,
    align: ColumnAlign,
    cell: Rect,
    shown: Option<Rect>,
    selected: bool,
}

struct CellColors {
    rule: noa_gpui_scene::Color,
    ink: noa_gpui_scene::Color,
    selected_ink: noa_gpui_scene::Color,
    range_fill: noa_gpui_scene::Color,
    focus: noa_gpui_scene::Color,
    plate: Color,
    grounds: Grounds,
    heading_grounds: Grounds,
    plain: RowInks,
    selected: RowInks,
    range: RowInks,
    heading: RowInks,
}

struct RowInks {
    /// The second line of a cell ([`TableData::cell_detail`]).
    muted: Color,
    mark: Color,
    text_grounds: Grounds,
}

impl RowInks {
    fn on(
        cx: &PaintCx,
        rows: &Grounds,
        text_grounds: Grounds,
        muted: Color,
        filtered: bool,
    ) -> Self {
        let theme = cx.theme();
        let mark = theme.mark_on(rows, theme.accent, theme.text, FILTER_MARK);
        let text_grounds = if filtered {
            text_grounds.and(rows.under(mark))
        } else {
            text_grounds
        };
        Self {
            muted,
            mark,
            text_grounds,
        }
    }

    fn on_selection(cx: &PaintCx, grounds: Grounds, ink: Role, muted: Color) -> Self {
        let theme = cx.theme();
        let ink = theme.color(ink);
        Self {
            muted,
            mark: cx.color(theme.mark_on(&grounds, ink, ink, SELECTED_FILTER_MARK)),
            text_grounds: grounds,
        }
    }
}

struct GroupLook {
    fill: Color,
    muted: Color,
    grounds: Grounds,
}

impl GroupLook {
    fn on(cx: &PaintCx, background: Color) -> Self {
        let fill = mix(background, cx.color(Role::Text), 0.07);
        let grounds = cx.theme().row_grounds(&[background]).under(fill);
        Self {
            fill,
            muted: cx.color(cx.theme().muted_on(&grounds)),
            grounds,
        }
    }
}

impl Widget for TableView {
    /// The widths of the columns the user resized, the sort keys, the columns
    /// hidden and the order of the columns:
    /// `columns:4;widths:0=120,2=88.5;sort:1,desc,0,asc;hidden:3;order:1,0,2,3`.
    /// Restored only into a table with the same number of columns. The hidden columns
    /// are recorded only when they differ from those the app hid (`hidden:` with none
    /// when every column is shown), and the order only once a column was moved.
    fn save_state(&self) -> Option<String> {
        let resized: Vec<usize> = (0..self.columns.len())
            .filter(|&c| self.columns[c].resized)
            .collect();
        let shown_changed = self.columns.iter().any(|c| c.hidden != c.hidden_at_start);
        let moved = self.column_order.iter().enumerate().any(|(p, &c)| p != c);
        // A table the person can filter always says which columns are filtered, so
        // clearing the last filter is saved too (an entry not written again keeps
        // its old value).
        let filters = self.value_filters || !self.filter.values.is_empty();
        if resized.is_empty() && self.sort.is_empty() && !shown_changed && !moved && !filters {
            return None;
        }
        let mut out = format!("columns:{}", self.columns.len());
        if !resized.is_empty() {
            out.push_str(";widths:");
            for (i, &c) in resized.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{c}="));
                view_state::push_number(&mut out, self.columns[c].width);
            }
        }
        if !self.sort.is_empty() {
            let keys: Vec<String> = self
                .sort
                .iter()
                .map(|&(column, ascending)| {
                    format!("{column},{}", if ascending { "asc" } else { "desc" })
                })
                .collect();
            out.push_str(";sort:");
            out.push_str(&keys.join(","));
        }
        if shown_changed {
            let hidden: Vec<String> = (0..self.columns.len())
                .filter(|&c| self.columns[c].hidden)
                .map(|c| c.to_string())
                .collect();
            out.push_str(";hidden:");
            out.push_str(&hidden.join(","));
        }
        if moved {
            let order: Vec<String> = self.column_order.iter().map(usize::to_string).collect();
            out.push_str(";order:");
            out.push_str(&order.join(","));
        }
        if filters {
            let columns: Vec<String> = self.filter.values.keys().map(usize::to_string).collect();
            out.push_str(";filtered:");
            out.push_str(&columns.join(","));
            for (column, hidden) in &self.filter.values {
                out.push_str(&format!(";hide{column}:"));
                out.push_str(&encode_values(hidden));
            }
        }
        Some(out)
    }

    fn restore_state(&mut self, cx: &mut UpdateCx, state: &str) {
        let columns = view_state::field(state, "columns").and_then(|n| n.parse::<usize>().ok());
        if columns != Some(self.columns.len()) {
            return;
        }
        if let Some(widths) = view_state::field(state, "widths") {
            for part in widths.split(',') {
                let Some((column, width)) = part.split_once('=') else {
                    continue;
                };
                let (Ok(column), Some(width)) = (
                    column.trim().parse::<usize>(),
                    view_state::parse_length(width),
                ) else {
                    continue;
                };
                if self.columns.get(column).is_some_and(|c| c.resizable) {
                    self.set_column_width(cx, column, width);
                }
            }
        }
        if let Some(sort) = view_state::field(state, "sort") {
            // Pairs of column and order; a pair that does not read is passed over.
            let parts: Vec<&str> = sort.split(',').map(str::trim).collect();
            let keys: Vec<(usize, bool)> = parts
                .chunks(2)
                .filter_map(|pair| {
                    let column = pair.first()?.parse::<usize>().ok()?;
                    match *pair.get(1)? {
                        "asc" => Some((column, true)),
                        "desc" => Some((column, false)),
                        _ => None,
                    }
                })
                .collect();
            if !keys.is_empty() {
                self.sort_by_keys(cx, keys);
            }
        }
        // State saved before columns could be hidden has no `hidden` field: the
        // columns stay as the app made them.
        if let Some(hidden) = view_state::field(state, "hidden") {
            let hidden: Vec<usize> = hidden
                .split(',')
                .filter_map(|c| c.trim().parse().ok())
                .collect();
            // Show first, so hiding never meets "the last column shown".
            for c in 0..self.columns.len() {
                if !hidden.contains(&c) {
                    self.set_column_visible(cx, c, true);
                }
            }
            for &c in &hidden {
                self.set_column_visible(cx, c, false);
            }
        }
        // State saved before columns could be moved has no `order` field, and an
        // order that does not name every column once is passed over: the columns
        // stay in the app's order.
        if let Some(order) = view_state::field(state, "order") {
            let order: Option<Vec<usize>> =
                order.split(',').map(|c| c.trim().parse().ok()).collect();
            if let Some(order) = order
                && self.set_column_order(order)
            {
                cx.request_paint();
            }
        }
        // State saved before value filters has no `filtered` field: the filters stay
        // as the app set them. A column whose values do not read is not filtered.
        if let Some(filtered) = view_state::field(state, "filtered") {
            let mut values = BTreeMap::new();
            for column in filtered
                .split(',')
                .filter_map(|c| c.trim().parse::<usize>().ok())
            {
                if column < self.columns.len()
                    && let Some(hidden) =
                        view_state::field(state, &format!("hide{column}")).and_then(decode_values)
                {
                    values.insert(column, hidden);
                }
            }
            if values != self.filter.values {
                self.filter.values = values;
                self.value_filter_changed();
                cx.request_paint();
            }
        }
    }

    /// Over a data cell, its [`TableView::cell_menu`] (none while a press in a cell's
    /// editor keeps it editing), remembered as the [`TableView::menu_cell`] until the
    /// menu closes; over the header, moving columns, value filters and the
    /// [`TableView::column_chooser`]. After a
    /// context press on a cell, that cell's, even if selecting it scrolled.
    fn context_menu(&self, local: Point) -> Option<Vec<MenuItem>> {
        self.menu_cell.set(None);
        let pressed = self.pressed_cell.take();
        // Set by the key that asks for this menu, and only for it.
        let any_column = self.header_menu_keys.take();
        let by_key = self.menu_key.take();
        if let Some(menu) = &self.cell_menu
            && let Some((row, column)) = pressed.or_else(|| {
                self.menu_cell_at(local)
                    .map(|(pos, column)| (self.order[pos], column))
            })
        {
            if self.editing_cell().is_some() {
                return None;
            }
            let items = menu(row, column);
            return (!items.is_empty()).then(|| {
                self.menu_cell.set(Some((row, column)));
                items
            });
        }
        if local.y >= self.header_height() && !by_key {
            return None;
        }
        // From the keyboard the menu is asked for at the table's top left corner,
        // after the key named the column (see `header_menu_column`).
        let column = (self.header_menu_column.take())
            .or_else(|| self.column_at(local.x))
            .filter(|_| self.reorderable_columns || self.value_filters);
        let (items, actions) = self.column_menu(column, any_column);
        if items.is_empty() {
            return None;
        }
        self.header_menu_column.set(column);
        *self.header_actions.borrow_mut() = actions;
        Some(items)
    }

    /// A cell button's [`CellButton::tooltip`], or the whole text of a cell shown
    /// shortened with an ellipsis.
    fn tooltip(&self, local: Point) -> Option<String> {
        if self.header && local.y < TABLE_HEADER {
            let (column, _) = self.hovered_header(local).filter(|&(_, on)| on)?;
            return Some(match self.filter.values.get(&column) {
                Some(hidden) => {
                    let n = hidden.len();
                    format!(
                        "Filtered: {n} {} hidden",
                        if n == 1 { "value" } else { "values" }
                    )
                }
                None => "Filter by values".to_owned(),
            });
        }
        if let Some(hit) = self.action_at(local) {
            let buttons = match hit.column {
                Some(column) => self.data.cell_buttons(hit.row, column),
                None => self.data.group_row_buttons(hit.row),
            };
            return buttons.into_iter().nth(hit.index).and_then(|b| b.tooltip);
        }
        let (pos, column) = self.cell_at(local)?;
        let row = *self.order.get(pos)?;
        if !self.shortened.contains(&(row, column)) {
            return None;
        }
        Some(self.cell_text(row, column, "\n"))
    }

    fn cursor(&self, local: Point, _size: Size) -> Option<Cursor> {
        if matches!(self.press, Press::MoveColumn { .. }) {
            return Some(Cursor::Grabbing);
        }
        let resizing = matches!(self.press, Press::Resize { .. });
        if resizing || self.resize_edge_at(local).is_some() {
            return Some(Cursor::ColResize);
        }
        self.editor.cursor(local)
    }

    fn style(&self) -> Style {
        let mut style = Style {
            size: LayoutSize {
                width: self.width,
                height: Dimension::auto(),
            },
            ..Default::default()
        };
        let min = if self.header { TABLE_HEADER } else { 0.0 } + self.row_height;
        view_height(&mut style, self.height, min);
        style
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        if self.families.is_none() {
            let store = cx.text_store();
            let families = (self.columns.iter())
                .map(|c| c.family.as_deref().map(|f| store.font_family(f)))
                .collect();
            self.families = Some(families);
            self.detail_families = (self.columns.iter())
                .map(|c| c.detail_family.as_deref().map(|f| store.font_family(f)))
                .collect();
            self.header_family_id = self.header_family.as_deref().map(|f| store.font_family(f));
        }
        self.sync(cx.size());
        self.hits.clear();
        self.editor.begin_paint(cx.text_store());
        let bounds = cx.bounds();
        let surface = table_surface(cx);
        let background = self.fill.map_or(surface, |fill| table_fill(cx, fill));
        let frame = if self.bordered {
            Border {
                width: 1.0,
                color: cx.color(Role::Outline),
            }
        } else {
            Border::default()
        };
        cx.rounded_rect(bounds, 0.0, background, frame);
        let v = self.viewport();
        let rh = self.row_height;
        let off = self.scroller.offset;
        let spans = self.column_spans();
        let row_width =
            (self.total_width() + 2.0 * self.content_inset + self.lead_width()).max(v.width);
        let focused = cx.is_focused();
        let (selected_fill, selected_role) = selection_fill_over(cx, surface, focused);
        let selected_muted = secondary_ink(cx, selected_role, &[background], selected_fill);
        let stripe = stripe_over(cx, surface);
        let ink = cx.color(Role::Text);
        let selected_ink = cx.color(selected_role);
        let hovered = (self.hover_rows)
            .then(|| self.hover.and_then(|p| self.position_at(p)))
            .flatten();
        let hover_fill = mix(background, ink, 0.06);
        let group = GroupLook::on(cx, background);

        cx.push_clip(v);
        let pinned = self.floating_group();
        if let Some((_, y)) = pinned {
            let top = y + rh;
            cx.push_clip(Rect::new(v.x, top, v.width, (v.bottom() - top).max(0.0)));
        }
        let first = (off.y.max(0.0) / rh) as usize;
        let last = ((off.y + v.height) / rh).ceil().max(0.0) as usize;
        let row_mode = !self.cell_mode;
        self.cells.begin();
        self.shortened.clear();
        for pos in first..last {
            let y = v.y + pos as f32 * rh - off.y;
            let row = Rect::new(v.x - off.x, y, row_width, rh);
            let Some(&id) = self.order.get(pos) else {
                // Stripes continue below the last row.
                if self.alternating && pos % 2 == 1 {
                    cx.fill_rect(Rect::new(v.x, y, v.width, rh), stripe);
                }
                continue;
            };
            if self.groups[id] {
                self.paint_group_row(cx, id, y, &group);
            } else if row_mode && self.selection.is_selected(id) {
                cx.fill_rect(row, selected_fill);
            } else if hovered == Some(pos) {
                cx.fill_rect(row, hover_fill);
            } else if self.alternating && pos % 2 == 1 {
                cx.fill_rect(row, stripe);
            }
        }
        if self.row_separators {
            self.paint_separators(cx, first..last.min(self.order.len()));
        }
        // The scrolling columns, then the frozen ones over their edges.
        let frozen = self.frozen_column_count();
        let trailing = self.trailing_start();
        let range = self.selected_cells();
        let rows = [background, stripe, hover_fill];
        let row_grounds = cx.theme().row_grounds(&rows);
        let range_fill = if focused {
            range_wash(cx.theme(), &row_grounds)
        } else {
            mix(background, ink, 0.1)
        };
        let muted = cx.color(Role::Muted);
        let range_muted = if range.is_some() {
            secondary_ink(cx, Role::Text, &rows, range_fill)
        } else {
            muted
        };
        let plate = opaque_on_a_card(cx, surface);
        let grounds = cx.theme().grounds(&[background, stripe, hover_fill, plate]);
        let filtered = !self.filter.query.is_empty();
        let range_grounds = row_grounds.under(range_fill);
        let heading_grounds = grounds.clone().and(group.grounds.clone());
        let selected_grounds = cx.theme().row_grounds(&[background]).under(selected_fill);
        let colors = CellColors {
            rule: cx.color(Role::Outline),
            ink,
            selected_ink,
            plain: RowInks::on(cx, &row_grounds, grounds.clone(), muted, filtered),
            selected: RowInks::on_selection(cx, selected_grounds, selected_role, selected_muted),
            range: RowInks::on(
                cx,
                &range_grounds,
                range_grounds.clone(),
                range_muted,
                filtered,
            ),
            heading: RowInks::on(
                cx,
                &group.grounds,
                heading_grounds.clone(),
                group.muted,
                filtered,
            ),
            heading_grounds,
            range_fill,
            focus: if focused {
                cx.color(Role::Accent)
            } else {
                cx.color(Role::Muted)
            },
            plate,
            grounds,
        };
        let passes = [
            (
                self.scrolling_area(v.y, v.height),
                self.columns_at(frozen..trailing),
            ),
            (
                self.trailing_area(v.y, v.height),
                self.columns_at(trailing..spans.len()),
            ),
            (
                Rect::new(v.x, v.y, self.frozen_edge().min(v.width), v.height),
                self.columns_at(0..frozen),
            ),
        ];
        for (area, columns) in passes.clone() {
            if columns.is_empty() || area.width <= 0.0 {
                continue;
            }
            cx.push_clip(area);
            for pos in first..last.min(self.order.len()) {
                let id = self.order[pos];
                if self.groups[id] && !self.group_cells {
                    continue;
                }
                let y = v.y + pos as f32 * rh - off.y;
                let at = (pos, id, y);
                self.paint_row_cells(cx, at, (area, columns.clone()), range.as_ref(), &colors);
            }
            cx.pop_clip();
        }
        for pos in first..last.min(self.order.len()) {
            let id = self.order[pos];
            if self.groups[id] {
                let y = v.y + pos as f32 * rh - off.y;
                self.paint_group_buttons(cx, (pos, id, y), &colors);
            }
        }
        if self.frozen_edge() > 0.0 && off.x > 0.0 {
            let edge = v.x + self.frozen_edge();
            let line = cx.color(Role::Separator);
            cx.fill_rect(Rect::new(edge - 0.5, v.y, 1.0, v.height), line);
        }
        if self.trailing_shift() > 0.0 {
            let edge = self.trailing_edge();
            let line = cx.color(Role::Separator);
            cx.fill_rect(Rect::new(edge - 0.5, v.y, 1.0, v.height), line);
        }
        if self.check_width() > 0.0 {
            let ring = cx.color(Role::OnAccent);
            for pos in first..last.min(self.order.len()) {
                let id = self.order[pos];
                if self.groups[id] {
                    continue;
                }
                let b = self.check_box(v.y + pos as f32 * rh - off.y, rh);
                let selected = self.selection.is_selected(id);
                if selected && focused {
                    // The box is the color of the selected row under it.
                    let around = Rect::new(b.x - 1.0, b.y - 1.0, b.width + 2.0, b.height + 2.0);
                    let radius = cx.corner(Corner::Inner, 4.0, b.height) + 1.0;
                    cx.rounded_rect(around, radius, ring, Border::default());
                }
                let state = if selected {
                    CheckState::On
                } else {
                    CheckState::Off
                };
                paint_check_box(cx, b, state, self.press == Press::Check(Some(id)), 1.0);
            }
        }
        if let Some((pos, y)) = pinned {
            cx.pop_clip();
            let id = self.order[pos];
            self.paint_group_row(cx, id, y, &group);
            if self.group_cells {
                for (area, columns) in passes.clone() {
                    if columns.is_empty() || area.width <= 0.0 {
                        continue;
                    }
                    cx.push_clip(area);
                    self.paint_row_cells(cx, (pos, id, y), (area, columns), None, &colors);
                    cx.pop_clip();
                }
            }
            self.paint_group_buttons(cx, (pos, id, y), &colors);
            let line = cx.color(Role::Separator);
            cx.fill_rect(Rect::new(v.x, y + rh - 1.0, v.width, 1.0), line);
        }
        if self.row_numbers {
            let ground = match self.fill {
                Some(Paint::Fixed(_)) => background,
                _ => opaque_on_a_card(cx, background),
            };
            self.paint_numbers(cx, first..last.min(self.order.len()), ground);
        }
        self.cells.end(cx.text_store());
        if let Press::Row {
            dragging: true,
            drop,
            ..
        } = self.press
        {
            let y = v.y + drop as f32 * rh - off.y;
            let accent = cx.color(Role::Accent);
            cx.fill_rect(Rect::new(v.x, y - 1.0, v.width, 2.0), accent);
            cx.rounded_rect(
                Rect::new(v.x + 2.0, y - 3.0, 6.0, 6.0),
                3.0,
                surface,
                Border {
                    width: 1.5,
                    color: accent,
                },
            );
        }
        cx.pop_clip();

        if self.header {
            let i = self.inset();
            let header = Rect::new(i, i, bounds.width - 2.0 * i, TABLE_HEADER - i);
            let header_fill = (self.header_fill).map_or(background, |fill| table_fill(cx, fill));
            cx.fill_rect(header, header_fill);
            let line = cx.color(Role::Separator);
            cx.fill_rect(
                Rect::new(header.x, TABLE_HEADER - 1.0, header.width, 1.0),
                line,
            );
            let muted = cx.color(Role::Muted);
            let pressed_tint = mix(header_fill, ink, PRESSED_TITLE_TINT);
            let pressed_ground = cx.theme().row_grounds(&[header_fill]).under(pressed_tint);
            let pressed_muted = cx.color(cx.theme().muted_on(&pressed_ground));
            let mut title_style = TextStyle::new(12.0).weight(600);
            if let Some(family) = self.header_family_id {
                title_style = title_style.family(family);
            }
            let frozen_area = Rect::new(
                header.x,
                header.y,
                self.frozen_edge().min(header.width),
                header.height,
            );
            let passes = [
                (
                    self.scrolling_area(header.y, header.height),
                    self.columns_at(frozen..trailing),
                ),
                (
                    self.trailing_area(header.y, header.height),
                    self.columns_at(trailing..spans.len()),
                ),
                (frozen_area, self.columns_at(0..frozen)),
            ];
            for (area, columns) in passes {
                if columns.is_empty() || area.width <= 0.0 {
                    continue;
                }
                cx.push_clip(area);
                for c in columns {
                    if self.columns[c].hidden {
                        continue;
                    }
                    let (left, right) = spans[c];
                    let pressed = matches!(
                        self.press,
                        Press::Header(p, _) | Press::MoveColumn { column: p, .. } if p == c
                    );
                    let muted = if pressed { pressed_muted } else { muted };
                    if pressed {
                        cx.fill_rect(
                            Rect::new(left, 1.0, right - left, TABLE_HEADER - 2.0),
                            pressed_tint,
                        );
                    }
                    let title = &self.columns[c].title;
                    let title = if self.header_uppercase {
                        Cow::Owned(title.to_uppercase())
                    } else {
                        Cow::Borrowed(title.as_str())
                    };
                    let size = self.titles[c].shape(cx.text_store(), &title, title_style, None);
                    let rank = self.sort.iter().position(|&(s, _)| s == c);
                    let sorted = rank.map(|r| self.sort[r]);
                    // With several keys, each sorted column says which key it is.
                    let rank_size = match rank.filter(|_| self.sort.len() > 1) {
                        Some(r) => {
                            let style = TextStyle::new(9.0).weight(600);
                            let label = (r + 1).to_string();
                            Some(self.sort_ranks[c].shape(cx.text_store(), &label, style, None))
                        }
                        None => None,
                    };
                    let rank_width = rank_size.map_or(0.0, |s| s.width + 2.0);
                    let arrow = if sorted.is_some() {
                        14.0 + rank_width
                    } else {
                        0.0
                    };
                    let filter = self.filter_room(c);
                    let room = right - left - 2.0 * self.cell_pad - arrow - filter;
                    let x = match self.columns[c].align {
                        ColumnAlign::Leading => left + self.cell_pad,
                        ColumnAlign::Center => left + self.cell_pad + (room - size.width) / 2.0,
                        ColumnAlign::Trailing => {
                            right - self.cell_pad - arrow - filter - size.width
                        }
                    };
                    if let Some(layout) = self.titles[c].layout() {
                        cx.push_clip(Rect::new(
                            left + self.cell_pad,
                            0.0,
                            room.max(0.0),
                            TABLE_HEADER,
                        ));
                        cx.text(
                            Rect::new(
                                x,
                                (TABLE_HEADER - size.height) / 2.0,
                                size.width,
                                size.height,
                            ),
                            layout,
                            if sorted.is_some() { ink } else { muted },
                        );
                        cx.pop_clip();
                    }
                    self.paint_filter_button(cx, c, muted);
                    if let Some((_, ascending)) = sorted {
                        let r = Rect::new(
                            right - self.cell_pad - filter - 8.0,
                            TABLE_HEADER / 2.0 - 2.0,
                            8.0,
                            4.0,
                        );
                        let direction = if ascending {
                            Direction::Up
                        } else {
                            Direction::Down
                        };
                        cx.chevron(r, direction, 1.5, muted);
                        if let (Some(size), Some(layout)) = (rank_size, self.sort_ranks[c].layout())
                        {
                            let at = Rect::new(
                                r.x - 2.0 - size.width,
                                (TABLE_HEADER - size.height) / 2.0,
                                size.width,
                                size.height,
                            );
                            cx.text(at, layout, muted);
                        }
                    }
                    cx.fill_rect(Rect::new(right - 0.5, 6.0, 1.0, TABLE_HEADER - 12.0), line);
                }
                cx.pop_clip();
            }
            if self.row_numbers {
                let width = self.content_inset + self.numbers_width();
                let corner = Rect::new(header.x, 0.0, width, TABLE_HEADER);
                let pressed = self.press == Press::Numbers;
                let muted = if pressed { pressed_muted } else { muted };
                if pressed {
                    cx.fill_rect(
                        Rect::new(corner.x, 1.0, corner.width, TABLE_HEADER - 2.0),
                        pressed_tint,
                    );
                }
                let size = self
                    .number_mark
                    .shape(cx.text_store(), "#", title_style, None);
                if let Some(layout) = self.number_mark.layout() {
                    let x = corner.right() - TABLE_CELL_PADDING - size.width;
                    let y = (TABLE_HEADER - size.height) / 2.0;
                    cx.text(Rect::new(x, y, size.width, size.height), layout, muted);
                }
                cx.fill_rect(
                    Rect::new(corner.right() - 0.5, 6.0, 1.0, TABLE_HEADER - 12.0),
                    line,
                );
            }
            if self.has_header_check() {
                let b = self.check_box(0.0, TABLE_HEADER);
                let pressed = self.press == Press::Check(None);
                paint_check_box(cx, b, self.header_check_state(), pressed, 1.0);
            }
            if let Press::MoveColumn { column, x, drop } = self.press {
                let colors = (mix(header_fill, ink, 0.1), ink, cx.color(Role::Accent));
                self.paint_column_move(cx, (column, x, drop), colors, title_style);
            }
        }
        self.scroller.paint(cx);
        if focused {
            focus_ring(cx, bounds, 0.0);
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        self.sync(cx.size());
        self.pressed_cell.set(None);
        self.menu_key.set(matches!(
            event,
            Event::KeyDown {
                key: Key::ContextMenu | Key::F10,
                ..
            }
        ));
        // The press or drag is over; the scroll bars below end theirs too.
        if matches!(event, Event::CaptureLost)
            && (!matches!(self.press, Press::None) || self.autoscroll.is_some())
        {
            self.press = Press::None;
            self.autoscroll = None;
            cx.request_paint();
        }
        if self.edit_event(cx, event) {
            return;
        }
        if let Event::AnimationFrame { now } = event {
            self.autoscroll_step(cx, *now);
        }
        if self.scroller.event(cx, event) {
            return;
        }
        match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => {
                let p = cx.local(*pos);
                if self.header && p.y < TABLE_HEADER {
                    if self.in_number_column(p.x) {
                        self.press = Press::Numbers;
                        cx.request_paint();
                    } else if self.has_header_check() && self.in_check_column(p.x) {
                        self.press = Press::Check(None);
                        cx.request_paint();
                    } else if let Some(column) = self.resize_edge_at(p) {
                        self.press = Press::Resize {
                            column,
                            x: p.x,
                            width: self.widths[column],
                        };
                    } else if let Some((c, true)) = self.hovered_header(p) {
                        self.press = Press::FilterButton(c);
                        cx.request_paint();
                    } else if let Some(c) = self.column_at(p.x) {
                        self.press = Press::Header(c, p.x);
                        cx.request_paint();
                    }
                    cx.capture_pointer();
                    cx.set_handled();
                    return;
                }
                if self.check_width() > 0.0
                    && self.in_check_column(p.x)
                    && let Some(pos) = self.position_at(p)
                    && !self.is_group_at(pos)
                {
                    self.press = Press::Check(Some(self.order[pos]));
                    cx.capture_pointer();
                    cx.request_paint();
                    cx.set_handled();
                    return;
                }
                if let Some(hit) = self.action_at(p) {
                    self.press = Press::Action {
                        row: hit.row,
                        column: hit.column,
                        index: hit.index,
                    };
                    cx.capture_pointer();
                    cx.request_paint();
                    cx.set_handled();
                    return;
                }
                if let Some(cell) = self.button_at(p) {
                    self.press = Press::Button {
                        row: cell.0,
                        column: cell.1,
                    };
                    cx.capture_pointer();
                    cx.request_paint();
                    cx.set_handled();
                    return;
                }
                if self.cell_mode {
                    self.cell_press(cx, p);
                    cx.set_handled();
                    return;
                }
                let Some(pos) = self.position_at(p) else {
                    // A press below the rows clears the selection.
                    if self.selection.count() > 0 && self.viewport().contains(p) {
                        self.selection.set(None);
                        self.changed(cx);
                    }
                    cx.set_handled();
                    return;
                };
                if self.is_group_at(pos) {
                    // Group rows are headings, not selected; a click is reported.
                    self.press = Press::Group(self.order[pos]);
                    cx.capture_pointer();
                    cx.set_handled();
                    return;
                }
                let id = self.order[pos];
                let now = cx.input_time();
                let double = self
                    .last_click
                    .is_some_and(|(t, last)| last == id && now - t <= DOUBLE_CLICK);
                self.last_click = Some((now, id));
                let modifiers = cx.modifiers();
                // Pressing an already selected row keeps the selection, so the rows
                // can be dragged together; the click lands on release.
                let keep = self.reorderable
                    && self.selection.is_selected(id)
                    && !modifiers.command
                    && !modifiers.shift;
                if !keep && self.selection.click(&self.order, pos, modifiers) {
                    self.drop_group_rows();
                    self.changed(cx);
                }
                if double {
                    cx.emit(RowActivated(id));
                    self.last_click = None;
                }
                if self.reorderable && self.selection.is_selected(id) {
                    self.press = Press::Row {
                        row: id,
                        at: p,
                        click: keep,
                        dragging: false,
                        drop: pos,
                    };
                    cx.capture_pointer();
                }
                cx.set_handled();
            }
            Event::PointerMove { pos } => {
                let p = cx.local(*pos);
                match self.press {
                    Press::Header(column, x)
                        if self.reorderable_columns
                            && (p.x - x).abs() >= DRAG_START
                            && self.movable(column) =>
                    {
                        let left = self.column_span(column).0;
                        self.press = Press::MoveColumn {
                            column,
                            x: p.x,
                            drop: self.column_drop(column, p.x),
                        };
                        self.column_grab = x - left;
                        self.track_autoscroll(cx, p);
                        cx.request_paint();
                        cx.set_handled();
                    }
                    Press::MoveColumn { column, .. } => {
                        self.press = Press::MoveColumn {
                            column,
                            x: p.x,
                            drop: self.column_drop(column, p.x),
                        };
                        self.track_autoscroll(cx, p);
                        cx.request_paint();
                        cx.set_handled();
                    }
                    Press::Resize { column, x, width } => {
                        let col = &mut self.columns[column];
                        let w = (width + p.x - x).max(col.min_width);
                        // A dragged column keeps the width it is dragged to.
                        if w != self.widths[column] || col.flex > 0.0 || col.shrink.is_some() {
                            col.width = w;
                            col.flex = 0.0;
                            col.shrink = None;
                            col.resized = true;
                            self.sync(cx.size());
                            cx.request_paint();
                        }
                        cx.set_handled();
                    }
                    Press::Row {
                        row,
                        at,
                        click,
                        dragging,
                        drop,
                    } => {
                        let moved = (p.y - at.y).abs().max((p.x - at.x).abs()) >= DRAG_START;
                        let next = self.drop_position(p.y);
                        if (moved || dragging) && (!dragging || next != drop) {
                            self.press = Press::Row {
                                row,
                                at,
                                click,
                                dragging: true,
                                drop: next,
                            };
                            cx.request_paint();
                        }
                        self.track_autoscroll(cx, p);
                        cx.set_handled();
                    }
                    Press::Cells => {
                        if let Some((pos, c)) = self.cell_at(p)
                            && !self.is_group_at(pos)
                        {
                            self.focus_cell(cx, pos, c, true);
                        }
                        self.track_autoscroll(cx, p);
                        cx.set_handled();
                    }
                    _ => {}
                }
                self.hover_to(cx, Some(p));
            }
            Event::PointerLeave | Event::HoverChanged(false) => self.hover_to(cx, None),
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } => {
                let p = cx.local(*pos);
                self.autoscroll = None;
                match std::mem::replace(&mut self.press, Press::None) {
                    Press::FilterButton(c) => {
                        cx.request_paint();
                        if self.hovered_header(p) == Some((c, true)) {
                            cx.release_pointer();
                            self.open_filter_panel(cx, c);
                        }
                    }
                    Press::Header(c, _) => {
                        cx.request_paint();
                        let spans = self.column_spans();
                        if p.y < TABLE_HEADER && p.x >= spans[c].0 && p.x < spans[c].1 {
                            self.header_click(cx, c);
                        }
                    }
                    Press::MoveColumn { column, drop, .. } => {
                        cx.request_paint();
                        if let Some(to) = self.drop_target(column, drop) {
                            self.column_moved(cx, column, to);
                        }
                    }
                    Press::Resize { column, .. } => {
                        cx.emit(ColumnResized {
                            column,
                            width: self.widths[column],
                        });
                    }
                    Press::Row {
                        row,
                        click,
                        dragging,
                        ..
                    } => {
                        if dragging {
                            // Where the pointer is now: the rows may have scrolled or
                            // changed since it last moved.
                            self.move_selected(cx, self.drop_position(p.y));
                            cx.request_paint();
                        } else if click
                            && let Some(pos) = self.shown_at(row)
                            && !self.is_group_at(pos)
                        {
                            // A plain click on a selected row selects only it.
                            if self.selection.click(&self.order, pos, cx.modifiers()) {
                                self.changed(cx);
                            }
                        }
                    }
                    Press::Cells => {}
                    Press::Button { row, column } => {
                        cx.request_paint();
                        if self.button_at(p) == Some((row, column)) {
                            cx.emit(CellButtonClicked { row, column });
                        }
                    }
                    Press::Action { row, column, index } => {
                        cx.request_paint();
                        if let Some(hit) = self.action_at(p)
                            && (hit.row, hit.column, hit.index) == (row, column, index)
                        {
                            let action = hit.action.clone();
                            match column {
                                Some(column) => cx.emit(CellActionClicked {
                                    row,
                                    column,
                                    action,
                                }),
                                None => cx.emit(GroupActionClicked { row, action }),
                            }
                        }
                    }
                    Press::Group(row) => {
                        let over = self.position_at(p).map(|pos| self.order[pos]);
                        if over == Some(row) && self.action_at(p).is_none() {
                            cx.emit(GroupRowClicked(row));
                        }
                    }
                    Press::Check(None) => {
                        cx.request_paint();
                        if p.y < TABLE_HEADER && self.in_check_column(p.x) {
                            self.toggle_all(cx);
                        }
                    }
                    Press::Numbers => {
                        cx.request_paint();
                        if p.y < TABLE_HEADER && self.in_number_column(p.x) {
                            self.toggle_everything(cx);
                        }
                    }
                    Press::Check(Some(row)) => {
                        cx.request_paint();
                        if self.in_check_column(p.x)
                            && let Some(pos) = self.position_at(p)
                            && self.order[pos] == row
                        {
                            self.toggle_row(cx, pos);
                        }
                    }
                    Press::None => return,
                }
                cx.release_pointer();
                cx.set_handled();
            }
            Event::ContextPress { pos } if self.cell_menu.is_some() => {
                self.context_press(cx, *pos);
            }
            Event::KeyDown {
                key: Key::Escape, ..
            } if matches!(self.press, Press::MoveColumn { .. }) => {
                // The column stays where it was.
                self.press = Press::None;
                self.autoscroll = None;
                cx.release_pointer();
                cx.request_paint();
                cx.set_handled();
            }
            Event::KeyDown { key, modifiers }
                if cx.is_focused()
                    && self.cell_menu.is_some()
                    && (*key == Key::ContextMenu || (*key == Key::F10 && modifiers.shift)) =>
            {
                self.open_cell_menu(cx);
                cx.set_handled();
            }
            Event::KeyDown { key, modifiers }
                if cx.is_focused()
                    && (self.reorderable_columns || self.value_filters)
                    && (*key == Key::ContextMenu || (*key == Key::F10 && modifiers.shift)) =>
            {
                // Not handled: the tree asks for the header's menu at the table's top
                // left corner, and gets the menu of the focused cell's column. With no
                // cell focused, its filter items name the columns.
                self.header_menu_keys
                    .set(self.value_filters && self.cell_focus.is_none());
                let column = self
                    .cell_focus
                    .map(|(_, c)| c)
                    .or_else(|| self.first_visible());
                if let Some(c) = column
                    && let Some(id) = self.cell_focus.map(|(id, _)| id)
                    && self.reveal_cell(id, c)
                {
                    self.scroller.flash(cx);
                }
                self.header_menu_column.set(column);
            }
            Event::KeyDown { key, modifiers } if cx.is_focused() => {
                let used = if self.cell_mode {
                    self.cell_key(cx, *key, modifiers.shift, modifiers.command)
                } else {
                    self.key(cx, *key, modifiers.shift, modifiers.command)
                };
                if used {
                    cx.set_handled();
                }
            }
            Event::Text(text) if cx.is_focused() && self.cell_mode => {
                // Typing into a focused editable cell replaces its text.
                if let Some((id, c)) = self.cell_focus
                    && !cx.modifiers().command
                    && !text.chars().any(char::is_control)
                    && self.start_edit(id, c)
                {
                    self.edit_event(cx, event);
                    cx.set_handled();
                }
            }
            Event::Text(text) if cx.is_focused() && !self.cell_mode && !cx.modifiers().command => {
                if !text.chars().any(char::is_control) && self.type_select(cx, text) {
                    cx.set_handled();
                }
            }
            Event::ActivateItem(i) if *i >= self.visible_rows().len() => {
                match self.check_items().get(i - self.visible_rows().len()) {
                    Some(None) => self.toggle_all(cx),
                    Some(&Some(pos)) => self.toggle_row(cx, pos),
                    None => {}
                }
            }
            Event::ActivateItem(i) if self.is_group_at(self.visible_rows().start + i) => {
                cx.emit(GroupRowClicked(self.order[self.visible_rows().start + i]));
            }
            Event::ActivateItem(i) if self.cell_mode => {
                let pos = self.visible_rows().start + i;
                let focused = self.cell_focus.map(|(_, c)| c);
                if pos < self.order.len()
                    && !self.is_group_at(pos)
                    && let Some(column) = focused.or_else(|| self.first_visible())
                {
                    self.focus_cell(cx, pos, column, false);
                }
            }
            Event::ActivateItem(i) => {
                let pos = self.visible_rows().start + i;
                if pos < self.order.len() && !self.is_group_at(pos) {
                    self.selection.set(Some(self.order[pos]));
                    self.changed(cx);
                }
            }
            Event::MenuClosed { chosen } if self.menu_cell.get().is_some() => {
                if let (Some((row, column)), Some(index)) = (self.menu_cell.take(), *chosen) {
                    cx.emit(CellMenuChosen { row, column, index });
                }
                cx.set_handled();
                cx.request_paint();
            }
            Event::MenuClosed { chosen } if self.has_header_menu() => {
                let target = self.header_menu_column.take();
                let actions = std::mem::take(&mut *self.header_actions.borrow_mut());
                let action = chosen.and_then(|i| actions.get(i).copied());
                match action {
                    Some(HeaderAction::Move(column, right)) if Some(column) == target => {
                        self.step_column(cx, column, right);
                    }
                    Some(HeaderAction::ToggleVisible(column)) if self.column_chooser => {
                        let visible = self.columns[column].hidden;
                        let cells = (self.cell_focus, self.selected_cells());
                        if self.change_visibility(column, visible) {
                            cx.emit(ColumnVisibilityChanged { column, visible });
                            if (self.cell_focus, self.selected_cells()) != cells {
                                self.cells_changed(cx);
                            }
                            cx.request_paint();
                        }
                    }
                    Some(HeaderAction::FilterValues(column)) => self.open_filter_panel(cx, column),
                    Some(HeaderAction::ClearFilter(column)) => {
                        if self.change_value_filter(column, BTreeSet::new()) {
                            cx.emit(ValueFilterChanged { column });
                            cx.request_paint();
                        }
                    }
                    Some(HeaderAction::ClearFilters) => {
                        let columns: Vec<usize> = self.filter.values.keys().copied().collect();
                        for &column in &columns {
                            self.change_value_filter(column, BTreeSet::new());
                            cx.emit(ValueFilterChanged { column });
                        }
                        cx.request_paint();
                    }
                    _ => {}
                }
                cx.set_handled();
            }
            Event::FromPopover(message) if self.filter_panel.is_some() => {
                let Some(column) = self.filter_panel else {
                    return;
                };
                match message.downcast_ref::<PanelRequest>() {
                    Some(PanelRequest::Apply(hidden)) => {
                        if self.change_value_filter(column, hidden.clone()) {
                            cx.emit(ValueFilterChanged { column });
                        }
                        cx.request_paint();
                    }
                    Some(PanelRequest::Search(query)) => {
                        let (values, complete) =
                            self.collect_values(column, query, VALUE_LIST_LIMIT);
                        cx.notify_popup(PanelValues {
                            query: query.clone(),
                            values,
                            complete,
                        });
                    }
                    None => {}
                }
                cx.set_handled();
            }
            Event::PopoverClosed if self.filter_panel.is_some() => {
                self.filter_panel = None;
                cx.request_paint();
                cx.set_handled();
            }
            _ => {}
        }
    }

    fn focusable(&self) -> bool {
        true
    }

    fn text_input_area(&self) -> Option<Rect> {
        self.editor.input_area()
    }

    fn ime_context(&self, text: &TextStore) -> Option<crate::ImeContext> {
        self.editor.ime_context(text)
    }

    fn accessibility_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Table)
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_row_count(self.order.len());
        node.set_column_count(self.visible_columns().len());
        self.scroller.accessibility(node);
        self.editor.accessibility(node);
        if !self.filter.values.is_empty() {
            let titles: Vec<&str> = (self.filter.values.keys())
                .map(|&c| self.columns[c].title.as_str())
                .collect();
            node.set_description(format!(
                "{} of {} rows, filtered by {}",
                self.matching_row_count(),
                self.total_row_count(),
                titles.join(", ")
            ));
        }
    }

    /// The rows on screen, each labelled with its cells, then their checkboxes
    /// ([`TableView::selection_checkboxes`]).
    fn accessibility_items(&self) -> Vec<accesskit::Node> {
        let v = self.viewport();
        let first_visible_column = self.columns.iter().position(|c| !c.hidden);
        let checks = self.check_items().into_iter().map(|target| {
            let mut node = accesskit::Node::new(accesskit::Role::CheckBox);
            let (state, top, height) = match target {
                None => {
                    node.set_label("Select all rows");
                    (self.header_check_state(), 0.0, TABLE_HEADER)
                }
                Some(pos) => {
                    let id = self.order[pos];
                    node.set_label(match first_visible_column {
                        Some(column) => format!("Select {}", self.accessible_cell_text(id, column)),
                        None => format!("Select row {}", pos + 1),
                    });
                    let state = if self.selection.is_selected(id) {
                        CheckState::On
                    } else {
                        CheckState::Off
                    };
                    let y = v.y + pos as f32 * self.row_height - self.scroller.offset.y;
                    (state, y, self.row_height)
                }
            };
            node.set_toggled(match state {
                CheckState::Off => accesskit::Toggled::False,
                CheckState::On => accesskit::Toggled::True,
                CheckState::Mixed => accesskit::Toggled::Mixed,
            });
            let b = self.check_box(top, height);
            node.set_bounds(accesskit::Rect {
                x0: f64::from(b.x),
                y0: f64::from(b.y),
                x1: f64::from(b.right()),
                y1: f64::from(b.bottom()),
            });
            node.add_action(accesskit::Action::Click);
            node
        });
        self.visible_rows()
            .map(|pos| {
                let id = self.order[pos];
                let mut node = accesskit::Node::new(accesskit::Role::Row);
                if self.groups[id] && !self.group_cells {
                    node.set_label(self.data.cell(id, 0).into_owned());
                } else {
                    let label: Vec<String> = (self.visible_columns().into_iter())
                        .map(|c| self.accessible_cell_text(id, c))
                        .collect();
                    node.set_label(label.join(", "));
                }
                node.set_row_index(pos);
                node.set_selected(self.selection.is_selected(id));
                let y = v.y + pos as f32 * self.row_height - self.scroller.offset.y;
                node.set_bounds(accesskit::Rect {
                    x0: f64::from(v.x),
                    y0: f64::from(y),
                    x1: f64::from(v.right()),
                    y1: f64::from(y + self.row_height),
                });
                node.add_action(accesskit::Action::Click);
                node
            })
            .chain(checks)
            .collect()
    }

    fn removed(&mut self, text: &mut TextStore) {
        self.editor.removed(text);
        self.cells.release(text);
        self.number_mark.release(text);
        for title in self.titles.iter_mut().chain(&mut self.sort_ranks) {
            title.release(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use noa_gpui_scene::{Color, DrawCommand, Point};

    use super::super::tone::drawn::{
        BLENDS, CARD, DrawnText, Stage, TONES, every_theme,
        every_theme_in_its_own_and_a_light_accent, named,
    };
    use super::{
        CellButton, CellLook, TABLE_HEADER, TABLE_ROW, TableColumn, TableData, TableView,
        leading_number,
    };
    use crate::event::PointerButton;
    use crate::theme::{Appearance, Design, Paint, Role, TEXT_CONTRAST, Theme, over};
    use crate::widgets::Tone;
    use crate::{Event, Key, Modifiers};

    struct Names;

    impl TableData for Names {
        fn row_count(&self) -> usize {
            6
        }

        fn cell(&self, row: usize, _column: usize) -> Cow<'_, str> {
            Cow::Owned(format!("Name {row}"))
        }

        fn cell_note(&self, _row: usize, _column: usize) -> Option<Cow<'_, str>> {
            Some(Cow::Borrowed("note"))
        }
    }

    const SELECTED: usize = 2;
    const HOVERED: usize = 4;

    impl Stage {
        fn showing_names(header: Option<Role>) -> Self {
            let mut table = TableView::new(vec![TableColumn::new("Title", 200.0)], Names)
                .height(200.0)
                .row_numbers(true)
                .highlights_hovered_row(true);
            if let Some(fill) = header {
                table = table.header_background(fill);
            }
            let mut this = Self::on(CARD, table);
            this.hover_a_row();
            this.tree
                .update::<TableView, _>(this.widget, |t, cx| t.select_rows(cx, [SELECTED]));
            this
        }

        fn hover_a_row(&mut self) {
            let row = Point::new(150.0, TABLE_HEADER + (HOVERED as f32 + 0.5) * TABLE_ROW);
            self.tree
                .dispatch(Event::PointerMove { pos: row }, &mut self.text);
        }

        fn select_cells_down_to_the_hovered_row(&mut self) {
            (self.tree).update::<TableView, _>(self.widget, |t, cx| t.select_cell(cx, 1, 0));
            self.tree.set_focus(Some(self.widget));
            let shift = Modifiers {
                shift: true,
                ..Default::default()
            };
            for _ in 1..HOVERED {
                let down = Event::KeyDown {
                    key: Key::ArrowDown,
                    modifiers: shift,
                };
                self.tree.dispatch(down, &mut self.text);
            }
            let range = (self.tree.get::<TableView>(self.widget).unwrap()).selected_cells();
            assert_eq!(range.unwrap().rows, 1..HOVERED + 1);
        }
    }

    #[test]
    fn text_and_muted_text_read_on_a_striped_table_in_a_card() {
        let mut failures = Vec::new();
        for header in [None, Some(Role::SurfaceAlt)] {
            let mut card = Stage::showing_names(header);
            for theme in every_theme() {
                card.tree.set_theme(theme);
                for focus in [None, Some(card.widget)] {
                    card.tree.set_focus(focus);
                    card.prepare();
                    let texts = card.texts(over);
                    let has = |wanted: &str| texts.iter().any(|t| t.text == wanted);
                    assert!(has("Title") && has("Name 1") && has("note") && has("3"));
                    failures.extend(card.hard_to_read());
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn text_and_notes_read_in_selected_cells_of_a_striped_table_in_a_card() {
        let columns = vec![TableColumn::new("Title", 200.0)];
        let table = TableView::new(columns, Names)
            .height(200.0)
            .cell_selection(true)
            .highlights_hovered_row(true);
        let mut card = Stage::on(CARD, table);
        card.hover_a_row();
        card.select_cells_down_to_the_hovered_row();
        let mut failures = Vec::new();
        for theme in every_theme_in_its_own_and_a_light_accent() {
            card.tree.set_theme(theme);
            for focus in [None, Some(card.widget)] {
                card.tree.set_focus(focus);
                card.prepare();
                let texts = card.texts(over);
                let notes = texts.iter().filter(|t| t.text == "note").count();
                assert_eq!(notes, Names.row_count());
                failures.extend(card.hard_to_read());
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn the_fill_of_selected_cells_weakens_only_under_an_accent_too_light_to_read_on() {
        let table = TableView::new(vec![TableColumn::new("Title", 200.0)], Names)
            .height(200.0)
            .cell_selection(true);
        let mut card = Stage::on(CARD, table);
        card.select_cells_down_to_the_hovered_row();
        let mut fill_of_a_cell = |theme: Theme| {
            let accent = theme.accent;
            card.tree.set_theme(theme);
            card.prepare();
            (card.tree.display_list().commands().iter()).find_map(|command| match command {
                DrawCommand::Quad { color, .. } if color.with_alpha(1.0) == accent => {
                    Some(color.a).filter(|&a| a < 1.0)
                }
                _ => None,
            })
        };
        for theme in every_theme() {
            let light = theme.clone().with_accent(Color::hex(0xfefe00));
            assert_eq!(
                fill_of_a_cell(theme.clone()),
                Some(0.16),
                "{}",
                named(&theme)
            );
            let weakened = fill_of_a_cell(light).unwrap();
            assert!(
                (0.05..=0.16).contains(&weakened),
                "{}: {weakened}",
                named(&theme)
            );
        }
    }

    struct Looking {
        look: CellLook,
        tone: Tone,
    }

    impl TableData for Looking {
        fn row_count(&self) -> usize {
            Names.row_count()
        }

        fn cell(&self, row: usize, column: usize) -> Cow<'_, str> {
            Names.cell(row, column)
        }

        fn cell_look(&self, _row: usize, _column: usize) -> CellLook {
            self.look
        }

        fn cell_buttons(&self, row: usize, _column: usize) -> Vec<CellButton> {
            vec![
                CellButton::new("open")
                    .label(format!("Name {row}"))
                    .tone(self.tone),
            ]
        }
    }

    #[test]
    fn every_look_of_a_cell_reads_on_every_row_of_a_table_in_a_card() {
        let mut failures = Vec::new();
        for tone in TONES {
            let looks = [
                CellLook::Colored(tone),
                CellLook::OutlinedBadge(tone),
                CellLook::StrongOutlinedBadge(tone),
                CellLook::Button,
                CellLook::Buttons,
            ];
            for (look, cells) in looks.iter().flat_map(|&l| [false, true].map(|c| (l, c))) {
                let columns = vec![TableColumn::new("Title", 200.0)];
                let table = TableView::new(columns, Looking { look, tone })
                    .height(200.0)
                    .cell_selection(cells)
                    .highlights_hovered_row(true);
                let mut card = Stage::on(CARD, table);
                card.hover_a_row();
                if cells {
                    card.select_cells_down_to_the_hovered_row();
                } else {
                    (card.tree).update::<TableView, _>(card.widget, |t, cx| {
                        t.select_rows(cx, [SELECTED]);
                    });
                }
                for theme in every_theme_in_its_own_and_a_light_accent() {
                    card.tree.set_theme(theme);
                    for focus in [None, Some(card.widget)] {
                        card.tree.set_focus(focus);
                        card.prepare();
                        let texts = card.texts(over);
                        let names = texts.iter().filter(|t| t.text.starts_with("Name"));
                        assert_eq!(names.count(), Names.row_count());
                        let unreadable = card.hard_to_read().into_iter();
                        failures.extend(unreadable.map(|t| {
                            let focused = focus.is_some();
                            format!("{look:?} cells {cells} focused {focused}: {t}")
                        }));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn a_button_s_label_reads_while_it_is_pressed() {
        let name = format!("Name {HOVERED}");
        let mut failures = Vec::new();
        for tone in TONES {
            for look in [CellLook::Button, CellLook::Buttons] {
                let columns = vec![TableColumn::new("Title", 200.0)];
                let table = TableView::new(columns, Looking { look, tone }).height(200.0);
                let mut card = Stage::on(CARD, table);
                for theme in every_theme() {
                    card.tree.set_theme(theme.clone());
                    card.prepare();
                    let label = |card: &Stage, blend| -> DrawnText {
                        (card.texts(blend).into_iter())
                            .find(|t| t.text == name)
                            .unwrap()
                    };
                    let resting = label(&card, over);
                    let (pos, button) = (resting.middle(), PointerButton::Primary);
                    (card.tree).dispatch(Event::PointerDown { pos, button }, &mut card.text);
                    card.prepare();
                    assert_ne!(
                        label(&card, over).ground,
                        resting.ground,
                        "{}",
                        named(&theme)
                    );
                    for (blend, over) in BLENDS {
                        let ratio = label(&card, over).contrast();
                        if ratio < TEXT_CONTRAST {
                            let theme = named(&theme);
                            failures.push(format!("{theme} {look:?} in {blend}: {ratio:.2}"));
                        }
                    }
                    (card.tree).dispatch(Event::PointerUp { pos, button }, &mut card.text);
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    fn badge_paints(commands: &[DrawCommand]) -> Vec<(Color, Color, Color)> {
        let framed = commands.iter().enumerate().filter_map(|(i, c)| match c {
            DrawCommand::Quad { color, border, .. } if border.width == 1.0 => {
                Some((i, *color, border.color))
            }
            _ => None,
        });
        framed
            .filter_map(|(i, fill, frame)| {
                let ink = commands[i..].iter().find_map(|c| match c {
                    DrawCommand::Text { color, .. } => Some(*color),
                    _ => None,
                })?;
                Some((fill, frame, ink))
            })
            .collect()
    }

    #[test]
    fn a_badge_keeps_its_colors_when_its_cell_or_row_is_selected() {
        let own = Color::hex(0x00a000);
        for (design, appearance) in (Design::ALL.iter())
            .flat_map(|&d| [Appearance::Light, Appearance::Dark].map(|a| (d, a)))
        {
            for cells in [false, true] {
                for tone in TONES {
                    let look = CellLook::StrongOutlinedBadge(tone);
                    let columns = vec![TableColumn::new("Title", 200.0)];
                    let table = TableView::new(columns, Looking { look, tone })
                        .height(200.0)
                        .bordered(false)
                        .cell_selection(cells);
                    let mut card = Stage::on(CARD, table);
                    let theme = Theme::new(design, appearance).with_status_colors(own, own, own);
                    card.tree.set_theme(theme);
                    card.prepare();
                    let before = badge_paints(card.tree.display_list().commands());
                    assert_eq!(before.len(), Names.row_count());
                    let chosen = !matches!(tone, Tone::Neutral | Tone::Accent);
                    assert!(before.iter().all(|&(fill, frame, ink)| {
                        fill.a > 0.05 && frame == ink && (ink == own) == chosen
                    }));
                    (card.tree).update::<TableView, _>(card.widget, |t, cx| {
                        if cells {
                            t.select_cell(cx, SELECTED, 0);
                        } else {
                            t.select_rows(cx, [SELECTED]);
                        }
                    });
                    card.tree.set_focus(Some(card.widget));
                    card.prepare();
                    let after = badge_paints(card.tree.display_list().commands());
                    assert_eq!(before, after, "{design:?} {appearance:?} {tone:?}");
                }
            }
        }
    }

    #[test]
    fn a_table_keeps_the_theme_s_surface_unless_it_would_lighten_a_dark_card() {
        for design in Design::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let theme = Theme::new(design, appearance);
                let mut card = Stage::showing_names(None);
                card.tree.set_theme(theme.clone());
                card.prepare();
                let bounds = card.tree.window_rect(card.widget).unwrap();
                let fill = (card.tree.display_list().commands().iter())
                    .find_map(|c| match c {
                        DrawCommand::Quad { rect, color, .. } if *rect == bounds => Some(*color),
                        _ => None,
                    })
                    .unwrap();
                let stacks = appearance == Appearance::Dark && theme.surface.a < 1.0;
                assert_eq!(fill != theme.surface, stacks, "{design:?} {appearance:?}");
                assert!(!stacks || fill.a == 1.0, "{design:?} {appearance:?}");
            }
        }
    }

    struct Grouped;

    impl TableData for Grouped {
        fn row_count(&self) -> usize {
            Names.row_count()
        }

        fn is_group_row(&self, row: usize) -> bool {
            row == 0
        }

        fn cell(&self, row: usize, column: usize) -> Cow<'_, str> {
            Names.cell(row, column)
        }

        fn cell_note(&self, _row: usize, _column: usize) -> Option<Cow<'_, str>> {
            Some(Cow::Borrowed("note"))
        }
    }

    #[test]
    fn a_pinned_heading_hides_the_row_under_it_and_looks_as_it_does_in_place() {
        const HEADING: &str = "Name 0";
        const COVERED: &str = "Name 2";
        let grays = [Color::BLACK, Color::WHITE].map(|gray| Paint::Fixed(gray.with_alpha(0.3)));
        let fills = [Paint::Role(Role::Surface)].into_iter().chain(grays);
        for (fill, cells) in fills.flat_map(|fill| [(fill, false), (fill, true)]) {
            let table = TableView::new(vec![TableColumn::new("Title", 200.0)], Grouped)
                .height(TABLE_HEADER + 2.0 * TABLE_ROW)
                .background(fill)
                .group_row_cells(cells);
            let mut card = Stage::on(CARD, table);
            for theme in every_theme_in_its_own_and_a_light_accent() {
                card.tree.set_theme(theme.clone());
                card.tree.set_focus(Some(card.widget));
                let mut look_scrolled_to = |row: usize, pinned: Option<usize>| {
                    (card.tree).update::<TableView, _>(card.widget, |t, cx| {
                        t.select_rows(cx, [2]);
                        t.scroll_to_row(cx, row);
                    });
                    card.prepare();
                    let table = card.tree.get::<TableView>(card.widget).unwrap();
                    assert_eq!(table.floating_group_row(), pinned);
                    BLENDS.map(|(_, over)| {
                        let texts = card.texts(over);
                        let covered = texts.iter().any(|t| t.text == COVERED);
                        assert!(!covered, "{}", named(&theme));
                        let heading = texts.iter().find(|t| t.text == HEADING).unwrap();
                        (heading.rect, heading.ink, heading.ground)
                    })
                };
                let in_place = look_scrolled_to(0, None);
                let pinned = look_scrolled_to(3, Some(0));
                assert_eq!(pinned, in_place, "{} {fill:?} {cells}", named(&theme));
            }
        }
    }

    #[test]
    fn a_fill_of_the_application_s_own_color_is_drawn_as_given() {
        let own = Color::WHITE.with_alpha(0.3);
        let mut card = Stage::showing_names(None);
        card.tree
            .set_theme(Theme::new(Design::LiquidGlass, Appearance::Dark));
        let table = TableView::new(vec![TableColumn::new("Title", 200.0)], Names)
            .background(Paint::Fixed(own));
        let root = card.tree.root().unwrap();
        let table = card.tree.insert(Some(root), table);
        card.prepare();
        let bounds = card.tree.window_rect(table).unwrap();
        assert!(card.tree.display_list().commands().iter().any(
            |c| matches!(c, DrawCommand::Quad { rect, color, .. } if *rect == bounds && *color == own)
        ));
    }

    #[test]
    fn leading_numbers_drop_thousands_separators_and_stop_at_whitespace() {
        let cases = [
            ("12 KB", Some(12.0)),
            ("1,024", Some(1024.0)),
            ("1,024 KB", Some(1024.0)),
            ("  3.5\tGB", Some(3.5)),
            ("-7", Some(-7.0)),
            (",5", Some(5.0)),
            ("1,2,3", Some(123.0)),
            ("12KB", None),
            ("Folder", None),
            ("", None),
            ("   ", None),
            (",", None),
        ];
        for (text, expected) in cases {
            assert_eq!(leading_number(text), expected, "{text:?}");
        }
    }

    /// xorshift64*, for the random cases below: deterministic, no dependency.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) % n as u64) as usize
        }

        fn bits(&mut self) -> u64 {
            (self.below(1 << 32) as u64) << 32 | self.below(1 << 32) as u64
        }

        /// Numbers at the edges of `f64::total_cmp`: NaNs of either sign and other
        /// payloads, both zeros, infinities, subnormals, ties, and any bit pattern.
        fn number(&mut self) -> f64 {
            let edges = [
                f64::NAN,
                -f64::NAN,
                f64::from_bits(0x7ff0_0000_0000_0001),
                f64::from_bits(0xfff8_0000_0000_0042),
                0.0,
                -0.0,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::MIN_POSITIVE,
                5e-324,
                -5e-324,
                f64::MAX,
                f64::MIN,
            ];
            match self.below(3) {
                0 => edges[self.below(edges.len())],
                1 => self.below(5) as f64 - 2.0,
                _ => f64::from_bits(self.bits()),
            }
        }

        /// Texts that share their first 8 bytes or less, with NUL bytes, letters
        /// beyond ASCII, and the empty text.
        fn text(&mut self) -> String {
            let parts = [
                "",
                "a",
                "b",
                "\0",
                "abcdefgh",
                "abcdefg",
                "é",
                "z",
                "\u{10ffff}",
            ];
            (0..self.below(5))
                .map(|_| parts[self.below(parts.len())])
                .collect()
        }
    }

    /// The sort as it was before `sort_runs`: each comparison reads both rows' keys.
    fn sorted_by_comparing_keys(
        all: &[usize],
        groups: &[bool],
        keys: &[(super::SortValues, bool)],
    ) -> Vec<usize> {
        let mut all = all.to_vec();
        for run in all.split_mut(|&id| groups[id]) {
            run.sort_by(|&a, &b| {
                keys.iter()
                    .map(|(values, ascending)| values.compare(a, b, *ascending))
                    .find(|o| o.is_ne())
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        all
    }

    #[test]
    fn sorting_with_prefixes_orders_rows_as_comparing_their_keys_does() {
        use super::{SortValues, sort_runs};
        let mut reached = [0_usize; 2];
        for seed in 1..3001_u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let rows = rng.below(60);
            let groups: Vec<bool> = (0..rows).map(|_| rng.below(10) == 0).collect();
            let mut all: Vec<usize> = (0..rows).collect();
            for i in (1..rows).rev() {
                all.swap(i, rng.below(i + 1));
            }
            let keys: Vec<(SortValues, bool)> = (0..1 + rng.below(3))
                .map(|_| {
                    let values = match rng.below(2) {
                        0 => SortValues::Number((0..rows).map(|_| rng.number()).collect()),
                        _ => SortValues::Text((0..rows).map(|_| rng.text()).collect()),
                    };
                    (values, rng.below(2) == 0)
                })
                .collect();
            let by_number = matches!(keys[0].0, SortValues::Number(_));
            reached[usize::from(keys.len() == 1 && by_number)] += 1;
            let expected = sorted_by_comparing_keys(&all, &groups, &keys);
            sort_runs(&mut all, &groups, &keys);
            assert_eq!(all, expected, "seed {seed}");
        }
        // Both ways of sorting were taken often.
        assert!(reached.iter().all(|&n| n > 500), "{reached:?}");
    }
}
