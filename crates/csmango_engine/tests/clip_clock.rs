//! The clock of the clip player: which frame is on show as time passes.

use std::time::Duration;

use csmango_engine::{ClipClock, FramesHeld, PlayerSpeed};

const ALL_READ: FramesHeld = FramesHeld {
    held: 30,
    complete: true,
};

fn playing() -> ClipClock {
    let mut clock = ClipClock::new(30);
    clock.toggle(ALL_READ);
    clock
}

#[test]
fn a_second_at_full_speed_is_thirty_frames() {
    let mut clock = playing();

    clock.advance(Duration::from_millis(500), ALL_READ);

    assert_eq!(clock.frame(ALL_READ.held), 15);
}

#[test]
fn a_quarter_speed_shows_a_quarter_of_the_frames() {
    let mut clock = playing();
    clock.speed = PlayerSpeed::Quarter;

    clock.advance(Duration::from_secs(1), ALL_READ);

    assert_eq!(clock.frame(ALL_READ.held), 7);
}

#[test]
fn the_end_stops_on_the_last_frame_and_play_starts_again() {
    let mut clock = playing();

    clock.advance(Duration::from_secs(5), ALL_READ);

    assert_eq!(clock.frame(ALL_READ.held), 29);
    assert!(!clock.playing);
    clock.toggle(ALL_READ);
    assert!(clock.playing);
    assert_eq!(clock.frame(ALL_READ.held), 0);
}

#[test]
fn frames_still_being_read_are_waited_for() {
    let mut clock = playing();
    let reading = FramesHeld {
        held: 10,
        complete: false,
    };

    clock.advance(Duration::from_secs(1), reading);

    assert_eq!(clock.frame(reading.held), 9);
    assert!(clock.playing);
}

#[test]
fn steps_pause_and_stay_inside_the_clip() {
    let mut clock = playing();

    clock.step(false, ALL_READ);
    assert_eq!(clock.frame(ALL_READ.held), 0);
    assert!(!clock.playing);
    for _ in 0..40 {
        clock.step(true, ALL_READ);
    }
    assert_eq!(clock.frame(ALL_READ.held), 29);
}

#[test]
fn a_paused_clock_does_not_move() {
    let mut clock = ClipClock::new(30);

    clock.advance(Duration::from_secs(1), ALL_READ);

    assert_eq!(clock.frame(ALL_READ.held), 0);
}
