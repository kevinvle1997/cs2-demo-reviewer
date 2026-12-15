// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::time::Duration;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{DrawList, MatchId, PlaybackCommand, Problem, ScreenPos, ViewTransform};
use csmango_feature_replay::{OpenMatchController, Replay, ReplayPaint, load_round};

const UNMOVED: ViewTransform = ViewTransform {
    scale: 1.0,
    shift: ScreenPos { x: 0.0, y: 0.0 },
};

fn dots_drawn(replay: &Replay) -> usize {
    let mut list = DrawList::default();
    replay.fill(&ReplayPaint { view: &UNMOVED }, &mut list);
    list.dots.len()
}

/// The hand-written demo, stored: round 1 is ticks 100 to 149 and round 2 is
/// 150 to 200, with four players in each.
fn stored() -> MemoryStore {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    store
}

fn opened(store: &MemoryStore) -> Replay {
    let controller = OpenMatchController {
        store: drivers_of(store),
    };
    let reply = controller
        .open(match_id(store))
        .expect("the match is stored");
    Replay::new(reply.value).expect("the match has a first round")
}

#[test]
fn a_match_opens_paused_at_round_one_with_its_players_drawn() {
    let replay = opened(&stored());
    let playback = replay.playback();
    assert_eq!(
        (playback.round, playback.tick, playback.playing),
        (1, 100.0, false),
        "paused at the start of round 1"
    );
    assert_eq!(replay.open().players.len(), 4, "the roster is open");
    assert_eq!(dots_drawn(&replay), 4, "four players stand in round 1");
}

#[test]
fn a_match_the_library_does_not_hold_does_not_open() {
    let store = stored();
    let controller = OpenMatchController {
        store: drivers_of(&store),
    };
    assert_eq!(
        controller.open(MatchId([9; 32])).map(|_| ()),
        Err(Problem::StoredMatchDamaged),
        "there is no such match"
    );
}

#[test]
fn a_replay_that_reaches_the_next_round_waits_for_its_ticks_and_then_goes_on() {
    let store = stored();
    let mut replay = opened(&store);
    replay.command(PlaybackCommand::TogglePlaying);
    replay.advance(Duration::from_secs(1));
    let wanted = replay.missing_round().expect("round 2 is not held yet");
    assert_eq!(wanted.round, 2, "one second from tick 100 is past tick 149");
    assert_eq!(
        dots_drawn(&replay),
        0,
        "nobody is drawn from the wrong round"
    );
    replay.advance(Duration::from_secs(1));
    assert_eq!(
        replay.playback().tick,
        150.0,
        "the replay waits at the start of round 2"
    );
    let ticks = load_round(wanted, drivers_of(&store)).expect("round 2 is stored");
    replay.round_loaded(ticks);
    assert_eq!(replay.missing_round(), None, "the round is held now");
    replay.advance(Duration::from_millis(250));
    assert_eq!(replay.playback().tick, 166.0, "and the replay moves again");
    assert_eq!(dots_drawn(&replay), 4, "with round 2's players drawn");
}

#[test]
fn ticks_of_a_round_the_replay_has_left_are_dropped() {
    let store = stored();
    let mut replay = opened(&store);
    replay.command(PlaybackCommand::NextRound);
    let wanted = replay.missing_round().expect("round 2 is not held yet");
    replay.command(PlaybackCommand::PreviousRound);
    let late = load_round(wanted, drivers_of(&store)).expect("round 2 is stored");
    replay.round_loaded(late);
    assert_eq!(replay.missing_round(), None, "round 1 was held all along");
    assert_eq!(dots_drawn(&replay), 4, "and it is still the one drawn");
}
