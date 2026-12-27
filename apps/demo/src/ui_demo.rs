use noa_gpui_core::style::{
    AlignItems, Dimension, FlexDirection, Rect as LayoutRect, Size as LayoutSize, auto, length,
    percent,
};
use noa_gpui_core::widgets::{
    Button, ButtonClicked, Container, Image, Label, ProgressBar, ScrollView, TextChanged, TextField,
};
use noa_gpui_core::{
    Event, Key, Length, Message, Role, Shortcut, ShortcutPressed, Style, StylePatch, UiTree,
    WidgetId,
};
use noa_gpui_scene::{Point, Size};
use noa_gpui_text::{TextAlign, TextStore};

use crate::assets::Assets;
use crate::bench::{Meter, RUN_FRAMES, RUN_SHORTCUT, Run, RunResult, center_of};
use crate::header::{DemoChosen, DemoScene, HEADER_HEIGHT, Header};
use noa_gpui_platform::{FrameReport, Screen};

const ROW_HEIGHT: f32 = 36.0;
const ROW_GAP: f32 = 4.0;
const LIST_PAD: f32 = 8.0;
const CONTROLS_WIDTH: f32 = 280.0;
const CONTROLS_PAD: f32 = 16.0;
const PANEL_CONTENT_WIDTH: f32 = CONTROLS_WIDTH - 2.0 * CONTROLS_PAD;
const PANEL_GROUP_GAP: f32 = 24.0;
const SCROLL_PER_FRAME: f32 = 7.0;
const RUN_PARTS_GAP: f32 = 16.0;
const RUN_BUTTON_WIDTH_WITH_EITHER_LABEL: f32 = 144.0;
const WIDEST_RESULT: f32 = 320.0;
const RUN_WHILE_FOCUSED: Shortcut = Shortcut::key(Key::Enter);
const STOP_SHORTCUT: Shortcut = Shortcut::key(Key::Escape);
const NARROWEST_LIST: f32 = 320.0;
const STACKED_BELOW: f32 = CONTROLS_WIDTH + NARROWEST_LIST;
const ROWS_KEPT_BELOW_STACKED_CONTROLS: f32 = 6.0;

struct RunIds {
    button: WidgetId,
    progress: WidgetId,
    progress_bar: WidgetId,
    progress_text: WidgetId,
    result: WidgetId,
    measured: WidgetId,
    unmeasured: WidgetId,
    fps: WidgetId,
    cpu_p95: WidgetId,
    frames: WidgetId,
    renderer: WidgetId,
}

struct Ids {
    run: RunIds,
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
    header: Header,
    demo_switch: Option<DemoScene>,
    fitted: Option<Size>,
    clicks: u32,
    randomized: u32,
    meter: Meter,
    run_scrolls_back: bool,
    run_step_awaits_presentation: bool,
}

fn panel_group(gap: f32) -> Container {
    Container::new(Style {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::START,
        gap: LayoutSize {
            width: zero(),
            height: length(gap),
        },
        size: LayoutSize {
            width: percent(1.0),
            height: auto(),
        },
        flex_shrink: 0.0,
        ..Default::default()
    })
}

fn heading(title: &str) -> Label {
    Label::new(title).font_size(15.0).weight(600)
}

fn note(text: &str) -> Label {
    Label::new(text)
        .font_size(12.0)
        .color(Role::Muted)
        .wrap(true)
}

fn insert_result_row(tree: &mut UiTree, rows: WidgetId, name: &str) -> WidgetId {
    let row = tree.insert(
        Some(rows),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: LayoutSize {
                width: length(12.0),
                height: zero(),
            },
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            max_size: LayoutSize {
                width: length(WIDEST_RESULT),
                height: auto(),
            },
            ..Default::default()
        }),
    );
    let name = tree.insert(
        Some(row),
        Label::new(name).font_size(12.0).color(Role::Muted),
    );
    let mut name_style = StylePatch::EMPTY;
    name_style.flex_shrink = Some(0.0);
    tree.set_inline_style(name, name_style);
    let value = tree.insert(Some(row), heading("").align(TextAlign::End).wrap(true));
    let mut value_style = StylePatch::EMPTY;
    value_style.flex_grow = Some(1.0);
    value_style.flex_basis = Some(Length::Px(0.0));
    value_style.min_width = Some(Length::Px(0.0));
    tree.set_inline_style(value, value_style);
    value
}

impl RunIds {
    fn insert(tree: &mut UiTree, group: WidgetId) -> Self {
        let start = tree.insert(Some(group), panel_group(8.0));
        let button = tree.insert(
            Some(start),
            Button::new("Run benchmark")
                .default_button(true)
                .shortcut(RUN_SHORTCUT),
        );
        let mut button_style = StylePatch::EMPTY;
        button_style.min_width = Some(Length::Px(RUN_BUTTON_WIDTH_WITH_EITHER_LABEL));
        tree.set_inline_style(button, button_style);
        tree.add_shortcut(RUN_WHILE_FOCUSED, button);
        tree.add_shortcut(STOP_SHORTCUT, button);
        tree.insert(
            Some(start),
            note(&format!(
                "Scrolls the list and changes a row for {RUN_FRAMES} frames."
            )),
        );

        let progress = tree.insert(Some(group), panel_group(6.0));
        let progress_bar = tree.insert(Some(progress), ProgressBar::new(PANEL_CONTENT_WIDTH));
        let mut progress_bar_style = StylePatch::EMPTY;
        progress_bar_style.width = Some(Length::Percent(1.0));
        tree.set_inline_style(progress_bar, progress_bar_style);
        tree.set_accessible_label(progress_bar, "Benchmark progress");
        let progress_text = tree.insert(Some(progress), note(""));

        let result = tree.insert(Some(group), panel_group(8.0));
        tree.insert(Some(result), heading("Result"));
        let measured = tree.insert(Some(result), panel_group(6.0));
        let fps = insert_result_row(tree, measured, "Frames per second");
        let cpu_p95 = insert_result_row(tree, measured, "CPU time per frame, p95");
        let frames = insert_result_row(tree, measured, "Frames");
        let renderer = insert_result_row(tree, measured, "Renderer");
        tree.insert(
            Some(measured),
            note(
                "The display's refresh rate limits frames per second. \
                 p95 is the CPU time 95% of frames stay under.",
            ),
        );
        let unmeasured = tree.insert(
            Some(result),
            note("Stopped before a frame was measured. Run it again for a result."),
        );
        tree.set_hidden(progress, true);
        tree.set_hidden(result, true);
        Self {
            button,
            progress,
            progress_bar,
            progress_text,
            result,
            measured,
            unmeasured,
            fps,
            cpu_p95,
            frames,
            renderer,
        }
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

        let header = Header::insert(&mut tree, root, DemoScene::Benchmark);
        tree.set_hidden(header.tools, true);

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
                    height: length(PANEL_GROUP_GAP),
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
        let run_group = tree.insert(Some(controls_scroll), panel_group(RUN_PARTS_GAP));
        tree.insert(
            Some(run_group),
            Label::new(format!("{rows} rows in one widget tree"))
                .font_size(24.0)
                .weight(700)
                .wrap(true),
        );
        let run = RunIds::insert(&mut tree, run_group);

        let about = tree.insert(Some(controls_scroll), panel_group(8.0));
        tree.insert(
            Some(about),
            Label::new(
                "Scroll the list, change its sample values or type a name. Scrolling only \
                 re-composites cached commands. Editing a row re-lays-out and repaints that \
                 row alone; offscreen rows are culled.",
            )
            .color(Role::Muted)
            .wrap(true),
        );
        let stacked_status = tree.insert(Some(about), note(""));
        tree.set_hidden(stacked_status, true);

        let section = |tree: &mut UiTree, title: &str| {
            let group = tree.insert(Some(controls_scroll), panel_group(10.0));
            tree.insert(Some(group), heading(title));
            group
        };
        let wrapping_row = |tree: &mut UiTree, group: WidgetId| {
            tree.insert(
                Some(group),
                Container::wrapping_row(10.0, 10.0).align_items(AlignItems::CENTER),
            )
        };
        let rows_section = section(&mut tree, "Rows");
        let row = wrapping_row(&mut tree, rows_section);
        let randomize = tree.insert(Some(row), Button::new("Change visible values"));
        let jump = tree.insert(Some(row), Button::new("Jump to the middle"));
        let widgets_section = section(&mut tree, "Widgets in the same tree");
        let row = wrapping_row(&mut tree, widgets_section);
        let increment = tree.insert(Some(row), Button::new("Increment"));
        let counter = tree.insert(Some(row), Label::new("Clicked 0 times"));
        let name = tree.insert(
            Some(widgets_section),
            TextField::new("Type your name", PANEL_CONTENT_WIDTH),
        );
        tree.set_accessible_label(name, "Your name");
        let greeting = tree.insert(Some(widgets_section), Label::new("Hello!").wrap(true));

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
                padding: LayoutRect::length(LIST_PAD),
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
                run,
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
            header,
            demo_switch: None,
            fitted: None,
            clicks: 0,
            randomized: 0,
            meter: Meter::default(),
            run_scrolls_back: false,
            run_step_awaits_presentation: false,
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
        self.header.set_compact(&mut self.tree, stacked);
        self.tree.set_hidden(self.header.status, stacked);
        self.show_status();
    }

    fn show_status(&mut self) {
        let status = self.meter.status().to_owned();
        let stacked = self.stacked();
        self.tree
            .set_hidden(self.ids.stacked_status, !stacked || status.is_empty());
        for label in [self.header.status, self.ids.stacked_status] {
            self.tree
                .update::<Label, _>(label, |l, cx| l.set_text(cx, status.clone()));
        }
    }

    pub fn metered(mut self, meter: Meter) -> Self {
        self.meter = meter;
        self.tree
            .set_enabled(self.ids.run.button, !self.meter.bench());
        self
    }

    fn toggle_run(&mut self) {
        if self.meter.running() {
            self.meter.stop_run();
        } else {
            self.meter.start_run();
            self.run_step_awaits_presentation = false;
            self.tree
                .update::<ScrollView, _>(self.ids.scroll, |s, cx| s.set_offset(cx, 0.0));
        }
        self.show_run();
    }

    fn next_run_offset_between_the_ends(&mut self) -> f32 {
        let (offset, end) = (self.list_offset(), self.list_end());
        if offset >= end {
            self.run_scrolls_back = true;
        } else if offset <= 0.0 {
            self.run_scrolls_back = false;
        }
        if self.run_scrolls_back {
            (offset - SCROLL_PER_FRAME).max(0.0)
        } else {
            (offset + SCROLL_PER_FRAME).min(end)
        }
    }

    fn show_run(&mut self) {
        let tree = &mut self.tree;
        let ids = &self.ids.run;
        let run = self.meter.run();
        let running = self.meter.running();
        tree.update::<Button, _>(ids.button, |button, cx| {
            button.set_label(cx, if running { "Stop" } else { "Run benchmark" });
        });
        tree.set_hidden(ids.progress, !running);
        let has_ended = matches!(run, Run::Finished(_) | Run::StoppedEmpty);
        tree.set_hidden(ids.result, !has_ended);
        tree.set_hidden(ids.measured, !matches!(run, Run::Finished(_)));
        tree.set_hidden(ids.unmeasured, !matches!(run, Run::StoppedEmpty));
        match run {
            Run::Running { done } => {
                tree.update::<ProgressBar, _>(ids.progress_bar, |bar, cx| {
                    bar.set_value(cx, f64::from(*done), f64::from(RUN_FRAMES));
                });
                tree.update::<Label, _>(ids.progress_text, |label, cx| {
                    label.set_text(cx, format!("{done} of {RUN_FRAMES} frames"));
                });
            }
            Run::Finished(result) => {
                for (id, value) in [
                    (ids.fps, format!("{:.1}", result.fps)),
                    (ids.cpu_p95, format!("{:.2} ms", result.cpu_p95)),
                    (ids.frames, frames_text(result)),
                    (ids.renderer, result.backend.clone()),
                ] {
                    tree.update::<Label, _>(id, |label, cx| label.set_text(cx, value));
                }
            }
            Run::Idle | Run::StoppedEmpty => {}
        }
    }

    fn ask_for_the_frame_that_shows_the_result(&mut self) {
        self.tree
            .update::<Container, _>(self.ids.controls, |_, cx| cx.request_animation_frame());
    }

    fn clicked(&mut self, source: WidgetId) {
        if source == self.ids.run.button {
            self.toggle_run();
        } else if source == self.ids.increment {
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

    fn list_offset(&self) -> f32 {
        self.tree
            .get::<ScrollView>(self.ids.scroll)
            .map_or(0.0, ScrollView::offset)
    }

    fn list_end(&self) -> f32 {
        self.tree
            .layout(self.ids.scroll)
            .map_or(0.0, |l| (l.content_size.height - l.rect.height).max(0.0))
    }

    fn visible_rows(&self) -> std::ops::Range<usize> {
        let offset = self.list_offset();
        let height = self
            .tree
            .layout(self.ids.scroll)
            .map_or(0.0, |l| l.rect.height);
        let below_the_row_above_first = offset - LIST_PAD + ROW_GAP;
        let first = (below_the_row_above_first / (ROW_HEIGHT + ROW_GAP)) as usize;
        let last = ((offset + height - LIST_PAD) / (ROW_HEIGHT + ROW_GAP)).ceil() as usize;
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
        if self.continuous() {
            self.bench_step(self.meter.frame(), text);
        }
        self.show_status();
    }

    fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
        self.fit_to(viewport);
        self.tree.prepare(viewport, text).is_some()
    }

    fn frame_presented(&mut self, report: &FrameReport<'_>) {
        let widgets = Some(self.widget_count());
        let shows_a_run_step = std::mem::take(&mut self.run_step_awaits_presentation);
        if !(self.meter.running() && shows_a_run_step) {
            self.meter.presented_without_a_run_step(report, widgets);
            return;
        }
        self.meter.presented(report, widgets);
        self.show_run();
        if !self.meter.running() {
            self.ask_for_the_frame_that_shows_the_result();
        }
    }

    fn continuous(&self) -> bool {
        self.meter.bench() || self.meter.running()
    }

    fn wants_close(&self) -> bool {
        self.meter.finished()
    }

    fn handle(&mut self, message: Message, _text: &mut TextStore) {
        if let Some(&DemoChosen(demo)) = message.downcast_ref() {
            self.demo_switch = Some(demo);
        } else if message.downcast_ref::<ButtonClicked>().is_some() {
            self.clicked(message.source);
        } else if let Some(&ShortcutPressed(shortcut)) = message.downcast_ref() {
            if shortcut == STOP_SHORTCUT {
                self.meter.stop_run();
                self.show_run();
            } else if self.tree.focused() == Some(self.ids.run.button) {
                self.toggle_run();
            }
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
        if self.meter.running() {
            if std::mem::replace(&mut self.run_step_awaits_presentation, true) {
                return;
            }
            let offset = self.next_run_offset_between_the_ends();
            self.tree
                .update::<ScrollView, _>(self.ids.scroll, |s, cx| s.set_offset(cx, offset));
        } else {
            let pos = center_of(&self.tree, self.ids.scroll);
            self.dispatch(
                Event::Wheel {
                    pos,
                    delta: Point::new(0.0, -SCROLL_PER_FRAME),
                    glide: false,
                },
                text,
            );
        }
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

fn frames_text(result: &RunResult) -> String {
    if result.stopped {
        format!("{} of {RUN_FRAMES}, stopped", result.frames)
    } else {
        result.frames.to_string()
    }
}

fn value_text(row: u32, seed: u32) -> String {
    let v = (row.wrapping_mul(2_654_435_761) ^ seed.wrapping_mul(40_503)) % 10_000;
    format!("{}.{:02}", v / 100, v % 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y_audit::{describe, press_as_assistive_technology, unnamed_controls};
    use noa_gpui_core::{Modifiers, PointerButton};
    use noa_gpui_scene::{ImageId, Rect};
    use noa_gpui_text::FontOptions;

    fn demo_at(width: f32, height: f32) -> (UiDemo, TextStore, Size) {
        demo_with_rows(1000, width, height)
    }

    fn demo_with_rows(rows: u32, width: f32, height: f32) -> (UiDemo, TextStore, Size) {
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        let mut demo = UiDemo::new(rows, &assets);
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

    fn metal_frame() -> FrameReport<'static> {
        FrameReport {
            backend: "Metal",
            viewport: noa_gpui_platform::noa_gpui_render_wgpu::Viewport {
                width: 640,
                height: 1280,
                scale_factor: 2.0,
            },
            stats: Default::default(),
            cpu: std::time::Duration::from_millis(1),
        }
    }

    fn present(demo: &mut UiDemo, text: &mut TextStore, size: Size, frames: u32) {
        for _ in 0..frames {
            demo.before_frame(text);
            demo.prepare(size, text);
            demo.frame_presented(&metal_frame());
        }
    }

    fn click(demo: &mut UiDemo, text: &mut TextStore, size: Size, id: WidgetId) {
        let pos = center_of(&demo.tree, id);
        let button = PointerButton::Primary;
        demo.dispatch(Event::PointerMove { pos }, text);
        demo.dispatch(Event::PointerDown { pos, button }, text);
        demo.dispatch(Event::PointerUp { pos, button }, text);
        demo.prepare(size, text);
    }

    fn command_return(demo: &mut UiDemo, text: &mut TextStore, size: Size) {
        let modifiers = Modifiers {
            command: true,
            ..Default::default()
        };
        let key = Key::Enter;
        demo.dispatch(Event::KeyDown { key, modifiers }, text);
        demo.prepare(size, text);
    }

    fn button_label(demo: &UiDemo) -> &str {
        demo.tree
            .get::<Button>(demo.ids.run.button)
            .unwrap()
            .label()
    }

    #[test]
    fn a_run_shows_its_progress_then_its_result_and_the_window_rests() {
        let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
        let RunIds {
            button,
            progress,
            progress_bar,
            progress_text,
            result,
            measured,
            unmeasured,
            fps,
            cpu_p95,
            frames,
            renderer,
        } = demo.ids.run;
        assert!(demo.tree.is_hidden(progress) && demo.tree.is_hidden(result));
        assert!(!demo.continuous());

        click(&mut demo, &mut text, size, button);
        assert_eq!(button_label(&demo), "Stop");
        assert_eq!(demo.tree.focused(), Some(button));
        assert!(!demo.tree.is_hidden(progress) && demo.tree.is_hidden(result));
        assert_eq!(rect(&demo, progress_bar).width, PANEL_CONTENT_WIDTH);
        assert_eq!(label(&demo, progress_text), "0 of 300 frames");

        present(&mut demo, &mut text, size, 120);
        assert_eq!(*demo.meter.run(), Run::Running { done: 120 });
        assert_eq!(label(&demo, progress_text), "120 of 300 frames");
        let bar = demo.tree.get::<ProgressBar>(progress_bar).unwrap();
        assert_eq!(bar.fraction(), Some(0.4));
        assert!(demo.continuous());
        assert!(demo.visible_rows().start > 0, "the list scrolls");

        present(&mut demo, &mut text, size, 180);
        assert!(!demo.continuous());
        assert!(!demo.wants_close());
        for seconds_until_the_scroller_has_faded in [1.0, 2.0, 3.0] {
            demo.before_frame(&mut text);
            demo.animate(seconds_until_the_scroller_has_faded, &mut text);
            demo.prepare(size, &mut text);
            demo.frame_presented(&metal_frame());
        }
        assert!(!demo.needs_update(size), "nothing asks for a frame");

        assert_eq!(button_label(&demo), "Run benchmark");
        assert_eq!(demo.tree.focused(), Some(button));
        assert!(demo.tree.is_hidden(progress));
        assert!(!demo.tree.is_hidden(measured) && demo.tree.is_hidden(unmeasured));
        assert!(label(&demo, fps).parse::<f32>().unwrap() > 0.0);
        assert_eq!(label(&demo, cpu_p95), "1.00 ms");
        assert_eq!(label(&demo, frames), "300");
        assert_eq!(label(&demo, renderer), "Metal");
        let explanation = *demo.tree.children(measured).last().unwrap();
        assert_eq!(
            label(&demo, explanation),
            "The display's refresh rate limits frames per second. \
             p95 is the CPU time 95% of frames stay under."
        );
    }

    #[test]
    fn one_more_frame_shows_the_result_when_no_scroller_is_fading() {
        let rows_that_all_show = 3;
        let (mut demo, mut text, size) = demo_with_rows(rows_that_all_show, 1280.0, 800.0);
        command_return(&mut demo, &mut text, size);
        present(&mut demo, &mut text, size, RUN_FRAMES - 1);
        demo.before_frame(&mut text);
        demo.animate(5.0, &mut text);
        demo.prepare(size, &mut text);
        assert!(demo.continuous() && !demo.tree.wants_animation_frame());
        demo.frame_presented(&metal_frame());
        assert!(!demo.continuous() && demo.tree.wants_animation_frame());
        demo.before_frame(&mut text);
        demo.animate(5.1, &mut text);
        assert!(demo.prepare(size, &mut text));
        assert!(demo.tree.visible_rect(demo.ids.run.fps).is_some());
        demo.frame_presented(&metal_frame());
        assert!(!demo.needs_update(size));
    }

    #[test]
    fn a_run_can_be_stopped_and_run_again() {
        let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
        let RunIds {
            button,
            result,
            frames,
            ..
        } = demo.ids.run;
        let stops: [fn(&mut UiDemo, &mut TextStore, Size); 5] = [
            |demo, text, size| click(demo, text, size, demo.ids.run.button),
            command_return,
            |demo, text, size| key(demo, text, size, Key::Escape),
            |demo, text, size| key(demo, text, size, Key::Space),
            |demo, text, size| key(demo, text, size, Key::Enter),
        ];
        for (i, stop) in stops.into_iter().enumerate() {
            demo.tree.set_focus(Some(button));
            command_return(&mut demo, &mut text, size);
            assert!(demo.meter.running(), "{i}");
            assert!(demo.tree.is_hidden(result), "{i}: the last result is gone");
            let done = 2 + i as u32;
            present(&mut demo, &mut text, size, done);
            stop(&mut demo, &mut text, size);
            assert!(!demo.continuous(), "{i}");
            assert_eq!(
                label(&demo, frames),
                format!("{done} of 300, stopped"),
                "{i}"
            );
            assert_eq!(demo.tree.focused(), Some(button), "{i}");
        }
        key(&mut demo, &mut text, size, Key::Escape);
        assert!(!demo.meter.running(), "Escape only stops");
        assert!(!demo.tree.is_hidden(result), "and keeps the result");
        key(&mut demo, &mut text, size, Key::Enter);
        assert!(demo.meter.running(), "Return on the focused button");
        present(&mut demo, &mut text, size, RUN_FRAMES);
        assert_eq!(label(&demo, frames), "300");
    }

    #[test]
    fn a_run_scrolls_in_every_frame_from_the_top_wherever_the_list_was() {
        for rows in [20, 70, 1000] {
            let mut offsets_of_the_first_run = Vec::new();
            for start in ["the top", "the last run's end", "the end of the list"] {
                let case = format!("{rows} rows from {start}");
                let (mut demo, mut text, size) = demo_with_rows(rows, 1280.0, 800.0);
                match start {
                    "the last run's end" => {
                        command_return(&mut demo, &mut text, size);
                        present(&mut demo, &mut text, size, RUN_FRAMES);
                    }
                    "the end of the list" => {
                        let pos = center_of(&demo.tree, demo.ids.scroll);
                        let delta = Point::new(0.0, -1.0e6);
                        let glide = false;
                        demo.dispatch(Event::Wheel { pos, delta, glide }, &mut text);
                        demo.prepare(size, &mut text);
                        assert!(demo.visible_rows().contains(&(rows as usize - 1)));
                    }
                    _ => {}
                }

                command_return(&mut demo, &mut text, size);
                assert_eq!(demo.list_offset(), 0.0, "{case}");
                let mut offsets = vec![0.0];
                for frame in 1..=RUN_FRAMES {
                    present(&mut demo, &mut text, size, 1);
                    let offset = demo.list_offset();
                    let end = demo.list_end();
                    assert!(
                        (0.0..=end).contains(&offset),
                        "{case}, {frame}: {offset} of {end}"
                    );
                    assert_ne!(Some(&offset), offsets.last(), "{case}, frame {frame}");
                    offsets.push(offset);
                }
                assert!(!demo.meter.running(), "{case}");
                if start == "the top" {
                    offsets_of_the_first_run = offsets;
                } else {
                    assert_eq!(offsets, offsets_of_the_first_run, "{case}");
                }
            }
        }
    }

    #[test]
    fn a_run_scrolls_by_the_same_amount_whatever_keys_are_held() {
        let none = Modifiers::default();
        let shift = Modifiers {
            shift: true,
            ..none
        };
        let every_modifier = Modifiers {
            shift: true,
            ctrl: true,
            alt: true,
            command: true,
            ..none
        };
        let offsets_of_a_run_with = |held: Modifiers| -> Vec<f32> {
            let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
            command_return(&mut demo, &mut text, size);
            demo.dispatch(Event::ModifiersChanged(held), &mut text);
            let offsets = (0..RUN_FRAMES)
                .map(|_| {
                    present(&mut demo, &mut text, size, 1);
                    demo.list_offset()
                })
                .collect();
            assert!(matches!(demo.meter.run(), Run::Finished(_)), "{held:?}");
            offsets
        };
        let scrolled_in_every_frame: Vec<f32> = (1..=RUN_FRAMES)
            .map(|frame| frame as f32 * SCROLL_PER_FRAME)
            .collect();
        for held in [none, shift, every_modifier] {
            assert_eq!(
                offsets_of_a_run_with(held),
                scrolled_in_every_frame,
                "{held:?}"
            );
        }
    }

    #[test]
    fn a_run_scrolls_once_for_each_frame_it_counts() {
        type Start = fn(&mut UiDemo, &mut TextStore, Size);
        let starts: [(&str, Start); 2] = [
            ("a key between two frames", command_return),
            ("assistive technology within a frame", |demo, text, size| {
                demo.before_frame(text);
                press_as_assistive_technology(demo, text, size, "Run benchmark");
                demo.frame_presented(&metal_frame());
                assert_eq!(*demo.meter.run(), Run::Running { done: 0 });
            }),
        ];
        for (started_with, start) in starts {
            let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
            for run in 1..=2 {
                start(&mut demo, &mut text, size);
                assert_eq!(demo.list_offset(), 0.0, "{started_with}, run {run}");
                for frame in 1..=RUN_FRAMES {
                    let case = format!("{started_with}, run {run}, frame {frame}");
                    let scrolled = frame as f32 * SCROLL_PER_FRAME;
                    let attempts_without_a_surface = match frame {
                        1 | 31 => 1,
                        RUN_FRAMES => 3,
                        _ => 0,
                    };
                    for _ in 0..attempts_without_a_surface {
                        demo.before_frame(&mut text);
                        demo.prepare(size, &mut text);
                        assert_eq!(demo.list_offset(), scrolled, "{case}: not presented");
                        assert_eq!(*demo.meter.run(), Run::Running { done: frame - 1 });
                    }
                    present(&mut demo, &mut text, size, 1);
                    assert_eq!(demo.list_offset(), scrolled, "{case}");
                }
                assert_eq!(label(&demo, demo.ids.run.frames), "300", "{started_with}");
                assert!(!demo.continuous(), "{started_with}, run {run}");
            }
        }
    }

    #[test]
    fn a_run_restarted_before_its_frame_is_presented_scrolls_from_the_top() {
        let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
        command_return(&mut demo, &mut text, size);
        present(&mut demo, &mut text, size, 10);
        demo.before_frame(&mut text);
        press_as_assistive_technology(&mut demo, &mut text, size, "Stop");
        assert_eq!(label(&demo, demo.ids.run.frames), "10 of 300, stopped");
        press_as_assistive_technology(&mut demo, &mut text, size, "Run benchmark");
        demo.frame_presented(&metal_frame());
        assert_eq!(*demo.meter.run(), Run::Running { done: 0 });
        assert_eq!(demo.list_offset(), 0.0);
        present(&mut demo, &mut text, size, 1);
        assert_eq!(*demo.meter.run(), Run::Running { done: 1 });
        assert_eq!(demo.list_offset(), SCROLL_PER_FRAME);
    }

    #[test]
    fn the_launch_benchmark_scrolls_on_from_where_the_list_is() {
        let (demo, mut text, size) = demo_at(1280.0, 800.0);
        let mut demo = demo.metered(Meter::new(crate::app::Config {
            bench_frames: Some(RUN_FRAMES),
            ..Default::default()
        }));
        let scroll = demo.ids.scroll;
        demo.tree
            .update::<ScrollView, _>(scroll, |s, cx| s.set_offset(cx, 400.0));
        demo.prepare(size, &mut text);
        present(&mut demo, &mut text, size, 10);
        assert_eq!(demo.list_offset(), 470.0);
    }

    #[test]
    fn stopping_before_a_frame_says_so() {
        for presented in [0, 1] {
            let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
            let ids = &demo.ids.run;
            let (button, result, measured, unmeasured) =
                (ids.button, ids.result, ids.measured, ids.unmeasured);
            click(&mut demo, &mut text, size, button);
            present(&mut demo, &mut text, size, presented);
            click(&mut demo, &mut text, size, button);
            assert_eq!(*demo.meter.run(), Run::StoppedEmpty, "{presented}");
            assert!(!demo.tree.is_hidden(result), "{presented}");
            assert!(demo.tree.is_hidden(measured), "{presented}");
            assert!(!demo.tree.is_hidden(unmeasured), "{presented}");
            assert_eq!(
                label(&demo, unmeasured),
                "Stopped before a frame was measured. Run it again for a result."
            );
        }
    }

    #[test]
    fn return_in_the_name_field_does_not_start_a_run() {
        let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
        loop {
            key(&mut demo, &mut text, size, Key::Tab);
            let focused = demo.tree.focused().expect("Tab focuses a control");
            if demo.tree.get::<TextField>(focused).is_some() {
                break;
            }
        }
        key(&mut demo, &mut text, size, Key::Enter);
        assert_eq!(*demo.meter.run(), Run::Idle);
        command_return(&mut demo, &mut text, size);
        assert!(demo.meter.running());
        key(&mut demo, &mut text, size, Key::Enter);
        assert!(demo.meter.running());
        key(&mut demo, &mut text, size, Key::Escape);
        assert!(!demo.meter.running());
    }

    #[test]
    fn command_return_on_a_focused_demo_button_runs_and_stops_without_leaving() {
        for (width, tabs_to_the_button, demo_plain_return_opens) in [
            (1280.0, 1, None),
            (1280.0, 2, Some(DemoScene::Catalog)),
            (1280.0, 3, Some(DemoScene::MiniOs)),
            (320.0, 1, None),
        ] {
            let case = format!("{width}, {tabs_to_the_button}");
            let (mut demo, mut text, size) = demo_at(width, 640.0);
            for _ in 0..tabs_to_the_button {
                key(&mut demo, &mut text, size, Key::Tab);
            }
            let focused = demo.tree.focused().expect("Tab focuses a demo button");
            assert!(
                demo.tree
                    .ancestors(focused)
                    .any(|above| above == demo.header.bar),
                "{case}"
            );

            command_return(&mut demo, &mut text, size);
            assert!(demo.meter.running(), "{case}");
            present(&mut demo, &mut text, size, 2);
            command_return(&mut demo, &mut text, size);
            assert!(!demo.meter.running(), "{case}");
            let frames = label(&demo, demo.ids.run.frames);
            assert_eq!(frames, "2 of 300, stopped", "{case}");
            assert_eq!(demo.take_demo_switch(), None, "{case}");
            assert_eq!(demo.tree.focused(), Some(focused), "{case}");

            for plain in [Key::Enter, Key::Space] {
                demo.tree.set_focus(Some(focused));
                key(&mut demo, &mut text, size, plain);
                let opens = demo.take_demo_switch();
                assert_eq!(opens, demo_plain_return_opens, "{case}: {plain:?}");
                assert!(!demo.meter.running(), "{case}: {plain:?}");
                let menu_shows = demo.tree.overlays().count() > 0;
                assert_eq!(menu_shows, demo.stacked(), "{case}: {plain:?}");
                key(&mut demo, &mut text, size, Key::Escape);
                assert_eq!(demo.tree.overlays().count(), 0, "{case}: {plain:?}");
            }
        }
    }

    #[test]
    fn the_run_button_shows_without_scrolling_at_320_points() {
        let (mut demo, mut text, size) = demo_at(320.0, 640.0);
        let button = demo.ids.run.button;
        for run in ["idle", "running", "stopped"] {
            let r = rect(&demo, button);
            assert_eq!(demo.tree.visible_rect(button), Some(r), "{run}");
            assert!(r.width > 0.0 && r.height > 0.0, "{run}: {r:?}");
            command_return(&mut demo, &mut text, size);
            present(&mut demo, &mut text, size, 2);
        }
    }

    #[test]
    fn the_run_button_stays_under_the_pointer_when_its_label_changes() {
        let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
        let button = demo.ids.run.button;
        let idle = rect(&demo, button);
        click(&mut demo, &mut text, size, button);
        assert_eq!(rect(&demo, button), idle);
    }

    #[test]
    fn the_launch_benchmark_leaves_the_button_out_of_use() {
        let (demo, mut text, size) = demo_at(1280.0, 800.0);
        let config = crate::app::Config {
            bench_frames: Some(3),
            ..Default::default()
        };
        let mut demo = demo.metered(Meter::new(config));
        command_return(&mut demo, &mut text, size);
        assert!(!demo.tree.is_enabled(demo.ids.run.button));
        assert_eq!(button_label(&demo), "Run benchmark");
        assert!(demo.continuous() && !demo.wants_close());
        present(&mut demo, &mut text, size, 3);
        assert!(demo.wants_close());
        assert_eq!(*demo.meter.run(), Run::Idle);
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
        for (width, shown, hidden) in [(320.0, 1, 0), (1280.0, 0, 1)] {
            let (mut demo, mut text, size) = demo_at(width, 640.0);
            let labels = [demo.header.status, demo.ids.stacked_status];
            assert!(
                demo.tree.is_hidden(labels[1]),
                "{width}: empty before a frame"
            );
            demo.frame_presented(&metal_frame());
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

    #[test]
    fn change_visible_values_changes_every_row_in_sight() {
        for offset in [0.0, 40.0, 43.0, 47.0, 100.0] {
            let (mut demo, mut text, size) = demo_at(1280.0, 800.0);
            let scroll = demo.ids.scroll;
            demo.tree
                .update::<ScrollView, _>(scroll, |s, cx| s.set_offset(cx, offset));
            demo.prepare(size, &mut text);
            let in_sight: Vec<usize> = (0..demo.ids.values.len())
                .filter(|&row| {
                    let row = demo.tree.parent(demo.ids.values[row]).unwrap();
                    demo.tree.visible_rect(row).is_some_and(|r| !r.is_empty())
                })
                .collect();
            assert_eq!(
                demo.visible_rows().collect::<Vec<_>>(),
                in_sight,
                "{offset}"
            );
        }
    }
}
