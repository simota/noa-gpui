use std::ops::Range;

use noa_gpui_layout::style::{Dimension, Size as LayoutSize, percent};
use noa_gpui_layout::{MeasureInput, Style};
use noa_gpui_scene::{Border, Color, Direction, Point, Rect, Size};
use noa_gpui_text::{TextStore, TextStyle};

use super::editable::SingleLine;
use super::tone::{hide_surfaces_behind, without_gloss_on_dark};
use super::{CachedText, LogView, TableView, TextArea, TextView};
use crate::event::{Cursor, Event, Key, Message, PointerButton};
use crate::shortcut::Shortcut;
pub(crate) use crate::text_edit::compile;
use crate::text_edit::{expand, is_grapheme_boundary};
use crate::theme::{Corner, Role};
use crate::tree::{UiTree, WidgetId};
use crate::widget::{EventCx, MeasureCx, PaintCx, UpdateCx, Widget};

pub(crate) const FOUND: Color = Color::rgba(1.0, 0.85, 0.2, 0.35);
pub(crate) const FOUND_CURRENT: Color = Color::rgba(1.0, 0.75, 0.0, 0.85);

/// ⌘F (Ctrl+F elsewhere). Register it with [`UiTree::add_shortcut`].
pub const FIND_SHORTCUT: Shortcut = Shortcut::command('f');

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindOptions {
    pub case_sensitive: bool,
    /// Only whole words: no letter, digit or `_` right before or after a match.
    pub whole_word: bool,
    /// The query is a regular expression (Rust `regex` syntax); replacements may then
    /// use `$1` or `${name}` for its groups.
    pub regex: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindError(pub String);

/// The byte ranges of `text` that `query` matches, in order and not overlapping. An
/// empty query matches nothing, and neither do empty matches of a regular expression.
pub fn find_matches(
    text: &str,
    query: &str,
    options: FindOptions,
) -> Result<Vec<Range<usize>>, FindError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let re = compile(query, options)?;
    Ok(regex_matches(text, &re))
}

/// The ranges of `text` a compiled query matches, as [`find_matches`] gives them.
pub(crate) fn regex_matches(text: &str, re: &regex::Regex) -> Vec<Range<usize>> {
    // Whole characters only: "cafe" is not in a "café" written with a combining accent,
    // and a match that ends inside a character can be neither selected nor replaced.
    re.find_iter(text)
        .map(|m| m.range())
        .filter(|r| {
            !r.is_empty()
                && is_grapheme_boundary(text, r.start)
                && is_grapheme_boundary(text, r.end)
        })
        .collect()
}

/// Whether a compiled query matches `text` anywhere, as [`regex_matches`] would.
pub(crate) fn regex_found(text: &str, re: &regex::Regex) -> bool {
    re.find_iter(text).any(|m| {
        let r = m.range();
        !r.is_empty() && is_grapheme_boundary(text, r.start) && is_grapheme_boundary(text, r.end)
    })
}

/// `text` with every match of a compiled query replaced, and how many there were.
pub(crate) fn regex_replace(
    text: &str,
    re: &regex::Regex,
    options: FindOptions,
    replacement: &str,
) -> (String, usize) {
    let matches = regex_matches(text, re);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for range in &matches {
        out.push_str(&text[last..range.start]);
        out.push_str(&expand(text, range, re, options, replacement));
        last = range.end;
    }
    out.push_str(&text[last..]);
    (out, matches.len())
}

/// Returns the new text and the number of matches.
pub fn replace_all(
    text: &str,
    query: &str,
    options: FindOptions,
    replacement: &str,
) -> Result<(String, usize), FindError> {
    if query.is_empty() {
        return Ok((text.to_owned(), 0));
    }
    let re = compile(query, options)?;
    Ok(regex_replace(text, &re, options, replacement))
}

/// Emitted by a [`FindBar`]. Hand it to [`drive_find`], or to [`TextView::find`] /
/// [`TextArea::find`] / [`TableView::find`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindAction {
    Search {
        query: String,
        options: FindOptions,
    },
    /// Wraps around.
    Next,
    Previous,
    /// Replaces the current match and moves to the next. A read-only text is not changed;
    /// both replacements then only select a match.
    Replace(String),
    ReplaceAll(String),
    /// Removes the highlights.
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FindStatus {
    pub total: usize,
    /// Selected in the text.
    pub current: Option<usize>,
    pub error: Option<String>,
    /// How many matches the last [`FindAction::ReplaceAll`] replaced.
    pub replaced: Option<usize>,
}

/// Returns whether `message` was a [`FindAction`] from `bar`. `target` is a
/// [`TextView`], [`TextArea`], [`LogView`] or [`TableView`]. On [`FindAction::Close`]
/// the bar is hidden and the target gets the focus back. A table's replacements are
/// edits of its cells: an app that keeps its own copy of the data reads them from
/// [`TableView::take_find_edits`] afterwards.
///
/// For an editor an app builds on [`crate::text_edit::TextEditor`], keep a
/// [`TextFinder`](crate::text_edit::TextFinder) beside it and handle the message the
/// same way (see its example).
pub fn drive_find(tree: &mut UiTree, bar: WidgetId, target: WidgetId, message: &Message) -> bool {
    if message.source != bar {
        return false;
    }
    let Some(action) = message.downcast_ref::<FindAction>() else {
        return false;
    };
    let status = tree
        .update::<TextView, _>(target, |view, cx| view.find(cx, action))
        .or_else(|| tree.update::<TextArea, _>(target, |area, cx| area.find(cx, action)))
        .or_else(|| tree.update::<LogView, _>(target, |log, cx| log.find(cx, action)))
        .or_else(|| tree.update::<TableView, _>(target, |table, cx| table.find(cx, action)))
        .unwrap_or_default();
    if *action == FindAction::Close {
        tree.set_hidden(bar, true);
        tree.set_focus(Some(target));
    } else {
        tree.update::<FindBar, _>(bar, |bar, cx| bar.set_status(cx, status));
    }
    true
}

const PAD: f32 = 6.0;
const ROW: f32 = 26.0;
const BUTTON: f32 = 26.0;
const GAP: f32 = 4.0;
const FIELD_LEFT: f32 = 24.0;
const FIELD_RIGHT: f32 = 8.0;
/// The least widths of the Done button and of the Replace and All buttons; a longer
/// label widens its button.
const DONE_W: f32 = 52.0;
const ACTION_W: f32 = 64.0;
/// Room beside a button's label.
const LABEL_PAD: f32 = 16.0;
const TEXT: f32 = 13.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Disclosure,
    Case,
    Word,
    Regex,
    Previous,
    Next,
    Done,
    Replace,
    ReplaceAll,
}

const PARTS: [Part; 9] = [
    Part::Disclosure,
    Part::Case,
    Part::Word,
    Part::Regex,
    Part::Previous,
    Part::Next,
    Part::Done,
    Part::Replace,
    Part::ReplaceAll,
];

/// What [`FindBar::status_text`] gives.
type StatusText = dyn Fn(&FindStatus) -> String;

/// A find and replace bar for a [`TextView`] or [`TextArea`] (`NSTextFinder`). Emits
/// [`FindAction`]s; pass them to [`drive_find`], or for an editor an app builds on
/// [`crate::text_edit::TextEditor`], to its
/// [`TextFinder::apply`](crate::text_edit::TextFinder::apply). Show it by un-hiding
/// it and giving it the focus.
pub struct FindBar {
    search: SingleLine,
    replace: SingleLine,
    options: FindOptions,
    replacing: bool,
    /// The replace field has the keyboard (else the search field).
    in_replace: bool,
    status: FindStatus,
    width: f32,
    pressed: Option<Part>,
    count: CachedText,
    labels: Vec<CachedText>,
    searched: Option<(String, FindOptions)>,
    done_label: String,
    replace_label: String,
    replace_all_label: String,
    status_text: Option<Box<StatusText>>,
    /// The widths of the Done, Replace and All buttons, from their labels.
    done_w: f32,
    replace_w: f32,
    all_w: f32,
}

impl std::fmt::Debug for FindBar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FindBar")
            .field("query", &self.query())
            .field("replacement", &self.replacement())
            .field("options", &self.options)
            .field("replacing", &self.replacing)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Default for FindBar {
    fn default() -> Self {
        Self::new()
    }
}

impl FindBar {
    pub fn new() -> Self {
        let field = |placeholder: &str| {
            let mut line = SingleLine::new(placeholder.into(), 200.0, FIELD_RIGHT);
            line.edit.style = TextStyle::new(TEXT);
            line
        };
        Self {
            search: field("Find"),
            replace: field("Replace"),
            options: FindOptions::default(),
            replacing: false,
            in_replace: false,
            status: FindStatus::default(),
            width: 480.0,
            pressed: None,
            count: CachedText::default(),
            labels: (0..6).map(|_| CachedText::default()).collect(),
            searched: None,
            done_label: "Done".into(),
            replace_label: "Replace".into(),
            replace_all_label: "All".into(),
            status_text: None,
            done_w: DONE_W,
            replace_w: ACTION_W,
            all_w: ACTION_W,
        }
    }

    /// The search field's placeholder, also the bar's accessible name: "Find" by
    /// default.
    pub fn find_placeholder(mut self, text: impl Into<String>) -> Self {
        self.search.edit.placeholder = text.into();
        self
    }

    /// The replace field's placeholder: "Replace" by default.
    pub fn replace_placeholder(mut self, text: impl Into<String>) -> Self {
        self.replace.edit.placeholder = text.into();
        self
    }

    /// The label of the button that closes the bar: "Done" by default.
    pub fn done_label(mut self, text: impl Into<String>) -> Self {
        self.done_label = text.into();
        self
    }

    /// The label of the button that replaces the current match: "Replace" by default.
    pub fn replace_label(mut self, text: impl Into<String>) -> Self {
        self.replace_label = text.into();
        self
    }

    /// The label of the button that replaces every match: "All" by default.
    pub fn replace_all_label(mut self, text: impl Into<String>) -> Self {
        self.replace_all_label = text.into();
        self
    }

    /// The count shown after the query (not asked while the query is empty), also the
    /// bar's accessible description. Default: "Invalid", "{n} replaced", "No results",
    /// "{i} of {n}", "{n} found".
    pub fn status_text(mut self, text: impl Fn(&FindStatus) -> String + 'static) -> Self {
        self.status_text = Some(Box::new(text));
        self
    }

    pub fn replacing(mut self, replacing: bool) -> Self {
        self.replacing = replacing;
        self
    }

    pub fn options(mut self, options: FindOptions) -> Self {
        self.options = options;
        self
    }

    pub fn query(&self) -> &str {
        self.search.edit.editor.text()
    }

    pub fn replacement(&self) -> &str {
        self.replace.edit.editor.text()
    }

    pub fn find_options(&self) -> FindOptions {
        self.options
    }

    pub fn is_replacing(&self) -> bool {
        self.replacing
    }

    pub fn status(&self) -> &FindStatus {
        &self.status
    }

    /// [`drive_find`] calls this.
    pub fn set_status(&mut self, cx: &mut UpdateCx, status: FindStatus) {
        if status != self.status {
            self.status = status;
            cx.request_layout();
        }
    }

    pub fn set_query(&mut self, cx: &mut UpdateCx, query: impl Into<String>) {
        self.search.edit.editor.set_text(&query.into());
        self.search.edit.editor.select_all();
        cx.request_layout();
    }

    fn count_text(&self) -> String {
        if self.query().is_empty() {
            return String::new();
        }
        if let Some(text) = &self.status_text {
            return text(&self.status);
        }
        if self.status.error.is_some() {
            return "Invalid".into();
        }
        if let Some(n) = self.status.replaced {
            return format!("{n} replaced");
        }
        match (self.status.total, self.status.current) {
            (0, _) => "No results".into(),
            (n, Some(i)) => format!("{} of {n}", i + 1),
            (n, None) => format!("{n} found"),
        }
    }

    fn height(&self) -> f32 {
        let rows = if self.replacing { 2.0 } else { 1.0 };
        PAD * 2.0 + rows * ROW + (rows - 1.0) * GAP
    }

    /// Widget coordinates.
    fn rect(&self, part: Part) -> Rect {
        let w = self.width;
        let top = PAD;
        let second = PAD + ROW + GAP;
        let right_of = |n: f32| w - PAD - self.done_w - GAP - n * (BUTTON + GAP);
        match part {
            Part::Disclosure => Rect::new(PAD, top, 18.0, ROW),
            Part::Done => Rect::new(w - PAD - self.done_w, top, self.done_w, ROW),
            Part::Next => Rect::new(right_of(1.0), top, BUTTON, ROW),
            Part::Previous => Rect::new(right_of(2.0), top, BUTTON, ROW),
            Part::Regex => Rect::new(right_of(3.0) - GAP, top, BUTTON, ROW),
            Part::Word => Rect::new(right_of(4.0) - GAP, top, BUTTON, ROW),
            Part::Case => Rect::new(right_of(5.0) - GAP, top, BUTTON, ROW),
            Part::ReplaceAll => Rect::new(w - PAD - self.all_w, second, self.all_w, ROW),
            Part::Replace => Rect::new(
                w - PAD - self.all_w - GAP - self.replace_w,
                second,
                self.replace_w,
                ROW,
            ),
        }
    }

    fn search_field(&self) -> Rect {
        let left = PAD + 18.0 + GAP;
        let right = self.rect(Part::Case).x - GAP;
        Rect::new(left, PAD, (right - left).max(40.0), ROW)
    }

    fn replace_field(&self) -> Rect {
        let left = PAD + 18.0 + GAP;
        let right = self.rect(Part::Replace).x - GAP;
        Rect::new(left, PAD + ROW + GAP, (right - left).max(40.0), ROW)
    }

    fn part_at(&self, p: Point) -> Option<Part> {
        PARTS
            .into_iter()
            .filter(|part| self.replacing || !matches!(part, Part::Replace | Part::ReplaceAll))
            .find(|&part| self.rect(part).contains(p))
    }

    /// Lay a field's line out as if the field started at the bar's left edge.
    fn fit_line(line: &mut SingleLine, field: Rect, left: f32, right: f32) {
        line.width = field.right();
        line.pad_left = field.x + left;
        line.pad_right = right;
    }

    fn text_origin(line: &SingleLine, field: Rect) -> Point {
        let o = line.origin();
        Point::new(
            o.x,
            field.y + (field.height - line.edit.style.line_height) / 2.0,
        )
    }

    fn active(&mut self) -> (&mut SingleLine, Rect) {
        if self.in_replace && self.replacing {
            let field = self.replace_field();
            (&mut self.replace, field)
        } else {
            let field = self.search_field();
            (&mut self.search, field)
        }
    }

    /// The line that has the keyboard and where its text starts.
    fn active_line(&self) -> (&SingleLine, Point) {
        let (line, field) = if self.in_replace && self.replacing {
            (&self.replace, self.replace_field())
        } else {
            (&self.search, self.search_field())
        };
        (line, Self::text_origin(line, field))
    }

    fn emit_search(&mut self, cx: &mut EventCx) {
        let key = (self.query().to_owned(), self.options);
        if self.searched.as_ref() != Some(&key) {
            self.status.replaced = None;
            cx.emit(FindAction::Search {
                query: key.0.clone(),
                options: key.1,
            });
            self.searched = Some(key);
        }
    }

    /// Ask to close. Closing clears the matches in the text, so the query is searched
    /// again when the bar is used next.
    fn close(&mut self, cx: &mut EventCx) {
        self.searched = None;
        self.status = FindStatus::default();
        cx.emit(FindAction::Close);
    }

    fn press(&mut self, cx: &mut EventCx, part: Part) {
        match part {
            Part::Disclosure => {
                self.replacing = !self.replacing;
                self.in_replace = self.replacing;
            }
            Part::Case => self.options.case_sensitive = !self.options.case_sensitive,
            Part::Word => self.options.whole_word = !self.options.whole_word,
            Part::Regex => self.options.regex = !self.options.regex,
            Part::Previous => cx.emit(FindAction::Previous),
            Part::Next => cx.emit(FindAction::Next),
            Part::Done => self.close(cx),
            Part::Replace => cx.emit(FindAction::Replace(self.replacement().to_owned())),
            Part::ReplaceAll => cx.emit(FindAction::ReplaceAll(self.replacement().to_owned())),
        }
        if matches!(part, Part::Case | Part::Word | Part::Regex) {
            self.emit_search(cx);
        }
        cx.request_layout();
    }

    fn toggled(&self, part: Part) -> bool {
        match part {
            Part::Case => self.options.case_sensitive,
            Part::Word => self.options.whole_word,
            Part::Regex => self.options.regex,
            _ => false,
        }
    }

    fn paint_field(&self, cx: &mut PaintCx, field: Rect, focused: bool) {
        let radius = cx.corner(Corner::Control, 5.0, field.height);
        let fill = cx.color(Role::Surface);
        let border = if focused {
            Border {
                width: 2.0,
                color: cx.color(Role::Accent),
            }
        } else {
            Border {
                width: 1.0,
                color: cx.color(Role::Outline),
            }
        };
        hide_surfaces_behind(cx, field, radius);
        without_gloss_on_dark(cx, |cx| cx.bezel(field, radius, fill, border));
    }
}

impl Widget for FindBar {
    fn cursor(&self, local: Point, _size: Size) -> Option<Cursor> {
        let over = self.search_field().contains(local)
            || (self.replacing && self.replace_field().contains(local));
        over.then_some(Cursor::Text)
    }

    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: percent(1.0),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn measures(&self) -> bool {
        true
    }

    fn measure(&mut self, cx: &mut MeasureCx, input: MeasureInput) -> Size {
        if let Some(width) = input.known.width.or(input.wrap_width()) {
            self.width = width.max(360.0);
        }
        let labels = [
            (Part::Case, "Aa"),
            (Part::Word, "W"),
            (Part::Regex, ".*"),
            (Part::Done, self.done_label.as_str()),
            (Part::Replace, self.replace_label.as_str()),
            (Part::ReplaceAll, self.replace_all_label.as_str()),
        ];
        for (index, (part, label)) in labels.into_iter().enumerate() {
            let style = TextStyle::new(12.0).weight(if part == Part::Case { 600 } else { 500 });
            let width = self.labels[index].shape(cx.text, label, style, None).width + LABEL_PAD;
            match part {
                Part::Done => self.done_w = width.max(DONE_W),
                Part::Replace => self.replace_w = width.max(ACTION_W),
                Part::ReplaceAll => self.all_w = width.max(ACTION_W),
                _ => {}
            }
        }
        let count = self.count_text();
        let count_w = if count.is_empty() {
            self.count.release(cx.text);
            0.0
        } else {
            self.count
                .shape(cx.text, &count, TextStyle::new(11.0), None)
                .width
                + 8.0
        };
        let search = self.search_field();
        let replace = self.replace_field();
        Self::fit_line(&mut self.search, search, FIELD_LEFT, FIELD_RIGHT + count_w);
        Self::fit_line(&mut self.replace, replace, FIELD_LEFT, FIELD_RIGHT);
        self.search.measure(cx.text);
        if self.replacing {
            self.replace.measure(cx.text);
        }
        Size::new(self.width, self.height())
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let fill = cx.color(Role::SurfaceAlt);
        hide_surfaces_behind(cx, bounds, 0.0);
        cx.fill_rect(bounds, fill);
        let line = cx.color(Role::Separator);
        cx.fill_rect(Rect::new(0.0, bounds.height - 1.0, bounds.width, 1.0), line);
        let focused = cx.is_focused();
        let ink = cx.color(Role::Text);
        let muted = cx.color(Role::Muted);

        let d = self.rect(Part::Disclosure);
        let (r, dir) = if self.replacing {
            (
                Rect::new(d.x + 4.0, d.y + d.height / 2.0 - 2.5, 9.0, 5.0),
                Direction::Down,
            )
        } else {
            (
                Rect::new(d.x + 6.0, d.y + d.height / 2.0 - 4.5, 5.0, 9.0),
                Direction::Right,
            )
        };
        cx.chevron(r, dir, 1.5, muted);

        let search = self.search_field();
        let search_focused = focused && !(self.in_replace && self.replacing);
        self.paint_field(cx, search, search_focused);
        let lens = Rect::new(
            search.x + 7.0,
            search.y + search.height / 2.0 - 6.0,
            9.0,
            9.0,
        );
        cx.rounded_rect(
            lens,
            4.5,
            Color::TRANSPARENT,
            Border {
                width: 1.5,
                color: muted,
            },
        );
        cx.line(
            Point::new(lens.right() - 1.0, lens.bottom() - 1.0),
            Point::new(lens.right() + 2.5, lens.bottom() + 2.5),
            1.5,
            muted,
        );
        let origin = Self::text_origin(&self.search, search);
        cx.push_clip(Rect::new(
            search.x + FIELD_LEFT - 2.0,
            search.y,
            (self.search.width - self.search.pad_left - self.search.pad_right + 4.0).max(0.0),
            search.height,
        ));
        self.search.edit.paint(cx, origin, search_focused);
        cx.pop_clip();
        if let Some(layout) = self.count.layout().filter(|_| !self.query().is_empty()) {
            let size = self.count.size();
            let ink = if self.status.error.is_some() || self.status.total == 0 {
                super::Tone::Critical.ink(cx)
            } else {
                muted
            };
            let at = Point::new(
                search.right() - FIELD_RIGHT - size.width,
                search.y + (search.height - size.height) / 2.0,
            );
            cx.text(Rect::new(at.x, at.y, size.width, size.height), layout, ink);
        }

        if self.replacing {
            let replace = self.replace_field();
            let replace_focused = focused && self.in_replace;
            self.paint_field(cx, replace, replace_focused);
            let origin = Self::text_origin(&self.replace, replace);
            cx.push_clip(Rect::new(
                replace.x + FIELD_LEFT - 2.0,
                replace.y,
                (self.replace.width - self.replace.pad_left - self.replace.pad_right + 4.0)
                    .max(0.0),
                replace.height,
            ));
            self.replace.edit.paint(cx, origin, replace_focused);
            cx.pop_clip();
        }

        let parts = [
            Part::Case,
            Part::Word,
            Part::Regex,
            Part::Done,
            Part::Replace,
            Part::ReplaceAll,
        ];
        let surface = cx.color(Role::Surface);
        let outline = cx.color(Role::Outline);
        let accent = cx.color(Role::Accent);
        let wash = cx.theme().accent_wash(0.2);
        for part in [
            Part::Case,
            Part::Word,
            Part::Regex,
            Part::Previous,
            Part::Next,
            Part::Done,
        ]
        .into_iter()
        .chain(
            self.replacing
                .then_some([Part::Replace, Part::ReplaceAll])
                .into_iter()
                .flatten(),
        ) {
            let rect = self.rect(part);
            let radius = cx.corner(Corner::Control, 5.0, rect.height);
            let on = self.toggled(part);
            let fill = if on {
                cx.color(wash.fill)
            } else if self.pressed == Some(part) {
                super::pressed_tint(cx, surface)
            } else {
                surface
            };
            let border = Border {
                width: 1.0,
                color: if on { accent } else { outline },
            };
            if !on {
                hide_surfaces_behind(cx, rect, radius);
            }
            without_gloss_on_dark(cx, |cx| cx.bezel(rect, radius, fill, border));
            let color = if on { cx.color(wash.ink) } else { ink };
            match part {
                Part::Previous | Part::Next => {
                    let dir = if part == Part::Next {
                        Direction::Right
                    } else {
                        Direction::Left
                    };
                    let c = Rect::new(
                        rect.x + rect.width / 2.0 - 2.5,
                        rect.y + rect.height / 2.0 - 5.0,
                        5.0,
                        10.0,
                    );
                    cx.chevron(c, dir, 1.5, color);
                }
                _ => {
                    let index = parts.iter().position(|p| *p == part).expect("labelled");
                    let cached = &self.labels[index];
                    if let Some(layout) = cached.layout() {
                        let size = cached.size();
                        let at = Point::new(
                            rect.x + (rect.width - size.width) / 2.0,
                            rect.y + (rect.height - size.height) / 2.0,
                        );
                        cx.text(
                            Rect::new(at.x, at.y, size.width, size.height),
                            layout,
                            color,
                        );
                        if part == Part::Word {
                            let y = at.y + size.height - 2.0;
                            cx.fill_rect(Rect::new(at.x - 3.0, y, size.width + 6.0, 1.0), color);
                        }
                    }
                }
            }
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        let composing = !self.search.edit.composition().is_empty()
            || !self.replace.edit.composition().is_empty();
        match event {
            // The press is over (of the text as well, below).
            Event::CaptureLost => {
                if self.pressed.take().is_some() {
                    cx.request_paint();
                }
            }
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } if !composing => {
                let p = cx.local(*pos);
                cx.request_focus();
                if let Some(part) = self.part_at(p) {
                    self.pressed = Some(part);
                    cx.capture_pointer();
                    cx.request_paint();
                    cx.set_handled();
                    return;
                }
                if self.replacing && self.replace_field().contains(p) {
                    self.in_replace = true;
                } else if self.search_field().contains(p) {
                    self.in_replace = false;
                } else {
                    cx.set_handled();
                    return;
                }
                cx.request_paint();
            }
            // Shown again after closing, or given another query meanwhile.
            Event::FocusChanged(true) => {
                if self.searched.is_some() || !self.query().is_empty() {
                    self.emit_search(cx);
                }
                return;
            }
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed.is_some() => {
                let part = self.pressed.take().expect("checked");
                cx.release_pointer();
                if self.rect(part).contains(cx.local(*pos)) {
                    self.press(cx, part);
                }
                cx.request_paint();
                cx.set_handled();
                return;
            }
            Event::KeyDown { key, modifiers } if !composing => {
                let handled = match key {
                    Key::Escape => {
                        self.close(cx);
                        true
                    }
                    Key::Enter if self.in_replace && self.replacing => {
                        cx.emit(FindAction::Replace(self.replacement().to_owned()));
                        true
                    }
                    Key::Enter => {
                        self.emit_search(cx);
                        cx.emit(if modifiers.shift {
                            FindAction::Previous
                        } else {
                            FindAction::Next
                        });
                        true
                    }
                    Key::Char('g') if modifiers.command => {
                        cx.emit(if modifiers.shift {
                            FindAction::Previous
                        } else {
                            FindAction::Next
                        });
                        true
                    }
                    Key::Tab if self.replacing && self.in_replace == modifiers.shift => {
                        self.in_replace = !modifiers.shift;
                        cx.request_paint();
                        true
                    }
                    _ => false,
                };
                if handled {
                    cx.set_handled();
                    return;
                }
            }
            _ => {}
        }
        let in_replace = self.in_replace && self.replacing;
        let (line, field) = self.active();
        let origin = Self::text_origin(line, field);
        line.edit.event(cx, event, origin);
        if !in_replace && matches!(event, Event::Text(_) | Event::KeyDown { .. }) {
            self.emit_search(cx);
        }
    }

    fn focusable(&self) -> bool {
        true
    }

    fn text_input_area(&self) -> Option<Rect> {
        let (line, origin) = self.active_line();
        Some(line.edit.input_area(origin))
    }

    fn ime_context(&self, text: &TextStore) -> Option<crate::ImeContext> {
        let (line, origin) = self.active_line();
        line.edit.ime_context(text, origin)
    }

    fn accessibility_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::SearchInput)
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.search.edit.placeholder.clone());
        self.search.edit.accessibility(node);
        let count = self.count_text();
        if !count.is_empty() {
            node.set_description(count);
        }
    }

    fn removed(&mut self, text: &mut TextStore) {
        self.search.edit.removed(text);
        self.replace.edit.removed(text);
        self.count.release(text);
        for cached in &mut self.labels {
            cached.release(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tone::drawn::{CARD, PAGE, Stage, every_theme_in_its_own_and_a_light_accent};
    use super::*;

    #[test]
    fn labels_and_the_result_count_read_as_they_are_drawn() {
        let mut failures = Vec::new();
        for grounds in [PAGE, CARD] {
            for on in [false, true] {
                let bar = FindBar::new().options(opts(on, on, on));
                let mut stage = Stage::on(grounds, bar);
                (stage.tree).update::<FindBar, _>(stage.widget, |bar, cx| bar.set_query(cx, "q"));
                for theme in every_theme_in_its_own_and_a_light_accent() {
                    stage.tree.set_theme(theme);
                    stage.prepare();
                    let labels = ["No results", "Aa", "W", ".*", "Done"];
                    let unreadable = stage.hard_to_read_among(&labels);
                    failures.extend(
                        unreadable
                            .iter()
                            .map(|t| format!("{grounds:?} on {on} {t}")),
                    );
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    fn opts(case_sensitive: bool, whole_word: bool, regex: bool) -> FindOptions {
        FindOptions {
            case_sensitive,
            whole_word,
            regex,
        }
    }

    #[test]
    fn plain_queries_ignore_case_unless_asked() {
        let text = "Cat cat CAT concat";
        assert_eq!(
            find_matches(text, "cat", FindOptions::default()).unwrap(),
            [0..3, 4..7, 8..11, 15..18]
        );
        assert_eq!(
            find_matches(text, "cat", opts(true, false, false)).unwrap(),
            [4..7, 15..18]
        );
        // Regex syntax is literal text in a plain query.
        let found = find_matches("a.b axb", "a.b", FindOptions::default()).unwrap();
        assert_eq!((found.len(), found[0].clone()), (1, 0..3));
        assert!(
            find_matches(text, "", FindOptions::default())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn matches_are_whole_characters() {
        // "cafe" is not in "café" written with a combining accent, nor 👍 in 👍🏽.
        let text = "cafe\u{301} cafe 👍🏽 👍";
        let found = find_matches(text, "cafe", FindOptions::default()).unwrap();
        assert_eq!((found.len(), found[0].clone()), (1, 7..11));
        let found = find_matches(text, "👍", FindOptions::default()).unwrap();
        assert_eq!(
            (found.len(), found[0].clone()),
            (1, text.len() - 4..text.len())
        );
        let (replaced, count) = replace_all(text, "cafe", FindOptions::default(), "tea").unwrap();
        assert_eq!((replaced.as_str(), count), ("cafe\u{301} tea 👍🏽 👍", 1));
    }

    #[test]
    fn whole_words_need_boundaries_on_both_sides() {
        let text = "cat concat cat_x cats (cat)";
        assert_eq!(
            find_matches(text, "cat", opts(false, true, false)).unwrap(),
            [0..3, 23..26]
        );
        let text = "猫 と 猫たち";
        let found = find_matches(text, "猫", opts(false, true, false)).unwrap();
        assert_eq!((found.len(), found[0].clone()), (1, 0..3));
        // A whole word that starts inside a match that is not one is still found.
        let found = find_matches("ba a a", "a a", opts(false, true, false)).unwrap();
        assert_eq!((found.len(), found[0].clone()), (1, 3..6));
    }

    #[test]
    fn a_long_run_that_is_no_whole_word_is_searched_in_linear_time() {
        // Every `a+` here is followed by a letter: none is a whole word. Looking again
        // from each character of the run would take 50 000 scans of it.
        let text = format!("{}b", "a".repeat(50_000));
        let start = std::time::Instant::now();
        let found = find_matches(&text, "a+", opts(false, true, true)).unwrap();
        assert!(found.is_empty());
        assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
    }

    #[test]
    fn regular_expressions_match_and_report_errors() {
        let text = "id=12, id=345";
        assert_eq!(
            find_matches(text, r"\d+", opts(false, false, true)).unwrap(),
            [3..5, 10..13]
        );
        assert_eq!(
            find_matches("abc", "x*", opts(false, false, true)).unwrap(),
            Vec::<Range<usize>>::new()
        );
        assert!(find_matches(text, "(", opts(false, false, true)).is_err());
    }

    #[test]
    fn replacing_all_expands_groups_in_regex_mode() {
        let (text, n) =
            replace_all("a-1 b-2", r"(\w)-(\d)", opts(false, false, true), "$2:$1").unwrap();
        assert_eq!((text.as_str(), n), ("1:a 2:b", 2));
        let (text, n) = replace_all("$1 $1", "$1", FindOptions::default(), "x").unwrap();
        assert_eq!((text.as_str(), n), ("x x", 2));
    }
}
