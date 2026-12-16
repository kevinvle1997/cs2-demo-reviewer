use std::time::Duration;

use csmango_engine::{Frame, FrameTimes, Redraw, refresh_interval};

fn frame(gap_micros: u64, cost_micros: u64) -> Frame {
    Frame {
        gap: Duration::from_micros(gap_micros),
        cost: Duration::from_micros(cost_micros),
    }
}

#[test]
fn there_is_no_reading_before_the_first_frame() {
    assert_eq!(
        FrameTimes::default().reading(),
        None,
        "nothing measured yet"
    );
}

#[test]
fn a_missed_refresh_does_not_change_the_refresh_interval_read() {
    let mut times = FrameTimes::default();
    for _ in 0..98 {
        times.note_frame(frame(6944, 800));
    }
    times.note_frame(frame(13_888, 9000));
    times.note_frame(frame(13_888, 9000));
    let reading = times.reading().expect("100 frames were noted");
    assert_eq!(
        reading.refresh,
        Duration::from_micros(6944),
        "the 144 Hz interval, not the doubled gaps"
    );
    assert_eq!(
        reading.cost_p50,
        Duration::from_micros(800),
        "the usual frame"
    );
    assert_eq!(
        reading.cost_p99,
        Duration::from_micros(9000),
        "the slow frames show at the 99th percentile"
    );
}

#[test]
fn only_the_most_recent_frames_are_remembered() {
    let mut times = FrameTimes::default();
    for _ in 0..5000 {
        times.note_frame(frame(4167, 5000));
    }
    for _ in 0..600 {
        times.note_frame(frame(4167, 700));
    }
    let reading = times.reading().expect("frames were noted");
    assert_eq!(reading.frames, 600, "the window holds 600 frames");
    assert_eq!(
        reading.cost_p99,
        Duration::from_micros(700),
        "the old slow frames have left the window"
    );
}

#[test]
fn forgetting_frames_leaves_fresh_frame_times() {
    let mut times = FrameTimes::default();
    times.note_frame(frame(4167, 700));
    times.forget_frames();
    assert_eq!(times, FrameTimes::default(), "forgot every frame");
}

#[test]
fn the_refresh_interval_is_the_systems_figure_or_else_the_usual_frame_gap() {
    let mut times = FrameTimes::default();
    for _ in 0..100 {
        times.note_frame(frame(13_888, 800));
    }
    let reading = times.reading().expect("100 frames were noted");
    assert_eq!(
        refresh_interval(
            Some(Duration::from_micros(4167)),
            &reading,
            Redraw::EveryRefresh
        ),
        Duration::from_micros(4167),
        "the system's figure wins over the gaps"
    );
    assert_eq!(
        refresh_interval(None, &reading, Redraw::EveryRefresh),
        Duration::from_micros(13_888),
        "drawing every refresh, the gap is the refresh"
    );
    assert_eq!(
        refresh_interval(None, &reading, Redraw::EverySecondRefresh),
        Duration::from_micros(6944),
        "drawing every second refresh, the gap is two refreshes"
    );
}
