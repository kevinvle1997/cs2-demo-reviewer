use std::time::Duration;

use csmango_engine::{
    Bytes, CheckFrame, CheckReport, CheckResult, CheckStep, CheckVerdict, Frame, FrameCheck,
    MachineFacts, PowerUse, Redraw, RefreshSource, WindowPixels, WindowPlace, check_step,
    write_check_report,
};

fn frame(gap_micros: u64, cost_micros: u64) -> CheckFrame {
    CheckFrame {
        frame: Frame {
            gap: Duration::from_micros(gap_micros),
            cost: Duration::from_micros(cost_micros),
        },
        present: Duration::from_micros(200),
        window: WindowPlace::InFront,
        power: PowerUse::Normal,
    }
}

fn report_text(result: &CheckResult) -> String {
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
        pixels: Some(WindowPixels {
            scale: 1.5,
            screen_pixels: true,
        }),
        result,
    };
    let mut text = String::new();
    write_check_report(&mut text, &report).expect("writing to a String cannot fail");
    text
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
    assert_eq!(result.every_refresh.expected_frames, 2880, "20 s at 144 Hz");
    assert_eq!(result.every_refresh.late_frames, 0, "no gap ran long");
    assert_eq!(
        result.verdict,
        CheckVerdict::WithinBudget,
        "fast and on time"
    );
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
    assert_eq!(
        result.verdict,
        CheckVerdict::OverBudget,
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
    let expected = "\
CsMango frame-time check (Spike A)
App           0.1.0, release build
System        windows x86_64
This PC       16 threads, 32.0 GB memory (20.0 GB free), 400.0 GB disk free
Display       144.0 Hz, 6.94 ms a refresh, measured from the gaps between frames
Frame budget  3.47 ms, half a refresh
Scale         150%, drawn at the screen's own pixels

Redrawing every refresh
  Frames      2880 in 20.0 s, 2880 expected
  Frame cost  p50 0.90 ms, p99 0.90 ms, worst 0.90 ms
  Present     p50 0.20 ms, p99 0.20 ms
  Frame gap   p1 6.94 ms, p50 6.94 ms, p99 6.94 ms, 0 late, 0 early
Redrawing every second refresh
  Frames      720 in 10.0 s, 720 expected
  Frame cost  p50 0.90 ms, p99 0.90 ms, worst 0.90 ms
  Present     p50 0.20 ms, p99 0.20 ms
  Frame gap   p1 13.89 ms, p50 13.89 ms, p99 13.89 ms, 0 late, 0 early

Result        Within budget. The 99th percentile frame cost is 26% of the budget, and frames kept pace with the display.
";
    assert_eq!(
        report_text(&result),
        expected,
        "the report that gets pasted back"
    );
}

/// Kevin's first Windows run (240 Hz, 2026-12-18): cheap frames, but a third
/// of them 33 ms apart, which once read "Within budget".
fn check_held_to_30_fps_at_240_hz(window: WindowPlace) -> FrameCheck {
    let mut check = FrameCheck::default();
    let held = CheckFrame {
        window,
        ..frame(33_333, 590)
    };
    for _ in 0..1435 {
        check.note_frame(Redraw::EveryRefresh, frame(4167, 190));
    }
    for _ in 0..425 {
        check.note_frame(Redraw::EveryRefresh, held);
    }
    for _ in 0..151 {
        check.note_frame(Redraw::EverySecondRefresh, frame(66_667, 390));
    }
    check
}

#[test]
fn frames_that_come_late_fail_the_check_even_when_they_are_cheap() {
    let result = check_held_to_30_fps_at_240_hz(WindowPlace::InFront)
        .result(Some(Duration::from_micros(4167)))
        .expect("frames were measured");
    assert_eq!(
        result.plan.redraw,
        Redraw::EveryRefresh,
        "0.59 ms fits the 2.08 ms budget"
    );
    assert_eq!(
        result.verdict,
        CheckVerdict::FramesLate,
        "425 of 1860 frames is far more than 1 in 100"
    );
    let text = report_text(&result);
    assert!(
        text.contains("  Frames      1860 in 20.1 s, 4835 expected\n"),
        "the frames a 240 Hz display would have shown: {text}"
    );
    assert!(
        text.ends_with(
            "Result        Frames late. Drawing fits: the 99th percentile frame cost is 28% of the budget. \
But 425 of 1860 frames came late at every refresh and 151 of 151 at every second refresh, \
so frames did not keep pace with the display.\n"
        ),
        "the verdict names the late frames and no outside cause: {text}"
    );
}

#[test]
fn one_late_frame_in_a_hundred_still_passes() {
    let mut check = FrameCheck::default();
    for _ in 0..99 {
        check.note_frame(Redraw::EveryRefresh, frame(6944, 900));
    }
    check.note_frame(Redraw::EveryRefresh, frame(13_888, 900));
    let result = check.result(None).expect("frames were measured");
    assert_eq!(
        result.every_refresh.late_frames, 1,
        "one refresh was missed"
    );
    assert_eq!(
        result.verdict,
        CheckVerdict::WithinBudget,
        "1 in 100 is the allowance"
    );
}

#[test]
fn the_report_says_when_the_window_was_behind_or_the_pc_was_saving_power() {
    let mut check = check_held_to_30_fps_at_240_hz(WindowPlace::Behind);
    check.note_frame(
        Redraw::EverySecondRefresh,
        CheckFrame {
            power: PowerUse::Saving,
            ..frame(8333, 390)
        },
    );
    let result = check
        .result(Some(Duration::from_micros(4167)))
        .expect("frames were measured");
    assert_eq!(result.every_refresh.frames_behind, 425, "the held frames");
    let text = report_text(&result);
    assert!(
        text.contains(
            "Note          425 frames were drawn while the window was not in front. \
Run the check again and leave the window in front.\n"
        ),
        "a disturbed run is named as one: {text}"
    );
    assert!(
        text.ends_with(
            "Note          1 frame was drawn while the PC was saving power, \
which slows redrawing on purpose. Turn energy saver off and run the check again.\n"
        ),
        "power saving is named too: {text}"
    );
}

#[test]
fn a_second_draw_inside_one_refresh_counts_as_early_and_passes() {
    let mut check = FrameCheck::default();
    for _ in 0..99 {
        check.note_frame(Redraw::EveryRefresh, frame(4167, 200));
    }
    check.note_frame(Redraw::EveryRefresh, frame(500, 200));
    let result = check
        .result(Some(Duration::from_micros(4167)))
        .expect("frames were measured");
    assert_eq!(
        result.every_refresh.early_frames, 1,
        "0.5 ms after the last"
    );
    assert_eq!(result.every_refresh.late_frames, 0, "nothing came late");
    assert_eq!(
        result.verdict,
        CheckVerdict::WithinBudget,
        "an extra frame costs work, not pace"
    );
}
