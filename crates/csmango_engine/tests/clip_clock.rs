use std::time::Duration;

use csmango_engine::{ClipClock, FramesHeld, PlayerSpeed, player_height, player_width};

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

#[test]
fn a_clip_is_read_at_the_narrowest_width_that_covers_its_picture() {
    let widths = [590, 640, 641, 722, 1280, 1632].map(|drawn| player_width(drawn, 1920));

    assert_eq!(widths, [640, 640, 800, 800, 1280, 1760]);
}

#[test]
fn a_clip_is_never_read_wider_than_the_widest_allowed() {
    assert_eq!(player_width(1377, 1280), 1280);
    assert_eq!(player_width(3800, 1920), 1920);
}

#[test]
fn every_width_a_clip_is_read_at_keeps_the_players_shape_on_even_pixels() {
    let sizes: Vec<(u32, u32)> = (0..=8)
        .map(|step| player_width(640 + step * 160, 1920))
        .map(|width| (width, player_height(width)))
        .collect();

    assert_eq!(sizes.first(), Some(&(640, 360)));
    assert_eq!(sizes.last(), Some(&(1920, 1080)));
    for (width, height) in sizes {
        assert_eq!(width * 9, height * 16);
        assert_eq!((width % 2, height % 2), (0, 0));
    }
}
