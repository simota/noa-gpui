use noa_gpui_layout::Style;
use noa_gpui_layout::style::{
    Dimension, Rect as LayoutRect, Size as LayoutSize, auto, length, percent,
};
use noa_gpui_scene::{Color, Point, Rect, Size, TextLayoutId};
use noa_gpui_text::{CaretPosition, TextStore, TextStyle};
use unicode_segmentation::UnicodeSegmentation;

use super::CachedText;
use crate::event::{Cursor, Event, Key, PointerButton};
use crate::styling::StylePatch;
use crate::text_edit::{TextEditor, TextFinder};
use crate::theme::Role;
use crate::widget::{EventCx, PaintCx};

/// Emitted by a text input after its committed text changes (not during composition).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextChanged(pub String);

/// Emitted by a single-line text input when Return is pressed, with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSubmitted(pub String);

/// Emitted by a [`super::TextField`] that captures readings
/// ([`super::TextField::capture_reading`]) when its reading changes: the kana typed
/// into the IME before conversion, for every committed piece of the text, as typed
/// (usually hiragana). [`crate::kana::to_katakana`] gives the フリガナ form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingChanged(pub String);

/// The reading of the committed text, collected from IME compositions.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    pub text: String,
    /// The last composition that was only kana: the reading of the next commit.
    pending: Option<String>,
}

impl Reading {
    /// A composition of kana, possibly with spaces between words (a family and a given
    /// name), is the reading of what it will be converted to.
    fn composed(&mut self, composition: &str) {
        let words = composition
            .split([' ', '\u{3000}'])
            .filter(|w| !w.is_empty());
        let mut words = words.peekable();
        if words.peek().is_some() && words.all(crate::kana::is_kana) {
            self.pending = Some(composition.to_owned());
        }
    }

    /// The reading of `committed`: the kana composed before it was converted, or the
    /// text itself when it was typed as kana. ASCII typed directly has no reading.
    fn committed(&mut self, committed: &str) -> Option<String> {
        match self.pending.take() {
            Some(kana) if !committed.is_ascii() => Some(kana),
            _ => crate::kana::is_kana(committed).then(|| committed.to_owned()),
        }
    }
}

const BULLET: &str = "\u{2022}";

#[derive(Debug)]
pub(crate) struct Editable {
    pub editor: TextEditor,
    pub placeholder: String,
    pub style: TextStyle,
    pub shaped: CachedText,
    /// Selection, navigation and copying only; no edits, no caret.
    pub read_only: bool,
    /// Show a bullet per character, refuse copy and cut, ignore IME composition.
    pub secure: bool,
    preedit: String,
    preedit_cursor: Option<(usize, usize)>,
    /// The wrap width of the last [`Editable::shape`].
    wrap: Option<f32>,
    /// Geometry of the last [`Editable::shape`], in text layout coordinates.
    caret: CaretPosition,
    /// The caret when it was put at the end of a line that wraps there: it is drawn on
    /// that line, not at the start of the next, while it stays at this byte.
    above_wrap: Option<usize>,
    selection: Vec<Rect>,
    preedit_spans: Vec<Rect>,
    clause_spans: Vec<Rect>,
    goal_x: Option<f32>,
    /// A press in the text holds the pointer capture and selects as it moves.
    dragging: bool,
    /// The search (see [`super::FindBar`]) whose matches are highlighted in the text.
    pub finder: TextFinder,
    found_spans: Vec<Rect>,
    current_spans: Vec<Rect>,
    base_style: TextStyle,
    /// The stylesheet's `color` for the typed text (the placeholder stays muted).
    pub text_color: Option<crate::theme::Paint>,
    /// `Some` when the reading of the text is captured from the IME.
    pub reading: Option<Reading>,
    /// An event edited the text, if only to what it was, since the owner cleared this.
    pub edited: bool,
}

impl Editable {
    pub fn new(editor: TextEditor, placeholder: String, style: TextStyle) -> Self {
        Self {
            editor,
            placeholder,
            style,
            shaped: CachedText::default(),
            read_only: false,
            secure: false,
            preedit: String::new(),
            preedit_cursor: None,
            wrap: None,
            caret: CaretPosition {
                x: 0.0,
                top: 0.0,
                height: style.line_height,
            },
            above_wrap: None,
            selection: Vec::new(),
            preedit_spans: Vec::new(),
            clause_spans: Vec::new(),
            goal_x: None,
            dragging: false,
            finder: TextFinder::new(),
            found_spans: Vec::new(),
            current_spans: Vec::new(),
            base_style: style,
            text_color: None,
            reading: None,
            edited: false,
        }
    }

    /// Applies the stylesheet's `font-size` and `font-weight`. Call while measuring; a
    /// style change releases the shaped text, so the next [`Editable::shape`] uses it.
    pub fn restyle(&mut self, store: &mut TextStore, patch: &StylePatch) {
        let mut style = self.base_style;
        if let Some(size) = patch.font_size {
            style.font_size = size;
            style.line_height = TextStyle::new(size).line_height;
        }
        if let Some(weight) = patch.font_weight {
            style = style.weight(weight);
        }
        if style != self.style {
            self.style = style;
            self.shaped.release(store);
        }
    }

    /// Whether a press in the text is under way, selecting as it moves.
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    pub fn composition(&self) -> &str {
        &self.preedit
    }

    /// Read-only text takes no composition: one under way is dropped.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
        if read_only {
            self.cancel_composition();
        }
    }

    fn cancel_composition(&mut self) {
        if let Some(reading) = &mut self.reading {
            reading.pending = None;
        }
        self.preedit.clear();
        self.preedit_cursor = None;
    }

    pub fn showing_placeholder(&self) -> bool {
        self.editor.text().is_empty() && self.preedit.is_empty()
    }

    /// Caret geometry in text layout coordinates, from the last [`Editable::shape`].
    pub fn caret(&self) -> CaretPosition {
        self.caret
    }

    /// What is laid out: composition replaces the selection visually, without
    /// changing the committed text until the IME commits it.
    fn display(&self) -> String {
        if self.showing_placeholder() {
            return self.placeholder.clone();
        }
        if self.secure {
            return BULLET.repeat(self.editor.text().graphemes(true).count());
        }
        let text = self.editor.text();
        let range = if self.preedit.is_empty() {
            self.editor.caret()..self.editor.caret()
        } else {
            self.editor.selection()
        };
        let mut shown = String::with_capacity(text.len() + self.preedit.len());
        shown.push_str(&text[..range.start]);
        shown.push_str(&self.preedit);
        shown.push_str(&text[range.end..]);
        shown
    }

    /// A byte index into the content as an index into what is shown (they differ only
    /// for secure text).
    fn shown_index(&self, index: usize) -> usize {
        if self.secure {
            self.editor.text()[..index].graphemes(true).count() * BULLET.len()
        } else {
            index
        }
    }

    fn content_index(&self, index: usize) -> usize {
        if !self.secure {
            return index;
        }
        let n = index / BULLET.len();
        self.editor
            .text()
            .grapheme_indices(true)
            .nth(n)
            .map_or(self.editor.text().len(), |(i, _)| i)
    }

    /// Returns the text size.
    pub fn shape(&mut self, store: &mut TextStore, wrap: Option<f32>) -> Size {
        self.wrap = wrap;
        let shown = self.display();
        let size = self.shaped.shape(store, &shown, self.style, wrap);
        let layout = self.shaped.layout().expect("shaped above");
        self.selection.clear();
        self.preedit_spans.clear();
        self.clause_spans.clear();
        self.found_spans.clear();
        self.current_spans.clear();
        if self.showing_placeholder() {
            self.caret = CaretPosition {
                x: 0.0,
                top: 0.0,
                height: self.style.line_height,
            };
            return size;
        }
        if self.preedit.is_empty() && !self.secure {
            let len = self.editor.text().len();
            let current = self.finder.current();
            for (i, range) in self.finder.matches().iter().enumerate() {
                if range.end > len {
                    continue;
                }
                let rects = store.selection_rects(layout, range.start, range.end);
                if Some(i) == current {
                    self.current_spans.extend(rects);
                } else {
                    self.found_spans.extend(rects);
                }
            }
        }
        if self.preedit.is_empty() {
            self.caret = self.caret_in(store, layout);
            if self.editor.has_selection() {
                let range = self.editor.selection();
                let (start, end) = (self.shown_index(range.start), self.shown_index(range.end));
                self.selection = store.selection_rects(layout, start, end);
            }
        } else {
            // The IME reports the clause being converted as a range; the caret sits at
            // its end, as in native text fields. Without a range it follows the
            // composition.
            let caret = self.editor.selection().start;
            let (start, end) = self
                .preedit_cursor
                .unwrap_or((self.preedit.len(), self.preedit.len()));
            self.caret = store.caret(layout, caret + end);
            self.preedit_spans = store.selection_rects(layout, caret, caret + self.preedit.len());
            if start < end {
                self.clause_spans = store.selection_rects(layout, caret + start, caret + end);
            }
        }
        size
    }

    /// Where `layout`, of the committed text, has the caret.
    fn caret_in(&self, store: &TextStore, layout: TextLayoutId) -> CaretPosition {
        let caret = self.editor.caret();
        if self.above_wrap == Some(caret) {
            store.caret_above_wrap(layout, self.shown_index(caret))
        } else {
            store.caret(layout, self.shown_index(caret))
        }
    }

    /// The layout of the committed text as it is now, which may have changed since the
    /// last [`Editable::shape`]. `None` before the first one and for an empty text.
    fn layout_now(&mut self, store: &mut TextStore) -> Option<TextLayoutId> {
        self.shaped.layout()?;
        if self.editor.text().is_empty() {
            return None;
        }
        if self.secure {
            let shown = self.display();
            self.shaped.shape(store, &shown, self.style, self.wrap);
        } else {
            let text = self.editor.text();
            self.shaped.shape(store, text, self.style, self.wrap);
        }
        self.shaped.layout()
    }

    /// Move the caret to where `layout` has the point `(x, y)`.
    fn move_to_point(
        &mut self,
        store: &TextStore,
        layout: TextLayoutId,
        (x, y): (f32, f32),
        extend: bool,
    ) {
        let shown = store.hit(layout, x, y);
        self.editor.move_to(self.content_index(shown), extend);
        // The start of the line below, for a point past the text of a wrapped line.
        let wraps_there = store.caret(layout, shown).top > y;
        self.above_wrap = wraps_there.then_some(self.editor.caret());
    }

    /// `origin` is the text layout's origin in widget coordinates. Emits [`TextChanged`]
    /// when the content changed, and [`ReadingChanged`] when the captured reading did.
    pub fn event(&mut self, cx: &mut EventCx, event: &Event, origin: Point) {
        let replaces_all =
            self.editor.has_selection() && self.editor.selection() == (0..self.editor.text().len());
        let mut piece = None;
        let changed = match event {
            Event::FocusChanged(false) => {
                if !self.preedit.is_empty() {
                    cx.request_layout();
                }
                self.cancel_composition();
                self.goal_x = None;
                if self.dragging {
                    self.dragging = false;
                    cx.release_pointer();
                }
                return;
            }
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } if self.preedit.is_empty() => {
                let index = self.hit(cx, *pos, origin);
                // A fourth click starts over with a single one.
                match (cx.click_count().max(1) - 1) % 3 + 1 {
                    // A secure field has no visible words: select everything.
                    2 if self.secure => self.editor.select_all(),
                    2 => self.editor.select_word_at(index),
                    3 => {
                        let start = self.editor.line_start(index);
                        let end = self.editor.line_end(index);
                        self.editor.select(start..end);
                    }
                    _ => {
                        let extend = cx.is_focused() && cx.modifiers().shift;
                        self.move_to_pointer(cx, *pos, origin, extend);
                    }
                }
                self.goal_x = None;
                self.dragging = true;
                cx.capture_pointer();
                cx.set_handled();
                false
            }
            Event::PointerMove { pos } if self.dragging && self.preedit.is_empty() => {
                self.move_to_pointer(cx, *pos, origin, true);
                false
            }
            Event::PointerUp {
                button: PointerButton::Primary,
                ..
            } if self.dragging => {
                self.dragging = false;
                cx.release_pointer();
                cx.set_handled();
                return;
            }
            // The press is over without its release: the input was disabled or hidden,
            // another button was released, or another widget took the pointer.
            Event::CaptureLost => {
                self.dragging = false;
                return;
            }
            Event::Text(_) | Event::Composition { .. } | Event::ImeSelect(_) if self.read_only => {
                return;
            }
            Event::Composition { .. } | Event::ImeSelect(_) if self.secure => return,
            Event::ImeSelect(range) => {
                // Only before a composition: the text shown is then the content.
                if self.preedit.is_empty() {
                    let len = self.editor.text().len();
                    self.editor.select(range.start.min(len)..range.end.min(len));
                    self.goal_x = None;
                    cx.request_layout();
                }
                cx.set_handled();
                return;
            }
            Event::Text(input) => {
                self.preedit.clear();
                self.preedit_cursor = None;
                self.goal_x = None;
                piece = self.reading.as_mut().and_then(|r| r.committed(input));
                let changed = self.editor.insert(input);
                cx.set_handled();
                changed
            }
            Event::Composition { text, cursor } => {
                if let Some(reading) = &mut self.reading {
                    reading.composed(text);
                }
                self.preedit = text.clone();
                self.preedit_cursor = cursor.filter(|(start, end)| {
                    *start <= *end && text.is_char_boundary(*start) && text.is_char_boundary(*end)
                });
                cx.request_layout();
                cx.set_handled();
                return;
            }
            Event::KeyDown { key, modifiers } if self.refuses(*key, *modifiers) => {
                // Swallow Cmd+C / Cmd+X in a secure field so nothing else copies.
                if self.secure && modifiers.command {
                    cx.set_handled();
                }
                return;
            }
            Event::KeyDown {
                key: key @ (Key::ArrowLeft | Key::ArrowRight),
                modifiers,
            } if self.secure
                && (modifiers.alt || (modifiers.command && !modifiers.command_is_meta)) =>
            {
                // Word movement would reveal where the hidden words break: go to the end.
                let target = if *key == Key::ArrowLeft {
                    0
                } else {
                    self.editor.text().len()
                };
                self.editor.move_to(target, modifiers.shift);
                cx.set_handled();
                false
            }
            Event::KeyDown {
                key: key @ (Key::Backspace | Key::Delete),
                modifiers,
            } if self.secure
                && !self.editor.has_selection()
                && (modifiers.alt || (modifiers.command && !modifiers.command_is_meta)) =>
            {
                // Deleting a word would reveal where the hidden words break: delete to
                // the end, as the arrows go there.
                let caret = self.editor.caret();
                let range = if *key == Key::Backspace {
                    0..caret
                } else {
                    caret..self.editor.text().len()
                };
                self.editor.select(range);
                cx.set_handled();
                self.editor.backspace(false)
            }
            Event::KeyDown { key, modifiers } => {
                // A key pressed after the composition ended (a cancelled one, as a
                // commit comes without one) starts other input: a character typed
                // with it is not what the kana were converted to.
                if let Some(reading) = &mut self.reading {
                    reading.pending = None;
                }
                let visual = match key {
                    Key::ArrowUp | Key::ArrowDown => {
                        !(modifiers.command && modifiers.command_is_meta)
                    }
                    Key::Home | Key::End => !modifiers.command,
                    _ => false,
                };
                if self.editor.is_multiline() && visual {
                    self.move_vertically(cx, *key, modifiers.shift);
                    cx.set_handled();
                    cx.request_layout();
                    return;
                }
                let caret = self.editor.caret();
                let outcome = self.editor.handle_key(*key, *modifiers, cx.clipboard());
                if self.editor.caret() != caret {
                    self.above_wrap = None;
                }
                if let Some(vertical) = outcome.vertical {
                    let key = if vertical.down {
                        Key::ArrowDown
                    } else {
                        Key::ArrowUp
                    };
                    self.move_vertically(cx, key, vertical.extend);
                    cx.set_handled();
                    cx.request_layout();
                    return;
                }
                if !outcome.handled {
                    return;
                }
                self.goal_x = None;
                cx.set_handled();
                outcome.changed
            }
            _ => return,
        };
        cx.request_layout();
        if changed {
            self.edited = true;
            cx.emit(TextChanged(self.editor.text().to_owned()));
            if let Some(reading) = &mut self.reading {
                let before = reading.text.clone();
                if replaces_all || self.editor.text().is_empty() {
                    reading.text.clear();
                }
                reading.text.extend(piece);
                if reading.text != before {
                    cx.emit(ReadingChanged(reading.text.clone()));
                }
            }
        }
    }

    fn refuses(&self, key: Key, modifiers: crate::event::Modifiers) -> bool {
        let command = |c: char| modifiers.command && key == Key::Char(c);
        if self.secure && (command('c') || command('x')) {
            return true;
        }
        if !self.read_only {
            return false;
        }
        let mac_ctrl = modifiers.control() && !modifiers.command && !modifiers.alt;
        let navigation = matches!(
            key,
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End
        ) || (mac_ctrl && matches!(key, Key::Char('b' | 'f' | 'p' | 'n')));
        !(navigation || command('a') || command('c'))
    }

    /// Moves through the visual lines of the text as it is now, which may have changed
    /// since the last layout.
    fn move_vertically(&mut self, cx: &mut EventCx, key: Key, extend: bool) {
        if self.shaped.layout().is_none() {
            return;
        }
        self.shape(cx.text_store(), self.wrap);
        let Some(layout) = self.shaped.layout() else {
            return;
        };
        let store = cx.text_store();
        let caret = self.caret_in(store, layout);
        let middle = caret.top + caret.height / 2.0;
        let point = match key {
            Key::ArrowUp if caret.top <= 0.0 => {
                self.above_wrap = None;
                self.editor.move_to(0, extend);
                return;
            }
            Key::ArrowUp | Key::ArrowDown => {
                let x = *self.goal_x.get_or_insert(caret.x);
                let y = if key == Key::ArrowUp {
                    middle - caret.height
                } else {
                    middle + caret.height
                };
                (x, y)
            }
            Key::Home => (0.0, middle),
            _ => (f32::MAX / 4.0, middle),
        };
        if matches!(key, Key::Home | Key::End) {
            self.goal_x = None;
        }
        self.move_to_point(store, layout, point, extend);
    }

    fn move_to_pointer(&mut self, cx: &mut EventCx, pos: Point, origin: Point, extend: bool) {
        let Some(layout) = self.layout_now(cx.text_store()) else {
            self.editor.move_to(0, extend);
            return;
        };
        let local = cx.local(pos);
        let point = (local.x - origin.x, local.y - origin.y);
        self.move_to_point(cx.text_store(), layout, point, extend);
    }

    fn hit(&self, cx: &mut EventCx, pos: Point, origin: Point) -> usize {
        let Some(layout) = self.shaped.layout() else {
            return 0;
        };
        if self.showing_placeholder() {
            return 0;
        }
        let local = cx.local(pos);
        let shown = cx
            .text_store()
            .hit(layout, local.x - origin.x, local.y - origin.y);
        self.content_index(shown)
    }

    fn color(&self, cx: &PaintCx) -> Color {
        cx.color(if self.showing_placeholder() {
            Role::Muted.into()
        } else {
            self.text_color.unwrap_or(Role::Text.into())
        })
    }

    /// Draws the caret only when `focused`. `origin` is the text layout's origin.
    pub fn paint(&self, cx: &mut PaintCx, origin: Point, focused: bool) {
        self.paint_colored(cx, origin, focused, self.color(cx));
    }

    pub fn paint_colored(&self, cx: &mut PaintCx, origin: Point, focused: bool, color: Color) {
        let at = |r: &Rect| r.translate(origin.x, origin.y);
        if !self.found_spans.is_empty() || !self.current_spans.is_empty() {
            let found = cx.color(super::find::FOUND);
            let current = cx.color(super::find::FOUND_CURRENT);
            for rect in &self.found_spans {
                cx.rounded_rect(at(rect), 2.0, found, noa_gpui_scene::Border::default());
            }
            for rect in &self.current_spans {
                cx.rounded_rect(at(rect), 2.0, current, noa_gpui_scene::Border::default());
            }
        }
        if focused {
            let selection = cx.color(Role::Selection);
            for rect in &self.selection {
                cx.fill_rect(at(rect), selection);
            }
        }
        if let Some(layout) = self.shaped.layout() {
            let size = self.shaped.size();
            cx.text(
                Rect::new(origin.x, origin.y, size.width, size.height),
                layout,
                color,
            );
        }
        let ink = cx.color(Role::Text);
        let underline = |cx: &mut PaintCx, rect: &Rect, thickness: f32| {
            let r = at(rect);
            cx.fill_rect(
                Rect::new(r.x, r.bottom() - 2.0, r.width.max(1.0), thickness),
                ink,
            );
        };
        for rect in &self.preedit_spans {
            underline(cx, rect, 1.0);
        }
        for rect in &self.clause_spans {
            underline(cx, rect, 2.5);
        }
        // During composition the IME decides whether a cursor is shown.
        let caret_visible = self.preedit.is_empty() || self.preedit_cursor.is_some();
        if focused
            && caret_visible
            && !self.read_only
            && (!self.preedit.is_empty() || !self.editor.has_selection())
        {
            cx.fill_rect(
                Rect::new(
                    origin.x + self.caret.x,
                    origin.y + self.caret.top + 1.0,
                    1.5,
                    self.caret.height - 2.0,
                ),
                ink,
            );
        }
    }

    /// What the input method may ask about the text, for a layout drawn at `origin` in
    /// widget coordinates, as of the last [`Editable::shape`]. `None` for secure text,
    /// which takes no composition.
    pub fn ime_context(&self, text: &TextStore, origin: Point) -> Option<crate::ImeContext> {
        if self.secure || self.read_only {
            return None;
        }
        let Some(layout) = self.shaped.layout() else {
            // Composing before the first layout: only the boxes are missing.
            return (!self.preedit.is_empty()).then(|| crate::ImeContext {
                text: self.preedit.clone(),
                base: self.editor.selection().start,
                selection: self.preedit.len()..self.preedit.len(),
                composition: Some(0..self.preedit.len()),
                ..Default::default()
            });
        };
        if self.showing_placeholder() {
            let caret = Rect::new(origin.x, origin.y, 1.0, self.style.line_height);
            return Some(crate::ImeContext {
                caret,
                ..Default::default()
            });
        }
        let selection = self.editor.selection();
        let (selection, composition) = if self.preedit.is_empty() {
            (selection, None)
        } else {
            let start = selection.start;
            let (from, to) = self
                .preedit_cursor
                .unwrap_or((self.preedit.len(), self.preedit.len()));
            (
                start + from..start + to,
                Some(start..start + self.preedit.len()),
            )
        };
        // Only the caret's paragraph of what is shown: the rest is not copied.
        let content = self.editor.text();
        let replaced = self.editor.selection();
        let start = content[..replaced.start].rfind('\n').map_or(0, |i| i + 1);
        let end = content[replaced.end..]
            .find('\n')
            .map_or(content.len(), |i| replaced.end + i);
        let shown = if self.preedit.is_empty() {
            std::borrow::Cow::Borrowed(&content[start..end])
        } else {
            std::borrow::Cow::Owned(format!(
                "{}{}{}",
                &content[start..replaced.start],
                self.preedit,
                &content[replaced.end..end]
            ))
        };
        Some(crate::ImeContext::of_layout(
            text,
            layout,
            (&shown, start),
            selection,
            composition,
            origin,
        ))
    }

    /// The caret rectangle in widget coordinates, for placing the IME candidate window.
    pub fn input_area(&self, origin: Point) -> Rect {
        Rect::new(
            origin.x + self.caret.x,
            origin.y + self.caret.top,
            1.0,
            self.caret.height,
        )
    }

    pub fn accessibility(&self, node: &mut accesskit::Node) {
        if self.secure {
            node.set_value(BULLET.repeat(self.editor.text().graphemes(true).count()));
        } else {
            node.set_value(self.editor.text().to_owned());
        }
        if self.read_only {
            node.set_read_only();
        }
        if !self.placeholder.is_empty() {
            node.set_placeholder(self.placeholder.clone());
        }
    }

    pub fn removed(&mut self, text: &mut TextStore) {
        self.shaped.release(text);
    }
}

pub(crate) const FIELD_PAD_Y: f32 = 7.0;

/// The scroll position nearest to `scroll_x` that shows the caret at `caret` of a line of
/// `width` in `visible`, with no more room after the line than the caret takes.
pub(crate) fn scrolled_to_caret(scroll_x: f32, caret: f32, width: f32, visible: f32) -> f32 {
    let scroll_x = if caret - scroll_x > visible - 1.0 {
        caret - visible + 1.0
    } else {
        scroll_x.min(caret)
    };
    scroll_x.min((width + 1.0 - visible).max(0.0)).max(0.0)
}

/// A single-line [`Editable`] that scrolls horizontally to keep the caret visible. It is
/// either the whole widget (a text field: [`SingleLine::origin`]) or a field inside a
/// larger one, which says where the field is (a toolbar's search: the `_in` methods).
#[derive(Debug)]
pub(crate) struct SingleLine {
    pub edit: Editable,
    pub width: f32,
    pub scroll_x: f32,
    pub pad_left: f32,
    pub pad_right: f32,
    /// Room inside the padding for fixed text before and after the input (a
    /// [`super::TextField`]'s prefix and suffix), set when measuring.
    pub affix_left: f32,
    pub affix_right: f32,
    /// The border-box width layout gave the field when it differs from
    /// [`SingleLine::width`] (see [`SingleLine::measure_laid`]); `None` uses that width.
    laid_width: Option<f32>,
    /// The border-box height of the last paint: the text line is centred in it, so a
    /// stylesheet `height` or `min-height` keeps the text in the middle of the box.
    laid_height: Option<f32>,
}

impl SingleLine {
    pub fn new(placeholder: String, width: f32, pad: f32) -> Self {
        Self {
            edit: Editable::new(
                crate::text_edit::TextEditor::single_line(),
                placeholder,
                TextStyle::new(14.0),
            ),
            width,
            scroll_x: 0.0,
            pad_left: pad,
            pad_right: pad,
            affix_left: 0.0,
            affix_right: 0.0,
            laid_width: None,
            laid_height: None,
        }
    }

    pub fn box_width(&self) -> f32 {
        self.laid_width.unwrap_or(self.width)
    }

    /// [`SingleLine::measure`] that applies the stylesheet's `font-size`, `font-weight`
    /// and width, so the text scrolls and clips inside the box that is drawn.
    pub fn measure_styled(
        &mut self,
        store: &mut TextStore,
        patch: &StylePatch,
        known_width: Option<f32>,
    ) -> Size {
        self.edit.restyle(store, patch);
        self.measure_laid(store, known_width)
    }

    /// [`SingleLine::measure`] in the border box layout gave the field (narrower than
    /// [`SingleLine::width`] in a narrow container, or changed by a stylesheet).
    pub fn measure_laid(&mut self, store: &mut TextStore, known_width: Option<f32>) -> Size {
        // Layout also measures without a known width (for content sizes): keep the
        // width from the last pass that had one.
        if let Some(width) = known_width {
            self.laid_width = ((width - self.width).abs() > 0.5).then_some(width);
        }
        self.measure(store)
    }

    pub fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: length(self.width),
                height: Dimension::auto(),
            },
            // The width given is the most it takes: in a narrower container (a sheet in a
            // narrow window) it narrows to fit instead of being cut off.
            max_size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            padding: LayoutRect {
                left: length(self.pad_left),
                right: length(self.pad_right),
                top: length(FIELD_PAD_Y),
                bottom: length(FIELD_PAD_Y),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn visible(&self) -> f32 {
        (self.box_width() - self.pad_left - self.pad_right - self.affix_left - self.affix_right)
            .max(1.0)
    }

    pub fn measure(&mut self, store: &mut TextStore) -> Size {
        let size = self.edit.shape(store, None);
        let visible = self.visible();
        self.scroll_x = scrolled_to_caret(self.scroll_x, self.edit.caret().x, size.width, visible);
        Size::new(size.width.min(visible), self.edit.style.line_height)
    }

    /// The top of the text line: centred in the box as last painted.
    pub fn text_y(&self) -> f32 {
        self.origin().y
    }

    /// The text layout's origin in a field that is the whole widget.
    pub fn origin(&self) -> Point {
        self.origin_in(self.whole())
    }

    /// The text layout's origin in `field` (widget coordinates).
    pub fn origin_in(&self, field: Rect) -> Point {
        Point::new(
            field.x + self.pad_left + self.affix_left - self.scroll_x,
            field.y + ((field.height - self.edit.style.line_height) / 2.0).max(0.0),
        )
    }

    /// The field when it is the whole widget, as last painted.
    fn whole(&self) -> Rect {
        let natural = self.edit.style.line_height + 2.0 * FIELD_PAD_Y;
        let height = self.laid_height.unwrap_or(natural);
        Rect::new(0.0, 0.0, self.box_width(), height)
    }

    /// Take the box's height for [`SingleLine::text_y`]; called first in `paint`.
    pub fn fit_height(&mut self, height: f32) {
        self.laid_height = Some(height);
    }

    pub fn paint_text(&self, cx: &mut PaintCx, focused: bool) {
        self.paint_text_in(cx, self.whole(), focused);
    }

    pub fn paint_text_in(&self, cx: &mut PaintCx, field: Rect, focused: bool) {
        let color = self.edit.color(cx);
        self.paint_colored_in(cx, field, focused, color);
    }

    pub fn paint_colored_in(&self, cx: &mut PaintCx, field: Rect, focused: bool, color: Color) {
        cx.push_clip(Rect::new(
            field.x + self.pad_left + self.affix_left - 2.0,
            field.y,
            self.visible() + 4.0,
            field.height,
        ));
        self.edit
            .paint_colored(cx, self.origin_in(field), focused, color);
        cx.pop_clip();
    }

    /// Editing, plus [`TextSubmitted`] on Return (left unhandled, so a default button
    /// still answers it).
    pub fn event(&mut self, cx: &mut EventCx, event: &Event) {
        if let Event::KeyDown {
            key: Key::Enter, ..
        } = event
        {
            cx.emit(TextSubmitted(self.edit.editor.text().to_owned()));
            return;
        }
        let origin = self.origin();
        self.edit.event(cx, event, origin);
    }

    pub fn input_area(&self) -> Rect {
        self.edit.input_area(self.origin())
    }

    pub fn ime_context(&self, text: &TextStore) -> Option<crate::ImeContext> {
        self.edit.ime_context(text, self.origin())
    }

    pub fn cursor(&self, local: Point) -> Option<Cursor> {
        let inside = local.x >= self.pad_left && local.x < self.box_width() - self.pad_right;
        inside.then_some(Cursor::Text)
    }

    /// [`Editable::event`] for a field inside a larger widget, which answers Return itself.
    pub fn event_in(&mut self, cx: &mut EventCx, event: &Event, field: Rect) {
        let origin = self.origin_in(field);
        self.edit.event(cx, event, origin);
    }

    pub fn input_area_in(&self, field: Rect) -> Rect {
        self.edit.input_area(self.origin_in(field))
    }

    pub fn ime_context_in(&self, text: &TextStore, field: Rect) -> Option<crate::ImeContext> {
        self.edit.ime_context(text, self.origin_in(field))
    }
}
