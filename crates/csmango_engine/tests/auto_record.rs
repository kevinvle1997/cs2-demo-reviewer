//! Recording by itself: what a run waits for, and what the Clips screen
//! says about it.

use std::time::Duration;

use csmango_engine::{
    AutoRecord, AutoRecordFacts, ClipQueue, MatchId, auto_record, auto_record_line,
};

const FIVE_MINUTES: Duration = Duration::from_secs(5 * 60);

fn ready() -> AutoRecordFacts {
    AutoRecordFacts {
        on: true,
        set_up: true,
        me_known: true,
        waiting: 1,
        recording: false,
        game_running: false,
        idle: Some(FIVE_MINUTES),
        idle_needed: FIVE_MINUTES,
    }
}

#[test]
fn a_waiting_match_starts_once_everything_is_ready() {
    assert_eq!(auto_record(&ready()), AutoRecord::Start);
}

type Change = fn(&mut AutoRecordFacts);

#[test]
fn each_missing_fact_holds_the_run_back() {
    let cases: [(Change, AutoRecord); 8] = [
        (|facts| facts.waiting = 0, AutoRecord::Nothing),
        (|facts| facts.on = false, AutoRecord::Off),
        (|facts| facts.set_up = false, AutoRecord::NotSetUp),
        (|facts| facts.me_known = false, AutoRecord::NeedsMe),
        (|facts| facts.recording = true, AutoRecord::Recording),
        (|facts| facts.game_running = true, AutoRecord::GameOpen),
        (
            |facts| facts.idle = Some(Duration::from_secs(60)),
            AutoRecord::NotIdle,
        ),
        // A PC that cannot say how long it was left alone never records
        // by itself.
        (|facts| facts.idle = None, AutoRecord::NotIdle),
    ];

    for (change, expected) in cases {
        let mut facts = ready();
        change(&mut facts);
        assert_eq!(auto_record(&facts), expected, "{facts:?}");
    }
}

#[test]
fn the_game_being_open_is_said_before_the_pc_being_in_use() {
    let facts = AutoRecordFacts {
        game_running: true,
        idle: Some(Duration::ZERO),
        ..ready()
    };

    assert_eq!(auto_record(&facts), AutoRecord::GameOpen);
}

#[test]
fn the_line_says_what_the_queue_waits_for() {
    let line = |state, waiting| auto_record_line(state, waiting, FIVE_MINUTES);

    assert_eq!(
        line(AutoRecord::GameOpen, 1).as_deref(),
        Some("1 match waits to be recorded once CS2 is closed.")
    );
    assert_eq!(
        line(AutoRecord::NotIdle, 2).as_deref(),
        Some("2 matches wait to be recorded once the PC has been left alone for 5 minutes.")
    );
    assert_eq!(line(AutoRecord::Start, 1), None);
    assert_eq!(line(AutoRecord::Off, 3), None);
}

#[test]
fn a_match_is_queued_once_and_leaves_when_done() {
    let (first, second) = (MatchId([1; 32]), MatchId([2; 32]));
    let mut queue = ClipQueue::default();

    queue.add(first);
    queue.add(second);
    queue.add(first);

    assert_eq!(queue.matches, [first, second]);
    assert_eq!(queue.next(), Some(first));
    queue.remove(first);
    assert_eq!(queue.next(), Some(second));
}
