//! Editing a long text in a `TextView`, without a GPU: one frame of input dispatch and
//! `UiTree::prepare` per keystroke, for typing at the start, middle and end of the
//! text, deleting, breaking and joining lines, pasting several lines, composing with
//! an input method, and undoing. Fails when any frame takes longer than 16 ms (one
//! frame at 60 Hz).
//!
//! ```sh
//! cargo bench -p noa-gpui-core --bench text_view            # 10,000 lines (539 KB)
//! BENCH_LINES=100000 cargo bench -p noa-gpui-core --bench text_view
//! ```

use std::time::{Duration, Instant};

use noa_gpui_core::style::{FlexDirection, Size as LayoutSize, percent};
use noa_gpui_core::widgets::{Container, TextView};
use noa_gpui_core::{Event, Key, Modifiers, Style, UiTree, WidgetId};
use noa_gpui_scene::Size;
use noa_gpui_text::{FontOptions, TextStore};

const VIEWPORT: Size = Size::new(1280.0, 800.0);
const FRAMES: usize = 200;
const BUDGET: Duration = Duration::from_millis(16);

fn build(lines: usize, text: &mut TextStore) -> (UiTree, WidgetId) {
    let mut tree = UiTree::new();
    let root = tree.insert(
        None,
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: percent(1.0),
                height: percent(1.0),
            },
            ..Default::default()
        }),
    );
    let view = tree.insert(Some(root), TextView::new(700.0).width(1000.0));
    // Some lines are long enough to wrap at the view's width.
    let body: String = (0..lines)
        .map(|i| match i % 10 {
            9 => format!(
                "{i}: {}\n",
                "a longer line that wraps at the width of the view ".repeat(3)
            ),
            _ => format!("line {i} the quick brown fox jumps over the lazy dog\n"),
        })
        .collect();
    tree.update::<TextView, _>(view, |t, cx| t.set_text(cx, body));
    let started = Instant::now();
    tree.prepare(VIEWPORT, text).expect("first frame");
    println!(
        "build: {lines} lines, {} bytes, first frame {:.1} ms",
        tree.get::<TextView>(view).unwrap().text().len(),
        started.elapsed().as_secs_f64() * 1000.0,
    );
    tree.set_focus(Some(view));
    (tree, view)
}

struct Run {
    name: &'static str,
    times: Vec<Duration>,
}

fn report(run: &Run) {
    let mut ms: Vec<f64> = run.times.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
    println!(
        "{:<12} p50 {:.3} / p95 {:.3} / p99 {:.3} / max {:.3} ms",
        run.name,
        at(0.50),
        at(0.95),
        at(0.99),
        ms[ms.len() - 1],
    );
}

fn key(tree: &mut UiTree, text: &mut TextStore, key: Key, modifiers: Modifiers) {
    tree.dispatch(Event::KeyDown { key, modifiers }, text);
}

fn main() {
    let lines: usize = std::env::var("BENCH_LINES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10_000);
    let mut text = TextStore::new(FontOptions {
        locale: "en-US".into(),
        load_system_fonts: false,
    });
    let (mut tree, view) = build(lines, &mut text);
    let cmd = Modifiers {
        meta: true,
        command: true,
        ..Default::default()
    };
    let len = |tree: &UiTree| tree.get::<TextView>(view).unwrap().text().len();
    let mut runs = Vec::new();
    let mut run = |name: &'static str,
                   tree: &mut UiTree,
                   text: &mut TextStore,
                   at: Option<f64>,
                   frame: &mut dyn FnMut(usize, &mut UiTree, &mut TextStore)| {
        if let Some(at) = at {
            // Put the caret at the start of a line that far into the text.
            let body = tree.get::<TextView>(view).unwrap().text();
            let target = (body.len() as f64 * at) as usize;
            let caret = body[..target].rfind('\n').map_or(0, |i| i + 1);
            tree.update::<TextView, _>(view, |t, cx| t.select(cx, caret..caret));
            tree.prepare(VIEWPORT, text);
        }
        let mut times = Vec::with_capacity(FRAMES);
        for i in 0..FRAMES {
            let shown = |tree: &UiTree| {
                let view = tree.get::<TextView>(view).unwrap();
                (view.text().len(), view.composition().to_owned())
            };
            let before = shown(tree);
            let started = Instant::now();
            frame(i, tree, text);
            let produced = tree.prepare(VIEWPORT, text).is_some();
            times.push(started.elapsed());
            assert!(produced, "{name}: every frame changes something");
            assert_ne!(before, shown(tree), "{name}: every frame edits the text");
        }
        let run = Run { name, times };
        report(&run);
        runs.push(run);
    };
    let typing = |i: usize, tree: &mut UiTree, text: &mut TextStore| {
        let c = ["x", "y", "z", " "][i % 4];
        tree.dispatch(Event::Text(c.into()), text);
    };

    run("type start", &mut tree, &mut text, Some(0.0), &mut {
        typing
    });
    run("type middle", &mut tree, &mut text, Some(0.5), &mut {
        typing
    });
    run("type end", &mut tree, &mut text, Some(1.0), &mut { typing });
    run(
        "backspace",
        &mut tree,
        &mut text,
        Some(0.5),
        &mut |_, tree, text| key(tree, text, Key::Backspace, Modifiers::default()),
    );
    run(
        "enter",
        &mut tree,
        &mut text,
        Some(0.5),
        &mut |i, tree, text| match i % 2 {
            0 => key(tree, text, Key::Enter, Modifiers::default()),
            _ => key(tree, text, Key::Backspace, Modifiers::default()),
        },
    );
    run(
        "paste",
        &mut tree,
        &mut text,
        Some(0.25),
        &mut |_, tree, text| {
            tree.dispatch(Event::Text("pasted one\npasted two\n".into()), text);
        },
    );
    // Each composition grows by one kana, then commits.
    let kana = ["に", "にほ", "にほん", "にほんご"];
    run(
        "compose",
        &mut tree,
        &mut text,
        Some(0.75),
        &mut |i, tree, text| {
            match i % 5 {
                4 => tree.dispatch(Event::Text("日本語".into()), text),
                n => tree.dispatch(
                    Event::Composition {
                        text: kana[n].into(),
                        cursor: Some((kana[n].len(), kana[n].len())),
                    },
                    text,
                ),
            };
        },
    );
    run("undo", &mut tree, &mut text, None, &mut |_, tree, text| {
        key(tree, text, Key::Char('z'), cmd);
    });
    println!("{} bytes after the edits", len(&tree));

    let slow: Vec<String> = runs
        .iter()
        .filter_map(|r| {
            let max = *r.times.iter().max().unwrap();
            (max > BUDGET).then(|| format!("{} ({:.2} ms)", r.name, max.as_secs_f64() * 1000.0))
        })
        .collect();
    if slow.is_empty() {
        println!("every frame within {} ms", BUDGET.as_millis());
    } else {
        eprintln!("over {} ms: {}", BUDGET.as_millis(), slow.join(", "));
        std::process::exit(1);
    }
}
