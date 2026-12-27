//! Filtering a table column by its values: the values a column has, the hidden values
//! kept in the table's view state, and the panel that picks them
//! ([`super::TableView::value_filters`]).

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use noa_gpui_layout::{MeasureInput, Style};
use noa_gpui_scene::{Border, Point, Rect, Size};
use noa_gpui_text::{TextStore, TextStyle};

use super::CachedText;
use super::appear::shadow;
use super::editable::Editable;
use super::rows::{contains_ignoring_case, fold_case};
use super::table::leading_number;
use super::toggles::{CheckState, paint_check_box};
use crate::event::{Event, Key, PointerButton};
use crate::text_edit::TextEditor;
use crate::theme::{Corner, Role};
use crate::widget::{EventCx, MeasureCx, PaintCx, Widget};

/// The most distinct values the panel lists (as spreadsheets do); typing in its search
/// box searches every row again.
pub const VALUE_LIST_LIMIT: usize = 10_000;

/// A distinct text of a column and the number of rows that have it, from
/// [`super::TableView::column_values`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnValue {
    pub text: String,
    pub count: usize,
}

impl ColumnValue {
    /// How the value is shown: an empty (or only blank) cell is "(Blank)".
    pub fn label(&self) -> &str {
        if self.text.trim().is_empty() {
            "(Blank)"
        } else {
            &self.text
        }
    }
}

/// Emitted when the person changes a column's value filter from the table (its header
/// menu or the filter panel), not when the app calls
/// [`super::TableView::set_hidden_values`]. Read the filter with
/// [`super::TableView::hidden_values`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueFilterChanged {
    pub column: usize,
}

/// Counts the distinct texts of `cells` (with `query`, only those containing it in any
/// letter case), up to `limit` of them; also says whether every value was listed.
pub(crate) fn count_values<'a>(
    cells: impl Iterator<Item = std::borrow::Cow<'a, str>>,
    query: &str,
    limit: usize,
) -> (Vec<ColumnValue>, bool) {
    let word = fold_case(query);
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut complete = true;
    for text in cells {
        if let Some(n) = counts.get_mut(text.as_ref()) {
            *n += 1;
            continue;
        }
        if !word.is_empty() && !contains_ignoring_case(&text, &word) {
            continue;
        }
        if counts.len() >= limit {
            complete = false;
            continue;
        }
        counts.insert(text.into_owned(), 1);
    }
    let values = counts
        .into_iter()
        .map(|(text, count)| ColumnValue { text, count })
        .collect();
    (values, complete)
}

/// Blanks last; numbers by value when `numeric` (those without one after them), the
/// rest in letter order ignoring case.
pub(crate) fn sort_values(values: &mut [ColumnValue], numeric: bool) {
    let blank = |v: &ColumnValue| v.text.trim().is_empty();
    let number = |v: &ColumnValue| leading_number(&v.text).filter(|n| !n.is_nan());
    values.sort_by(|a, b| {
        blank(a)
            .cmp(&blank(b))
            .then_with(|| {
                if numeric {
                    match (number(a), number(b)) {
                        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                        (Some(_), None) => Ordering::Less,
                        (None, Some(_)) => Ordering::Greater,
                        (None, None) => Ordering::Equal,
                    }
                } else {
                    Ordering::Equal
                }
            })
            .then_with(|| a.text.to_lowercase().cmp(&b.text.to_lowercase()))
            .then_with(|| a.text.cmp(&b.text))
    });
}

/// A value list as written to a saved view state: comma-separated, each value with
/// `%`, the separators of the state and white space written as `%XX`.
pub(crate) fn encode_values<'a>(values: impl IntoIterator<Item = &'a String>) -> String {
    let mut out = String::new();
    for (i, value) in values.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        for c in value.chars() {
            if matches!(c, '%' | ',' | ';' | ':' | '=' | '\\')
                || c.is_whitespace()
                || c.is_control()
            {
                let mut bytes = [0; 4];
                for b in c.encode_utf8(&mut bytes).bytes() {
                    out.push_str(&format!("%{b:02X}"));
                }
            } else {
                out.push(c);
            }
        }
    }
    out
}

/// The values of [`encode_values`]; `None` when one does not read.
pub(crate) fn decode_values(text: &str) -> Option<BTreeSet<String>> {
    let mut values = BTreeSet::new();
    for part in text.split(',') {
        let mut bytes = Vec::with_capacity(part.len());
        let mut rest = part.as_bytes();
        while let Some((&b, tail)) = rest.split_first() {
            if b == b'%' {
                let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
                bytes.push(u8::from_str_radix(hex, 16).ok()?);
                rest = &tail[2..];
            } else {
                bytes.push(b);
                rest = tail;
            }
        }
        values.insert(String::from_utf8(bytes).ok()?);
    }
    Some(values)
}

/// What the panel asks of the table that opened it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PanelRequest {
    /// Hide these values of the column (none: show every value).
    Apply(BTreeSet<String>),
    /// List the values containing this text again (the list was cut at the limit).
    Search(String),
}

/// The values the table sends the panel after a [`PanelRequest::Search`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelValues {
    /// The search they were listed for: an answer to an older search is passed over.
    pub query: String,
    pub values: Vec<ColumnValue>,
    pub complete: bool,
}

const WIDTH: f32 = 268.0;
const PAD: f32 = 10.0;
const ROW: f32 = 24.0;
const ROWS: usize = 8;
const SEARCH_TOP: f32 = 34.0;
const SEARCH_HEIGHT: f32 = 26.0;
const LIST_TOP: f32 = SEARCH_TOP + SEARCH_HEIGHT + 8.0;
const LIST_HEIGHT: f32 = ROWS as f32 * ROW + 2.0;
const NOTE_TOP: f32 = LIST_TOP + LIST_HEIGHT + 4.0;
const BUTTONS_TOP: f32 = NOTE_TOP + 22.0;
const BUTTON_HEIGHT: f32 = 26.0;
const HEIGHT: f32 = BUTTONS_TOP + BUTTON_HEIGHT + PAD;
const CHECK: f32 = 14.0;

/// Where the panel's keyboard focus is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Search,
    List,
    Clear,
    Cancel,
    Ok,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Clear,
    Cancel,
    Ok,
}

/// The panel opened under a column's header: a search box, the column's values with
/// their counts and check boxes, and Clear Filter / Cancel / OK.
#[derive(Debug)]
pub(crate) struct ValueFilterPanel {
    title: String,
    values: Vec<ColumnValue>,
    /// Every distinct value of the rows containing `listed_for` is in `values`.
    complete: bool,
    /// The search the table listed `values` for.
    listed_for: String,
    numeric: bool,
    /// The values unchecked: kept whatever the list shows, so a search forgets nothing.
    hidden: BTreeSet<String>,
    /// The column had a filter when the panel opened.
    filtered: bool,
    search: Editable,
    /// The search the list was made for.
    query: String,
    /// Indices into `values` of those listed for `query`.
    shown: Vec<usize>,
    /// The list's row with the keyboard: 0 is "Select All", `1 + i` is `shown[i]`.
    highlight: usize,
    /// The first list row in view.
    first: usize,
    part: Part,
    pressed: Option<Button>,
    texts: Vec<CachedText>,
    counts: Vec<CachedText>,
    labels: [CachedText; 6],
}

impl ValueFilterPanel {
    pub fn new(
        title: &str,
        values: Vec<ColumnValue>,
        complete: bool,
        numeric: bool,
        hidden: BTreeSet<String>,
    ) -> Self {
        let mut panel = Self {
            title: format!("Filter \u{201c}{title}\u{201d}"),
            values: Vec::new(),
            complete,
            listed_for: String::new(),
            numeric,
            filtered: !hidden.is_empty(),
            hidden,
            search: Editable::new(
                TextEditor::single_line(),
                "Search values".to_owned(),
                TextStyle::new(13.0),
            ),
            query: String::new(),
            shown: Vec::new(),
            highlight: 0,
            first: 0,
            part: Part::Search,
            pressed: None,
            texts: Vec::new(),
            counts: Vec::new(),
            labels: Default::default(),
        };
        panel.set_values(values, complete);
        panel
    }

    fn set_values(&mut self, mut values: Vec<ColumnValue>, complete: bool) {
        sort_values(&mut values, self.numeric);
        self.values = values;
        self.complete = complete;
        self.relist();
    }

    /// List the values containing the search text.
    fn relist(&mut self) {
        let query = self.search.editor.text().trim().to_owned();
        let word = fold_case(&query);
        self.shown = (0..self.values.len())
            .filter(|&i| {
                let value = &self.values[i];
                word.is_empty()
                    || contains_ignoring_case(&value.text, &word)
                    || contains_ignoring_case(value.label(), &word)
            })
            .collect();
        self.query = query;
        self.highlight = self.highlight.min(self.shown.len());
        self.first = self.first.min(self.max_first());
    }

    fn rows(&self) -> usize {
        if self.shown.is_empty() {
            0
        } else {
            self.shown.len() + 1
        }
    }

    fn max_first(&self) -> usize {
        self.rows().saturating_sub(ROWS)
    }

    fn reveal(&mut self) {
        if self.highlight < self.first {
            self.first = self.highlight;
        } else if self.highlight >= self.first + ROWS {
            self.first = self.highlight + 1 - ROWS;
        }
        self.first = self.first.min(self.max_first());
    }

    fn is_checked(&self, value: usize) -> bool {
        !self.hidden.contains(&self.values[value].text)
    }

    fn all_state(&self) -> CheckState {
        let checked = self.shown.iter().filter(|&&i| self.is_checked(i)).count();
        if checked == self.shown.len() {
            CheckState::On
        } else if checked == 0 {
            CheckState::Off
        } else {
            CheckState::Mixed
        }
    }

    /// Check or uncheck list row `row` (0: every value listed).
    fn toggle(&mut self, row: usize) {
        if row == 0 {
            let hide = self.all_state() == CheckState::On;
            for &i in &self.shown {
                let text = &self.values[i].text;
                if hide {
                    self.hidden.insert(text.clone());
                } else {
                    self.hidden.remove(text);
                }
            }
        } else if let Some(&i) = self.shown.get(row - 1) {
            let text = self.values[i].text.clone();
            if !self.hidden.remove(&text) {
                self.hidden.insert(text);
            }
        }
    }

    /// OK would leave no row: every value of the column (a complete list, not one
    /// made for a search) is unchecked.
    fn ok_enabled(&self) -> bool {
        !(self.complete
            && self.listed_for.is_empty()
            && !self.values.is_empty()
            && self.values.iter().all(|v| self.hidden.contains(&v.text)))
    }

    fn clear_enabled(&self) -> bool {
        self.filtered || !self.hidden.is_empty()
    }

    fn enabled(&self, button: Button) -> bool {
        match button {
            Button::Clear => self.clear_enabled(),
            Button::Cancel => true,
            Button::Ok => self.ok_enabled(),
        }
    }

    fn parts(&self) -> Vec<Part> {
        let mut parts = vec![Part::Search];
        if self.rows() > 0 {
            parts.push(Part::List);
        }
        if self.clear_enabled() {
            parts.push(Part::Clear);
        }
        parts.push(Part::Cancel);
        if self.ok_enabled() {
            parts.push(Part::Ok);
        }
        parts
    }

    fn step_part(&mut self, back: bool) {
        let parts = self.parts();
        let at = parts.iter().position(|&p| p == self.part).unwrap_or(0);
        let n = parts.len();
        self.part = parts[if back { (at + n - 1) % n } else { (at + 1) % n }];
    }

    fn search_rect(&self) -> Rect {
        Rect::new(PAD, SEARCH_TOP, WIDTH - 2.0 * PAD, SEARCH_HEIGHT)
    }

    fn search_origin(&self) -> Point {
        let r = self.search_rect();
        Point::new(
            r.x + 8.0,
            r.y + (SEARCH_HEIGHT - self.search.style.line_height) / 2.0,
        )
    }

    fn list_rect(&self) -> Rect {
        Rect::new(PAD, LIST_TOP, WIDTH - 2.0 * PAD, LIST_HEIGHT)
    }

    fn row_rect(&self, row: usize) -> Rect {
        let list = self.list_rect();
        let y = list.y + 1.0 + (row - self.first) as f32 * ROW;
        Rect::new(list.x + 1.0, y, list.width - 2.0, ROW)
    }

    fn row_at(&self, p: Point) -> Option<usize> {
        let list = self.list_rect();
        if !list.contains(p) {
            return None;
        }
        let row = self.first + ((p.y - list.y - 1.0) / ROW).floor().max(0.0) as usize;
        (row < self.rows() && row < self.first + ROWS).then_some(row)
    }

    fn button_rect(&self, button: Button) -> Rect {
        let w = 72.0;
        match button {
            Button::Clear => Rect::new(PAD, BUTTONS_TOP, 86.0, BUTTON_HEIGHT),
            Button::Cancel => Rect::new(WIDTH - PAD - 2.0 * w - 8.0, BUTTONS_TOP, w, BUTTON_HEIGHT),
            Button::Ok => Rect::new(WIDTH - PAD - w, BUTTONS_TOP, w, BUTTON_HEIGHT),
        }
    }

    fn button_at(&self, p: Point) -> Option<Button> {
        [Button::Clear, Button::Cancel, Button::Ok]
            .into_iter()
            .find(|&b| self.button_rect(b).contains(p))
    }

    fn press(&mut self, cx: &mut EventCx, button: Button) {
        if !self.enabled(button) {
            return;
        }
        match button {
            Button::Clear => cx.notify_owner(PanelRequest::Apply(BTreeSet::new())),
            Button::Cancel => {}
            Button::Ok => cx.notify_owner(PanelRequest::Apply(self.hidden.clone())),
        }
        cx.close_overlay();
    }

    /// The search text changed: list again, and ask the table for the values that
    /// contain it unless the list it gave already has every one of them.
    fn searched(&mut self, cx: &mut EventCx) {
        let query = self.search.editor.text().trim().to_owned();
        if query == self.query {
            return;
        }
        let narrower = fold_case(&query).contains(&fold_case(&self.listed_for));
        self.highlight = 0;
        self.first = 0;
        self.relist();
        if !(self.complete && narrower) {
            cx.notify_owner(PanelRequest::Search(query));
        }
    }

    fn note(&self) -> String {
        if self.values.is_empty() {
            return "No values".to_owned();
        }
        if !self.complete {
            return format!(
                "First {} values \u{00b7} type to search for more",
                group_digits(self.values.len())
            );
        }
        if self.shown.is_empty() {
            return "No values match".to_owned();
        }
        let hidden = self
            .values
            .iter()
            .filter(|v| self.hidden.contains(&v.text))
            .count();
        let n = self.values.len();
        let values = if n == 1 { "value" } else { "values" };
        if hidden == 0 {
            format!("{} {values}", group_digits(n))
        } else {
            format!(
                "{} of {} {values} hidden",
                group_digits(hidden),
                group_digits(n)
            )
        }
    }

    fn paint_button(&mut self, cx: &mut PaintCx, button: Button, label: usize, text: &str) {
        let rect = self.button_rect(button);
        let enabled = self.enabled(button);
        let default = button == Button::Ok;
        let (mut fill, ink, border) = if default {
            (cx.color(Role::Accent), cx.color(Role::OnAccent), None)
        } else {
            (
                cx.color(Role::SurfaceAlt),
                cx.color(Role::Text),
                Some(cx.color(Role::Outline)),
            )
        };
        if self.pressed == Some(button) {
            fill = super::pressed_tint(cx, fill);
        }
        let radius = cx.corner(Corner::Control, 6.0, rect.height);
        let border = border.map_or(Border::default(), |color| Border { width: 1.0, color });
        let alpha = if enabled { 1.0 } else { 0.45 };
        cx.bezel(rect, radius, fill.with_alpha(fill.a * alpha), border);
        let size = self.labels[label].shape(
            cx.text_store(),
            text,
            TextStyle::new(13.0).weight(if default { 600 } else { 400 }),
            None,
        );
        if let Some(layout) = self.labels[label].layout() {
            let at = Rect::new(
                rect.x + (rect.width - size.width) / 2.0,
                rect.y + (rect.height - size.height) / 2.0,
                size.width,
                size.height,
            );
            cx.text(at, layout, ink.with_alpha(ink.a * alpha));
        }
        let part = match button {
            Button::Clear => Part::Clear,
            Button::Cancel => Part::Cancel,
            Button::Ok => Part::Ok,
        };
        if cx.is_focused() && self.part == part {
            super::focus_ring(cx, rect, radius);
        }
    }
}

impl Widget for ValueFilterPanel {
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
        self.search.shape(cx.text, None);
        Size::new(WIDTH, HEIGHT)
    }

    fn focusable(&self) -> bool {
        true
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let radius = cx.corner(Corner::Container, 10.0, bounds.height);
        shadow(cx, bounds, radius);
        let fill = cx.color(Role::Surface);
        let outline = cx.color(Role::Outline);
        cx.floating_surface(
            bounds,
            radius,
            fill,
            Border {
                width: 1.0,
                color: outline,
            },
        );
        let ink = cx.color(Role::Text);
        let muted = cx.color(Role::Muted);
        let focused = cx.is_focused();

        let title = self.title.clone();
        let size = self.labels[0].shape(
            cx.text_store(),
            &title,
            TextStyle::new(13.0).weight(600),
            None,
        );
        if let Some(layout) = self.labels[0].layout() {
            cx.push_clip(Rect::new(PAD, 0.0, WIDTH - 2.0 * PAD, SEARCH_TOP));
            cx.text(Rect::new(PAD, 11.0, size.width, size.height), layout, ink);
            cx.pop_clip();
        }

        // The search box.
        let search = self.search_rect();
        let field_radius = cx.corner(Corner::Control, 6.0, search.height);
        let field_fill = cx.color(Role::Background);
        cx.bezel(
            search,
            field_radius,
            field_fill,
            Border {
                width: 1.0,
                color: outline,
            },
        );
        cx.push_clip(Rect::new(
            search.x + 6.0,
            search.y,
            search.width - 12.0,
            search.height,
        ));
        self.search.paint(
            cx,
            self.search_origin(),
            focused && self.part == Part::Search,
        );
        cx.pop_clip();
        if focused && self.part == Part::Search {
            super::focus_ring(cx, search, field_radius);
        }

        // The list.
        let list = self.list_rect();
        let list_radius = cx.corner(Corner::Inner, 6.0, list.height);
        cx.rounded_rect(
            list,
            list_radius,
            field_fill,
            Border {
                width: 1.0,
                color: outline,
            },
        );
        cx.push_clip(list);
        let rows = self.rows();
        let accent = cx.color(Role::Accent);
        let shown_rows: Vec<usize> = (self.first..rows).take(ROWS).collect();
        while self.texts.len() < shown_rows.len() {
            self.texts.push(CachedText::default());
            self.counts.push(CachedText::default());
        }
        let count_style = TextStyle::new(12.0);
        for (slot, &row) in shown_rows.iter().enumerate() {
            let rect = self.row_rect(row);
            if row == self.highlight && self.part == Part::List && focused {
                let r = cx.corner(Corner::Inner, 4.0, ROW);
                cx.rounded_rect(
                    Rect::new(
                        rect.x + 2.0,
                        rect.y + 1.0,
                        rect.width - 4.0,
                        rect.height - 2.0,
                    ),
                    r,
                    accent.with_alpha(0.16),
                    Border::default(),
                );
            }
            let (state, label, count) = if row == 0 {
                (self.all_state(), "(Select All)".to_owned(), None)
            } else {
                let i = self.shown[row - 1];
                let state = if self.is_checked(i) {
                    CheckState::On
                } else {
                    CheckState::Off
                };
                let value = &self.values[i];
                (
                    state,
                    value.label().to_owned(),
                    Some(group_digits(value.count)),
                )
            };
            let b = Rect::new(rect.x + 8.0, rect.y + (ROW - CHECK) / 2.0, CHECK, CHECK);
            paint_check_box(cx, b, state, false, 1.0);
            let count_width = match &count {
                Some(count) => {
                    let size = self.counts[slot].shape(cx.text_store(), count, count_style, None);
                    if let Some(layout) = self.counts[slot].layout() {
                        let at = Rect::new(
                            rect.right() - 8.0 - size.width,
                            rect.y + (ROW - size.height) / 2.0,
                            size.width,
                            size.height,
                        );
                        cx.text(at, layout, muted);
                    }
                    size.width + 12.0
                }
                None => 0.0,
            };
            let x = b.right() + 8.0;
            let style = TextStyle::new(13.0).weight(if row == 0 { 600 } else { 400 });
            let size = self.texts[slot].shape(cx.text_store(), &label, style, None);
            if let Some(layout) = self.texts[slot].layout() {
                let room = (rect.right() - 8.0 - count_width - x).max(0.0);
                cx.push_clip(Rect::new(x, rect.y, room, ROW));
                let blank = row > 0 && self.values[self.shown[row - 1]].text.trim().is_empty();
                cx.text(
                    Rect::new(
                        x,
                        rect.y + (ROW - size.height) / 2.0,
                        size.width,
                        size.height,
                    ),
                    layout,
                    if blank { muted } else { ink },
                );
                cx.pop_clip();
            }
        }
        if rows > ROWS {
            // Where the rows in view are among all of them.
            let track = Rect::new(list.x, list.y + 3.0, list.width, list.height - 6.0);
            let height = (track.height * ROWS as f32 / rows as f32).max(16.0);
            let top =
                track.y + (track.height - height) * self.first as f32 / self.max_first() as f32;
            let bar = Rect::new(list.right() - 6.0, top, 3.0, height);
            cx.rounded_rect(bar, 1.5, muted.with_alpha(0.5), Border::default());
        }
        cx.pop_clip();
        if focused && self.part == Part::List {
            super::focus_ring(cx, list, list_radius);
        }

        let note = self.note();
        let size = self.labels[1].shape(cx.text_store(), &note, TextStyle::new(12.0), None);
        if let Some(layout) = self.labels[1].layout() {
            cx.push_clip(Rect::new(PAD, NOTE_TOP, WIDTH - 2.0 * PAD, 20.0));
            cx.text(
                Rect::new(PAD + 2.0, NOTE_TOP + 2.0, size.width, size.height),
                layout,
                muted,
            );
            cx.pop_clip();
        }

        self.paint_button(cx, Button::Clear, 2, "Clear Filter");
        self.paint_button(cx, Button::Cancel, 3, "Cancel");
        self.paint_button(cx, Button::Ok, 4, "OK");
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        match event {
            Event::FromOwner(message) => {
                if let Some(answer) = message.downcast_ref::<PanelValues>()
                    && answer.query == self.query
                {
                    self.listed_for.clone_from(&answer.query);
                    self.set_values(answer.values.clone(), answer.complete);
                    cx.request_paint();
                }
            }
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => {
                let p = cx.local(*pos);
                if self.search_rect().contains(p) {
                    self.part = Part::Search;
                    let origin = self.search_origin();
                    self.search.event(cx, event, origin);
                } else if let Some(row) = self.row_at(p) {
                    self.part = Part::List;
                    self.highlight = row;
                    self.toggle(row);
                } else if let Some(button) = self.button_at(p)
                    && self.enabled(button)
                {
                    self.pressed = Some(button);
                }
                cx.request_paint();
                cx.set_handled();
            }
            Event::PointerUp { pos, button } if self.pressed.is_some() => {
                let pressed = self.pressed.take();
                let p = cx.local(*pos);
                if let Some(pressed) = pressed
                    && *button == PointerButton::Primary
                    && self.button_at(p) == Some(pressed)
                {
                    self.press(cx, pressed);
                }
                cx.request_paint();
                cx.set_handled();
            }
            Event::PointerMove { .. } | Event::PointerUp { .. } | Event::FocusChanged(false) => {
                let origin = self.search_origin();
                self.search.event(cx, event, origin);
            }
            Event::CaptureLost => {
                // The search box's drag ends as when focus goes.
                let origin = self.search_origin();
                self.search.event(cx, &Event::FocusChanged(false), origin);
                self.pressed = None;
                cx.request_paint();
            }
            Event::Wheel { delta, .. } => {
                let steps = (delta.y.abs() / ROW).round().max(1.0) as usize;
                self.first = if delta.y > 0.0 {
                    self.first.saturating_sub(steps)
                } else if delta.y < 0.0 {
                    (self.first + steps).min(self.max_first())
                } else {
                    self.first
                };
                cx.request_paint();
                cx.set_handled();
            }
            Event::KeyDown { key, modifiers } => {
                let used = match (key, self.part) {
                    (Key::Tab, _) => {
                        self.step_part(modifiers.shift);
                        true
                    }
                    (Key::Enter, Part::Clear) | (Key::Space, Part::Clear) => {
                        self.press(cx, Button::Clear);
                        true
                    }
                    (Key::Enter, Part::Cancel) | (Key::Space, Part::Cancel) => {
                        self.press(cx, Button::Cancel);
                        true
                    }
                    (Key::Enter, _) if self.search.composition().is_empty() => {
                        self.press(cx, Button::Ok);
                        true
                    }
                    (Key::Space, Part::Ok) => {
                        self.press(cx, Button::Ok);
                        true
                    }
                    (Key::ArrowDown, Part::Search) if self.rows() > 0 => {
                        self.part = Part::List;
                        self.highlight = 0;
                        self.reveal();
                        true
                    }
                    (Key::Space, Part::List) => {
                        self.toggle(self.highlight);
                        true
                    }
                    (Key::ArrowDown | Key::ArrowUp | Key::Home | Key::End, Part::List)
                    | (Key::PageDown | Key::PageUp, Part::List) => {
                        let last = self.rows().saturating_sub(1);
                        self.highlight = match key {
                            Key::ArrowDown => (self.highlight + 1).min(last),
                            Key::ArrowUp => self.highlight.saturating_sub(1),
                            Key::Home => 0,
                            Key::End => last,
                            Key::PageDown => (self.highlight + ROWS - 1).min(last),
                            _ => self.highlight.saturating_sub(ROWS - 1),
                        };
                        self.reveal();
                        true
                    }
                    (Key::Escape, _) => false,
                    (Key::Backspace | Key::Delete, Part::List) => {
                        // Erasing goes on with the search, as typing does.
                        self.part = Part::Search;
                        let origin = self.search_origin();
                        self.search.event(cx, event, origin);
                        self.searched(cx);
                        true
                    }
                    (_, Part::Search) => {
                        // The search box takes the rest (editing keys; Escape and
                        // shortcuts it does not use go on to the overlay).
                        let origin = self.search_origin();
                        self.search.event(cx, event, origin);
                        self.searched(cx);
                        cx.request_paint();
                        false
                    }
                    _ => false,
                };
                if used {
                    cx.request_paint();
                    cx.set_handled();
                }
            }
            Event::Text(text) => {
                // Typing anywhere in the panel searches.
                if self.part != Part::Search && !text.chars().any(char::is_control) {
                    self.part = Part::Search;
                }
                if self.part == Part::Search {
                    let origin = self.search_origin();
                    self.search.event(cx, event, origin);
                    self.searched(cx);
                    cx.request_paint();
                }
            }
            Event::Composition { .. } | Event::ImeSelect(_) => {
                self.part = Part::Search;
                let origin = self.search_origin();
                self.search.event(cx, event, origin);
                self.searched(cx);
                cx.request_paint();
            }
            Event::ActivateItem(i) => {
                // In the order of `accessibility_items`.
                let rows: Vec<usize> = (self.first..self.rows()).take(ROWS).collect();
                match i.checked_sub(1) {
                    None => self.part = Part::Search,
                    Some(r) if r < rows.len() => {
                        self.part = Part::List;
                        self.highlight = rows[r];
                        self.toggle(rows[r]);
                    }
                    Some(r) => match r - rows.len() {
                        0 => self.press(cx, Button::Clear),
                        1 => self.press(cx, Button::Cancel),
                        2 => self.press(cx, Button::Ok),
                        _ => {}
                    },
                }
                cx.request_paint();
            }
            _ => {}
        }
    }

    fn text_input_area(&self) -> Option<Rect> {
        (self.part == Part::Search).then(|| self.search.input_area(self.search_origin()))
    }

    fn ime_context(&self, text: &TextStore) -> Option<crate::ImeContext> {
        (self.part == Part::Search)
            .then(|| self.search.ime_context(text, self.search_origin()))
            .flatten()
    }

    fn cursor(&self, local: Point, _size: Size) -> Option<crate::event::Cursor> {
        self.search_rect()
            .contains(local)
            .then_some(crate::event::Cursor::Text)
    }

    fn accessibility_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Dialog)
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.title.clone());
        node.set_description(self.note());
    }

    fn accessibility_items(&self) -> Vec<accesskit::Node> {
        let bounds = |r: Rect| accesskit::Rect {
            x0: f64::from(r.x),
            y0: f64::from(r.y),
            x1: f64::from(r.right()),
            y1: f64::from(r.bottom()),
        };
        let mut items = Vec::new();
        let mut search = accesskit::Node::new(accesskit::Role::SearchInput);
        search.set_label("Search values");
        self.search.accessibility(&mut search);
        search.set_bounds(bounds(self.search_rect()));
        search.add_action(accesskit::Action::Focus);
        items.push(search);
        for row in (self.first..self.rows()).take(ROWS) {
            let mut node = accesskit::Node::new(accesskit::Role::CheckBox);
            let state = if row == 0 {
                node.set_label("Select All");
                self.all_state()
            } else {
                let value = &self.values[self.shown[row - 1]];
                let rows = if value.count == 1 { "row" } else { "rows" };
                node.set_label(format!(
                    "{}, {} {rows}",
                    value.label(),
                    group_digits(value.count)
                ));
                if self.is_checked(self.shown[row - 1]) {
                    CheckState::On
                } else {
                    CheckState::Off
                }
            };
            node.set_toggled(match state {
                CheckState::Off => accesskit::Toggled::False,
                CheckState::On => accesskit::Toggled::True,
                CheckState::Mixed => accesskit::Toggled::Mixed,
            });
            node.set_selected(row == self.highlight && self.part == Part::List);
            node.set_bounds(bounds(self.row_rect(row)));
            node.add_action(accesskit::Action::Click);
            items.push(node);
        }
        for (button, label) in [
            (Button::Clear, "Clear Filter"),
            (Button::Cancel, "Cancel"),
            (Button::Ok, "OK"),
        ] {
            let mut node = accesskit::Node::new(accesskit::Role::Button);
            node.set_label(label);
            if self.enabled(button) {
                node.add_action(accesskit::Action::Click);
            } else {
                node.set_disabled();
            }
            node.set_bounds(bounds(self.button_rect(button)));
            items.push(node);
        }
        items
    }

    fn removed(&mut self, text: &mut TextStore) {
        self.search.removed(text);
        for cached in self
            .texts
            .iter_mut()
            .chain(&mut self.counts)
            .chain(&mut self.labels)
        {
            cached.release(text);
        }
    }
}

/// `12345` as "12,345".
fn group_digits(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    fn texts(values: &[ColumnValue]) -> Vec<&str> {
        values.iter().map(|v| v.text.as_str()).collect()
    }

    #[test]
    fn values_are_counted_once_each_and_cut_at_the_limit() {
        let cells = ["b", "a", "b", "c", "a", "b"].map(Cow::Borrowed);
        let (mut values, complete) = count_values(cells.clone().into_iter(), "", 10);
        sort_values(&mut values, false);
        assert!(complete);
        assert_eq!(
            values
                .iter()
                .map(|v| (v.text.as_str(), v.count))
                .collect::<Vec<_>>(),
            [("a", 2), ("b", 3), ("c", 1)]
        );
        // Past the limit, values already listed are still counted.
        let (mut values, complete) = count_values(cells.clone().into_iter(), "", 2);
        sort_values(&mut values, false);
        assert!(!complete);
        assert_eq!(
            values
                .iter()
                .map(|v| (v.text.as_str(), v.count))
                .collect::<Vec<_>>(),
            [("a", 2), ("b", 3)]
        );
        // A search counts only the values containing it, in any letter case.
        let (values, complete) = count_values(cells.into_iter(), "B", 1);
        assert!(complete, "only b matches, and it fits");
        assert_eq!(texts(&values), ["b"]);
    }

    #[test]
    fn numbers_sort_by_value_and_blanks_go_last() {
        let value = |t: &str| ColumnValue {
            text: t.into(),
            count: 1,
        };
        let mut values = vec![
            value("10 KB"),
            value(""),
            value("n/a"),
            value("9 KB"),
            value("1,024"),
        ];
        sort_values(&mut values, true);
        assert_eq!(texts(&values), ["9 KB", "10 KB", "1,024", "n/a", ""]);
        sort_values(&mut values, false);
        assert_eq!(texts(&values), ["1,024", "10 KB", "9 KB", "n/a", ""]);
        let mut letters = vec![value("beta"), value("Alpha"), value("alpha"), value(" ")];
        sort_values(&mut letters, false);
        assert_eq!(texts(&letters), ["Alpha", "alpha", "beta", " "]);
        assert_eq!(letters[3].label(), "(Blank)");
    }

    #[test]
    fn hidden_values_survive_the_view_state_text() {
        let values: BTreeSet<String> = [
            "",
            " lead",
            "a,b;c:d=e",
            "100%",
            "日本語",
            "tab\there",
            "\\",
        ]
        .map(String::from)
        .into();
        let text = encode_values(&values);
        assert!(
            !text.contains([';', ':', '=', ' ', '\t', '\\']),
            "only commas between values: {text}"
        );
        assert_eq!(decode_values(&text), Some(values));
        assert_eq!(decode_values("%4"), None);
        assert_eq!(decode_values("%zz"), None);
        assert_eq!(decode_values("%FF"), None, "not UTF-8");
    }

    #[test]
    fn values_that_say_nan_among_signed_numbers_have_a_total_order() {
        let number = |i: usize| i * 37 % 101;
        let mut values: Vec<ColumnValue> = (0..64)
            .map(|i| ColumnValue {
                text: match number(i) % 3 {
                    0 => format!("+{}", number(i)),
                    1 => format!("-{}", number(i)),
                    _ => format!("+nan {i}"),
                },
                count: 1,
            })
            .collect();
        sort_values(&mut values, true);
        let nan = values.partition_point(|v| !v.text.starts_with("+nan"));
        assert!(values[nan..].iter().all(|v| v.text.starts_with("+nan")));
        assert!(values[..nan].is_sorted_by_key(|v| leading_number(&v.text)));
    }
}
