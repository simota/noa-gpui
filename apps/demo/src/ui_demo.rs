use noa_gpui_core::style::{
    AlignItems, Dimension, FlexDirection, FlexWrap, Rect as LayoutRect, Size as LayoutSize, auto,
    length, percent,
};
use noa_gpui_core::widgets::{
    Button, ButtonClicked, Container, Image, Label, ScrollView, TextChanged, TextField,
};
use noa_gpui_core::{Event, Length, Message, Role, Style, StylePatch, UiTree, WidgetId};
use noa_gpui_scene::{Point, Size};
use noa_gpui_text::TextStore;

use crate::assets::Assets;
use crate::bench::{Meter, center_of};
use crate::header::{self, DemoChosen, DemoScene, HEADER_HEIGHT, Switcher};
use noa_gpui_platform::{FrameReport, Screen};

const ROW_HEIGHT: f32 = 36.0;
const ROW_GAP: f32 = 4.0;
const CONTROLS_WIDTH: f32 = 280.0;
const CONTROLS_PAD: f32 = 16.0;
const NAME_FIELD_WIDTH: f32 = CONTROLS_WIDTH - 2.0 * CONTROLS_PAD;
const NARROWEST_LIST: f32 = 320.0;
const STACKED_BELOW: f32 = CONTROLS_WIDTH + NARROWEST_LIST;
const ROWS_KEPT_BELOW_STACKED_CONTROLS: f32 = 6.0;

struct Ids {
    header_status: WidgetId,
    stacked_status: WidgetId,
    body: WidgetId,
    controls: WidgetId,
    controls_scroll: WidgetId,
    increment: WidgetId,
    counter: WidgetId,
    randomize: WidgetId,
    jump: WidgetId,
    greeting: WidgetId,
    scroll: WidgetId,
    values: Vec<WidgetId>,
}

pub struct UiDemo {
    tree: UiTree,
    ids: Ids,
    switcher: Switcher,
    demo_switch: Option<DemoScene>,
    fitted: Option<Size>,
    clicks: u32,
    randomized: u32,
    meter: Meter,
}

fn timing_option() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "bench=300 in the address"
    } else {
        "--\u{2060}bench=300"
    }
}

impl UiDemo {
    pub fn new(rows: u32, assets: &Assets) -> Self {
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
            })
            .background(Role::Background),
        );

        let bar = header::insert_bar_above_divider(&mut tree, root, 16.0);
        tree.insert(Some(bar), header::brand_title());
        let switcher = Switcher::insert(&mut tree, bar, DemoScene::Benchmark);
        tree.insert(Some(bar), header::status_spacer());
        let header_status = tree.insert(Some(bar), header::renderer_status());

        let body = tree.insert(
            Some(root),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: auto(),
                    height: length(0.0),
                },
                ..Default::default()
            }),
        );

        let controls = tree.insert(
            Some(body),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                size: LayoutSize {
                    width: length(CONTROLS_WIDTH),
                    height: Dimension::auto(),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .background(Role::Surface)
            .border(1.0, Role::Separator),
        );
        let controls_scroll = tree.insert(
            Some(controls),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::START,
                gap: LayoutSize {
                    width: zero(),
                    height: length(10.0),
                },
                padding: LayoutRect::length(CONTROLS_PAD),
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: auto(),
                    height: length(0.0),
                },
                ..Default::default()
            }),
        );
        tree.set_accessible_label(controls_scroll, "About this demo and its controls");
        tree.insert(
            Some(controls_scroll),
            Label::new(format!("{rows} rows in one widget tree"))
                .font_size(24.0)
                .weight(700)
                .wrap(true),
        );
        tree.insert(
            Some(controls_scroll),
            Label::new(
                "Scroll the list, change its sample values or type a name. Scrolling only \
                 re-composites cached commands. Editing a row re-lays-out and repaints that \
                 row alone; offscreen rows are culled.",
            )
            .color(Role::Muted)
            .wrap(true),
        );
        tree.insert(
            Some(controls_scroll),
            Label::new(format!(
                "The status line names the renderer and counts the widgets; {} adds frames \
                 per second and cpu p95, the CPU time 95% of frames stay under.",
                timing_option()
            ))
            .color(Role::Muted)
            .wrap(true),
        );
        let stacked_status = tree.insert(
            Some(controls_scroll),
            Label::new("").font_size(12.0).color(Role::Muted).wrap(true),
        );
        tree.set_hidden(stacked_status, true);
        let section = |tree: &mut UiTree, title: &str| {
            tree.insert(
                Some(controls_scroll),
                Label::new(title)
                    .font_size(12.0)
                    .weight(700)
                    .color(Role::Muted),
            );
        };
        let wrapping_row = |tree: &mut UiTree| {
            tree.insert(
                Some(controls_scroll),
                Container::new(Style {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::CENTER,
                    gap: LayoutSize {
                        width: length(10.0),
                        height: length(10.0),
                    },
                    ..Default::default()
                }),
            )
        };
        section(&mut tree, "BUTTON · click, Tab + Enter/Space");
        let row = wrapping_row(&mut tree);
        let increment = tree.insert(Some(row), Button::new("Increment"));
        let counter = tree.insert(Some(row), Label::new("Clicked 0 times"));
        section(&mut tree, "LIST");
        let row = wrapping_row(&mut tree);
        let randomize = tree.insert(Some(row), Button::new("Change visible values"));
        let jump = tree.insert(Some(row), Button::new("Jump to the middle"));
        section(&mut tree, "TEXT FIELD");
        let name = tree.insert(
            Some(controls_scroll),
            TextField::new("Type your name", NAME_FIELD_WIDTH),
        );
        tree.set_accessible_label(name, "Your name");
        let greeting = tree.insert(Some(controls_scroll), Label::new("Hello!").wrap(true));

        let scroll = tree.insert(
            Some(body),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                // `flex: 1 1 0; min-width: 0`: the viewport's width comes from the
                // window, so Taffy never sizes it from the (long) content.
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: LayoutSize {
                    width: length(0.0),
                    height: length(0.0),
                },
                gap: LayoutSize {
                    width: zero(),
                    height: length(ROW_GAP),
                },
                padding: LayoutRect::length(8.0),
                ..Default::default()
            }),
        );
        tree.set_accessible_label(scroll, "Rows");
        let mut values = Vec::with_capacity(rows as usize);
        for i in 0..rows {
            let row = tree.insert(
                Some(scroll),
                Container::new(Style {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: LayoutSize {
                        width: length(10.0),
                        height: zero(),
                    },
                    padding: LayoutRect {
                        left: length(8.0),
                        right: length(12.0),
                        top: zero(),
                        bottom: zero(),
                    },
                    size: LayoutSize {
                        width: percent(1.0),
                        height: length(ROW_HEIGHT),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .background(if i % 2 == 0 {
                    Role::Surface
                } else {
                    Role::SurfaceAlt
                })
                .radius(6.0),
            );
            tree.insert(
                Some(row),
                Image::new(assets.icons[(i % 4) as usize], Size::new(22.0, 22.0)),
            );
            tree.insert(Some(row), Label::new(format!("Row {i}")));
            tree.insert(
                Some(row),
                Container::new(Style {
                    flex_grow: 1.0,
                    ..Default::default()
                }),
            );
            values.push(tree.insert(Some(row), Label::new(value_text(i, 0)).color(Role::Muted)));
        }

        Self {
            tree,
            ids: Ids {
                header_status,
                stacked_status,
                body,
                controls,
                controls_scroll,
                increment,
                counter,
                randomize,
                jump,
                greeting,
                scroll,
                values,
            },
            switcher,
            demo_switch: None,
            fitted: None,
            clicks: 0,
            randomized: 0,
            meter: Meter::default(),
        }
    }

    pub fn take_demo_switch(&mut self) -> Option<DemoScene> {
        self.demo_switch.take()
    }

    fn stacked(&self) -> bool {
        self.fitted.is_some_and(|size| size.width < STACKED_BELOW)
    }

    fn fit_to(&mut self, viewport: Size) {
        if self.fitted == Some(viewport) {
            return;
        }
        self.fitted = Some(viewport);
        let stacked = self.stacked();
        let mut body = StylePatch::EMPTY;
        let mut controls = StylePatch::EMPTY;
        let mut controls_scroll = StylePatch::EMPTY;
        if stacked {
            body.flex_direction = Some(FlexDirection::Column);
            controls.width = Some(Length::Percent(1.0));
            let body_height = viewport.height - HEADER_HEIGHT - 1.0;
            let list_kept = ROWS_KEPT_BELOW_STACKED_CONTROLS * (ROW_HEIGHT + ROW_GAP);
            controls.max_height = Some(Length::Px((body_height - list_kept).max(0.0)));
            controls_scroll.flex_basis = Some(Length::Auto);
        }
        self.tree.set_inline_style(self.ids.body, body);
        self.tree.set_inline_style(self.ids.controls, controls);
        self.tree
            .set_inline_style(self.ids.controls_scroll, controls_scroll);
        self.switcher.set_compact(&mut self.tree, stacked);
        self.tree.set_hidden(self.ids.header_status, stacked);
        self.show_status();
    }

    fn show_status(&mut self) {
        let status = self.meter.status().to_owned();
        let stacked = self.stacked();
        self.tree
            .set_hidden(self.ids.stacked_status, !stacked || status.is_empty());
        for label in [self.ids.header_status, self.ids.stacked_status] {
            self.tree
                .update::<Label, _>(label, |l, cx| l.set_text(cx, status.clone()));
        }
    }

    pub fn metered(mut self, meter: Meter) -> Self {
        self.meter = meter;
        self
    }

    fn clicked(&mut self, source: WidgetId) {
        if source == self.ids.increment {
            self.clicks += 1;
            let label = format!(
                "Clicked {} time{}",
                self.clicks,
                if self.clicks == 1 { "" } else { "s" }
            );
            self.tree
                .update::<Label, _>(self.ids.counter, |l, cx| l.set_text(cx, label));
        } else if source == self.ids.randomize {
            self.randomized += 1;
            for row in self.visible_rows() {
                let value = value_text(row as u32, self.randomized);
                self.tree
                    .update::<Label, _>(self.ids.values[row], |l, cx| l.set_text(cx, value));
            }
        } else if source == self.ids.jump {
            let middle = self.ids.values.len() as f32 / 2.0 * (ROW_HEIGHT + ROW_GAP);
            self.tree
                .update::<ScrollView, _>(self.ids.scroll, |s, cx| s.set_offset(cx, middle));
        }
    }

    fn visible_rows(&self) -> std::ops::Range<usize> {
        let offset = self
            .tree
            .get::<ScrollView>(self.ids.scroll)
            .map_or(0.0, ScrollView::offset);
        let height = self
            .tree
            .layout(self.ids.scroll)
            .map_or(0.0, |l| l.rect.height);
        let first = (offset / (ROW_HEIGHT + ROW_GAP)) as usize;
        let last = ((offset + height) / (ROW_HEIGHT + ROW_GAP)).ceil() as usize;
        first.min(self.ids.values.len())..last.min(self.ids.values.len())
    }
}

impl Screen for UiDemo {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }

    fn before_frame(&mut self, text: &mut TextStore) {
        if self.meter.bench() {
            self.bench_step(self.meter.frame(), text);
        }
        self.show_status();
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.fit_to(viewport);
        self.tree.prepare(viewport, text).is_some()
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

    fn handle(&mut self, message: Message, _text: &mut TextStore) {
        if let Some(&DemoChosen(demo)) = message.downcast_ref() {
            self.demo_switch = Some(demo);
        } else if message.downcast_ref::<ButtonClicked>().is_some() {
            self.clicked(message.source);
        } else if let Some(TextChanged(name)) = message.downcast_ref::<TextChanged>() {
            let greeting = if name.is_empty() {
                "Hello!".to_owned()
            } else {
                format!("Hello, {name}!")
            };
            self.tree
                .update::<Label, _>(self.ids.greeting, |l, cx| l.set_text(cx, greeting));
        }
    }
}

impl UiDemo {
    fn bench_step(&mut self, frame: u64, text: &mut TextStore) {
        let pos = center_of(&self.tree, self.ids.scroll);
        self.dispatch(
            Event::Wheel {
                pos,
                delta: Point::new(0.0, -7.0),
                glide: false,
            },
            text,
        );
        let rows = self.visible_rows();
        if !rows.is_empty() {
            let row = rows.start + (frame as usize % rows.len());
            let value = value_text(row as u32, frame as u32 + 1);
            self.tree
                .update::<Label, _>(self.ids.values[row], |l, cx| l.set_text(cx, value));
        }
    }
}

fn zero() -> noa_gpui_core::style::LengthPercentage {
    length(0.0)
}

fn value_text(row: u32, seed: u32) -> String {
    let v = (row.wrapping_mul(2_654_435_761) ^ seed.wrapping_mul(40_503)) % 10_000;
    format!("{}.{:02}", v / 100, v % 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y_audit::{describe, unnamed_controls};
    use noa_gpui_core::{Key, Modifiers};
    use noa_gpui_scene::{ImageId, Rect};
    use noa_gpui_text::FontOptions;

    fn demo_at(width: f32, height: f32) -> (UiDemo, TextStore, Size) {
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let mut demo = UiDemo::new(1000, &assets);
        let size = Size::new(width, height);
        demo.prepare(size, &mut text);
        (demo, text, size)
    }

    fn rect(demo: &UiDemo, id: WidgetId) -> Rect {
        demo.tree.window_rect(id).expect("laid out")
    }

    fn label(demo: &UiDemo, id: WidgetId) -> String {
        demo.tree.get::<Label>(id).unwrap().text().to_owned()
    }

    fn key(demo: &mut UiDemo, text: &mut TextStore, size: Size, key: Key) {
        let modifiers = Modifiers::default();
        demo.dispatch(Event::KeyDown { key, modifiers }, text);
        demo.prepare(size, text);
    }

    #[test]
    fn from_320_points_up_each_row_shows_its_icon_name_and_value_beside_or_below_the_controls() {
        for (width, height) in [
            (320.0, 640.0),
            (320.0, 400.0),
            (390.0, 780.0),
            (STACKED_BELOW - 1.0, 700.0),
            (STACKED_BELOW, 700.0),
            (1280.0, 800.0),
        ] {
            let (demo, _text, _) = demo_at(width, height);
            let controls = rect(&demo, demo.ids.controls);
            let list = rect(&demo, demo.ids.scroll);
            if width < STACKED_BELOW {
                assert!(controls.bottom() <= list.y + 0.5, "{width}: above the list");
                assert_eq!((controls.width, list.width), (width, width), "{width}");
            } else {
                assert!(controls.right() <= list.x + 0.5, "{width}: beside the list");
                assert_eq!(controls.width, CONTROLS_WIDTH, "{width}");
            }
            assert!(
                list.bottom() <= height + 0.5,
                "{width}: the list ends in the window"
            );
            let rows = demo.visible_rows();
            assert!(rows.len() >= 6, "{width}: only {} rows show", rows.len());
            for row in rows {
                let value = demo.ids.values[row];
                let parts = demo.tree.children(demo.tree.parent(value).unwrap());
                let [icon, name, _, _] = parts else {
                    panic!("a row is an icon, a name, a spacer and a value");
                };
                let (icon, name, value) =
                    (rect(&demo, *icon), rect(&demo, *name), rect(&demo, value));
                assert!(
                    list.x <= icon.x && icon.right() <= name.x && name.right() <= value.x,
                    "{width}: row {row} overlaps: {icon:?} {name:?} {value:?}"
                );
                assert!(
                    value.right() <= list.right() && value.width > 0.0,
                    "{width}: row {row}'s value {value:?} leaves the list {list:?}"
                );
            }
        }
    }

    #[test]
    fn the_keyboard_reaches_every_control_and_sees_it_in_the_narrowest_window() {
        let (mut demo, mut text, size) = demo_at(320.0, 640.0);
        let mut reached = Vec::new();
        loop {
            key(&mut demo, &mut text, size, Key::Tab);
            let focused = demo.tree.focused().expect("Tab focuses a control");
            if reached.contains(&focused) {
                break;
            }
            let r = rect(&demo, focused);
            assert!(
                r.x >= 0.0 && r.right() <= size.width && r.y >= 0.0 && r.bottom() <= size.height,
                "{r:?} is out of the window"
            );
            if demo.tree.ancestors(focused).any(|a| a == demo.ids.controls) {
                let view = rect(&demo, demo.ids.controls);
                assert!(
                    r.y >= view.y && r.bottom() <= view.bottom() + 0.5,
                    "{r:?} is scrolled out of the controls {view:?}"
                );
            }
            reached.push(focused);
        }
        let Ids {
            increment,
            randomize,
            jump,
            ..
        } = demo.ids;
        for control in [increment, randomize, jump] {
            assert!(reached.contains(&control));
        }
        let field = reached
            .iter()
            .copied()
            .find(|id| demo.tree.get::<TextField>(*id).is_some())
            .expect("the text field takes the focus");

        demo.tree.set_focus(Some(increment));
        key(&mut demo, &mut text, size, Key::Space);
        assert_eq!(label(&demo, demo.ids.counter), "Clicked 1 time");
        demo.tree.set_focus(Some(field));
        demo.dispatch(Event::Text("Ada".into()), &mut text);
        assert_eq!(label(&demo, demo.ids.greeting), "Hello, Ada!");
        let before = label(&demo, demo.ids.values[0]);
        demo.tree.set_focus(Some(randomize));
        key(&mut demo, &mut text, size, Key::Space);
        assert_ne!(label(&demo, demo.ids.values[0]), before);
        demo.tree.set_focus(Some(jump));
        key(&mut demo, &mut text, size, Key::Space);
        assert!(demo.visible_rows().contains(&500));
    }

    #[test]
    fn every_control_has_an_accessible_name() {
        for width in [320.0, 1280.0] {
            let (demo, _text, _) = demo_at(width, 800.0);
            let unnamed: Vec<String> = unnamed_controls(&demo.tree)
                .into_iter()
                .map(|c| describe(&demo.tree, c))
                .collect();
            assert!(unnamed.is_empty(), "{width}: {}", unnamed.join("\n"));
        }
    }

    #[test]
    fn the_frame_timing_status_shows_in_the_header_or_with_the_controls_below_it() {
        let report = FrameReport {
            backend: "Metal",
            viewport: noa_gpui_platform::noa_gpui_render_wgpu::Viewport {
                width: 640,
                height: 1280,
                scale_factor: 2.0,
            },
            stats: Default::default(),
            cpu: std::time::Duration::from_millis(1),
        };
        for (width, shown, hidden) in [(320.0, 1, 0), (1280.0, 0, 1)] {
            let (mut demo, mut text, size) = demo_at(width, 640.0);
            let labels = [demo.ids.header_status, demo.ids.stacked_status];
            assert!(
                demo.tree.is_hidden(labels[1]),
                "{width}: empty before a frame"
            );
            demo.frame_presented(&report);
            demo.before_frame(&mut text);
            demo.prepare(size, &mut text);
            assert!(!demo.tree.is_hidden(labels[shown]), "{width}");
            assert!(demo.tree.is_hidden(labels[hidden]), "{width}");
            let status = label(&demo, labels[shown]);
            assert!(status.starts_with("Metal · "), "{width}: {status:?}");
            let r = rect(&demo, labels[shown]);
            assert!(r.right() <= width && r.width > 0.0, "{width}: {r:?}");
        }
    }
}
