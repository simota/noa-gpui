//! Hidden evaluation probes (not shown to executors). Each test is one scored probe.
use noa_gpui_core::style::{FlexDirection, Size as LayoutSize, percent};
use noa_gpui_core::widgets::{Container, TextField};
use noa_gpui_core::{Event, Style, UiTree, WidgetId, kana};
use noa_gpui_scene::Size;
use noa_gpui_text::{FontOptions, TextStore};

struct H {
    tree: UiTree,
    text: TextStore,
    field: WidgetId,
}

impl H {
    fn new() -> Self {
        let mut tree = UiTree::new();
        let root = tree.insert(
            None,
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                size: LayoutSize { width: percent(1.0), height: percent(1.0) },
                ..Default::default()
            }),
        );
        let field = tree.insert(Some(root), TextField::new("", 200.0).capture_reading(true));
        let mut h = Self {
            tree,
            text: TextStore::new(FontOptions { locale: "en-US".into(), load_system_fonts: false }),
            field,
        };
        h.prepare();
        h.tree.set_focus(Some(field));
        h.prepare();
        h
    }
    fn prepare(&mut self) {
        self.tree.prepare(Size::new(800.0, 600.0), &mut self.text);
    }
    fn compose(&mut self, t: &str) {
        let cursor = Some((t.len(), t.len()));
        self.tree.dispatch(Event::Composition { text: t.into(), cursor }, &mut self.text);
        self.prepare();
    }
    fn commit(&mut self, t: &str) {
        self.tree.dispatch(Event::Text(t.into()), &mut self.text);
        self.prepare();
    }
    fn reading(&self) -> String {
        self.tree.get::<TextField>(self.field).unwrap().reading().to_owned()
    }
}

fn convert(h: &mut H, steps: &[&str], committed: &str) {
    for s in steps {
        h.compose(s);
    }
    h.compose("");
    h.commit(committed);
}

#[test]
fn p1_full_width_space_reading_kept() {
    let mut h = H::new();
    convert(&mut h, &["やまだ", "やまだ　たろう", "山田　太郎"], "山田　太郎");
    assert_eq!(h.reading(), "やまだ　たろう");
}

#[test]
fn p2_half_width_space_reading_kept() {
    let mut h = H::new();
    convert(&mut h, &["すずき", "すずき はなこ", "鈴木 花子"], "鈴木 花子");
    assert_eq!(h.reading(), "すずき はなこ");
}

#[test]
fn p3_spaces_only_is_no_reading() {
    let mut h = H::new();
    convert(&mut h, &["　"], "　");
    convert(&mut h, &["  "], "  ");
    assert_eq!(h.reading(), "");
}

#[test]
fn p4_mixed_words_are_no_reading() {
    let mut h = H::new();
    convert(&mut h, &["やまだ abc", "山田 abc"], "山田 abc");
    assert_eq!(h.reading(), "");
    // and a later plain kana word is still captured
    convert(&mut h, &["たろう", "太郎"], "太郎");
    assert_eq!(h.reading(), "たろう");
}

#[test]
fn p5_marks_typed_after_their_letter_merge() {
    assert_eq!(kana::normalize_width("カﾞ"), "ガ");
    assert_eq!(kana::normalize_width("ﾍﾟ"), "ペ");
    assert_eq!(kana::normalize_width("ウﾞ"), "ヴ");
    let typed = ["ﾊ", "ﾟ", "ﾝ"]
        .iter()
        .fold(String::new(), |t, k| kana::normalize_width(&(t + k)));
    assert_eq!(typed, "パン");
    let typed = ["ｶ", "ﾞ", "ｯ", "ｺ", "ｳ"]
        .iter()
        .fold(String::new(), |t, k| kana::normalize_width(&(t + k)));
    assert_eq!(typed, "ガッコウ");
}

#[test]
fn p6_whole_string_behaviour_unchanged() {
    assert_eq!(
        kana::normalize_width("ＡＢＣ１２３－ｶﾞｯｺｳ ﾊﾟﾝ ﾞ　山田"),
        "ABC123-ガッコウ パン ゛　山田"
    );
}

#[test]
fn p8_marks_that_cannot_combine_stay_marks() {
    assert_eq!(kana::normalize_width("アﾞ"), "ア゛");
    assert_eq!(kana::normalize_width("ガﾞ"), "ガ゛");
    assert_eq!(kana::normalize_width("ﾟ"), "゜");
    assert_eq!(kana::normalize_width("かﾞ"), "か゛");
    let typed = ["ｱ", "ﾞ"]
        .iter()
        .fold(String::new(), |t, k| kana::normalize_width(&(t + k)));
    assert_eq!(typed, "ア゛");
}

#[test]
fn p7_stress_incremental_equals_whole_and_idempotent() {
    let alphabet: Vec<char> = "ｱｶｷｸｹｺｻﾀﾊﾋﾌﾍﾎｳﾝｯｰﾞﾟﾞﾟアカハウガパかは゛゜ＡＢ１a1 　-山"
        .chars()
        .collect();
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..20_000 {
        let len = next(12);
        let s: String = (0..len).map(|_| alphabet[next(alphabet.len())]).collect();
        let whole = kana::normalize_width(&s);
        assert_eq!(kana::normalize_width(&whole), whole, "idempotent for {s:?}");
        // typed in random chunks, normalizing after each
        let chars: Vec<char> = s.chars().collect();
        let mut typed = String::new();
        let mut i = 0;
        while i < chars.len() {
            let take = 1 + next(3).min(chars.len() - i - 1);
            let chunk: String = chars[i..i + take].iter().collect();
            typed = kana::normalize_width(&(typed + &chunk));
            i += take;
        }
        assert_eq!(typed, whole, "incremental for {s:?}");
    }
}
