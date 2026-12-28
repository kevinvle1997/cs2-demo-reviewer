use std::time::Duration;

use csmango_engine::{
    AutoRecord, AutoRecordFacts, ClipOutcome, ClipQueue, JobState, MatchId, Need, PcNow, Problem,
    RecordingTools, RunConditions, auto_record, auto_record_line, pauses_the_queue,
    recorded_nothing,
};
use serde::Deserialize;

const FIVE_MINUTES: Duration = Duration::from_secs(5 * 60);
const MINUTE_MS: u64 = 60_000;

fn ready() -> AutoRecordFacts {
    AutoRecordFacts {
        on: true,
        tools: RecordingTools::Ready,
        me_known: true,
        waiting: 1,
        recording: false,
        paused: false,
        pc: PcNow {
            game_running: false,
            steam_running: true,
            idle: Some(FIVE_MINUTES),
            full_screen: false,
        },
        idle_needed: FIVE_MINUTES,
    }
}

/// This build, so many milliseconds after the first try.
fn at(now_ms: u64) -> RunConditions<'static> {
    RunConditions {
        pc: PcNow::default(),
        now_ms,
        app_version: "this build",
        import_while_playing: false,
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
    let cases: [(Change, AutoRecord); 8] = [
        (|facts| facts.waiting = 0, AutoRecord::Nothing),
        (|facts| facts.on = false, AutoRecord::Off),
        (
            |facts| facts.tools = RecordingTools::NeedsWindows,
            AutoRecord::NeedsWindows,
        ),
        (
            |facts| facts.tools = RecordingTools::NotDownloaded,
            AutoRecord::NotSetUp,
        ),
        (
            |facts| facts.tools = RecordingTools::GameNotFound,
            AutoRecord::GameNotFound,
        ),
        (|facts| facts.me_known = false, AutoRecord::NeedsMe),
        (|facts| facts.recording = true, AutoRecord::Recording),
        (|facts| facts.paused = true, AutoRecord::Paused),
    ];

    for (change, expected) in cases {
        let mut facts = ready();
        change(&mut facts);
        assert_eq!(auto_record(&facts), expected, "{facts:?}");
    }
}

#[test]
fn each_thing_the_pc_is_not_doing_holds_the_run_back_and_is_named() {
    let idle = Need::Idle(FIVE_MINUTES);
    let cases: [(Change, Need); 5] = [
        (|facts| facts.pc.game_running = true, Need::GameClosed),
        // The game is started through Steam. With Steam closed a run used
        // to start, make nothing and stop the queue.
        (|facts| facts.pc.steam_running = false, Need::SteamOpen),
        (|facts| facts.pc.idle = Some(Duration::from_secs(60)), idle),
        // A PC that cannot say how long it was left alone never records
        // by itself.
        (|facts| facts.pc.idle = None, idle),
        // A film or a game played with a controller: no key is pressed,
        // and somebody is watching.
        (|facts| facts.pc.full_screen = true, Need::NothingFullScreen),
    ];

    for (change, need) in cases {
        let mut facts = ready();
        change(&mut facts);
        assert_eq!(auto_record(&facts), AutoRecord::Needs(need), "{facts:?}");
    }
}

#[test]
fn the_game_being_open_is_said_before_the_pc_being_in_use() {
    let mut facts = ready();
    facts.pc.game_running = true;
    facts.pc.idle = Some(Duration::ZERO);

    assert_eq!(
        auto_record(&facts),
        AutoRecord::Needs(Need::GameClosed),
        "the open game is named, not the busy PC"
    );
}

#[test]
fn the_line_says_what_the_queue_waits_for() {
    let line = |state, waiting| auto_record_line(state, waiting);
    let needs = |need| line(AutoRecord::Needs(need), 2);

    assert_eq!(
        line(AutoRecord::Needs(Need::GameClosed), 1).as_deref(),
        Some("1 match to record once CS2 closes."),
        "the queue waits for the game"
    );
    assert_eq!(
        needs(Need::Idle(FIVE_MINUTES)).as_deref(),
        Some("2 matches to record after 5 idle minutes."),
        "the queue waits for the PC to be left alone"
    );
    assert_eq!(
        needs(Need::SteamOpen).as_deref(),
        Some("2 matches to record once Steam is open."),
        "the queue waits for Steam"
    );
    assert_eq!(
        needs(Need::NothingFullScreen).as_deref(),
        Some("2 matches to record once nothing fills the screen."),
        "the queue waits for the film or the other game to end"
    );
    assert_eq!(
        line(AutoRecord::GameNotFound, 1).as_deref(),
        Some("1 match to record once CS2 is found."),
        "with the tools there, what is missing is the game, not the setup"
    );
    assert_eq!(
        line(AutoRecord::Paused, 2).as_deref(),
        Some("2 matches to record once you press Record clips."),
        "the queue waits for the user after a run that made no clips"
    );
}

#[test]
fn the_line_says_nothing_once_a_run_starts_or_while_recording_by_itself_is_off() {
    assert_eq!(auto_record_line(AutoRecord::Start, 1), None, "it starts");
    assert_eq!(auto_record_line(AutoRecord::Off, 3), None, "it is off");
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
    assert_eq!(
        queue.next(&at(0)),
        Some(first),
        "the first added goes first"
    );
    queue.remove(first);
    assert_eq!(
        queue.next(&at(0)),
        Some(second),
        "a finished match leaves the queue"
    );
}

fn queue_of(matches: &[MatchId]) -> ClipQueue {
    let mut queue = ClipQueue::default();
    matches.iter().for_each(|match_id| queue.add(*match_id));
    queue
}

#[test]
fn a_match_whose_run_failed_keeps_its_place_and_is_tried_again_a_minute_on() {
    let (first, second) = (MatchId([1; 32]), MatchId([2; 32]));
    let mut queue = queue_of(&[first, second]);

    queue.failed((first, Problem::ClipsNotMade), &at(0));

    assert_eq!(queue.matches, [first, second], "it keeps its place");
    assert_eq!(queue.to_record(), 2, "both may still be recorded");
    assert_eq!(
        queue.next(&at(MINUTE_MS - 1)),
        Some(second),
        "within the minute the match behind it goes first"
    );
    assert_eq!(
        queue.next(&at(MINUTE_MS)),
        Some(first),
        "a minute on it has its second try"
    );
}

#[test]
fn a_match_whose_second_run_failed_is_given_up_and_the_queue_goes_on() {
    let (first, second) = (MatchId([1; 32]), MatchId([2; 32]));
    let mut queue = queue_of(&[first, second]);

    queue.failed((first, Problem::ClipsNotMade), &at(0));
    queue.failed((first, Problem::RecordingTimedOut), &at(MINUTE_MS));

    assert_eq!(
        queue.matches,
        [first, second],
        "it is still in the queue, where its clips screen finds why"
    );
    assert_eq!(
        queue.problem_of(first),
        Some(&Problem::RecordingTimedOut),
        "the last failure is the one kept"
    );
    assert_eq!(queue.to_record(), 1, "one match is left to record");
    assert_eq!(
        queue.next(&at(100 * MINUTE_MS)),
        Some(second),
        "however long it waits, the given up match is not started again"
    );
    queue.remove(first);
    assert_eq!(
        queue.tried,
        [],
        "recorded by hand, it leaves with its state"
    );
}

#[test]
fn a_run_the_pc_was_not_ready_for_waits_a_minute_and_is_not_given_up_at_the_second() {
    let only = MatchId([1; 32]);
    let mut queue = queue_of(&[only]);

    queue.failed((only, Problem::SteamNotRunning), &at(0));
    queue.failed((only, Problem::GameIsOpen), &at(MINUTE_MS));

    assert_eq!(queue.next(&at(2 * MINUTE_MS - 1)), None, "it waits");
    assert_eq!(queue.next(&at(2 * MINUTE_MS)), Some(only), "and is tried");
    assert!(
        !pauses_the_queue(&Problem::SteamNotRunning),
        "a closed Steam says nothing about the recorder: the queue goes on"
    );
    assert!(
        pauses_the_queue(&Problem::ClipsNotMade),
        "a run that made nothing may be a broken recorder: the queue waits for the user"
    );
}

#[test]
fn a_failure_of_a_match_that_is_not_queued_changes_nothing() {
    let mut queue = queue_of(&[MatchId([1; 32])]);
    let before = queue.clone();

    queue.failed((MatchId([9; 32]), Problem::ClipsNotMade), &at(0));

    assert_eq!(
        queue, before,
        "a match recorded by hand has no place to keep"
    );
}

/// The queue file as the builds before this one read it.
#[derive(Deserialize)]
struct QueueBeforeStates {
    matches: Vec<MatchId>,
}

#[test]
fn the_queue_file_is_read_in_its_old_shape_and_by_the_build_before() {
    let (first, second) = (MatchId([1; 32]), MatchId([2; 32]));
    let old_file = format!(r#"{{"matches":["{}","{}"]}}"#, first.hex(), second.hex());

    let mut queue: ClipQueue = serde_json::from_str(&old_file).expect("the old shape is read");
    assert_eq!(queue, queue_of(&[first, second]), "with nothing tried yet");

    queue.failed((first, Problem::ClipsNotMade), &at(0));
    let new_file = serde_json::to_string(&queue).expect("a queue is written");
    let again: ClipQueue = serde_json::from_str(&new_file).expect("and read back");
    assert_eq!(again, queue, "the state comes back with its match");
    let before: QueueBeforeStates =
        serde_json::from_str(&new_file).expect("the build before reads the new file");
    assert_eq!(
        before.matches,
        [first, second],
        "after going back to it, the same matches wait"
    );
}

#[test]
fn a_state_this_build_cannot_read_is_left_out_and_the_rest_is_kept() {
    let (first, second) = (MatchId([1; 32]), MatchId([2; 32]));
    let mut queue = queue_of(&[first, second]);
    queue.failed((first, Problem::ClipsNotMade), &at(0));
    queue.failed((second, Problem::ClipsNotMade), &at(0));
    let written = serde_json::to_string(&queue).expect("a queue is written");
    let from_a_newer_build = written.replacen("clips_not_made", "a_problem_named_later", 1);
    assert_ne!(written, from_a_newer_build, "the first state now names it");

    let read: ClipQueue =
        serde_json::from_str(&from_a_newer_build).expect("the queue is still read");

    assert_eq!(read.matches, [first, second], "both matches still wait");
    assert_eq!(
        *read.state_of(first),
        JobState::Queued,
        "the one with the unknown problem counts as not tried"
    );
    assert_eq!(
        read.state_of(second),
        queue.state_of(second),
        "the other keeps its state"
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
