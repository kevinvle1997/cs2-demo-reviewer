use std::fmt::{self, Write};
use std::time::Duration;

use crate::constants::{
    CHECK_EVERY_REFRESH, CHECK_EVERY_SECOND_REFRESH, CHECK_FRAMES_KEPT, CHECK_SETTLE,
    LATE_FRAMES_ALLOWED_PERCENT, LATE_GAP_HALVES,
};
use crate::frames::{Frame, FramePlan, Redraw, percentile, plan_frames, sorted};
use crate::machine::MachineFacts;
use crate::types::Bytes;

/// What the frame-time check does at one moment of its run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStep {
    Settle,
    Measure(Redraw),
    Done,
}

pub fn check_step(elapsed: Duration) -> CheckStep {
    let every_refresh_ends = CHECK_SETTLE + CHECK_EVERY_REFRESH;
    if elapsed < CHECK_SETTLE {
        CheckStep::Settle
    } else if elapsed < every_refresh_ends {
        CheckStep::Measure(Redraw::EveryRefresh)
    } else if elapsed < every_refresh_ends + CHECK_EVERY_SECOND_REFRESH {
        CheckStep::Measure(Redraw::EverySecondRefresh)
    } else {
        CheckStep::Done
    }
}

/// Whether the window was in front while a frame was drawn. A window behind
/// others can be slowed down by the system, so its late frames say little
/// about the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowPlace {
    InFront,
    Behind,
}

/// Whether the PC was saving power (energy saver, battery saver) while a
/// frame was drawn. The window redraws less often then, on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerUse {
    Normal,
    Saving,
}

/// One frame of the check: what drawing it cost and what handing it to the
/// display cost, and what the window was doing. The two costs are kept apart
/// because some systems wait for the display inside the hand-over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheckFrame {
    pub frame: Frame,
    pub present: Duration,
    pub window: WindowPlace,
    pub power: PowerUse,
}

/// The frames of one check run, kept whole so the percentiles cover the run.
#[derive(Debug, Default, PartialEq)]
pub struct FrameCheck {
    every_refresh: Vec<CheckFrame>,
    every_second_refresh: Vec<CheckFrame>,
}

impl FrameCheck {
    pub fn note_frame(&mut self, redraw: Redraw, frame: CheckFrame) {
        let frames = match redraw {
            Redraw::EveryRefresh => &mut self.every_refresh,
            Redraw::EverySecondRefresh => &mut self.every_second_refresh,
        };
        if frames.len() < CHECK_FRAMES_KEPT {
            frames.push(frame);
        }
    }

    /// `None` until the every-refresh phase has a frame: the budget is judged
    /// on that phase.
    pub fn result(&self, reported_refresh: Option<Duration>) -> Option<CheckResult> {
        let (refresh, refresh_source) = match reported_refresh {
            Some(reported) => (reported, RefreshSource::System),
            None => (median_gap(&self.every_refresh)?, RefreshSource::FrameGaps),
        };
        let every_refresh = phase_result(&self.every_refresh, refresh)?;
        let every_second_refresh = phase_result(&self.every_second_refresh, refresh * 2);
        let plan = plan_frames(refresh, every_refresh.cost_p99);
        let verdict = verdict(&plan, &every_refresh, every_second_refresh.as_ref());
        Some(CheckResult {
            refresh,
            refresh_source,
            plan,
            verdict,
            every_refresh,
            every_second_refresh,
        })
    }

    pub fn forget_frames(&mut self) {
        let Self {
            every_refresh,
            every_second_refresh,
        } = self;
        every_refresh.clear();
        every_second_refresh.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshSource {
    System,
    FrameGaps,
}

/// What the check concludes. Drawing fast enough is not enough: the frames
/// also have to reach the display on time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckVerdict {
    WithinBudget,
    /// The slow frame (1 in 100) costs more than the budget.
    OverBudget,
    /// Drawing fits the budget, but more than 1 frame in 100 came late.
    FramesLate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhaseResult {
    pub frames: u32,
    /// How many frames the phase would have drawn had none come late.
    pub expected_frames: u32,
    pub measured: Duration,
    pub cost_p50: Duration,
    pub cost_p99: Duration,
    pub cost_worst: Duration,
    pub present_p50: Duration,
    pub present_p99: Duration,
    pub gap_p1: Duration,
    pub gap_p50: Duration,
    pub gap_p99: Duration,
    pub late_frames: u32,
    /// Frames drawn less than half a wanted gap after the one before: a
    /// second draw inside one refresh. They don't fail the check.
    pub early_frames: u32,
    pub frames_behind: u32,
    pub frames_saving_power: u32,
}

impl PhaseResult {
    pub fn too_many_late(&self) -> bool {
        self.late_frames * 100 > self.frames * LATE_FRAMES_ALLOWED_PERCENT
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    pub refresh: Duration,
    pub refresh_source: RefreshSource,
    /// The budget, and whether the every-refresh phase held it.
    pub plan: FramePlan,
    pub verdict: CheckVerdict,
    pub every_refresh: PhaseResult,
    pub every_second_refresh: Option<PhaseResult>,
}

fn median_gap(frames: &[CheckFrame]) -> Option<Duration> {
    if frames.is_empty() {
        return None;
    }
    let gaps = sorted(frames.iter().map(|frame| frame.frame.gap));
    Some(percentile(&gaps, 50))
}

fn phase_result(frames: &[CheckFrame], wanted_gap: Duration) -> Option<PhaseResult> {
    if frames.is_empty() {
        return None;
    }
    let costs = sorted(frames.iter().map(|frame| frame.frame.cost));
    let presents = sorted(frames.iter().map(|frame| frame.present));
    let gaps = sorted(frames.iter().map(|frame| frame.frame.gap));
    let late_gap = wanted_gap * LATE_GAP_HALVES / 2;
    let late_frames = gaps.iter().filter(|gap| **gap > late_gap).count();
    let early_gap = wanted_gap / 2;
    let early_frames = gaps.iter().filter(|gap| **gap < early_gap).count();
    let measured: Duration = gaps.iter().sum();
    let count = |kept: fn(&CheckFrame) -> bool| {
        let counted = frames.iter().filter(|frame| kept(frame)).count();
        u32::try_from(counted).expect("bounded by CHECK_FRAMES_KEPT")
    };
    Some(PhaseResult {
        frames: u32::try_from(frames.len()).expect("bounded by CHECK_FRAMES_KEPT"),
        expected_frames: expected_frames(measured, wanted_gap),
        measured,
        cost_p50: percentile(&costs, 50),
        cost_p99: percentile(&costs, 99),
        cost_worst: percentile(&costs, 100),
        present_p50: percentile(&presents, 50),
        present_p99: percentile(&presents, 99),
        gap_p1: percentile(&gaps, 1),
        gap_p50: percentile(&gaps, 50),
        gap_p99: percentile(&gaps, 99),
        late_frames: u32::try_from(late_frames).expect("bounded by CHECK_FRAMES_KEPT"),
        early_frames: u32::try_from(early_frames).expect("bounded by CHECK_FRAMES_KEPT"),
        frames_behind: count(|frame| frame.window == WindowPlace::Behind),
        frames_saving_power: count(|frame| frame.power == PowerUse::Saving),
    })
}

fn expected_frames(measured: Duration, wanted_gap: Duration) -> u32 {
    // Rounded and never negative; `as` saturates far past the check's length.
    measured.div_duration_f64(wanted_gap).round() as u32
}

fn verdict(
    plan: &FramePlan,
    every_refresh: &PhaseResult,
    every_second_refresh: Option<&PhaseResult>,
) -> CheckVerdict {
    if plan.redraw == Redraw::EverySecondRefresh {
        return CheckVerdict::OverBudget;
    }
    let fallback_late = every_second_refresh.is_some_and(PhaseResult::too_many_late);
    let frames_late = every_refresh.too_many_late() || fallback_late;
    if frames_late {
        return CheckVerdict::FramesLate;
    }
    CheckVerdict::WithinBudget
}

/// Everything the report prints. The shell fills in what only it knows.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckReport<'a> {
    pub app_version: &'a str,
    pub build: &'a str,
    pub system: &'a str,
    pub machine: Option<&'a MachineFacts>,
    pub pixels: Option<WindowPixels>,
    pub result: &'a CheckResult,
}

/// How the window is put on the screen, which decides whether lines and
/// letters are sharp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPixels {
    /// Screen pixels to one layout pixel, as the window sees it: 1.5 at 150%.
    pub scale: f32,
    /// Whether the window is drawn at the screen's own pixels. When it is
    /// not, a display set above 100% gets a 100% drawing stretched to fit,
    /// and every line and letter comes out soft.
    pub screen_pixels: bool,
}

/// Plain text, made to be pasted into a message: numbers only, nothing that
/// names the person or their files.
pub fn write_check_report(out: &mut dyn Write, report: &CheckReport<'_>) -> fmt::Result {
    let result = report.result;
    writeln!(out, "CsMango frame-time check (Spike A)")?;
    writeln!(
        out,
        "App           {}, {} build",
        report.app_version, report.build
    )?;
    writeln!(out, "System        {}", report.system)?;
    if let Some(machine) = report.machine {
        write_machine(out, machine)?;
    }
    write_display(out, result)?;
    if let Some(pixels) = report.pixels {
        write_pixels(out, pixels)?;
    }
    writeln!(out)?;
    writeln!(out, "Redrawing every refresh")?;
    write_phase(out, &result.every_refresh)?;
    if let Some(phase) = &result.every_second_refresh {
        writeln!(out, "Redrawing every second refresh")?;
        write_phase(out, phase)?;
    }
    writeln!(out)?;
    write_verdict(out, result)?;
    write_conditions(out, result)
}

fn write_machine(out: &mut dyn Write, machine: &MachineFacts) -> fmt::Result {
    writeln!(
        out,
        "This PC       {} threads, {} memory ({} free), {} disk free",
        machine.threads,
        gigabytes(machine.memory_total),
        gigabytes(machine.memory_free),
        gigabytes(machine.disk_free),
    )
}

fn write_display(out: &mut dyn Write, result: &CheckResult) -> fmt::Result {
    let source = match result.refresh_source {
        RefreshSource::System => "reported by the system",
        RefreshSource::FrameGaps => "measured from the gaps between frames",
    };
    writeln!(
        out,
        "Display       {:.1} Hz, {} a refresh, {source}",
        1.0 / result.refresh.as_secs_f64(),
        millis(result.refresh),
    )?;
    writeln!(
        out,
        "Frame budget  {}, half a refresh",
        millis(result.plan.budget)
    )
}

fn write_pixels(out: &mut dyn Write, pixels: WindowPixels) -> fmt::Result {
    let how = if pixels.screen_pixels {
        "drawn at the screen's own pixels"
    } else {
        "not marked for display scaling, so the system may stretch it and soften lines"
    };
    writeln!(out, "Scale         {:.0}%, {how}", pixels.scale * 100.0)
}

fn write_phase(out: &mut dyn Write, phase: &PhaseResult) -> fmt::Result {
    writeln!(
        out,
        "  Frames      {} in {:.1} s, {} expected",
        phase.frames,
        phase.measured.as_secs_f64(),
        phase.expected_frames,
    )?;
    writeln!(
        out,
        "  Frame cost  p50 {}, p99 {}, worst {}",
        millis(phase.cost_p50),
        millis(phase.cost_p99),
        millis(phase.cost_worst),
    )?;
    writeln!(
        out,
        "  Present     p50 {}, p99 {}",
        millis(phase.present_p50),
        millis(phase.present_p99),
    )?;
    writeln!(
        out,
        "  Frame gap   p1 {}, p50 {}, p99 {}, {} late, {} early",
        millis(phase.gap_p1),
        millis(phase.gap_p50),
        millis(phase.gap_p99),
        phase.late_frames,
        phase.early_frames,
    )
}

fn write_verdict(out: &mut dyn Write, result: &CheckResult) -> fmt::Result {
    let share = result.every_refresh.cost_p99.as_secs_f64() / result.plan.budget.as_secs_f64();
    let percent = share * 100.0;
    match result.verdict {
        CheckVerdict::WithinBudget => writeln!(
            out,
            "Result        Within budget. The 99th percentile frame cost is {percent:.0}% of the budget, and frames kept pace with the display."
        ),
        CheckVerdict::OverBudget => writeln!(
            out,
            "Result        Over budget. The 99th percentile frame cost is {percent:.0}% of the budget, so the replay would redraw every second refresh."
        ),
        CheckVerdict::FramesLate => writeln!(
            out,
            "Result        Frames late. Drawing fits: the 99th percentile frame cost is {percent:.0}% of the budget. But {}, so frames did not keep pace with the display.",
            late_counts(result),
        ),
    }
}

fn late_counts(result: &CheckResult) -> String {
    let every_refresh = &result.every_refresh;
    let mut counts = format!(
        "{} of {} frames came late at every refresh",
        every_refresh.late_frames, every_refresh.frames
    );
    if let Some(phase) = &result.every_second_refresh {
        write!(
            counts,
            " and {} of {} at every second refresh",
            phase.late_frames, phase.frames
        )
        .expect("writing to a String cannot fail");
    }
    counts
}

/// Why frames may have come late for reasons outside the app, so a run that
/// was disturbed is not read as the app's own result.
fn write_conditions(out: &mut dyn Write, result: &CheckResult) -> fmt::Result {
    let phases = [
        Some(&result.every_refresh),
        result.every_second_refresh.as_ref(),
    ];
    let behind: u32 = phases
        .iter()
        .flatten()
        .map(|phase| phase.frames_behind)
        .sum();
    let saving: u32 = phases
        .iter()
        .flatten()
        .map(|phase| phase.frames_saving_power)
        .sum();
    if behind > 0 {
        writeln!(
            out,
            "Note          {} drawn while the window was not in front. Run the check again and leave the window in front.",
            frames_were(behind),
        )?;
    }
    if saving > 0 {
        writeln!(
            out,
            "Note          {} drawn while the PC was saving power, which slows redrawing on purpose. Turn energy saver off and run the check again.",
            frames_were(saving),
        )?;
    }
    Ok(())
}

fn frames_were(count: u32) -> String {
    match count {
        1 => "1 frame was".to_owned(),
        _ => format!("{count} frames were"),
    }
}

fn millis(duration: Duration) -> String {
    format!("{:.2} ms", duration.as_secs_f64() * 1000.0)
}

fn gigabytes(bytes: Bytes) -> String {
    format!("{:.1} GB", bytes.gigabytes())
}
