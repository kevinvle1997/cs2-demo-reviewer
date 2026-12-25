use std::time::Duration;

use csmango_engine::{
    AutoRecord, AutoRecordFacts, ClipOutcome, ClipQueue, MatchId, auto_record, auto_record_line,
    recorded_nothing,
};

const FIVE_MINUTES: Duration = Duration::from_secs(5 * 60);

fn ready() -> AutoRecordFacts {
    AutoRecordFacts {
        on: true,
        set_up: true,
        me_known: true,
        waiting: 1,
        recording: false,
        paused: false,
        game_running: false,
        idle: Some(FIVE_MINUTES),
        idle_needed: FIVE_MINUTES,
    }
}

#[test]
fn a_waiting_match_starts_once_everything_is_ready() {
    assert_eq!(
        auto_record(&ready()),
        AutoRecord::Start,
        "on, set up, me known, a match waiting and the PC idle"
    );
}

type Change = fn(&mut AutoRecordFacts);

#[test]
fn each_missing_fact_holds_the_run_back() {
    let cases: [(Change, AutoRecord); 9] = [
        (|facts| facts.waiting = 0, AutoRecord::Nothing),
        (|facts| facts.on = false, AutoRecord::Off),
        (|facts| facts.set_up = false, AutoRecord::NotSetUp),
        (|facts| facts.me_known = false, AutoRecord::NeedsMe),
        (|facts| facts.recording = true, AutoRecord::Recording),
        (|facts| facts.paused = true, AutoRecord::Paused),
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

    assert_eq!(
        auto_record(&facts),
        AutoRecord::GameOpen,
        "the open game is named, not the busy PC"
    );
}

#[test]
fn the_line_says_what_the_queue_waits_for() {
    let line = |state, waiting| auto_record_line(state, waiting, FIVE_MINUTES);

    assert_eq!(
        line(AutoRecord::GameOpen, 1).as_deref(),
        Some("1 match to record once CS2 closes."),
        "the queue waits for the game"
    );
    assert_eq!(
        line(AutoRecord::NotIdle, 2).as_deref(),
        Some("2 matches to record after 5 idle minutes."),
        "the queue waits for the PC to be left alone"
    );
    assert_eq!(
        line(AutoRecord::Paused, 2).as_deref(),
        Some("2 matches to record once you press Record clips."),
        "the queue waits for the user after a run that made no clips"
    );
    assert_eq!(
        line(AutoRecord::Start, 1),
        None,
        "nothing to say once it starts"
    );
    assert_eq!(
        line(AutoRecord::Off, 3),
        None,
        "nothing to say while it is off"
    );
}

#[test]
fn a_match_is_queued_once_and_leaves_when_done() {
    let (first, second) = (MatchId([1; 32]), MatchId([2; 32]));
    let mut queue = ClipQueue::default();

    queue.add(first);
    queue.add(second);
    queue.add(first);

    assert_eq!(
        queue.matches,
        [first, second],
        "a match added twice is queued once"
    );
    assert_eq!(queue.next(), Some(first), "the first added goes first");
    queue.remove(first);
    assert_eq!(
        queue.next(),
        Some(second),
        "a finished match leaves the queue"
    );
}

#[test]
fn a_run_recorded_nothing_when_every_clip_it_tried_is_missing() {
    let recorded = ClipOutcome::Recorded { bytes: 1 };
    let (missing, skipped) = (ClipOutcome::Missing, ClipOutcome::Skipped);
    assert!(
        recorded_nothing(&[missing, missing]),
        "the game played the demo and no clip came out of it"
    );
    assert!(
        recorded_nothing(&[missing, skipped]),
        "a clip that was never tried does not make the run a success"
    );
    for takes in [
        vec![missing, recorded],
        vec![ClipOutcome::NotFilled { bytes: 1 }, missing],
        vec![ClipOutcome::NotReplaced, missing],
    ] {
        assert!(
            !recorded_nothing(&takes),
            "{takes:?}: one clip came out, so the recorder works"
        );
    }
    assert!(
        !recorded_nothing(&[skipped, skipped]),
        "nothing was tried, so nothing says the recorder is broken"
    );
    assert!(!recorded_nothing(&[]), "an empty plan tried nothing");
}
