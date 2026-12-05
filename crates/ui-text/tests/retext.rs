//! `TextStore::retext` keeps the paragraphs an edit left alone and shapes the others.
//! Its contract: afterwards the layout is the one `TextStore::create` makes for the new
//! text, in the same style and at the same width. These tests compare the two in every
//! detail a caller can read (glyphs, lines, size, carets, selections, hits), for random
//! texts and edits, in a store of their own for the reference so that nothing the
//! edited store keeps can leak into it.

use noa_gpui_scene::TextLayoutId;
use noa_gpui_text::{FontOptions, TextAlign, TextSpan, TextStore, TextStyle};

fn store() -> TextStore {
    TextStore::new(FontOptions {
        locale: "en-US".into(),
        load_system_fonts: false,
    })
}

/// A small deterministic generator (xorshift64*), so a failure names its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Pieces texts are made of: every line ending cosmic-text splits on (alone and next
/// to each other, so an edit can join `\r` and `\n` into one ending or split one),
/// tabs, kerning pairs and ligatures, combining marks, right-to-left and Japanese text,
/// emoji with a modifier, and words long enough to wrap.
const PIECES: &[&str] = &[
    "a",
    "b",
    " ",
    "  ",
    "\n",
    "\r",
    "\r\n",
    "\n\r",
    "\n\n",
    "\t",
    "AV",
    "fi",
    "e\u{301}",
    "é",
    "日本語",
    "مرحبا",
    "שלום",
    "👍🏽",
    "word ",
    "supercalifragilistic",
    "The quick brown fox ",
];

fn text(rng: &mut Rng, max_pieces: usize) -> String {
    (0..rng.below(max_pieces + 1))
        .map(|_| *rng.pick(PIECES))
        .collect()
}

fn boundary(rng: &mut Rng, text: &str) -> usize {
    let mut i = rng.below(text.len() + 1);
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Replace a random range of `text` with random pieces (or nothing): a keystroke, a
/// deletion, a paste over a selection.
fn edit(rng: &mut Rng, text: &str) -> String {
    match rng.below(10) {
        // Now and then, a text with nothing in common.
        0 => self::text(rng, 12),
        _ => {
            let (a, b) = (boundary(rng, text), boundary(rng, text));
            let (start, end) = (a.min(b), a.max(b));
            let end = if rng.below(2) == 0 { start } else { end };
            let inserted = self::text(rng, 3);
            format!("{}{inserted}{}", &text[..start], &text[end..])
        }
    }
}

const STYLES: &[(f32, TextAlign, u16)] = &[
    (14.0, TextAlign::Start, 400),
    (17.5, TextAlign::Start, 700),
    (14.0, TextAlign::Center, 400),
    (13.0, TextAlign::End, 400),
];
const WIDTHS: &[Option<f32>] = &[None, Some(0.0), Some(45.0), Some(120.0), Some(400.0)];

fn style(&(size, align, weight): &(f32, TextAlign, u16)) -> TextStyle {
    TextStyle::new(size).align(align).weight(weight)
}

/// Everything a caller can learn from a layout, written out.
fn dump(store: &TextStore, id: TextLayoutId, text: &str) -> Vec<String> {
    let layouts = store.layouts();
    let mut out = vec![format!("size {:?}", store.size(id))];
    for run in layouts.buffer(id).layout_runs() {
        out.push(format!(
            "run line {} {:?} rtl {} y {} top {} height {} w {}",
            run.line_i, run.text, run.rtl, run.line_y, run.line_top, run.line_height, run.line_w
        ));
        for g in run.glyphs {
            out.push(format!(
                "  glyph {}..{} font {:?} {} id {} x {} y {} w {} level {:?} offset {} {}",
                g.start,
                g.end,
                g.font_id,
                g.font_size,
                g.glyph_id,
                g.x,
                g.y,
                g.w,
                g.level,
                g.x_offset,
                g.y_offset
            ));
        }
    }
    let boundaries: Vec<usize> = (0..=text.len())
        .filter(|&i| text.is_char_boundary(i))
        .collect();
    for &i in &boundaries {
        out.push(format!("caret {i} {:?}", store.caret(id, i)));
    }
    for pair in boundaries.windows(2).step_by(3) {
        out.push(format!(
            "selection {}..{} {:?}",
            pair[0],
            pair[1],
            store.selection_rects(id, pair[0], pair[1])
        ));
    }
    out.push(format!(
        "selection all {:?}",
        store.selection_rects(id, 0, text.len())
    ));
    for (x, y) in [(0.0, 0.0), (30.0, 10.0), (90.0, 40.0), (500.0, 500.0)] {
        out.push(format!("hit {x} {y} {}", store.hit(id, x, y)));
    }
    out
}

fn assert_same(
    edited: &TextStore,
    id: TextLayoutId,
    text: &str,
    style: TextStyle,
    width: Option<f32>,
    context: &str,
) {
    let mut reference = store();
    let fresh = reference.create(text, style, width);
    let (got, want) = (dump(edited, id, text), dump(&reference, fresh, text));
    if got != want {
        let at = got
            .iter()
            .zip(&want)
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(want.len()));
        panic!(
            "{context}: the edited layout differs from a fresh one for {text:?} at line {at}:\n  edited: {:?}\n  fresh:  {:?}",
            got.get(at),
            want.get(at)
        );
    }
}

/// Random edit sequences on one layout, each step compared with a layout made from
/// scratch. The width changes now and then too, as when a view is resized while edited.
#[test]
fn an_edited_layout_is_the_one_made_from_scratch() {
    let cases = std::env::var("RETEXT_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300u64);
    for seed in 1..=cases {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let style_of = style(rng.pick(STYLES));
        let mut width = *rng.pick(WIDTHS);
        let mut edited = store();
        let mut current = text(&mut rng, 14);
        let id = edited.create(&current, style_of, width);
        for step in 0..6 {
            current = edit(&mut rng, &current);
            if rng.below(4) == 0 {
                width = *rng.pick(WIDTHS);
            }
            assert!(
                edited.retext(id, &current, style_of, width),
                "seed {seed} step {step}: a plain layout in its own style is edited in place"
            );
            let context = format!("seed {seed} step {step}");
            assert_same(&edited, id, &current, style_of, width, &context);
        }
    }
}

/// Edits of long texts like those of a text view: one keystroke at a time in a text
/// of many paragraphs, some of which wrap.
#[test]
fn keystrokes_in_a_long_text_keep_it_identical() {
    let mut rng = Rng(0x5eed);
    let mut current: String = (0..60)
        .map(|i| match i % 7 {
            6 => "a line long enough to wrap at the width the view gives it\n".to_owned(),
            _ => format!("line {i}\n"),
        })
        .collect();
    let style_of = TextStyle::new(14.0);
    let width = Some(200.0);
    let mut edited = store();
    let id = edited.create(&current, style_of, width);
    for step in 0..40 {
        let at = boundary(&mut rng, &current);
        let typed = *rng.pick(&["x", " ", "\n", "日", "", "\r\n"]);
        current = match typed {
            // Backspace.
            "" if at > 0 => {
                let mut start = at - 1;
                while !current.is_char_boundary(start) {
                    start -= 1;
                }
                format!("{}{}", &current[..start], &current[at..])
            }
            _ => format!("{}{typed}{}", &current[..at], &current[at..]),
        };
        assert!(edited.retext(id, &current, style_of, width));
        let context = format!("keystroke {step}");
        assert_same(&edited, id, &current, style_of, width, &context);
    }
}

#[test]
fn layouts_that_cannot_be_edited_in_place_are_left_alone() {
    let mut s = store();
    let plain = s.create("one\ntwo", TextStyle::new(14.0), None);
    let size = s.size(plain);
    assert!(
        !s.retext(plain, "one\nthree", TextStyle::new(20.0), None),
        "another style is shaped anew"
    );
    assert_eq!(s.size(plain), size, "and the layout is unchanged");
    assert!(!s.retext(plain, "one\nthree", TextStyle::new(14.0).weight(700), None));

    let rich = s.create_rich(
        "one\ntwo",
        &[TextSpan::new(0..3).weight(700)],
        TextStyle::new(14.0),
        None,
    );
    let size = s.size(rich);
    assert!(
        !s.retext(rich, "one\nthree", TextStyle::new(14.0), None),
        "rich text keeps its spans' styles, which plain text does not have"
    );
    assert_eq!(s.size(rich), size);

    // A font loaded after the layout was shaped may draw characters it showed as
    // missing: its paragraphs are not kept.
    s.load_font(noa_gpui_text::BUNDLED_FONT.to_vec());
    assert!(!s.retext(plain, "one\nthree", TextStyle::new(14.0), None));
    let fresh = s.create("one\nthree", TextStyle::new(14.0), None);
    assert!(
        s.retext(fresh, "one\nfour", TextStyle::new(14.0), None),
        "one shaped since then is"
    );
}

#[test]
fn editing_changes_the_revision_and_the_layout_count_stays() {
    let mut s = store();
    let id = s.create("one\ntwo", TextStyle::new(14.0), None);
    let (revision, count) = (s.layouts().revision(), s.layouts().len());
    assert!(s.retext(id, "one\ntwo!", TextStyle::new(14.0), None));
    assert_ne!(
        s.layouts().revision(),
        revision,
        "renderers see the new text"
    );
    assert_eq!(s.layouts().len(), count);
}
