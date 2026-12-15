use std::fmt::{self, Write};
use std::time::Duration;

use crate::constants::{
    CHECK_EVERY_REFRESH, CHECK_EVERY_SECOND_REFRESH, CHECK_FRAMES_KEPT, CHECK_SETTLE,
    LATE_GAP_HALVES,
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

/// One frame of the check: what drawing it cost and what handing it to the
/// display cost. The two are kept apart because some systems wait for the
/// display inside the hand-over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheckFrame {
    pub frame: Frame,
    pub present: Duration,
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
        Some(CheckResult {
            refresh,
            refresh_source,
            plan: plan_frames(refresh, every_refresh.cost_p99),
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

#[derive(Clone, Debug, PartialEq)]
pub struct PhaseResult {
    pub frames: u32,
    pub measured: Duration,
    pub cost_p50: Duration,
    pub cost_p99: Duration,
    pub cost_worst: Duration,
    pub present_p50: Duration,
    pub present_p99: Duration,
    pub gap_p50: Duration,
    pub gap_p99: Duration,
    pub late_frames: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    pub refresh: Duration,
    pub refresh_source: RefreshSource,
    /// The budget, and whether the every-refresh phase held it.
    pub plan: FramePlan,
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
    Some(PhaseResult {
        frames: u32::try_from(frames.len()).expect("bounded by CHECK_FRAMES_KEPT"),
        measured: gaps.iter().sum(),
        cost_p50: percentile(&costs, 50),
        cost_p99: percentile(&costs, 99),
        cost_worst: percentile(&costs, 100),
        present_p50: percentile(&presents, 50),
        present_p99: percentile(&presents, 99),
        gap_p50: percentile(&gaps, 50),
        gap_p99: percentile(&gaps, 99),
        late_frames: u32::try_from(late_frames).expect("bounded by CHECK_FRAMES_KEPT"),
    })
}

/// Everything the report prints. The shell fills in what only it knows.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckReport<'a> {
    pub app_version: &'a str,
    pub build: &'a str,
    pub system: &'a str,
    pub machine: Option<&'a MachineFacts>,
    pub result: &'a CheckResult,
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
    writeln!(out)?;
    writeln!(out, "Redrawing every refresh")?;
    write_phase(out, &result.every_refresh)?;
    if let Some(phase) = &result.every_second_refresh {
        writeln!(out, "Redrawing every second refresh")?;
        write_phase(out, phase)?;
    }
    writeln!(out)?;
    write_verdict(out, result)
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

fn write_phase(out: &mut dyn Write, phase: &PhaseResult) -> fmt::Result {
    writeln!(
        out,
        "  Frames      {} in {:.1} s",
        phase.frames,
        phase.measured.as_secs_f64()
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
        "  Frame gap   p50 {}, p99 {}, {} late",
        millis(phase.gap_p50),
        millis(phase.gap_p99),
        phase.late_frames,
    )
}

fn write_verdict(out: &mut dyn Write, result: &CheckResult) -> fmt::Result {
    let share = result.every_refresh.cost_p99.as_secs_f64() / result.plan.budget.as_secs_f64();
    let percent = share * 100.0;
    match result.plan.redraw {
        Redraw::EveryRefresh => writeln!(
            out,
            "Result        Within budget. The 99th percentile frame cost is {percent:.0}% of the budget."
        ),
        Redraw::EverySecondRefresh => writeln!(
            out,
            "Result        Over budget. The 99th percentile frame cost is {percent:.0}% of the budget, so the replay would redraw every second refresh."
        ),
    }
}

fn millis(duration: Duration) -> String {
    format!("{:.2} ms", duration.as_secs_f64() * 1000.0)
}

fn gigabytes(bytes: Bytes) -> String {
    format!("{:.1} GB", bytes.gigabytes())
}
