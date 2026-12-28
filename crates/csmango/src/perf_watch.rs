use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use csmango_driver_os::{open_machine_driver, open_settings_driver};
use csmango_engine::{
    Hang, HangCause, HangCauseKind, LogEvent, ProgramUse, TimeTaken, TimeTally, Timed, micros,
    read_settings, times_measured,
};
use gpui_kit::hang::{
    HangIncident, HangMonitorConfig, HangMonitorPoll, HangTrigger, SerializedHangIncident,
};
use gpui_kit::journal::ForegroundEvent;
use gpui_kit::{App, AppContext as _, FrameEvent, FrameTimingCollector, Global, Window};

use crate::build_identity::APP_VERSION;
use crate::log_file::append_log;
use crate::perf_reports::write_report;

/// How often the window's frames are read from GPUI's buffer. One wakeup a
/// second, beside the 65 GPUI makes on its own.
const FRAMES_READ_EVERY: Duration = Duration::from_secs(1);

/// How often each kind's times become one log line: a few lines an hour per
/// screen, with percentiles over enough frames to mean something.
pub(crate) const TIMES_SUMMED_EVERY: Duration = Duration::from_secs(5 * 60);

/// A report is written when the app starts, and again after this long for
/// an app left open for days.
const REPORT_AGAIN_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// Work on the window thread this long is a hang worth its own log line: a
/// click that does nothing for a twentieth of a second can be felt.
const HANG_LOGGED: Duration = Duration::from_millis(50);

/// How often GPUI's hang monitor reads its journal.
const HANG_MONITOR_EVERY: Duration = Duration::from_secs(5);

/// The longest pieces of work kept on a hang's line.
const HANG_CAUSES_KEPT: usize = 4;

/// A task's source file, as the last folders of its path: enough to find
/// it, short of the folders it was built in, which can name the user.
const SOURCE_FOLDERS_KEPT: usize = 3;

/// What the hang monitor's thread counts between two summaries.
#[derive(Debug, Default)]
struct HangCounts {
    active: Duration,
    late_frames: u32,
}

/// What the window thread measures of itself, summed into the log every
/// `TIMES_SUMMED_EVERY`. One for the app.
pub(crate) struct PerfWatch {
    data_folder: Option<PathBuf>,
    launched: Instant,
    tally: TimeTally,
    frames: FrameTimingCollector,
    screen: &'static str,
    window: Option<WindowFacts>,
    window_shown_logged: bool,
    period_started: Instant,
    cpu_at_period_start: Duration,
    hangs: Arc<Mutex<HangCounts>>,
    last_report: Instant,
}

impl Global for PerfWatch {}

#[derive(Clone, Copy)]
struct WindowFacts {
    scale: f32,
    width_px: f32,
    height_px: f32,
}

pub(crate) fn start_perf_watch(launched: Instant, cx: &mut App) {
    let data_folder = open_machine_driver()
        .and_then(|driver| driver.data_folder())
        .ok();
    let hangs = Arc::new(Mutex::new(HangCounts::default()));
    cx.set_global(PerfWatch {
        data_folder: data_folder.clone(),
        launched,
        tally: TimeTally::default(),
        frames: FrameTimingCollector::new(),
        screen: "home",
        window: None,
        window_shown_logged: false,
        period_started: Instant::now(),
        cpu_at_period_start: Duration::ZERO,
        hangs: hangs.clone(),
        last_report: Instant::now(),
    });
    let Some(data_folder) = data_folder else {
        return;
    };
    report_the_last_run(data_folder.clone(), cx);
    watch_for_hangs(data_folder, launched, hangs, cx);
    read_frames_every_second(cx);
    cx.on_app_quit(|cx| {
        sum_up(cx, Write::Now);
        async {}
    })
    .detach();
}

/// The report of what was logged since the last one, then the line that
/// starts this run, so the report holds the runs before this one.
fn report_the_last_run(data_folder: PathBuf, cx: &App) {
    cx.background_spawn(async move {
        if reports_wanted(&data_folder) {
            let _unwritten = write_report(&data_folder);
        }
        append_log(&data_folder, &app_started());
    })
    .detach();
}

/// Settings > This PC can turn the reports off. The timing log goes on
/// either way: a report asked for later is made from it. Settings that do
/// not read leave them on, as they start.
fn reports_wanted(data_folder: &Path) -> bool {
    read_settings(open_settings_driver(data_folder).as_ref())
        .map_or(true, |settings| settings.pc.write_reports)
}

fn app_started() -> LogEvent {
    LogEvent::AppStarted {
        version: APP_VERSION,
        build: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        system: std::env::consts::OS,
    }
}

fn read_frames_every_second(cx: &App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(FRAMES_READ_EVERY).await;
            cx.update(|cx| {
                read_frames(cx);
                let due = cx.global::<PerfWatch>().period_started.elapsed() >= TIMES_SUMMED_EVERY;
                if due {
                    sum_up(cx, Write::InTheBackground);
                }
            });
        }
    })
    .detach();
}

pub(crate) fn note_screen(screen: &'static str, cx: &mut App) {
    if let Some(watch) = cx.try_global::<PerfWatch>()
        && watch.screen == screen
    {
        return;
    }
    // Frames drawn before the change belong to the screen they showed.
    read_frames(cx);
    if cx.has_global::<PerfWatch>() {
        cx.global_mut::<PerfWatch>().screen = screen;
    }
}

/// The window's scale and size, read on its first draw.
pub(crate) fn note_window(window: &Window, cx: &mut App) {
    let known = cx
        .try_global::<PerfWatch>()
        .is_none_or(|watch| watch.window.is_some());
    if known {
        return;
    }
    let scale = window.scale_factor();
    let size = window.viewport_size();
    cx.global_mut::<PerfWatch>().window = Some(WindowFacts {
        scale,
        width_px: f32::from(size.width) * scale,
        height_px: f32::from(size.height) * scale,
    });
}

pub(crate) fn note_times(times: impl IntoIterator<Item = TimeTaken>, cx: &mut App) {
    if !cx.has_global::<PerfWatch>() {
        return;
    }
    let watch = cx.global_mut::<PerfWatch>();
    for time in times {
        watch.tally.note(time);
    }
}

fn read_frames(cx: &mut App) {
    if !cx.has_global::<PerfWatch>() {
        return;
    }
    let watch = cx.global_mut::<PerfWatch>();
    let screen = watch.screen;
    let mut first_shown = None;
    for event in watch.frames.collect_unseen() {
        let FrameEvent::Draw(draw) = event else {
            continue;
        };
        watch.tally.note(TimeTaken {
            what: Timed::Frame,
            of: screen,
            took: draw.draw_duration(),
        });
        if let Some(waited) = draw.dirty_to_draw_duration() {
            watch.tally.note(TimeTaken {
                what: Timed::FrameWait,
                of: screen,
                took: waited,
            });
        }
        first_shown = first_shown.or(Some((draw.draw_end, draw.refresh_interval)));
    }
    if let Some((drawn, refresh)) = first_shown {
        log_window_shown_once(watch, drawn, refresh);
    }
}

fn log_window_shown_once(watch: &mut PerfWatch, drawn: Instant, refresh: Option<Duration>) {
    let (false, Some(window), Some(folder)) =
        (watch.window_shown_logged, watch.window, &watch.data_folder)
    else {
        return;
    };
    watch.window_shown_logged = true;
    let event = LogEvent::WindowShown {
        first_frame_ms: u32::try_from(drawn.duration_since(watch.launched).as_millis())
            .unwrap_or(u32::MAX),
        refresh_micros: refresh.map_or(0, micros),
        scale_percent: whole_number(window.scale * 100.0),
        width_px: u32::from(whole_number(window.width_px)),
        height_px: u32::from(whole_number(window.height_px)),
    };
    append_log(folder, &event);
}

fn whole_number(value: f32) -> u16 {
    // Rounded, and clamped into range first, so the cast cannot wrap.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to u16's range just before"
    )]
    let whole = value.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    whole
}

/// Whether a summary may wait for a background thread, or must be written
/// before the app quits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Write {
    InTheBackground,
    Now,
}

fn sum_up(cx: &mut App, write: Write) {
    if !cx.has_global::<PerfWatch>() {
        return;
    }
    read_frames(cx);
    let Some(summed) = cx.global_mut::<PerfWatch>().sum_the_period() else {
        return;
    };
    match write {
        Write::Now => {
            let cpu_now = write_summary(&summed);
            cx.global_mut::<PerfWatch>().cpu_at_period_start = cpu_now;
        }
        Write::InTheBackground => write_in_the_background(summed, cx),
    }
}

/// Logs what was measured so far, before a report is written by hand.
pub(crate) fn sum_up_now(cx: &mut App) {
    sum_up(cx, Write::Now);
}

impl PerfWatch {
    /// The period's lines, and a new period started.
    fn sum_the_period(&mut self) -> Option<Summed> {
        let folder = self.data_folder.clone()?;
        let period = self.period_started.elapsed();
        self.period_started = Instant::now();
        let lines: Vec<LogEvent> = self
            .tally
            .take_summaries()
            .iter()
            .map(|summary| times_measured(summary, period))
            .collect();
        let counts =
            std::mem::take(&mut *self.hangs.lock().expect("the counts hold plain numbers"));
        let report_due = self.last_report.elapsed() >= REPORT_AGAIN_AFTER;
        if report_due {
            self.last_report = Instant::now();
        }
        Some(Summed {
            folder,
            period,
            lines,
            counts,
            cpu_before: self.cpu_at_period_start,
            report_due,
        })
    }
}

fn write_in_the_background(summed: Summed, cx: &App) {
    cx.spawn(async move |cx| {
        let cpu_now = cx
            .background_spawn(async move { write_summary(&summed) })
            .await;
        cx.update(|cx| {
            if cx.has_global::<PerfWatch>() {
                cx.global_mut::<PerfWatch>().cpu_at_period_start = cpu_now;
            }
        });
    })
    .detach();
}

struct Summed {
    folder: PathBuf,
    period: Duration,
    lines: Vec<LogEvent>,
    counts: HangCounts,
    cpu_before: Duration,
    report_due: bool,
}

/// Writes the period's lines and returns the processor time used so far,
/// which the next period's is counted from.
fn write_summary(summed: &Summed) -> Duration {
    for line in &summed.lines {
        append_log(&summed.folder, line);
    }
    let used = program_use();
    let cpu_now = used.map_or(summed.cpu_before, |used| used.cpu_time);
    append_log(&summed.folder, &program_measured(summed, used));
    if summed.report_due && reports_wanted(&summed.folder) {
        let _unwritten = write_report(&summed.folder);
    }
    cpu_now
}

fn program_use() -> Option<ProgramUse> {
    open_machine_driver()
        .and_then(|driver| driver.program_use())
        .ok()
}

fn program_measured(summed: &Summed, used: Option<ProgramUse>) -> LogEvent {
    let cpu_ms = used.map_or(Duration::ZERO, |used| {
        used.cpu_time.saturating_sub(summed.cpu_before)
    });
    LogEvent::ProgramMeasured {
        period_s: u32::try_from(summed.period.as_secs()).unwrap_or(u32::MAX),
        active_s: u32::try_from(summed.counts.active.as_secs()).unwrap_or(u32::MAX),
        memory_mb: used.map_or(0, |used| used.memory.megabytes()),
        cpu_ms: u32::try_from(cpu_ms.as_millis()).unwrap_or(u32::MAX),
        late_frames: summed.counts.late_frames,
    }
}

/// GPUI's own hang monitor watches the window thread from a thread of its
/// own and hands over each stretch of work that held a frame up.
fn watch_for_hangs(
    data_folder: PathBuf,
    launched: Instant,
    hangs: Arc<Mutex<HangCounts>>,
    cx: &mut App,
) {
    let config = HangMonitorConfig {
        threshold: HANG_LOGGED,
        frame_budget: HANG_LOGGED,
        interval: HANG_MONITOR_EVERY,
    };
    // Without the monitor the app runs the same, and the report lists no
    // freezes.
    let _unwatched = cx.start_hang_monitor(config, move |poll| {
        note_hang_poll(&data_folder, launched, &hangs, poll);
    });
}

fn note_hang_poll(
    data_folder: &Path,
    launched: Instant,
    hangs: &Mutex<HangCounts>,
    poll: HangMonitorPoll,
) {
    let mut counts = hangs.lock().expect("the counts hold plain numbers");
    counts.active += poll.active_time;
    for incident in &poll.incidents {
        let shown = SerializedHangIncident::convert(launched, incident, 0, poll.first_present_at);
        let felt = Duration::from_secs_f64(shown.stall_ms / 1000.0) >= HANG_LOGGED;
        if !felt {
            counts.late_frames = counts.late_frames.saturating_add(1);
            continue;
        }
        append_log(data_folder, &window_hung(incident, &shown));
    }
}

fn window_hung(incident: &HangIncident, shown: &SerializedHangIncident) -> LogEvent {
    let millis_to_micros = |millis: f64| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to u32's range just before"
        )]
        let micros = (millis * 1000.0).round().clamp(0.0, f64::from(u32::MAX)) as u32;
        micros
    };
    LogEvent::WindowHung {
        trigger: hang_kind(incident.trigger),
        at_startup: shown.phase == "startup",
        during_use: incident.during_active_use,
        stall_micros: millis_to_micros(shown.stall_ms),
        active_micros: millis_to_micros(shown.active_ms),
        waited_micros: shown.dirty_to_present_ms.map_or(0, millis_to_micros),
        busy_percent: u8::try_from(millis_to_micros(shown.busy_fraction * 100.0) / 1000)
            .unwrap_or(u8::MAX),
        causes: incident
            .contributors
            .iter()
            .take(HANG_CAUSES_KEPT)
            .map(hang_cause)
            .collect(),
    }
}

fn hang_kind(trigger: HangTrigger) -> Hang {
    match trigger {
        HangTrigger::Threshold => Hang::Blocked,
        HangTrigger::LateFrame => Hang::LateFrame,
        HangTrigger::BlockingWork => Hang::BlockingWork,
    }
}

fn hang_cause(event: &ForegroundEvent) -> HangCause {
    let micros = micros(event.duration());
    let (kind, name, line) = match event {
        ForegroundEvent::TaskPoll(timing) => (
            HangCauseKind::Task,
            source_file(timing.location.file()),
            timing.location.line(),
        ),
        ForegroundEvent::Action(timing) => (HangCauseKind::Action, timing.name, 0),
        ForegroundEvent::Input(timing) => (HangCauseKind::Input, timing.kind, 0),
        ForegroundEvent::Draw(_) => (HangCauseKind::Draw, "", 0),
        ForegroundEvent::View(timing) => (HangCauseKind::View, timing.name, 0),
        ForegroundEvent::Present(_) => (HangCauseKind::Present, "", 0),
        ForegroundEvent::SmallPolls(_) => (HangCauseKind::SmallTasks, "", 0),
    };
    HangCause {
        kind,
        name,
        line,
        micros,
    }
}

fn source_file(path: &'static str) -> &'static str {
    let starts = path
        .char_indices()
        .filter(|(_, letter)| *letter == '/' || *letter == '\\')
        .map(|(at, _)| at + 1);
    let starts: Vec<usize> = starts.collect();
    let kept_from = starts
        .len()
        .checked_sub(SOURCE_FOLDERS_KEPT)
        .map_or(0, |first_kept| starts[first_kept]);
    &path[kept_from..]
}
