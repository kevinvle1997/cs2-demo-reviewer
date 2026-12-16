use std::time::Duration;

use csmango_engine::{
    Bytes, CheckFrame, CheckReport, CheckStep, Frame, FrameCheck, MachineFacts, Redraw,
    RefreshSource, check_step, write_check_report,
};

fn frame(gap_micros: u64, cost_micros: u64) -> CheckFrame {
    CheckFrame {
        frame: Frame {
            gap: Duration::from_micros(gap_micros),
            cost: Duration::from_micros(cost_micros),
        },
        present: Duration::from_micros(200),
    }
}

fn check_at_144_hz(cost_micros: u64) -> FrameCheck {
    let mut check = FrameCheck::default();
    for _ in 0..2880 {
        check.note_frame(Redraw::EveryRefresh, frame(6944, cost_micros));
    }
    for _ in 0..720 {
        check.note_frame(Redraw::EverySecondRefresh, frame(13_888, cost_micros));
    }
    check
}

#[test]
fn the_check_settles_then_measures_every_refresh_then_every_second_refresh() {
    let steps: Vec<CheckStep> = [0, 1, 2, 21, 22, 31, 32, 600]
        .into_iter()
        .map(|seconds| check_step(Duration::from_secs(seconds)))
        .collect();
    assert_eq!(
        steps,
        [
            CheckStep::Settle,
            CheckStep::Settle,
            CheckStep::Measure(Redraw::EveryRefresh),
            CheckStep::Measure(Redraw::EveryRefresh),
            CheckStep::Measure(Redraw::EverySecondRefresh),
            CheckStep::Measure(Redraw::EverySecondRefresh),
            CheckStep::Done,
            CheckStep::Done,
        ],
        "2 s to settle, 20 s every refresh, 10 s every second refresh"
    );
}

#[test]
fn there_is_no_result_before_a_frame_was_measured_at_every_refresh() {
    let mut check = FrameCheck::default();
    assert_eq!(check.result(None), None, "nothing measured yet");
    check.note_frame(Redraw::EverySecondRefresh, frame(13_888, 800));
    assert_eq!(
        check.result(None),
        None,
        "the budget is judged on the every-refresh phase"
    );
}

#[test]
fn a_frame_cost_under_half_a_refresh_is_within_budget() {
    let result = check_at_144_hz(900)
        .result(None)
        .expect("frames were measured");
    assert_eq!(
        result.refresh,
        Duration::from_micros(6944),
        "the median gap stands in for the refresh interval"
    );
    assert_eq!(
        result.refresh_source,
        RefreshSource::FrameGaps,
        "the system reported none"
    );
    assert_eq!(
        result.plan.budget,
        Duration::from_micros(3472),
        "half of 6.944 ms"
    );
    assert_eq!(
        result.plan.redraw,
        Redraw::EveryRefresh,
        "0.9 ms is under 3.47 ms"
    );
    assert_eq!(result.every_refresh.frames, 2880, "every frame is counted");
    assert_eq!(result.every_refresh.late_frames, 0, "no gap ran long");
}

#[test]
fn a_frame_cost_over_half_a_refresh_is_over_budget() {
    let result = check_at_144_hz(4000)
        .result(Some(Duration::from_micros(6944)))
        .expect("frames were measured");
    assert_eq!(
        result.refresh_source,
        RefreshSource::System,
        "the system's own figure wins"
    );
    assert_eq!(
        result.plan.redraw,
        Redraw::EverySecondRefresh,
        "4 ms is over 3.47 ms"
    );
}

#[test]
fn a_gap_of_two_refreshes_is_late_at_every_refresh_and_on_time_at_every_second() {
    let mut check = FrameCheck::default();
    for _ in 0..99 {
        check.note_frame(Redraw::EveryRefresh, frame(6944, 900));
    }
    check.note_frame(Redraw::EveryRefresh, frame(13_888, 900));
    check.note_frame(Redraw::EverySecondRefresh, frame(13_888, 900));
    let result = check.result(None).expect("frames were measured");
    assert_eq!(
        result.every_refresh.late_frames, 1,
        "one refresh was missed"
    );
    let second = result
        .every_second_refresh
        .expect("one frame was measured at every second refresh");
    assert_eq!(second.late_frames, 0, "two refreshes is the gap asked for");
}

#[test]
fn forgetting_the_frames_leaves_the_check_as_new() {
    let mut check = check_at_144_hz(900);
    check.forget_frames();
    assert_eq!(check, FrameCheck::default(), "nothing is kept");
}

#[test]
fn the_report_states_the_display_the_budget_both_phases_and_the_result() {
    let result = check_at_144_hz(900)
        .result(None)
        .expect("frames were measured");
    let machine = MachineFacts {
        threads: 16,
        memory_total: Bytes(32 * Bytes::GIGABYTE),
        memory_free: Bytes(20 * Bytes::GIGABYTE),
        disk_free: Bytes(400 * Bytes::GIGABYTE),
    };
    let report = CheckReport {
        app_version: "0.1.0",
        build: "release",
        system: "windows x86_64",
        machine: Some(&machine),
        result: &result,
    };
    let mut text = String::new();
    write_check_report(&mut text, &report).expect("writing to a String cannot fail");
    let expected = "\
CsMango frame-time check (Spike A)
App           0.1.0, release build
System        windows x86_64
This PC       16 threads, 32.0 GB memory (20.0 GB free), 400.0 GB disk free
Display       144.0 Hz, 6.94 ms a refresh, measured from the gaps between frames
Frame budget  3.47 ms, half a refresh

Redrawing every refresh
  Frames      2880 in 20.0 s
  Frame cost  p50 0.90 ms, p99 0.90 ms, worst 0.90 ms
  Present     p50 0.20 ms, p99 0.20 ms
  Frame gap   p50 6.94 ms, p99 6.94 ms, 0 late
Redrawing every second refresh
  Frames      720 in 10.0 s
  Frame cost  p50 0.90 ms, p99 0.90 ms, worst 0.90 ms
  Present     p50 0.20 ms, p99 0.20 ms
  Frame gap   p50 13.89 ms, p99 13.89 ms, 0 late

Result        Within budget. The 99th percentile frame cost is 26% of the budget.
";
    assert_eq!(text, expected, "the report that gets pasted back");
}
