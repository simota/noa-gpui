//! Text is shaped once with cosmic-text and kept in a [`TextStore`]. Draw commands
//! refer to a layout by [`TextLayoutId`], so the display list stays free of text and
//! GPU types. Layout sizes are in logical pixels.

pub use cosmic_text;

use std::borrow::Cow;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use cosmic_text::{
    Align, Attrs, AttrsList, Buffer, BufferLine, Cursor, Family, FontSystem, LayoutRun, LineEnding,
    LineIter, Metrics, Shaping, Style, TextDecoration, UnderlineStyle, Weight, fontdb,
};
use noa_gpui_scene::{Color, Rect, Size, TextLayoutId};

/// The font bundled with the framework (Inter, SIL Open Font License 1.1).
///
/// Lets Latin text render on platforms without system fonts, such as the Web.
pub const BUNDLED_FONT: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");
const BUNDLED_FAMILY: &str = "Inter";

#[derive(Debug, Clone)]
pub struct FontOptions {
    /// BCP 47 locale used for font fallback (for example `"ja-JP"`).
    pub locale: String,
    /// Needed for scripts the bundled font lacks, such as Japanese.
    pub load_system_fonts: bool,
}

impl Default for FontOptions {
    /// The operating system's locale (falling back to `en-US`) and, on native targets,
    /// the system fonts. The locale picks regional glyph variants for shared CJK
    /// characters, so Japanese text falls back to a Japanese font.
    fn default() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let locale = sys_locale::get_locale().unwrap_or_else(|| "en-US".to_owned());
        #[cfg(target_arch = "wasm32")]
        let locale = "en-US".to_owned();
        Self {
            locale,
            load_system_fonts: !cfg!(target_arch = "wasm32"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontFamily(u32);

/// Start is the default. The block is as wide as its widest line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Font size in logical pixels.
    pub font_size: f32,
    /// Line height in logical pixels.
    pub line_height: f32,
    /// CSS-style weight, 100..=900.
    pub weight: u16,
    /// The family; `None` is the default sans-serif (the bundled font).
    pub family: Option<FontFamily>,
    pub italic: bool,
    pub align: TextAlign,
}

impl TextStyle {
    pub fn new(font_size: f32) -> Self {
        Self {
            font_size,
            line_height: (font_size * 1.3).ceil(),
            weight: 400,
            family: None,
            italic: false,
            align: TextAlign::Start,
        }
    }

    pub fn align(self, align: TextAlign) -> Self {
        Self { align, ..self }
    }

    pub fn weight(self, weight: u16) -> Self {
        Self { weight, ..self }
    }

    pub fn family(self, family: FontFamily) -> Self {
        Self {
            family: Some(family),
            ..self
        }
    }

    pub fn italic(self, italic: bool) -> Self {
        Self { italic, ..self }
    }
}

/// The style of bytes `range` of a text made with [`TextStore::create_rich`]. What is
/// `None` comes from the text's [`TextStyle`] (and, for the color, from the color the
/// text is drawn in). Where spans overlap, the later one wins.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextSpan {
    pub range: Range<usize>,
    pub color: Option<Color>,
    /// CSS-style weight, 100..=900.
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    /// Filled behind the glyphs, a line high.
    pub background: Option<Color>,
    /// A line under the glyphs, placed and as thick as the font says.
    pub underline: Option<Color>,
}

impl TextSpan {
    pub fn new(range: Range<usize>) -> Self {
        Self {
            range,
            ..Self::default()
        }
    }

    pub fn color(self, color: Color) -> Self {
        Self {
            color: Some(color),
            ..self
        }
    }

    pub fn weight(self, weight: u16) -> Self {
        Self {
            weight: Some(weight),
            ..self
        }
    }

    pub fn italic(self, italic: bool) -> Self {
        Self {
            italic: Some(italic),
            ..self
        }
    }

    pub fn background(self, color: Color) -> Self {
        Self {
            background: Some(color),
            ..self
        }
    }

    pub fn underline(self, color: Color) -> Self {
        Self {
            underline: Some(color),
            ..self
        }
    }
}

/// What to draw with a layout made by [`TextStore::create_rich`], in layout coordinates:
/// the backgrounds before the text, the underlines after it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextDecorations {
    pub backgrounds: Vec<(Rect, Color)>,
    pub underlines: Vec<(Rect, Color)>,
}

impl TextDecorations {
    pub fn is_empty(&self) -> bool {
        self.backgrounds.is_empty() && self.underlines.is_empty()
    }
}

struct Layout {
    buffer: Buffer,
    size: Size,
    /// Made by [`TextStore::create_rich`]: never copied for plain text.
    rich: bool,
    /// The backgrounds of a rich text's spans, by bytes.
    backgrounds: Vec<(Range<usize>, Color)>,
    /// [`TextStore::fonts`] when it was shaped.
    fonts: u32,
}

/// A glyph cluster: the bytes it shows and its box, a line high.
#[derive(Debug, Clone, PartialEq)]
pub struct Cluster {
    pub bytes: Range<usize>,
    pub rect: Rect,
    /// Laid out right to left: the caret before it is at its right edge.
    pub rtl: bool,
}

impl Cluster {
    /// The caret's x before byte `index` of the cluster (part way across a cluster of
    /// several characters, such as a ligature).
    pub fn caret_x(&self, index: usize) -> f32 {
        let len = (self.bytes.end - self.bytes.start).max(1) as f32;
        let t = (index.clamp(self.bytes.start, self.bytes.end) - self.bytes.start) as f32 / len;
        if self.rtl {
            self.rect.right() - self.rect.width * t
        } else {
            self.rect.x + self.rect.width * t
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretPosition {
    pub x: f32,
    pub top: f32,
    pub height: f32,
}

impl Layout {
    /// Byte offset of each paragraph (cosmic-text `BufferLine`) in the original text.
    fn paragraph_starts(&self) -> Vec<usize> {
        let mut starts = Vec::with_capacity(self.buffer.lines.len());
        let mut offset = 0;
        for line in &self.buffer.lines {
            starts.push(offset);
            offset += line.text().len() + line.ending().as_str().len();
        }
        starts
    }

    /// `index` is clamped; the cursor is in the last paragraph that starts at or before it.
    fn cursor(&self, index: usize) -> Cursor {
        // Walk the paragraphs up to `index` instead of collecting every start: callers
        // ask for many cursors in long texts (one per search match).
        let (mut line, mut start) = (0, 0);
        let mut offset = 0;
        for (i, l) in self.buffer.lines.iter().enumerate() {
            if offset > index {
                break;
            }
            (line, start) = (i, offset);
            offset += l.text().len() + l.ending().as_str().len();
        }
        let text_len = self.buffer.lines.get(line).map_or(0, |l| l.text().len());
        Cursor::new(line, (index - start).min(text_len))
    }

    fn offset(&self, cursor: Cursor) -> usize {
        let lines = &self.buffer.lines;
        if cursor.line >= lines.len() {
            return 0;
        }
        let start: usize = lines[..cursor.line]
            .iter()
            .map(|l| l.text().len() + l.ending().as_str().len())
            .sum();
        start + cursor.index
    }
}

#[derive(Default)]
pub struct TextLayouts {
    slots: Vec<Option<Layout>>,
    free: Vec<u32>,
    /// Zero until read after a modification; nonzero revisions identify content
    /// across stores, since layout IDs themselves are local to one store.
    revision: AtomicU64,
    changes: u64,
}

static NEXT_LAYOUT_REVISION: AtomicU64 = AtomicU64::new(1);

impl TextLayouts {
    /// # Panics
    /// If `id` was removed or never created.
    pub fn buffer(&self, id: TextLayoutId) -> &Buffer {
        &self.get(id).buffer
    }

    /// In logical pixels.
    pub fn size(&self, id: TextLayoutId) -> Size {
        self.get(id).size
    }

    /// Horizontal position (logical pixels) of the caret before byte `index` of the
    /// first line. Positions past the end map to the end of the line.
    pub fn caret_x(&self, id: TextLayoutId, index: usize) -> f32 {
        let Some(run) = self.get(id).buffer.layout_runs().next() else {
            return 0.0;
        };
        for glyph in run.glyphs {
            if index <= glyph.start {
                return glyph.x;
            }
            if index < glyph.end {
                // Inside a multi-byte cluster (ligature): interpolate across it.
                let t = (index - glyph.start) as f32 / (glyph.end - glyph.start) as f32;
                return glyph.x + glyph.w * t;
            }
        }
        run.line_w
    }

    /// Caret geometry before byte `index` of the text (all lines; positions past the end
    /// map to the end). At a soft wrap the caret goes to the start of the next line.
    pub fn caret(&self, id: TextLayoutId, index: usize) -> CaretPosition {
        self.caret_around_wrap(id, index, false)
    }

    /// Like [`TextLayouts::caret`], but at a soft wrap the caret stays at the end of the
    /// line above it, where the End key or a click past that line's text puts it.
    pub fn caret_above_wrap(&self, id: TextLayoutId, index: usize) -> CaretPosition {
        self.caret_around_wrap(id, index, true)
    }

    fn caret_around_wrap(&self, id: TextLayoutId, index: usize, above: bool) -> CaretPosition {
        let layout = self.get(id);
        let cursor = layout.cursor(index);
        let line_height = layout.buffer.metrics().line_height;
        let mut found = None;
        for run in layout.buffer.layout_runs() {
            // Runs come in paragraph order.
            if run.line_i > cursor.line {
                break;
            }
            if run.line_i != cursor.line {
                continue;
            }
            // A cursor at the end of a wrapped run also matches the next run's start,
            // which `above` does not go on to.
            let ends_here = text_end(&run) == Some(cursor.index);
            if let Some(x) = run.cursor_position(&cursor) {
                found = Some(CaretPosition {
                    x,
                    top: run.line_top,
                    height: run.line_height,
                });
                if above || !ends_here {
                    break;
                }
            }
        }
        found.unwrap_or(CaretPosition {
            x: 0.0,
            top: 0.0,
            height: line_height,
        })
    }

    /// The byte index nearest to the point `(x, y)` (layout coordinates).
    pub fn hit(&self, id: TextLayoutId, x: f32, y: f32) -> usize {
        let layout = self.get(id);
        match layout.buffer.hit(x, y.max(0.0)) {
            Some(cursor) => layout.offset(cursor),
            None => layout
                .paragraph_starts()
                .last()
                .zip(layout.buffer.lines.last())
                .map_or(0, |(start, line)| start + line.text().len()),
        }
    }

    /// The glyph clusters overlapping bytes `range`, in text order, each with the bytes
    /// it shows and its box (a line high): what an input method asks to place its
    /// candidate window or to find the character under the pointer.
    pub fn clusters(&self, id: TextLayoutId, range: Range<usize>) -> Vec<Cluster> {
        let layout = self.get(id);
        let lines = &layout.buffer.lines;
        // Paragraph starts, counted up as the runs reach them: the paragraphs before
        // `range` cost an addition each, and those after it nothing.
        let (mut line, mut base) = (0, 0);
        let mut clusters = Vec::new();
        for run in layout.buffer.layout_runs() {
            while line < run.line_i {
                base += lines[line].text().len() + lines[line].ending().as_str().len();
                line += 1;
            }
            if base > range.end {
                break;
            }
            if base + lines[line].text().len() < range.start {
                continue;
            }
            for glyph in run.glyphs {
                let bytes = base + glyph.start..base + glyph.end;
                if bytes.end <= range.start || bytes.start >= range.end {
                    continue;
                }
                // Ligatures and combined characters are one glyph over several
                // characters; a cluster shaped into several glyphs comes once.
                if clusters.last().is_some_and(|c: &Cluster| c.bytes == bytes) {
                    continue;
                }
                clusters.push(Cluster {
                    bytes,
                    rect: Rect::new(glyph.x, run.line_top, glyph.w, run.line_height),
                    rtl: glyph.level.is_rtl(),
                });
            }
        }
        clusters.sort_by_key(|c| c.bytes.start);
        clusters
    }

    /// The backgrounds and underlines of a layout made by [`TextStore::create_rich`];
    /// empty for plain text.
    pub fn decorations(&self, id: TextLayoutId) -> TextDecorations {
        let layout = self.get(id);
        let mut decorations = TextDecorations::default();
        for (range, color) in &layout.backgrounds {
            let rects = self.selection_rects(id, range.start, range.end);
            decorations
                .backgrounds
                .extend(rects.into_iter().map(|r| (r, *color)));
        }
        for run in layout.buffer.layout_runs() {
            for span in run.decorations {
                let data = &span.data;
                let Some(color) = data.text_decoration.underline_color_opt else {
                    continue;
                };
                let glyphs = &run.glyphs[span.glyph_range.clone()];
                // Right-to-left runs keep their glyphs right to left.
                let left = glyphs.iter().map(|g| g.x).fold(f32::INFINITY, f32::min);
                let right = glyphs
                    .iter()
                    .map(|g| g.x + g.w)
                    .fold(f32::NEG_INFINITY, f32::max);
                if right <= left {
                    continue;
                }
                let thickness = (data.underline_metrics.thickness * span.font_size).max(1.0);
                let y = run.line_y - data.underline_metrics.offset * span.font_size;
                decorations.underlines.push((
                    Rect::new(left, y, right - left, thickness),
                    scene_color(color),
                ));
            }
        }
        decorations
    }

    /// Rectangles covering bytes `start..end`, one or more per visual line.
    pub fn selection_rects(&self, id: TextLayoutId, start: usize, end: usize) -> Vec<Rect> {
        let layout = self.get(id);
        let (from, to) = (layout.cursor(start.min(end)), layout.cursor(start.max(end)));
        let mut rects = Vec::new();
        for run in layout.buffer.layout_runs() {
            // Runs come in paragraph order.
            if run.line_i > to.line {
                break;
            }
            if run.line_i < from.line {
                continue;
            }
            for (x, width) in run.highlight(from, to) {
                rects.push(Rect::new(x, run.line_top, width, run.line_height));
            }
            // A selected line break shows as a sliver past the end of the line.
            let ends_paragraph = text_end(&run).is_none_or(|end| end == run.text.len());
            if ends_paragraph && run.line_i >= from.line && run.line_i < to.line {
                rects.push(line_break_rect(&run));
            }
        }
        rects
    }

    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    /// Changes whenever a layout is created, rewrapped or removed, and differs
    /// between stores. Equal revisions identify the same layout content.
    pub fn revision(&self) -> u64 {
        let current = self.revision.load(Ordering::Relaxed);
        if current != 0 {
            return current;
        }
        // Assign once per observed change, rather than for every label shaped
        // while building a frame. Concurrent readers keep the same revision.
        let fresh = NEXT_LAYOUT_REVISION.fetch_add(1, Ordering::Relaxed);
        match self
            .revision
            .compare_exchange(0, fresh, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => fresh,
            Err(numbered) => numbered,
        }
    }

    /// How many times a layout was created, rewrapped or removed in this store.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    fn modified(&mut self) {
        *self.revision.get_mut() = 0;
        self.changes += 1;
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn get(&self, id: TextLayoutId) -> &Layout {
        self.slots[id.0 as usize]
            .as_ref()
            .expect("text layout was removed")
    }

    fn insert(&mut self, layout: Layout) -> TextLayoutId {
        self.modified();
        match self.free.pop() {
            Some(index) => {
                self.slots[index as usize] = Some(layout);
                TextLayoutId(index)
            }
            None => {
                self.slots.push(Some(layout));
                TextLayoutId(self.slots.len() as u32 - 1)
            }
        }
    }
}

pub struct TextStore {
    font_system: FontSystem,
    layouts: TextLayouts,
    family_names: Vec<String>,
    locale: String,
    /// Hints for copying a layout instead of shaping the same text again (labels, table
    /// cells and list rows repeat): indexed by the hash of text, style and wrap width, each
    /// holds the layout last made of them, or [`NO_LAYOUT`]. [`TextStore::reusable`]
    /// checks that the layout really holds that text in that style and width. Small, as
    /// no layout keeps a key: see `recent_place`.
    recent: Vec<u32>,
    /// How many fonts [`TextStore::load_font`] added: a layout shaped with fewer keeps
    /// no paragraphs in [`TextStore::retext`].
    fonts: u32,
}

const NO_LAYOUT: u32 = u32::MAX;

/// Fixed-width families to stand for `monospace`, most preferred first.
const MONOSPACE_FAMILIES: &[&str] = if cfg!(target_os = "macos") {
    &["SF Mono", "Menlo", "Monaco"]
} else if cfg!(windows) {
    &["Cascadia Mono", "Consolas"]
} else {
    &[
        "DejaVu Sans Mono",
        "Noto Sans Mono",
        "Liberation Mono",
        "Ubuntu Mono",
    ]
};

/// Names that ask for the system's interface font, as CSS and AppKit write them.
const SYSTEM_UI_NAMES: &[&str] = &[
    "system-ui",
    ".SystemUIFont",
    "-apple-system",
    "BlinkMacSystemFont",
];

/// Families to stand for `system-ui`, most preferred first. macOS's San Francisco
/// (SFNS.ttf) is a variable font: [`TextStyle::weight`] sets its weight axis.
const SYSTEM_UI_FAMILIES: &[&str] = if cfg!(target_os = "macos") {
    &["System Font", ".SF NS", "Helvetica Neue"]
} else if cfg!(windows) {
    &["Segoe UI Variable Text", "Segoe UI"]
} else {
    &["Cantarell", "Ubuntu", "Noto Sans", "DejaVu Sans"]
};

fn first_loaded<'a>(db: &fontdb::Database, names: &[&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|name| {
        db.faces()
            .any(|face| face.families.iter().any(|(family, _)| family == name))
    })
}

impl TextStore {
    pub fn new(options: FontOptions) -> Self {
        let mut db = fontdb::Database::new();
        // The font is part of the program: read it where it is rather than from a copy.
        db.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(BUNDLED_FONT)));
        if options.load_system_fonts {
            db.load_system_fonts();
        }
        db.set_sans_serif_family(BUNDLED_FAMILY);
        // fontdb's own choice is Courier New, which is not what a terminal or code view
        // on the system looks like.
        if let Some(name) = first_loaded(&db, MONOSPACE_FAMILIES) {
            db.set_monospace_family(name);
        }
        Self {
            font_system: FontSystem::new_with_locale_and_db(options.locale.clone(), db),
            layouts: TextLayouts::default(),
            family_names: Vec::new(),
            locale: options.locale,
            recent: Vec::new(),
            fonts: 0,
        }
    }

    /// Add a font (TrueType or OpenType data) to fall back to for characters the other
    /// fonts lack, such as Japanese on the Web, where no system fonts are loaded.
    ///
    /// Load fonts before laying out text: layouts made earlier keep the glyphs they
    /// were shaped with.
    pub fn load_font(&mut self, data: Vec<u8>) {
        self.font_system
            .db_mut()
            .load_font_source(fontdb::Source::Binary(std::sync::Arc::new(data)));
        // Layouts made so far were shaped without the new font: text made from now on
        // must not copy them (characters they drew as missing may have glyphs now).
        self.recent.fill(NO_LAYOUT);
        self.fonts += 1;
    }

    /// The operating system's locale with [`FontOptions::default`]. Use it to format dates
    /// and numbers the user's way.
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// The names of the loaded font families, sorted and without duplicates.
    pub fn families(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .font_system
            .db()
            .faces()
            .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
            // Hidden system families (".SF NS", ...) are not for choosing.
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort_by_cached_key(|n| n.to_lowercase());
        names.dedup();
        names
    }

    /// The family named `name`, for [`TextStyle::family`]. Text falls back to other fonts
    /// when no loaded font has that name. `monospace` and `serif` stand for the system's
    /// fixed-width and serif fonts: `monospace` is the first of SF Mono, Menlo and
    /// Monaco on macOS, Cascadia Mono and Consolas on Windows, and DejaVu Sans Mono,
    /// Noto Sans Mono, Liberation Mono and Ubuntu Mono elsewhere that is loaded.
    ///
    /// `system-ui` (also `.SystemUIFont`, `-apple-system` and `BlinkMacSystemFont`)
    /// stands for the interface font: San Francisco on macOS, Segoe UI on Windows, and
    /// Cantarell, Ubuntu, Noto Sans or DejaVu Sans elsewhere. When none is loaded (the
    /// Web loads no system fonts) it is the bundled sans-serif font.
    pub fn font_family(&mut self, name: &str) -> FontFamily {
        let name = if SYSTEM_UI_NAMES.contains(&name) {
            first_loaded(self.font_system.db(), SYSTEM_UI_FAMILIES).unwrap_or(BUNDLED_FAMILY)
        } else {
            name
        };
        // The generic families go by the name of the font they stand for: for generic
        // monospace, cosmic-text prefers monospaced fallback fonts, and may pick one
        // without outlines (macOS's GB18030 Bitmap) whose glyphs have no width.
        let generic = match name {
            "monospace" => Some(fontdb::Family::Monospace),
            "serif" => Some(fontdb::Family::Serif),
            _ => None,
        };
        // Borrowed from the font database: only a newly registered name is copied.
        let name = match generic {
            Some(ref generic) => self.font_system.db().family_name(generic),
            None => name,
        };
        let index = match self.family_names.iter().position(|n| n == name) {
            Some(index) => index,
            None => {
                self.family_names.push(name.to_owned());
                self.family_names.len() - 1
            }
        };
        FontFamily(index as u32)
    }

    pub fn family_name(&self, family: FontFamily) -> &str {
        &self.family_names[family.0 as usize]
    }

    /// Lines wrap at `max_width` logical pixels if given.
    pub fn create(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> TextLayoutId {
        let text = &*in_one_bidi_paragraph(text);
        let place = self.recent_place(text, style, max_width);
        let attrs = attrs_of(&self.family_names, style);
        // The same text in the same style and width is laid out the same way: copy a
        // layout that holds it rather than shape it again (a tenth of the work).
        if let Some(place) = place
            && let Some(layout) = self.reusable(self.recent[place], text, &attrs, style, max_width)
        {
            let copy = Layout {
                buffer: layout.buffer.clone(),
                size: layout.size,
                rich: false,
                backgrounds: Vec::new(),
                fonts: layout.fonts,
            };
            return self.layouts.insert(copy);
        }
        // `Buffer::new` would shape an empty text first, only for `set_text` to replace
        // it: start empty, as the text is set and shaped right below.
        let mut buffer = Buffer::new_empty(Metrics::new(style.font_size, style.line_height));
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        let size = lay_out(&mut buffer, &mut self.font_system, style.align, max_width);
        let id = self.layouts.insert(Layout {
            buffer,
            size,
            rich: false,
            backgrounds: Vec::new(),
            fonts: self.fonts,
        });
        if let Some(place) = place {
            self.recent[place] = id.0;
        }
        id
    }

    /// Like [`TextStore::create`], with `spans` styling parts of the text: a line of
    /// highlighted code in one layout. Draw its [`TextLayouts::decorations`] with it.
    ///
    /// Span ranges are clamped to the text and to character boundaries.
    ///
    /// A span's color is drawn as given: the GPU renderer does not apply the draw
    /// command's alpha to it, so fading the text (as an overlay appears) leaves the
    /// colored spans opaque.
    pub fn create_rich(
        &mut self,
        text: &str,
        spans: &[TextSpan],
        style: TextStyle,
        max_width: Option<f32>,
    ) -> TextLayoutId {
        let text = &*in_one_bidi_paragraph(text);
        let attrs = attrs_of(&self.family_names, style);
        let at_char = |i: usize| {
            let mut i = i.min(text.len());
            while !text.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        let spans: Vec<TextSpan> = spans
            .iter()
            .map(|s| TextSpan {
                range: at_char(s.range.start)..at_char(s.range.end),
                ..s.clone()
            })
            .filter(|s| s.range.start < s.range.end)
            .collect();
        let mut cuts: Vec<usize> = spans
            .iter()
            .flat_map(|s| [s.range.start, s.range.end])
            .chain([0, text.len()])
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let pieces: Vec<(Range<usize>, Attrs)> = cuts
            .windows(2)
            .map(|w| {
                let piece = w[0]..w[1];
                let mut piece_attrs = attrs.clone();
                for span in spans
                    .iter()
                    .filter(|s| s.range.start <= piece.start && piece.end <= s.range.end)
                {
                    piece_attrs = styled(piece_attrs, span);
                }
                (piece, piece_attrs)
            })
            .collect();
        let mut buffer = Buffer::new_empty(Metrics::new(style.font_size, style.line_height));
        // `Buffer::set_rich_text` leaves out an empty last line and takes every line
        // ending for one byte.
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        style_lines(&mut buffer.lines, &attrs, &pieces);
        let size = lay_out(&mut buffer, &mut self.font_system, style.align, max_width);
        // Each piece takes the background of the last span over it that has one;
        // neighbours of one color are one range, and transparent ones none.
        let mut backgrounds: Vec<(Range<usize>, Color)> = Vec::new();
        for piece in cuts.windows(2).map(|w| w[0]..w[1]) {
            let Some(color) = spans
                .iter()
                .rev()
                .filter(|s| s.range.start <= piece.start && piece.end <= s.range.end)
                .find_map(|s| s.background)
                .filter(|c| c.a > 0.0)
            else {
                continue;
            };
            match backgrounds.last_mut() {
                Some((range, last)) if range.end == piece.start && *last == color => {
                    range.end = piece.end;
                }
                _ => backgrounds.push((piece, color)),
            }
        }
        self.layouts.insert(Layout {
            buffer,
            size,
            rich: true,
            backgrounds,
            fonts: self.fonts,
        })
    }

    /// Where [`TextStore::recent`] keeps a layout of `text` in `style` wrapped at
    /// `max_width`, after making room for one more layout; `None` for text that is not
    /// copied (see [`TextStore::reusable`]).
    fn recent_place(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
    ) -> Option<usize> {
        if style.align != TextAlign::Start {
            return None;
        }
        // A place for every four layouts (at most two bytes each), and 1 KiB in all for
        // a few layouts: repeated texts are mostly made close together (a column's
        // cells, a list's rows). The old places' keys are not known, so they start over
        // empty.
        let wanted = ((self.layouts.len() + 1).next_power_of_two() / 4).max(256);
        if self.recent.len() < wanted {
            // Freed first: never two tables at once.
            self.recent = Vec::new();
            self.recent = vec![NO_LAYOUT; wanted];
        }
        let TextStyle {
            font_size,
            line_height,
            weight,
            family,
            italic,
            align: _,
        } = style;
        let mut hasher = KeyHasher::default();
        (
            text,
            font_size.to_bits(),
            line_height.to_bits(),
            weight,
            family,
            italic,
            max_width.map(f32::to_bits),
        )
            .hash(&mut hasher);
        Some(hasher.finish() as usize & (self.recent.len() - 1))
    }

    /// Layout `id` if it is what [`TextStore::create`] makes of `text` in `style` (whose
    /// attributes are `attrs`) at `max_width`: of start-aligned text, the width the
    /// buffer wraps at is `max_width`, which tells the layout's wrap width.
    fn reusable(
        &self,
        id: u32,
        text: &str,
        attrs: &Attrs,
        style: TextStyle,
        max_width: Option<f32>,
    ) -> Option<&Layout> {
        let layout = self.layouts.slots.get(id as usize)?.as_ref()?;
        let buffer = &layout.buffer;
        // The buffer keeps the width clamped as `lay_out` set it.
        (style.align == TextAlign::Start
            && !layout.rich
            && buffer.size().0 == max_width.map(|w| w.max(0.0))
            && made_with_style(buffer, attrs, style)
            && holds_text(buffer, text))
        .then_some(layout)
    }

    /// Give layout `id` the text `text`, shaping again only the paragraphs that differ
    /// from those it holds (an edit in a long text changes one or a few). Afterwards the
    /// layout is the one [`TextStore::create`] makes for `text` and `style` at
    /// `max_width`: cosmic-text shapes and lays out each paragraph on its own, from its
    /// text, its attributes and the buffer's width, metrics and alignment, and those of
    /// the paragraphs kept are unchanged.
    ///
    /// Returns `false`, changing nothing, when `id` was made in another style, by
    /// [`TextStore::create_rich`], or before a [`TextStore::load_font`] (its glyphs may
    /// lack the new font): then the text has to be shaped anew.
    pub fn retext(
        &mut self,
        id: TextLayoutId,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
    ) -> bool {
        let text = &*in_one_bidi_paragraph(text);
        let attrs = attrs_of(&self.family_names, style);
        let layout = self.layouts.slots[id.0 as usize]
            .as_mut()
            .expect("text layout was removed");
        if layout.rich
            || layout.fonts != self.fonts
            || !made_with_style(&layout.buffer, &attrs, style)
        {
            return false;
        }
        let lines = &mut layout.buffer.lines;
        let (head, start, tail, paragraphs) = changed_paragraphs(lines, text);
        let fresh = paragraphs.iter().map(|(range, ending)| {
            BufferLine::new(
                &text[range.clone()],
                *ending,
                AttrsList::new(&attrs),
                Shaping::Advanced,
            )
        });
        debug_assert!(paragraphs.first().is_none_or(|(r, _)| r.start == start));
        let end = lines.len() - tail;
        lines.splice(head..end, fresh);
        let fresh = head..lines.len() - tail;
        if line_align(style.align).is_some() {
            // `lay_out` aligns the lines inside the widest one, which may have changed:
            // start from unaligned lines, as `create` does.
            for line in lines.iter_mut() {
                line.set_align(None);
            }
        }
        // `shape_until_scroll` only redoes lines it was told about (or invalidated
        // ones) and stops reading layouts at the first line without one: lay the new
        // lines out here. A change of width below lays every line out again.
        for line in fresh {
            layout.buffer.line_layout(&mut self.font_system, line);
        }
        layout.size = lay_out(
            &mut layout.buffer,
            &mut self.font_system,
            style.align,
            max_width,
        );
        self.layouts.modified();
        true
    }

    /// Lay the text of `id` out again for another `max_width`, keeping its shaped glyphs
    /// (finding them is most of the work of [`TextStore::create`]). Afterwards the
    /// layout is the one `create` makes for the same text and `style` at `max_width`.
    ///
    /// Returns `false`, changing nothing, when `id` was created with another style:
    /// that text has to be shaped again.
    ///
    /// # Panics
    /// If `id` was removed or never created.
    pub fn rewrap(&mut self, id: TextLayoutId, style: TextStyle, max_width: Option<f32>) -> bool {
        let layout = self.layouts.slots[id.0 as usize]
            .as_ref()
            .expect("text layout was removed");
        if !made_with_style(&layout.buffer, &attrs_of(&self.family_names, style), style) {
            return false;
        }
        let layout = self.layouts.slots[id.0 as usize]
            .as_mut()
            .expect("text layout was removed");
        let buffer = &mut layout.buffer;
        for line in &mut buffer.lines {
            line.set_align(None);
        }
        layout.size = lay_out(buffer, &mut self.font_system, style.align, max_width);
        for line in &mut buffer.lines {
            // A narrower width before this one left room for its many lines: keep no
            // more than a layout made by `create` has.
            let spare = line.layout_opt().is_some_and(|lines| {
                let fresh = match lines.len() {
                    0 | 1 => 1,
                    n => n.next_power_of_two().max(4),
                };
                lines.capacity() > fresh
            });
            if spare {
                *line = line.clone();
            }
        }
        self.layouts.modified();
        true
    }

    /// Drop a layout. Its id may be reused by a later [`TextStore::create`].
    pub fn remove(&mut self, id: TextLayoutId) {
        let slot = &mut self.layouts.slots[id.0 as usize];
        if slot.take().is_some() {
            self.layouts.free.push(id.0);
            self.layouts.modified();
        }
    }

    pub fn size(&self, id: TextLayoutId) -> Size {
        self.layouts.size(id)
    }

    pub fn caret_x(&self, id: TextLayoutId, index: usize) -> f32 {
        self.layouts.caret_x(id, index)
    }

    pub fn caret(&self, id: TextLayoutId, index: usize) -> CaretPosition {
        self.layouts.caret(id, index)
    }

    pub fn caret_above_wrap(&self, id: TextLayoutId, index: usize) -> CaretPosition {
        self.layouts.caret_above_wrap(id, index)
    }

    pub fn hit(&self, id: TextLayoutId, x: f32, y: f32) -> usize {
        self.layouts.hit(id, x, y)
    }

    pub fn selection_rects(&self, id: TextLayoutId, start: usize, end: usize) -> Vec<Rect> {
        self.layouts.selection_rects(id, start, end)
    }

    pub fn clusters(&self, id: TextLayoutId, range: Range<usize>) -> Vec<Cluster> {
        self.layouts.clusters(id, range)
    }

    pub fn decorations(&self, id: TextLayoutId) -> TextDecorations {
        self.layouts.decorations(id)
    }

    pub fn layouts(&self) -> &TextLayouts {
        &self.layouts
    }

    /// The renderer needs both at once.
    pub fn split_mut(&mut self) -> (&mut FontSystem, &TextLayouts) {
        (&mut self.font_system, &self.layouts)
    }
}

/// `text` with characters as long, but that separate no paragraphs, for those that do in
/// the Unicode bidirectional algorithm and not in cosmic-text: it splits only at `\r`
/// and `\n`, and panics on a line of paragraphs in both directions.
fn in_one_bidi_paragraph(text: &str) -> Cow<'_, str> {
    let alike = |c: char| match c {
        '\u{1c}'..='\u{1e}' => Some('\u{1f}'),
        '\u{85}' => Some('\u{a0}'),
        '\u{2029}' => Some('\u{2028}'),
        _ => None,
    };
    if text.contains(|c| alike(c).is_some()) {
        Cow::Owned(text.chars().map(|c| alike(c).unwrap_or(c)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

/// The cosmic-text attributes of `style` (its size and alignment are not among them).
fn attrs_of(family_names: &[String], style: TextStyle) -> Attrs<'_> {
    let family = match style.family {
        Some(family) => Family::Name(&family_names[family.0 as usize]),
        None => Family::SansSerif,
    };
    Attrs::new()
        .family(family)
        .weight(Weight(style.weight))
        .style(if style.italic {
            Style::Italic
        } else {
            Style::Normal
        })
}

/// `attrs` with what `span` sets.
fn styled<'a>(attrs: Attrs<'a>, span: &TextSpan) -> Attrs<'a> {
    let mut attrs = attrs;
    if let Some(color) = span.color {
        let [r, g, b, a] = color.to_rgba8();
        attrs = attrs.color(cosmic_text::Color::rgba(r, g, b, a));
    }
    if let Some(weight) = span.weight {
        attrs = attrs.weight(Weight(weight));
    }
    if let Some(italic) = span.italic {
        attrs = attrs.style(if italic { Style::Italic } else { Style::Normal });
    }
    if let Some(color) = span.underline {
        let [r, g, b, a] = color.to_rgba8();
        attrs.text_decoration = TextDecoration {
            underline: UnderlineStyle::Single,
            underline_color_opt: Some(cosmic_text::Color::rgba(r, g, b, a)),
            ..attrs.text_decoration
        };
    }
    attrs
}

fn scene_color(color: cosmic_text::Color) -> Color {
    let [r, g, b, a] = color.as_rgba().map(|c| f32::from(c) / 255.0);
    Color::rgba(r, g, b, a)
}

/// Hashes the key of a layout in [`TextStore::recent`] by mixing in a word at a time.
/// What it hashes may be typed by the user, but colliding keys only take each other's
/// place there: nothing is chained or compared at length.
#[derive(Default)]
struct KeyHasher(u64);

impl KeyHasher {
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl Hasher for KeyHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for &chunk in chunks {
            self.mix(u64::from_le_bytes(chunk));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.mix(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.mix(u64::from(value));
    }

    fn write_u16(&mut self, value: u16) {
        self.mix(u64::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.mix(u64::from(value));
    }

    fn write_u64(&mut self, value: u64) {
        self.mix(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.mix(value as u64);
    }

    fn finish(&self) -> u64 {
        // Places are taken from the low bits: give them the well-mixed high half too.
        self.0 ^ (self.0 >> 32)
    }
}

fn made_with_style(buffer: &Buffer, attrs: &Attrs, style: TextStyle) -> bool {
    buffer.metrics() == Metrics::new(style.font_size, style.line_height)
        && buffer.lines.first().is_some_and(|line| {
            line.align() == line_align(style.align) && line.attrs_list().defaults() == *attrs
        })
}

/// Whether the paragraphs of `buffer`, with their line endings, are exactly `text`.
fn holds_text(buffer: &Buffer, text: &str) -> bool {
    let mut rest = text;
    for line in &buffer.lines {
        let Some(after) = rest
            .strip_prefix(line.text())
            .and_then(|after| after.strip_prefix(line.ending().as_str()))
        else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

/// Which paragraphs of `lines` (a buffer's, made by `Buffer::set_text`) to keep for the
/// text `text`, and the new paragraphs between them, as `set_text` would split `text`:
/// `(head, start, tail, middle)` keeps the first `head` and the last `tail` lines, and
/// puts the paragraphs `middle` (byte ranges of `text` and their endings, the first at
/// byte `start`) between them. Only the bytes around the edit are split: a text of many
/// paragraphs edited in one is compared, not split again.
fn changed_paragraphs(
    lines: &[BufferLine],
    text: &str,
) -> (usize, usize, usize, Vec<(Range<usize>, LineEnding)>) {
    let bytes = text.as_bytes();
    let old_len: usize = lines
        .iter()
        .map(|l| l.text().len() + l.ending().as_str().len())
        .sum();
    // The bytes the old text and `text` start with in common.
    let mut same = 0;
    for line in lines {
        let mut whole = true;
        for part in [line.text().as_bytes(), line.ending().as_str().as_bytes()] {
            let theirs = &bytes[same.min(bytes.len())..(same + part.len()).min(bytes.len())];
            let n = common_prefix(part, theirs);
            same += n;
            if n < part.len() {
                whole = false;
                break;
            }
        }
        if !whole {
            break;
        }
    }
    // `set_text` splits a line where its ending starts, looking at the two bytes there
    // (`\r\n` and `\n\r` are one ending each). A line is the same in `text` when those
    // bytes are the same too; the last line (no ending) may go on in `text`.
    let mut head = 0;
    let mut start = 0;
    for line in lines {
        if line.ending() == LineEnding::None || start + line.text().len() + 2 > same {
            break;
        }
        start += line.text().len() + line.ending().as_str().len();
        head += 1;
    }
    // The bytes both end with, after the kept head.
    let room = old_len.min(text.len()) - start;
    let mut suffix = 0;
    'lines: for line in lines[head..].iter().rev() {
        for part in [line.ending().as_str().as_bytes(), line.text().as_bytes()] {
            let end = text.len() - suffix;
            let theirs = &bytes[end - part.len().min(end)..end];
            let n = common_suffix(part, theirs);
            suffix += n;
            if n < part.len() {
                break 'lines;
            }
        }
    }
    let suffix = suffix.min(room);
    // Split `text` from the head on, until a paragraph starts in the common end where an
    // old line starts: from there on the split is the old one, shifted.
    let shift = text.len() as isize - old_len as isize;
    let synced_from = text.len() - suffix;
    let mut old_start = start;
    let mut old_line = head;
    let mut middle = Vec::new();
    for (range, ending) in LineIter::new(&text[start..]) {
        let at = start + range.start;
        if at >= synced_from && at > start {
            let wanted = (at as isize - shift) as usize;
            while old_line < lines.len() && old_start < wanted {
                old_start += lines[old_line].text().len() + lines[old_line].ending().as_str().len();
                old_line += 1;
            }
            if old_start == wanted && old_line < lines.len() {
                return (head, start, lines.len() - old_line, middle);
            }
        }
        middle.push((at..start + range.end, ending));
    }
    if middle
        .last()
        .map_or(LineEnding::default(), |(_, ending)| *ending)
        != LineEnding::None
    {
        middle.push((text.len()..text.len(), LineEnding::None));
    }
    (head, start, 0, middle)
}

fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    if a[..n] == b[..n] {
        return n;
    }
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

fn common_suffix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    if a[a.len() - n..] == b[b.len() - n..] {
        return n;
    }
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

/// How cosmic-text lines up the lines of a text aligned as `align`: on its own for
/// [`TextAlign::Start`].
fn line_align(align: TextAlign) -> Option<Align> {
    match align {
        TextAlign::Start => None,
        TextAlign::Center => Some(Align::Center),
        TextAlign::End => Some(Align::End),
    }
}

/// The byte of its paragraph where the text of `run` ends; `None` without glyphs. In
/// mixed directions the last glyph drawn need not be the last of the text.
fn text_end(run: &LayoutRun) -> Option<usize> {
    run.glyphs.iter().map(|g| g.end).max()
}

/// The sliver a selected line break shows as: after the glyphs, in the direction the
/// paragraph reads.
fn line_break_rect(run: &LayoutRun) -> Rect {
    const WIDTH: f32 = 6.0;
    let x = if run.glyphs.is_empty() {
        run.line_w
    } else if run.rtl {
        run.glyphs.iter().map(|g| g.x).fold(f32::INFINITY, f32::min) - WIDTH
    } else {
        run.glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max)
    };
    Rect::new(x, run.line_top, WIDTH, run.line_height)
}

/// Give each part of the text in `pieces`, which are in order, its attributes.
fn style_lines(lines: &mut [BufferLine], attrs: &Attrs, pieces: &[(Range<usize>, Attrs)]) {
    let mut start = 0;
    let mut first = 0;
    for line in lines {
        let end = start + line.text().len();
        let mut list = AttrsList::new(attrs);
        while first < pieces.len() && pieces[first].0.end <= start {
            first += 1;
        }
        for (range, piece_attrs) in &pieces[first..] {
            if range.start >= end {
                break;
            }
            if *piece_attrs != *attrs {
                let shown = range.start.max(start) - start..range.end.min(end) - start;
                list.add_span(shown, piece_attrs);
            }
        }
        line.set_attrs_list(list);
        start = end + line.ending().as_str().len();
    }
}

fn lay_out(
    buffer: &mut Buffer,
    font_system: &mut FontSystem,
    align: TextAlign,
    max_width: Option<f32>,
) -> Size {
    buffer.set_size(max_width, None);
    buffer.shape_until_scroll(font_system, false);
    let mut size = measure(buffer);
    if let Some(align) = line_align(align) {
        // Line the lines up inside the widest one, so that the block is exactly as
        // wide as its text. (Lines that fit the wrap width also fit this.)
        for line in &mut buffer.lines {
            line.set_align(Some(align));
        }
        buffer.set_size(Some(size.width), None);
        buffer.shape_until_scroll(font_system, false);
        size = measure(buffer);
    }
    size
}

fn measure(buffer: &Buffer) -> Size {
    let mut width: f32 = 0.0;
    let mut height: f32 = 0.0;
    for run in buffer.layout_runs() {
        width = width.max(run.line_w);
        height = height.max(run.line_top + run.line_height);
    }
    Size::new(width.ceil(), height.ceil())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `changed_paragraphs` keeps lines and splits only the middle: the lines it gives
    /// must be those `Buffer::set_text` makes of the new text, text and ending, for
    /// texts made mostly of line endings (where `\r\n` and `\n\r` join or split with an
    /// edit next to them), every pair of such texts up to four bytes, and random edits.
    #[test]
    fn edited_paragraphs_are_split_as_set_text_splits_them() {
        let split = |text: &str| {
            let mut buffer = Buffer::new_empty(Metrics::new(10.0, 12.0));
            buffer.set_text(text, &Attrs::new(), Shaping::Basic, None);
            buffer
                .lines
                .iter()
                .map(|l| (l.text().to_owned(), l.ending()))
                .collect::<Vec<_>>()
        };
        let check = |old: &str, new: &str| {
            let mut buffer = Buffer::new_empty(Metrics::new(10.0, 12.0));
            buffer.set_text(old, &Attrs::new(), Shaping::Basic, None);
            let lines = &buffer.lines;
            let (head, start, tail, middle) = changed_paragraphs(lines, new);
            let mut got: Vec<(String, LineEnding)> = lines[..head]
                .iter()
                .map(|l| (l.text().to_owned(), l.ending()))
                .collect();
            if let Some((range, _)) = middle.first() {
                assert_eq!(range.start, start, "{old:?} -> {new:?}");
            }
            got.extend(middle.iter().map(|(r, e)| (new[r.clone()].to_owned(), *e)));
            got.extend(
                lines[lines.len() - tail..]
                    .iter()
                    .map(|l| (l.text().to_owned(), l.ending())),
            );
            assert_eq!(
                got,
                split(new),
                "{old:?} -> {new:?} (head {head}, tail {tail})"
            );
        };
        let alphabet = ["a", "\r", "\n", "é"];
        let mut all = vec![String::new()];
        for _ in 0..4 {
            let longer: Vec<String> = all
                .iter()
                .filter(|t| t.chars().count() == all.last().unwrap().chars().count())
                .flat_map(|t| alphabet.iter().map(move |c| format!("{t}{c}")))
                .collect();
            all.extend(longer);
        }
        for old in &all {
            for new in &all {
                check(old, new);
            }
        }
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: usize| {
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            (x.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 16) as usize % n
        };
        let pieces = ["ab", "\r", "\n", "\r\n", "\n\r", "x", "日本", ""];
        for _ in 0..20_000 {
            let old: String = (0..next(30)).map(|_| pieces[next(pieces.len())]).collect();
            let mut new = old.clone();
            for _ in 0..1 + next(2) {
                let mut at = next(new.len() + 1);
                while !new.is_char_boundary(at) {
                    at -= 1;
                }
                let mut to = (at + next(4)).min(new.len());
                while !new.is_char_boundary(to) {
                    to += 1;
                }
                let inserted: String = (0..next(3)).map(|_| pieces[next(pieces.len())]).collect();
                new.replace_range(at..to, &inserted);
            }
            check(&old, &new);
        }
    }

    #[test]
    fn layout_key_hashes_preserve_full_words_and_partial_tails() {
        // Captured values: they pin cache placement, so a rewrite of the hasher must
        // reproduce them.
        let bytes: Vec<u8> = (0..=u8::MAX).collect();
        for (len, expected) in [
            (0, 0x0000_0000_0000_0000),
            (1, 0x0000_0000_0000_0000),
            (7, 0xb17e_f0dc_30d8_e5dc),
            (8, 0x447e_f0dc_c5d8_e5dc),
            (9, 0x62b3_8a04_bbc4_aa04),
            (15, 0xe2b7_a68e_a5e6_7b8e),
            (16, 0xa7b7_a68e_e0e6_7b8e),
            (17, 0x748e_5772_2100_4726),
            (63, 0x86d8_90c5_407b_6716),
            (64, 0x5dd8_90c5_9b7b_6716),
            (65, 0xd08c_14f9_4589_4d7e),
            (255, 0x3c7d_f993_6c67_ef94),
            (256, 0xb97d_f993_e967_ef94),
        ] {
            let mut hash = KeyHasher::default();
            hash.write(&bytes[..len]);
            assert_eq!(hash.finish(), expected, "{len} bytes");
        }
    }

    fn store() -> TextStore {
        TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        })
    }

    #[test]
    fn families_are_listed_and_named_families_shape_differently() {
        let mut store = store();
        assert_eq!(store.families(), vec![BUNDLED_FAMILY.to_owned()]);
        let inter = store.font_family(BUNDLED_FAMILY);
        assert_eq!(store.font_family(BUNDLED_FAMILY), inter, "registered once");
        assert_eq!(store.family_name(inter), BUNDLED_FAMILY);
        let plain = store.create("Wide text", TextStyle::new(20.0), None);
        let named = store.create("Wide text", TextStyle::new(20.0).family(inter), None);
        assert_eq!(store.size(plain), store.size(named), "Inter is the default");
        let bold = store.create("Wide text", TextStyle::new(20.0).weight(700), None);
        assert!(store.size(bold).width > store.size(plain).width);
    }

    fn placed(store: &TextStore, id: TextLayoutId) -> String {
        let runs: Vec<String> = store
            .layouts()
            .buffer(id)
            .layout_runs()
            .map(|run| {
                format!(
                    "{} {} {} {} {} {:?}",
                    run.line_i, run.line_y, run.line_top, run.line_height, run.line_w, run.glyphs
                )
            })
            .collect();
        format!("{:?} {}", store.size(id), runs.join("\n"))
    }

    fn line_room(store: &TextStore, id: TextLayoutId) -> Vec<usize> {
        let lines = &store.layouts().buffer(id).lines;
        lines
            .iter()
            .map(|line| line.layout_opt().expect("laid out").capacity())
            .collect()
    }

    #[test]
    fn rewrapping_gives_the_layout_of_a_new_text_at_that_width() {
        let mut store = store();
        let texts = [
            "The quick brown fox jumps over the lazy dog, again and again and again.",
            "one\ntwo words\r\n\nthe fourth paragraph is the longest of them all",
            "left \u{5d0}\u{5d1}\u{5d2} \u{627}\u{644}\u{639} right, office affine fi",
            "",
        ];
        let widths = [
            Some(0.0),
            Some(120.0),
            None,
            Some(63.5),
            Some(0.0),
            Some(4000.0),
            Some(120.0),
        ];
        let aligns = [TextAlign::Start, TextAlign::Center, TextAlign::End];
        for text in texts {
            for align in aligns {
                let style = TextStyle::new(15.0).weight(600).align(align);
                let id = store.create(text, style, None);
                for width in widths {
                    let revision = store.layouts().revision();
                    assert!(store.rewrap(id, style, width));
                    assert_ne!(store.layouts().revision(), revision, "the layout changed");
                    let fresh = store.create(text, style, width);
                    assert_eq!(
                        placed(&store, id),
                        placed(&store, fresh),
                        "{text:?} {align:?} at {width:?}"
                    );
                    for (kept, new) in line_room(&store, id).iter().zip(line_room(&store, fresh)) {
                        assert!(*kept <= new, "{text:?} at {width:?}: {kept} > {new}");
                    }
                    store.remove(fresh);
                }
                store.remove(id);
            }
        }
        assert!(store.layouts().is_empty());
    }

    #[test]
    fn rewrapping_refuses_a_layout_of_another_style() {
        let mut store = store();
        let inter = store.font_family(BUNDLED_FAMILY);
        let style = TextStyle::new(16.0);
        let others = [
            TextStyle::new(17.0),
            TextStyle {
                line_height: 30.0,
                ..style
            },
            style.weight(700),
            style.italic(true),
            style.family(inter),
            style.align(TextAlign::Center),
            style.align(TextAlign::End),
        ];
        for other in others {
            let id = store.create("some words to wrap", style, None);
            let (before, revision) = (placed(&store, id), store.layouts().revision());
            assert!(!store.rewrap(id, other, Some(40.0)), "{other:?}");
            assert_eq!(placed(&store, id), before, "left as it was");
            assert_eq!(store.layouts().revision(), revision);
            let id = store.create("some words to wrap", other, None);
            assert!(!store.rewrap(id, style, Some(40.0)), "{other:?}");
            assert!(store.rewrap(id, other, Some(40.0)), "{other:?}");
        }
    }

    #[test]
    fn measures_single_line() {
        let mut store = store();
        let id = store.create("Hello", TextStyle::new(16.0), None);
        let size = store.size(id);
        assert!(size.width > 20.0 && size.width < 60.0, "{size:?}");
        assert_eq!(size.height, TextStyle::new(16.0).line_height);
    }

    #[test]
    fn wraps_at_max_width() {
        let mut store = store();
        let style = TextStyle::new(16.0);
        let id = store.create("one two three four five six", style, Some(60.0));
        let size = store.size(id);
        assert!(size.width <= 60.0, "{size:?}");
        assert!(size.height >= style.line_height * 3.0, "{size:?}");
    }

    #[test]
    fn carets_hits_and_selections_span_lines() {
        let mut store = store();
        let style = TextStyle::new(16.0);
        let text = "ab\ncd\r\nef";
        let id = store.create(text, style, None);
        let c = |i| store.caret(id, i);
        assert_eq!(c(0).top, 0.0);
        assert_eq!(c(0).x, 0.0);
        assert!(c(2).x > c(1).x);
        // After "ab\n": start of the second line.
        assert_eq!((c(3).x, c(3).top), (0.0, style.line_height));
        // After "cd\r\n" (two-byte ending): start of the third line.
        assert_eq!((c(7).x, c(7).top), (0.0, style.line_height * 2.0));
        assert_eq!(c(99).top, style.line_height * 2.0, "past the end clamps");

        for i in [0, 1, 2, 3, 4, 5, 7, 8, 9] {
            let p = c(i);
            assert_eq!(store.hit(id, p.x + 0.1, p.top + 2.0), i, "byte {i}");
        }
        assert_eq!(store.hit(id, 500.0, 500.0), text.len());

        let rects = store.selection_rects(id, 1, 8);
        let tops: Vec<f32> = rects.iter().map(|r| r.y).collect();
        assert!(tops.contains(&0.0) && tops.contains(&(style.line_height * 2.0)));
        assert!(rects.iter().all(|r| r.width > 0.0));
    }

    #[test]
    fn cursors_and_offsets_agree_with_the_paragraph_starts() {
        let mut store = store();
        let text = "one two three four\n\nfünf sechs sieben\r\n\r\nacht neun zehn elf zwölf\n";
        let id = store.create(text, TextStyle::new(16.0), Some(60.0));
        let layout = store.layouts.get(id);
        let starts = layout.paragraph_starts();
        for index in 0..=text.len() + 2 {
            let line = starts.partition_point(|&s| s <= index) - 1;
            let text_len = layout.buffer.lines[line].text().len();
            let expected = Cursor::new(line, (index - starts[line]).min(text_len));
            let cursor = layout.cursor(index);
            assert_eq!(cursor, expected, "byte {index}");
            assert_eq!(layout.offset(cursor), starts[line] + expected.index);
        }
        let past = Cursor::new(layout.buffer.lines.len(), 0);
        assert_eq!(layout.offset(past), 0, "a paragraph past the end");

        for (start, end) in [(0, 4), (3, 25), (19, 21), (22, text.len()), (40, 41)] {
            let (from, to) = (layout.cursor(start), layout.cursor(end));
            let mut expected = Vec::new();
            for run in layout.buffer.layout_runs() {
                if run.line_i < from.line || run.line_i > to.line {
                    continue;
                }
                for (x, width) in run.highlight(from, to) {
                    expected.push(Rect::new(x, run.line_top, width, run.line_height));
                }
                let ends_paragraph = run.glyphs.last().is_none_or(|g| g.end == run.text.len());
                if ends_paragraph && run.line_i >= from.line && run.line_i < to.line {
                    expected.push(Rect::new(run.line_w, run.line_top, 6.0, run.line_height));
                }
            }
            assert_eq!(
                store.selection_rects(id, start, end),
                expected,
                "{start}..{end}"
            );
        }
    }

    #[test]
    fn soft_wraps_put_the_caret_on_the_next_line() {
        let mut store = store();
        let style = TextStyle::new(16.0);
        let text = "one two three four";
        let id = store.create(text, style, Some(60.0));
        let last = store.caret(id, text.len());
        assert!(last.top >= style.line_height, "{last:?}");
        assert!(store.hit(id, 0.0, last.top + 1.0) > 0);
    }

    #[test]
    fn soft_wraps_inside_a_right_to_left_word_put_the_caret_on_the_next_line() {
        let mut text = store();
        let shown = format!("a{}", "ש".repeat(40));
        let id = text.create(&shown, TextStyle::new(14.0), Some(100.0));
        let starts: Vec<(usize, f32)> = text
            .layouts()
            .buffer(id)
            .layout_runs()
            .map(|run| {
                let start = run.glyphs.iter().map(|g| g.start).min().unwrap();
                (start, run.line_top)
            })
            .collect();
        assert!(starts.len() > 2, "{starts:?}");
        for (start, top) in starts {
            assert_eq!(text.caret(id, start).top, top, "byte {start}");
        }
    }

    #[test]
    fn a_selected_line_break_shows_where_a_right_to_left_line_ends() {
        let mut text = store();
        let style = TextStyle::new(14.0);
        for (shown, right_to_left) in [("ab שלום\nc", false), ("שלום\nc", true)] {
            let line = shown.find('\n').unwrap();
            let id = text.create(shown, style, Some(200.0));
            let words = text.selection_rects(id, 0, line);
            let with_break = text.selection_rects(id, 0, line + 1);
            assert_eq!(with_break.len(), words.len() + 1, "{shown:?}");
            let sliver = with_break[words.len()];
            if right_to_left {
                assert_eq!(sliver.right(), words[0].x, "{shown:?}");
            } else {
                assert_eq!(sliver.x, words[0].right(), "{shown:?}");
            }
        }
    }

    #[test]
    fn paragraph_separators_between_directions_are_laid_out() {
        let style = TextStyle::new(14.0);
        for separator in ['\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'] {
            for (before, after) in [("abc", "שלום"), ("שלום", "abc")] {
                let shown = format!("{before}{separator}{after}");
                let mut text = store();
                let plain = text.create(&shown, style, None);
                let spans = [TextSpan::new(0..1).weight(700)];
                let rich = text.create_rich(&shown, &spans, style, None);
                let edited = text.create("first\nsecond", style, None);
                assert!(text.retext(edited, &shown, style, None));
                for id in [plain, rich, edited] {
                    let bytes: usize = text
                        .clusters(id, 0..shown.len())
                        .iter()
                        .map(|c| c.bytes.len())
                        .sum();
                    assert_eq!(bytes, shown.len(), "{shown:?}");
                    assert_eq!(text.hit(id, 0.0, 1000.0), shown.len(), "{shown:?}");
                }
            }
        }
    }

    #[test]
    fn caret_positions_increase_through_the_line() {
        let mut store = store();
        let text = "Hello";
        let id = store.create(text, TextStyle::new(16.0), None);
        let xs: Vec<f32> = (0..=text.len()).map(|i| store.caret_x(id, i)).collect();
        assert_eq!(xs[0], 0.0);
        assert!(xs.windows(2).all(|w| w[1] > w[0]), "{xs:?}");
        assert!(xs[text.len()] <= store.size(id).width);
        assert_eq!(store.caret_x(id, 99), xs[text.len()]);
    }

    #[test]
    fn generic_monospace_text_falls_back_to_fonts_with_widths() {
        // Needs the system's fonts: on macOS, CJK text in the monospace family could fall
        // back to an outline-less bitmap font and measure infinitely wide.
        let mut store = TextStore::new(FontOptions::default());
        let mono = store.font_family("monospace");
        assert_ne!(store.family_name(mono), "monospace");
        let id = store.create("x 日本語", TextStyle::new(13.0).family(mono), None);
        let width = store.size(id).width;
        assert!(width.is_finite() && width > 0.0, "{width}");
    }

    #[test]
    fn monospace_stands_for_the_first_loaded_candidate() {
        let mut db = fontdb::Database::new();
        db.load_font_data(BUNDLED_FONT.to_vec());
        assert_eq!(
            first_loaded(&db, &["No Such Mono", BUNDLED_FAMILY]),
            Some(BUNDLED_FAMILY)
        );
        assert_eq!(first_loaded(&db, &["No Such Mono"]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn monospace_is_a_mac_terminal_font_on_macos() {
        let mut store = TextStore::new(FontOptions::default());
        let mono = store.font_family("monospace");
        let name = store.family_name(mono);
        assert!(MONOSPACE_FAMILIES.contains(&name), "{name}");
    }

    /// A glyph: its bytes, glyph id, position and advance.
    type Glyph = (usize, usize, u16, f32, f32, f32);
    /// A visual line: paragraph, top, height, width, and its glyphs.
    type Run = (usize, f32, f32, f32, Vec<Glyph>);

    fn runs(buffer: &Buffer) -> Vec<Run> {
        buffer
            .layout_runs()
            .map(|run| {
                let glyphs = run
                    .glyphs
                    .iter()
                    .map(|g| (g.start, g.end, g.glyph_id, g.x, g.y, g.w))
                    .collect();
                (
                    run.line_i,
                    run.line_top,
                    run.line_height,
                    run.line_w,
                    glyphs,
                )
            })
            .collect()
    }

    #[test]
    fn layouts_match_shaping_into_a_buffer_made_with_buffer_new() {
        // `create` starts from an empty buffer instead of `Buffer::new` (which shapes an
        // empty text first): the result must be the same glyphs in the same places.
        let mut store = store();
        let cases: [(&str, TextStyle, Option<f32>); 8] = [
            ("", TextStyle::new(14.0), None),
            ("Hello, world", TextStyle::new(14.0), None),
            ("ffi fl office", TextStyle::new(20.0).weight(700), None),
            (
                "one two three four five six",
                TextStyle::new(16.0),
                Some(60.0),
            ),
            ("ab\ncd\r\nef\n", TextStyle::new(13.0).italic(true), None),
            ("x 日本語 العربية", TextStyle::new(13.0), Some(40.0)),
            (
                "   leading and trailing   ",
                TextStyle::new(12.0),
                Some(1.0),
            ),
            ("tab\tstop", TextStyle::new(15.0), None),
        ];
        for (text, style, wrap) in cases {
            let id = store.create(text, style, wrap);
            let (font_system, layouts) = store.split_mut();
            let mut reference = Buffer::new(
                font_system,
                Metrics::new(style.font_size, style.line_height),
            );
            reference.set_size(wrap, None);
            let attrs = Attrs::new()
                .family(Family::SansSerif)
                .weight(Weight(style.weight))
                .style(if style.italic {
                    Style::Italic
                } else {
                    Style::Normal
                });
            reference.set_text(text, &attrs, Shaping::Advanced, None);
            reference.shape_until_scroll(font_system, false);
            assert_eq!(runs(layouts.buffer(id)), runs(&reference), "{text:?}");
            assert_eq!(layouts.size(id), measure(&reference), "{text:?}");
        }
    }

    #[test]
    fn a_text_made_again_is_laid_out_as_a_fresh_store_lays_it_out() {
        let mut store = store();
        let cases: [(&str, TextStyle, Option<f32>); 9] = [
            ("", TextStyle::new(14.0), None),
            ("Document", TextStyle::new(13.0), None),
            ("ffi fl office", TextStyle::new(20.0).weight(700), None),
            (
                "one two three four five six",
                TextStyle::new(16.0),
                Some(60.0),
            ),
            ("ab\ncd\r\nef\n", TextStyle::new(13.0).italic(true), None),
            ("x 日本語 العربية", TextStyle::new(13.0), Some(40.0)),
            (
                "centered\nlines",
                TextStyle::new(13.0).align(TextAlign::Center),
                None,
            ),
            (
                "end",
                TextStyle::new(13.0).align(TextAlign::End),
                Some(90.0),
            ),
            ("tab\tstop", TextStyle::new(15.0), None),
        ];
        for (text, style, wrap) in cases {
            let first = store.create(text, style, wrap);
            let again = store.create(text, style, wrap);
            assert_ne!(first, again, "a layout of its own");
            let mut fresh = self::store();
            let reference = fresh.create(text, style, wrap);
            assert_eq!(placed(&store, again), placed(&fresh, reference), "{text:?}");
            assert_eq!(
                store.layouts().buffer(again).lines.len(),
                fresh.layouts().buffer(reference).lines.len()
            );
        }
    }

    #[test]
    fn only_the_same_text_style_and_width_is_copied() {
        let mut store = store();
        let base = TextStyle::new(14.0);
        let original = store.create("Wide text here", base, None);
        let variants: [(&str, TextStyle, Option<f32>); 8] = [
            ("Wide text her", base, None),
            ("Wide text here\n", base, None),
            ("Wide text here", base, Some(50.0)),
            ("Wide text here", TextStyle::new(15.0), None),
            ("Wide text here", base.weight(700), None),
            ("Wide text here", base.italic(true), None),
            ("Wide text here", base.align(TextAlign::Center), Some(50.0)),
            (
                "Wide text here",
                TextStyle {
                    line_height: 30.0,
                    ..base
                },
                None,
            ),
        ];
        for (text, style, wrap) in variants {
            let id = store.create(text, style, wrap);
            let mut fresh = self::store();
            let reference = fresh.create(text, style, wrap);
            assert_eq!(
                placed(&store, id),
                placed(&fresh, reference),
                "{text:?} {style:?} {wrap:?}"
            );
        }
        let mut fresh = self::store();
        let reference = fresh.create("Wide text here", base, None);
        assert_eq!(placed(&store, original), placed(&fresh, reference));
    }

    #[test]
    fn copies_outlive_and_ignore_changes_to_the_layout_they_came_from() {
        let mut store = store();
        let style = TextStyle::new(16.0);
        let text = "one two three four five six";
        let mut fresh = self::store();
        let whole = fresh.create(text, style, None);
        let narrow = fresh.create(text, style, Some(60.0));

        let original = store.create(text, style, None);
        let copy = store.create(text, style, None);
        assert!(store.rewrap(original, style, Some(60.0)));
        assert_eq!(placed(&store, original), placed(&fresh, narrow));
        assert_eq!(placed(&store, copy), placed(&fresh, whole));
        let after_rewrap = store.create(text, style, None);
        assert_eq!(placed(&store, after_rewrap), placed(&fresh, whole));
        store.remove(original);
        store.remove(after_rewrap);
        let other = store.create("other", style, None);
        assert_eq!(other, after_rewrap, "the freed slot is reused");
        let later = store.create(text, style, None);
        assert_eq!(placed(&store, later), placed(&fresh, whole));
        assert_eq!(placed(&store, copy), placed(&fresh, whole));
        let other_reference = fresh.create("other", style, None);
        assert_eq!(placed(&store, other), placed(&fresh, other_reference));
    }

    #[test]
    fn a_text_made_after_loading_a_font_is_shaped_with_that_font() {
        let japanese = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/web/fonts/NotoSansJP-Regular.otf"
        ))
        .expect("the Web build's Japanese font");
        let style = TextStyle::new(14.0);
        let text = "日本語";
        let mut store = store();
        let before = store.create(text, style, None);
        store.load_font(japanese.clone());
        let after = store.create(text, style, None);
        let mut fresh = self::store();
        fresh.load_font(japanese);
        let reference = fresh.create(text, style, None);
        assert_ne!(
            placed(&store, before),
            placed(&fresh, reference),
            "the bundled font has no Japanese glyphs"
        );
        assert_eq!(placed(&store, after), placed(&fresh, reference));
    }

    #[test]
    fn many_repeated_texts_are_each_laid_out_as_a_fresh_store_lays_them_out() {
        let mut store = store();
        let mut fresh = self::store();
        let style = TextStyle::new(13.0);
        let widths = [None, Some(40.0), Some(-5.0), Some(0.0)];
        let mut kept = Vec::new();
        for i in 0..600_usize {
            let text = format!("cell {} of {}", i % 37, i % 5);
            let wrap = widths[i % widths.len()];
            let id = store.create(&text, style, wrap);
            let reference = fresh.create(&text, style, wrap);
            assert_eq!(
                placed(&store, id),
                placed(&fresh, reference),
                "{text} {wrap:?}"
            );
            fresh.remove(reference);
            match i % 7 {
                0 => store.remove(id),
                1 => {
                    let rewrap = widths[(i + 1) % widths.len()];
                    assert!(store.rewrap(id, style, rewrap));
                    kept.push((id, text, rewrap));
                }
                _ => kept.push((id, text, wrap)),
            }
        }
        for (id, text, wrap) in kept {
            let reference = fresh.create(&text, style, wrap);
            assert_eq!(
                placed(&store, id),
                placed(&fresh, reference),
                "{text} {wrap:?}"
            );
            fresh.remove(reference);
        }
    }

    #[test]
    fn removed_ids_are_reused() {
        let mut store = store();
        let a = store.create("a", TextStyle::new(12.0), None);
        let _b = store.create("b", TextStyle::new(12.0), None);
        store.remove(a);
        assert_eq!(store.layouts().len(), 1);
        let c = store.create("c", TextStyle::new(12.0), None);
        assert_eq!(c, a);
    }
}

#[cfg(test)]
mod align_tests {
    use super::*;

    fn store() -> TextStore {
        TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        })
    }

    /// (left edge of the first glyph, line width) of each line.
    fn lines(store: &TextStore, id: TextLayoutId) -> Vec<(f32, f32)> {
        store
            .layouts()
            .buffer(id)
            .layout_runs()
            .map(|run| (run.glyphs.first().map_or(0.0, |g| g.x), run.line_w))
            .collect()
    }

    #[test]
    fn centered_and_end_aligned_lines_line_up_inside_the_widest_one() {
        let mut store = store();
        let text = "Hi\nA much longer second line";
        let start = store.create(text, TextStyle::new(14.0), None);
        let center = store.create(text, TextStyle::new(14.0).align(TextAlign::Center), None);
        let end = store.create(text, TextStyle::new(14.0).align(TextAlign::End), None);
        // The block keeps the size of the unaligned text.
        assert_eq!(store.size(center), store.size(start));
        assert_eq!(store.size(end), store.size(start));
        let width = store.size(start).width;
        let [(x0, w0), (x1, _)] = lines(&store, start)[..] else {
            panic!("two lines")
        };
        assert_eq!((x0, x1), (0.0, 0.0));
        let [(c0, _), (c1, cw1)] = lines(&store, center)[..] else {
            panic!("two lines")
        };
        assert!((c0 - (width - w0) / 2.0).abs() < 1.0, "{c0} in {width}");
        assert!(
            c1.abs() < 1.0 && (width - cw1).abs() < 1.0,
            "the widest line stays put"
        );
        let [(e0, _), _] = lines(&store, end)[..] else {
            panic!("two lines")
        };
        assert!((e0 - (width - w0)).abs() < 1.0, "{e0} in {width}");
    }

    #[test]
    fn aligning_wrapped_text_keeps_its_lines() {
        let mut store = store();
        let text = "The quick brown fox jumps over the lazy dog, twice over";
        let plain = store.create(text, TextStyle::new(14.0), Some(120.0));
        let center = store.create(
            text,
            TextStyle::new(14.0).align(TextAlign::Center),
            Some(120.0),
        );
        assert_eq!(lines(&store, plain).len(), lines(&store, center).len());
        assert_eq!(store.size(plain), store.size(center));
        assert!(store.size(center).width <= 120.0);
        assert!(lines(&store, center).iter().any(|&(x, _)| x > 1.0));
    }
}

#[cfg(test)]
mod cluster_tests {
    use super::*;

    fn store() -> TextStore {
        TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        })
    }

    #[test]
    fn clusters_cover_their_bytes_across_paragraphs_and_lines() {
        let mut store = store();
        let style = TextStyle::new(14.0);
        let id = store.create("ab\ncdé", style, None);
        let clusters = store.clusters(id, 0..usize::MAX);
        let bytes: Vec<_> = clusters.iter().map(|c| c.bytes.clone()).collect();
        assert_eq!(bytes, [0..1, 1..2, 3..4, 4..5, 5..7]);
        // Each sits where the caret before it is, on its own line.
        for Cluster {
            bytes: range, rect, ..
        } in &clusters
        {
            let caret = store.caret(id, range.start);
            assert_eq!((rect.x, rect.y), (caret.x, caret.top), "{range:?}");
            assert_eq!(rect.height, style.line_height);
        }
        assert_eq!(clusters[2].rect.y, style.line_height);
        // Only those overlapping the range asked for.
        let middle: Vec<_> = store
            .clusters(id, 4..6)
            .into_iter()
            .map(|c| c.bytes)
            .collect();
        assert_eq!(middle, [4..5, 5..7]);
    }
}

#[cfg(test)]
mod rich_tests {
    use super::*;

    fn store() -> TextStore {
        TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        })
    }

    /// (byte start, color, weight) of each glyph.
    fn glyphs(store: &TextStore, id: TextLayoutId) -> Vec<(usize, Option<[u8; 4]>, u16)> {
        store
            .layouts()
            .buffer(id)
            .layout_runs()
            .flat_map(|run| run.glyphs.iter())
            .map(|g| (g.start, g.color_opt.map(|c| c.as_rgba()), g.font_weight.0))
            .collect()
    }

    const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);
    const BLUE: Color = Color::rgba(0.0, 0.0, 1.0, 1.0);

    #[test]
    fn spans_color_and_embolden_their_bytes_only() {
        let mut store = store();
        let spans = [
            TextSpan::new(0..2).color(RED),
            TextSpan::new(3..6).color(BLUE).weight(700),
        ];
        let id = store.create_rich("fn main", &spans, TextStyle::new(14.0), None);
        let red = Some([255, 0, 0, 255]);
        let blue = Some([0, 0, 255, 255]);
        assert_eq!(
            glyphs(&store, id),
            [
                (0, red, 400),
                (1, red, 400),
                (2, None, 400),
                (3, blue, 700),
                (4, blue, 700),
                (5, blue, 700),
                (6, None, 400),
            ]
        );
        // The bold part is wider than the same text in the base style.
        let plain = store.create("fn main", TextStyle::new(14.0), None);
        assert!(store.size(id).width > store.size(plain).width);
    }

    #[test]
    fn a_later_span_wins_where_spans_overlap() {
        let mut store = store();
        let spans = [
            TextSpan::new(0..4).color(RED),
            TextSpan::new(2..3).color(BLUE),
        ];
        let id = store.create_rich("abcd", &spans, TextStyle::new(14.0), None);
        let colors: Vec<_> = glyphs(&store, id).iter().map(|g| g.1).collect();
        let (red, blue) = (Some([255, 0, 0, 255]), Some([0, 0, 255, 255]));
        assert_eq!(colors, [red, red, blue, red]);
    }

    #[test]
    fn backgrounds_and_underlines_cover_their_spans() {
        let mut store = store();
        let spans = [
            TextSpan::new(0..3).background(BLUE),
            TextSpan::new(4..7).underline(RED),
        ];
        let text = "let x = 1";
        let id = store.create_rich(text, &spans, TextStyle::new(14.0), None);
        let decorations = store.decorations(id);
        let x = |i| store.caret_x(id, i);
        let [(background, BLUE)] = decorations.backgrounds[..] else {
            panic!("one blue background: {decorations:?}");
        };
        assert_eq!((background.x, background.right()), (x(0), x(3)));
        assert_eq!(background.height, TextStyle::new(14.0).line_height);
        let [(underline, RED)] = decorations.underlines[..] else {
            panic!("one red underline: {decorations:?}");
        };
        assert!((underline.x - x(4)).abs() < 0.5);
        assert!((underline.right() - x(7)).abs() < 0.5);
        let baseline = store
            .layouts()
            .buffer(id)
            .layout_runs()
            .next()
            .unwrap()
            .line_y;
        assert!(underline.y > baseline && underline.bottom() < background.bottom());
        assert!(underline.height >= 1.0);

        let plain = store.create(text, TextStyle::new(14.0), None);
        assert!(store.decorations(plain).is_empty());
    }

    /// Where backgrounds overlap the later one is drawn alone: a translucent one is
    /// not mixed with the one before it, and a transparent one clears it.
    #[test]
    fn a_later_background_replaces_an_earlier_one() {
        let mut store = store();
        let half_blue = BLUE.with_alpha(0.5);
        let spans = [
            TextSpan::new(0..6).background(RED),
            TextSpan::new(2..4).background(half_blue),
            TextSpan::new(5..6).background(Color::TRANSPARENT),
        ];
        let id = store.create_rich("abcdef", &spans, TextStyle::new(14.0), None);
        let x = |i| store.caret_x(id, i);
        let mut found: Vec<(f32, f32, Color)> = store
            .decorations(id)
            .backgrounds
            .iter()
            .map(|(r, c)| (r.x, r.right(), *c))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(
            found,
            [
                (x(0), x(2), RED),
                (x(2), x(4), half_blue),
                (x(4), x(5), RED),
            ]
        );
    }

    #[test]
    fn plain_text_never_copies_a_rich_layout() {
        let mut store = store();
        let rich = store.create_rich(
            "same",
            &[TextSpan::new(0..4).color(RED)],
            TextStyle::new(14.0),
            None,
        );
        let plain = store.create("same", TextStyle::new(14.0), None);
        assert!(glyphs(&store, plain).iter().all(|g| g.1.is_none()));
        store.remove(rich);
        // The freed id may be reused, but not as a copy of the rich text.
        let again = store.create("same", TextStyle::new(14.0), None);
        assert!(glyphs(&store, again).iter().all(|g| g.1.is_none()));
    }

    #[test]
    fn span_ranges_are_clamped_to_characters_and_the_text() {
        let mut store = store();
        // "é" is two bytes: a span ending inside it ends before it.
        let spans = [
            TextSpan::new(0..2).color(RED),
            TextSpan::new(3..99).color(BLUE),
        ];
        let id = store.create_rich("aéb", &spans, TextStyle::new(14.0), None);
        let colors: Vec<_> = glyphs(&store, id).iter().map(|g| (g.0, g.1)).collect();
        let (red, blue) = (Some([255, 0, 0, 255]), Some([0, 0, 255, 255]));
        assert_eq!(colors, [(0, red), (1, None), (3, blue)]);
    }

    #[test]
    fn rich_text_has_the_lines_of_the_same_plain_text() {
        let mut store = store();
        let style = TextStyle::new(14.0);
        for text in [
            "",
            "a",
            "a\n",
            "\n",
            "\n\n",
            "a\n\nb",
            "a\r\nb\r\n",
            "a\rb",
            "a\n\rb",
        ] {
            let spans = [TextSpan::new(1..text.len()).color(RED)];
            let rich = store.create_rich(text, &spans, style, None);
            let plain = store.create(text, style, None);
            assert_eq!(store.size(rich), store.size(plain), "{text:?}");
            for i in 0..=text.len() {
                assert_eq!(
                    store.caret(rich, i),
                    store.caret(plain, i),
                    "{text:?} at {i}"
                );
            }
            for y in [5.0, 25.0, 45.0] {
                let (rich, plain) = (store.hit(rich, 50.0, y), store.hit(plain, 50.0, y));
                assert_eq!(rich, plain, "{text:?} at {y}");
            }
        }
        let id = store.create_rich("a\r\nbc", &[TextSpan::new(4..5).color(RED)], style, None);
        let red = glyphs(&store, id).iter().filter(|g| g.1.is_some()).count();
        assert_eq!(red, 1);
    }

    #[test]
    fn a_rich_layout_rewraps_keeping_its_spans() {
        let mut store = store();
        let style = TextStyle::new(14.0);
        let text = "alpha beta gamma delta";
        let id = store.create_rich(text, &[TextSpan::new(6..10).color(RED)], style, None);
        assert!(store.rewrap(id, style, Some(60.0)));
        assert!(store.layouts().buffer(id).layout_runs().count() > 1);
        let red: Vec<usize> = glyphs(&store, id)
            .iter()
            .filter(|g| g.1.is_some())
            .map(|g| g.0)
            .collect();
        assert_eq!(red, [6, 7, 8, 9]);
    }
}
