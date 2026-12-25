mod common;

use std::time::Duration;

use common::{facts_of, two_round_demo};
use csmango_engine::{
    Playback, PlaybackCommand, RoundFact, Speed, Tick, advance, apply, playback_at_round,
    round_share, round_time,
};

fn rounds() -> Vec<RoundFact> {
    facts_of(two_round_demo())
        .expect("the demo is sound")
        .rounds
}

fn playing(round: u16, tick: f64, speed: Speed) -> Playback {
    Playback {
        round,
        tick,
        speed,
        playing: true,
    }
}

const HALF_A_SECOND: Duration = Duration::from_millis(500);

#[test]
fn a_replay_opens_paused_at_the_start_of_its_round() {
    let rounds = rounds();
    let expected = Playback {
        round: 2,
        tick: 150.0,
        speed: Speed::Normal,
        playing: false,
    };
    assert_eq!(playback_at_round(2, &rounds), Some(expected), "round 2");
    assert_eq!(playback_at_round(3, &rounds), None, "there is no round 3");
}

#[test]
fn a_round_with_a_long_buy_time_opens_three_seconds_before_it_goes_live() {
    let mut rounds = rounds();
    // Round 2 now waits 1000 ticks before it goes live at tick 1150.
    rounds[1].freeze_end = Tick(1150);
    rounds[1].end = Tick(1900);
    rounds[1].last = Tick(2000);
    let opened = playback_at_round(2, &rounds).expect("round 2 exists");
    assert_eq!(opened.tick, 958.0, "192 ticks, three seconds, before 1150");
    let played_into = advance(playing(1, 140.0, Speed::Normal), HALF_A_SECOND, &rounds);
    assert_eq!(
        played_into.tick, 958.0,
        "a replay that plays into the round enters at the same moment"
    );
    assert_eq!(
        round_share(
            &apply(opened, PlaybackCommand::Scrub(0.0), &rounds),
            &rounds
        ),
        0.0,
        "the buy time is still there to scrub back into"
    );
}

#[test]
fn a_playing_replay_moves_64_ticks_a_second_times_its_speed() {
    let rounds = rounds();
    let normal = advance(playing(1, 100.0, Speed::Normal), HALF_A_SECOND, &rounds);
    assert_eq!(normal.tick, 132.0, "half a second is 32 ticks");
    let quarter = advance(playing(1, 100.0, Speed::Quarter), HALF_A_SECOND, &rounds);
    assert_eq!(quarter.tick, 108.0, "a quarter of 32 ticks");
    let paused = Playback {
        playing: false,
        ..playing(1, 100.0, Speed::Normal)
    };
    assert_eq!(
        advance(paused, HALF_A_SECOND, &rounds),
        paused,
        "a paused replay stays where it is"
    );
}

#[test]
fn a_replay_runs_on_into_the_next_round_and_stops_at_the_end_of_the_last() {
    let rounds = rounds();
    let into_next = advance(playing(1, 140.0, Speed::Normal), HALF_A_SECOND, &rounds);
    assert_eq!(
        (into_next.round, into_next.tick, into_next.playing),
        (2, 150.0, true),
        "past tick 149 the replay is at the start of round 2, still playing"
    );
    let at_the_end = advance(playing(2, 190.0, Speed::Normal), HALF_A_SECOND, &rounds);
    assert_eq!(
        (at_the_end.round, at_the_end.tick, at_the_end.playing),
        (2, 200.0, false),
        "past the last tick of the last round the replay stops there"
    );
}

#[test]
fn scrubbing_goes_to_a_share_of_the_round_and_the_share_reads_back() {
    let rounds = rounds();
    let start = playing(1, 100.0, Speed::Double);
    let halfway = apply(start, PlaybackCommand::Scrub(0.5), &rounds);
    assert_eq!(halfway.tick, 124.5, "half of the 49 ticks after tick 100");
    assert_eq!(round_share(&halfway, &rounds), 0.5, "the share reads back");
    let past_the_end = apply(start, PlaybackCommand::Scrub(1.5), &rounds);
    assert_eq!(
        past_the_end.tick, 149.0,
        "a share over 1 is the round's end"
    );
    assert_eq!(
        round_time(&playing(1, 142.0, Speed::Normal), &rounds),
        HALF_A_SECOND,
        "32 ticks after freeze time ends at 110 is half a second"
    );
    assert_eq!(
        round_time(&playing(1, 105.0, Speed::Normal), &rounds),
        Duration::ZERO,
        "freeze time reads as the clock's start, like the game's round timer"
    );
}

#[test]
fn going_to_a_round_keeps_speed_and_play_and_a_round_that_is_not_there_changes_nothing() {
    let rounds = rounds();
    let start = playing(1, 120.0, Speed::Double);
    let next = apply(start, PlaybackCommand::NextRound, &rounds);
    assert_eq!(
        next,
        playing(2, 150.0, Speed::Double),
        "the start of round 2"
    );
    assert_eq!(
        apply(next, PlaybackCommand::NextRound, &rounds),
        next,
        "round 2 is the last"
    );
    assert_eq!(
        apply(start, PlaybackCommand::PreviousRound, &rounds),
        start,
        "round 1 is the first"
    );
    assert_eq!(
        apply(next, PlaybackCommand::GoToRound(1), &rounds),
        playing(1, 100.0, Speed::Double),
        "back to the start of round 1"
    );
}

#[test]
fn play_toggles_and_a_speed_is_set() {
    let rounds = rounds();
    let start = playing(1, 120.0, Speed::Normal);
    let paused = apply(start, PlaybackCommand::TogglePlaying, &rounds);
    assert!(!paused.playing, "a playing replay pauses");
    let slow = apply(paused, PlaybackCommand::SetSpeed(Speed::Half), &rounds);
    assert_eq!(slow.speed, Speed::Half, "the speed is the one asked for");
    assert_eq!(slow.tick, 120.0, "neither command moves the replay");
}
