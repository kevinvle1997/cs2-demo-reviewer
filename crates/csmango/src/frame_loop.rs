use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use csmango_engine::{
    CheckFrame, CheckReport, CheckResult, CheckStep, Frame, FrameCheck, FramePlan, FrameReading,
    FrameTimes, LogEvent, MachineFacts, PowerUse, Redraw, WindowPixels, WindowPlace, check_step,
    plan_frames, refresh_interval, write_check_report,
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FrameEvent, FrameTiming, FrameTimingCollector,
    PowerMode, Window, WindowId,
};

use crate::log_file::append_log;
use crate::machine_reading::MachineReading;

/// The panels show a new reading this often. Every frame would make the
/// numbers unreadable and make showing them part of the cost they report.
const SHOWN_EVERY: Duration = Duration::from_millis(250);

const REPORT_FILE: &str = "spike-a-report.txt";
const NO_FRAMES_REPORT: &str =
    "The check measured no frames. Keep the window visible while it runs.";

/// What the frame-time panel shows.
pub(crate) struct Shown {
    pub(crate) reading: FrameReading,
    pub(crate) refresh: Duration,
    /// Whether the system reported the refresh interval. Otherwise it is the
    /// usual gap between frames, which is only as steady as the frames are.
    pub(crate) refresh_reported: bool,
    pub(crate) plan: FramePlan,
}

pub(crate) enum Check {
    NotRun,
    Running {
        started: Instant,
        frames: FrameCheck,
        quit_when_done: bool,
    },
    Reported {
        /// The text that gets pasted back.
        report: String,
        /// `None` when no frame was measured.
        result: Option<Box<CheckResult>>,
        saved_to: Option<PathBuf>,
    },
}

/// What the window was doing at the last tick, which the frames drawn since
/// are counted under.
struct Surroundings {
    window: WindowPlace,
    power: PowerUse,
    /// Screen pixels to one layout pixel.
    scale: f32,
}

impl Surroundings {
    fn read(window: &Window, cx: &App) -> Self {
        Self {
            window: if window.is_window_active() {
                WindowPlace::InFront
            } else {
                WindowPlace::Behind
            },
            power: power_use(cx.power_mode()),
            scale: window.scale_factor(),
        }
    }
}

fn power_use(mode: PowerMode) -> PowerUse {
    match mode {
        PowerMode::LowPower => PowerUse::Saving,
        PowerMode::Unknown | PowerMode::Balanced | PowerMode::HighPower => PowerUse::Normal,
    }
}

/// A frame that was drawn and is waiting to be handed to the display.
struct DrawnFrame {
    frame: Frame,
    at: Instant,
}

/// The playing test scene and what its frames cost. GPUI's frame trace says
/// what each frame took; the engine says what that means.
pub(crate) struct FrameLoop {
    window: WindowId,
    machine: Entity<MachineReading>,
    trace: FrameTimingCollector,
    times: FrameTimes,
    drawn: Option<DrawnFrame>,
    last_draw: Option<Instant>,
    reported_refresh: Option<Duration>,
    playing: bool,
    played: Duration,
    last_tick: Option<Instant>,
    shown: Option<Shown>,
    shown_at: Option<Instant>,
    surroundings: Surroundings,
    /// Whether the window is drawn at the screen's own pixels.
    screen_pixels: bool,
    check: Check,
}

impl FrameLoop {
    pub(crate) fn new(
        window: WindowId,
        machine: Entity<MachineReading>,
        screen_pixels: bool,
    ) -> Self {
        Self {
            window,
            machine,
            trace: FrameTimingCollector::new(),
            times: FrameTimes::default(),
            drawn: None,
            last_draw: None,
            reported_refresh: None,
            playing: true,
            played: Duration::ZERO,
            last_tick: None,
            shown: None,
            shown_at: None,
            surroundings: Surroundings {
                window: WindowPlace::InFront,
                power: PowerUse::Normal,
                scale: 1.0,
            },
            screen_pixels,
            check: Check::NotRun,
        }
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.playing
    }

    pub(crate) fn scene_time(&self) -> Duration {
        self.played
    }

    pub(crate) fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    pub(crate) fn check(&self) -> &Check {
        &self.check
    }

    pub(crate) fn is_checking(&self) -> bool {
        matches!(self.check, Check::Running { .. })
    }

    /// How often the scene should redraw right now.
    pub(crate) fn redraw(&self, now: Instant) -> Redraw {
        if let Check::Running { started, .. } = &self.check {
            return match check_step(now.duration_since(*started)) {
                CheckStep::Measure(redraw) => redraw,
                CheckStep::Settle | CheckStep::Done => Redraw::EveryRefresh,
            };
        }
        self.shown
            .as_ref()
            .map_or(Redraw::EveryRefresh, |shown| shown.plan.redraw)
    }

    pub(crate) fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            self.pause(cx);
        } else {
            self.play();
        }
        cx.notify();
    }

    pub(crate) fn start_check(&mut self, quit_when_done: bool, cx: &mut Context<Self>) {
        self.play();
        self.check = Check::Running {
            started: Instant::now(),
            frames: FrameCheck::default(),
            quit_when_done,
        };
        cx.notify();
    }

    /// Called once before each frame of the playing scene, outside the draw.
    pub(crate) fn tick(&mut self, now: Instant, window: &Window, cx: &mut Context<Self>) {
        if !self.playing {
            return;
        }
        self.surroundings = Surroundings::read(window, cx);
        if let Some(last_tick) = self.last_tick {
            self.played += now.duration_since(last_tick);
        }
        self.last_tick = Some(now);
        self.note_new_frames();
        self.finish_check_when_done(now, cx);
        self.show_reading(now, cx);
    }

    fn play(&mut self) {
        if self.playing {
            return;
        }
        // Whatever the window drew while paused is not a frame of the scene.
        drop(self.trace.collect_unseen());
        self.playing = true;
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.playing = false;
        self.last_tick = None;
        self.last_draw = None;
        self.drawn = None;
        if matches!(self.check, Check::Running { .. }) {
            self.check = Check::NotRun;
        }
        self.log_frames_measured(cx);
    }

    fn note_new_frames(&mut self) {
        for event in self.trace.collect_unseen() {
            match event {
                FrameEvent::Draw(draw) => {
                    if draw.window_id == self.window {
                        self.note_draw(&draw);
                    }
                }
                FrameEvent::Present(present) => {
                    if present.window_id == self.window {
                        self.note_presented(present.present_duration());
                    }
                }
            }
        }
    }

    fn note_draw(&mut self, draw: &FrameTiming) {
        // A frame that was drawn and never handed over still cost its draw.
        self.note_presented(Duration::ZERO);
        let gap = self
            .last_draw
            .map(|last_draw| draw.draw_start.duration_since(last_draw));
        self.last_draw = Some(draw.draw_start);
        self.reported_refresh = draw.refresh_interval.or(self.reported_refresh);
        // The first frame after a pause has no frame before it to measure from.
        self.drawn = gap.map(|gap| DrawnFrame {
            frame: Frame {
                gap,
                cost: draw.draw_duration(),
            },
            at: draw.draw_start,
        });
    }

    fn note_presented(&mut self, present: Duration) {
        let Some(drawn) = self.drawn.take() else {
            return;
        };
        self.times.note_frame(drawn.frame);
        let Check::Running {
            started, frames, ..
        } = &mut self.check
        else {
            return;
        };
        let step = check_step(drawn.at.saturating_duration_since(*started));
        if let CheckStep::Measure(redraw) = step {
            let frame = CheckFrame {
                frame: drawn.frame,
                present,
                window: self.surroundings.window,
                power: self.surroundings.power,
            };
            frames.note_frame(redraw, frame);
        }
    }

    fn show_reading(&mut self, now: Instant, cx: &mut Context<Self>) {
        let shown_recently = self
            .shown_at
            .is_some_and(|shown_at| now.duration_since(shown_at) < SHOWN_EVERY);
        if shown_recently {
            return;
        }
        let Some(reading) = self.times.reading() else {
            return;
        };
        let refresh = refresh_interval(self.reported_refresh, &reading, self.redraw(now));
        let plan = plan_frames(refresh, reading.cost_p99);
        self.shown = Some(Shown {
            reading,
            refresh,
            refresh_reported: self.reported_refresh.is_some(),
            plan,
        });
        self.shown_at = Some(now);
        cx.notify();
    }

    fn finish_check_when_done(&mut self, now: Instant, cx: &mut Context<Self>) {
        let Check::Running {
            started,
            frames,
            quit_when_done,
        } = &self.check
        else {
            return;
        };
        if check_step(now.duration_since(*started)) != CheckStep::Done {
            return;
        }
        let quit_when_done = *quit_when_done;
        let result = frames.result(self.reported_refresh).map(Box::new);
        let report = self.report(result.as_deref(), cx);
        // One small file, written once the measuring is over.
        let saved_to = self.save_report(&report, cx);
        self.check = Check::Reported {
            report,
            result,
            saved_to,
        };
        self.log_frames_measured(cx);
        cx.notify();
        if quit_when_done {
            cx.quit();
        }
    }

    fn report(&self, result: Option<&CheckResult>, cx: &Context<Self>) -> String {
        let Some(result) = result else {
            return NO_FRAMES_REPORT.to_owned();
        };
        let facts = self.machine_facts(cx);
        let report = CheckReport {
            app_version: env!("CARGO_PKG_VERSION"),
            build: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            system: &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            machine: facts.as_ref(),
            pixels: Some(WindowPixels {
                scale: self.surroundings.scale,
                screen_pixels: self.screen_pixels,
            }),
            result,
        };
        let mut text = String::new();
        write_check_report(&mut text, &report).expect("writing to a String cannot fail");
        text
    }

    fn machine_facts(&self, cx: &Context<Self>) -> Option<MachineFacts> {
        match self.machine.read(cx) {
            MachineReading::Read(machine) => Some(machine.facts.clone()),
            MachineReading::Reading | MachineReading::Failed(_) => None,
        }
    }

    fn data_folder(&self, cx: &Context<Self>) -> Option<PathBuf> {
        match self.machine.read(cx) {
            MachineReading::Read(machine) => Some(machine.data_folder.clone()),
            MachineReading::Reading | MachineReading::Failed(_) => None,
        }
    }

    fn save_report(&self, report: &str, cx: &Context<Self>) -> Option<PathBuf> {
        let folder = self.data_folder(cx)?;
        let path = folder.join(REPORT_FILE);
        fs::create_dir_all(&folder)
            .and_then(|()| fs::write(&path, report))
            .ok()
            .map(|()| path)
    }

    fn log_frames_measured(&self, cx: &Context<Self>) {
        let (Some(shown), Some(folder)) = (&self.shown, self.data_folder(cx)) else {
            return;
        };
        let event = LogEvent::FramesMeasured {
            frames: shown.reading.frames,
            refresh_micros: micros(shown.refresh),
            cost_p50_micros: micros(shown.reading.cost_p50),
            cost_p99_micros: micros(shown.reading.cost_p99),
            redraw: shown.plan.redraw,
        };
        cx.background_spawn(async move { append_log(&folder, &event) })
            .detach();
    }
}

fn micros(duration: Duration) -> u32 {
    u32::try_from(duration.as_micros()).unwrap_or(u32::MAX)
}
