use noa_gpui_core::{Key, Shortcut, UiTree, WidgetId};
use noa_gpui_platform::FrameReport;
use noa_gpui_scene::Point;

use crate::app::Config;
use crate::timing::FrameTimer;

pub const RUN_FRAMES: u32 = 300;
pub const RUN_SHORTCUT: Shortcut = Shortcut {
    command: true,
    ..Shortcut::key(Key::Enter)
};
const FRAMES_FOR_AN_INTERVAL: u32 = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub fps: f32,
    pub cpu_p95: f32,
    pub frames: usize,
    pub backend: String,
    pub stopped: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Run {
    #[default]
    Idle,
    Running {
        done: u32,
    },
    Finished(RunResult),
    StoppedEmpty,
}

#[derive(Default)]
pub struct Meter {
    config: Config,
    timer: FrameTimer,
    frame: u64,
    status: String,
    finished: bool,
    run: Run,
    run_timer: FrameTimer,
    run_backend: String,
}

impl Meter {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            ..Default::default()
        }
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn bench(&self) -> bool {
        self.config.bench_frames.is_some()
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    /// The benchmark has rendered all its frames, so the app should quit.
    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn run(&self) -> &Run {
        &self.run
    }

    pub fn running(&self) -> bool {
        matches!(self.run, Run::Running { .. })
    }

    pub fn start_run(&mut self) {
        if self.bench() {
            return;
        }
        self.run_timer = FrameTimer::default();
        self.run = Run::Running { done: 0 };
    }

    pub fn stop_run(&mut self) {
        if let Run::Running { done } = self.run {
            self.run = if done < FRAMES_FOR_AN_INTERVAL {
                Run::StoppedEmpty
            } else {
                Run::Finished(self.run_result(true))
            };
        }
    }

    fn record_run(&mut self, report: &FrameReport<'_>) {
        let Run::Running { done } = &mut self.run else {
            return;
        };
        *done += 1;
        let complete = *done == RUN_FRAMES;
        self.run_timer.record(report.cpu);
        report.backend.clone_into(&mut self.run_backend);
        if complete {
            self.run = Run::Finished(self.run_result(false));
        }
    }

    fn run_result(&self, stopped: bool) -> RunResult {
        let summary = self.run_timer.summary();
        RunResult {
            fps: summary.fps(),
            cpu_p95: summary.cpu.p95,
            frames: summary.frames,
            backend: self.run_backend.clone(),
            stopped,
        }
    }

    /// `widgets` is the widget count of a tree screen.
    pub fn presented(&mut self, report: &FrameReport<'_>, widgets: Option<usize>) {
        self.record_run(report);
        self.presented_without_a_run_step(report, widgets);
    }

    pub fn presented_without_a_run_step(
        &mut self,
        report: &FrameReport<'_>,
        widgets: Option<usize>,
    ) {
        self.timer.record(report.cpu);
        self.frame += 1;
        self.update_status(report, widgets);
        if let Some(n) = self.config.bench_frames
            && self.timer.frames() >= n as usize
            && !self.finished
        {
            self.finished = true;
            self.print_report(report);
        }
    }

    fn update_status(&mut self, report: &FrameReport<'_>, widgets: Option<usize>) {
        if self.frame % 30 != 1 && !self.status.is_empty() {
            return;
        }
        let FrameReport {
            backend,
            viewport,
            stats,
            ..
        } = report;
        let mut status = match widgets {
            Some(widgets) => format!("{backend} · {widgets} widgets"),
            None => format!(
                "{} · {}×{} @{:.1}x · {} quads / {} images / {} texts in {} batches",
                backend,
                viewport.width,
                viewport.height,
                viewport.scale_factor,
                stats.quads,
                stats.images,
                stats.texts,
                stats.batches
            ),
        };
        if self.bench() && self.timer.frames() > 1 {
            let recent = self.timer.recent(60);
            status += &format!(
                " · {:.0} fps · cpu p95 {:.2} ms",
                recent.fps(),
                recent.cpu.p95
            );
        }
        self.status = status;
    }

    fn print_report(&self, report: &FrameReport<'_>) {
        let FrameReport {
            backend,
            viewport,
            stats,
            ..
        } = report;
        let report = format!(
            "bench result\nbackend:        {}\nscene:          {:?}\ntarget:         {}x{}\ndraw items:     {} quads, {} images, {} texts ({} culled)\nbatches:        {}\n{}",
            backend,
            self.config.scene,
            viewport.width,
            viewport.height,
            stats.quads,
            stats.images,
            stats.texts,
            stats.culled,
            stats.batches,
            self.timer.summary()
        );
        #[cfg(target_arch = "wasm32")]
        log::info!("{report}");
        #[cfg(not(target_arch = "wasm32"))]
        println!("{report}");
    }
}

/// Window-space center of `id`, for synthesizing pointer and wheel events.
pub fn center_of(tree: &UiTree, id: WidgetId) -> Point {
    let size = tree.layout(id).map(|l| l.rect).unwrap_or_default();
    let origin = tree.window_origin(id).unwrap_or_default();
    Point::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn report(cpu_ms: u64) -> FrameReport<'static> {
        FrameReport {
            backend: "Metal",
            viewport: noa_gpui_platform::noa_gpui_render_wgpu::Viewport {
                width: 640,
                height: 1280,
                scale_factor: 2.0,
            },
            stats: Default::default(),
            cpu: Duration::from_millis(cpu_ms),
        }
    }

    #[test]
    fn a_run_on_the_screen_leaves_the_launch_benchmark_alone() {
        let mut launched = Meter::new(Config {
            bench_frames: Some(3),
            ..Default::default()
        });
        launched.start_run();
        assert_eq!(*launched.run(), Run::Idle);
        for frame in 1..=3 {
            assert!(!launched.finished(), "{frame}");
            launched.presented(&report(1), None);
        }
        assert!(launched.finished());
        assert_eq!(*launched.run(), Run::Idle);
        assert!(launched.status().contains("Metal"));

        let mut on_screen = Meter::default();
        on_screen.start_run();
        for _ in 0..RUN_FRAMES {
            assert!(on_screen.running());
            on_screen.presented(&report(1), Some(7));
        }
        assert!(matches!(on_screen.run(), Run::Finished(_)));
        assert!(!on_screen.bench() && !on_screen.finished());
        assert_eq!(on_screen.status(), "Metal · 7 widgets");
    }

    #[test]
    fn a_run_measures_neither_the_frames_nor_the_pause_before_it() {
        let mut meter = Meter::default();
        meter.presented(&report(90), None);
        let pause = Duration::from_millis(250);
        std::thread::sleep(pause);
        meter.start_run();
        meter.presented(&report(1), None);
        meter.presented(&report(1), None);
        meter.stop_run();
        let Run::Finished(result) = meter.run() else {
            panic!("{:?}", meter.run());
        };
        assert_eq!((result.cpu_p95, result.frames), (1.0, 2));
        assert!(result.stopped);
        assert!(result.fps > 1.0 / pause.as_secs_f32(), "{}", result.fps);
    }
}
