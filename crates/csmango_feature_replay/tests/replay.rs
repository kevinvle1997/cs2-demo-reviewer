// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::time::Duration;

use common::duel::{DEATH, duel_demo};
use common::store::{MemoryStore, drivers_of, import, import_of, match_id};
use csmango_engine::{
    AimAsk, BombShown, Buy, Clutch, DrawList, FightEnd, FindingFilter, Flag, Language, MarkerKind,
    MatchAsk, MatchId, Opening, Plant, PlaybackCommand, PlayerSlot, Problem, RoundStory, ScreenPos,
    Side, Site, Tick, UNTUNED, ViewTransform, story_lines, words_in,
};
use csmango_feature_replay::{OpenMatchController, Replay, ReplayMoment, ReplayPaint, load_round};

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
        .open(MatchAsk {
            match_id: match_id(store),
            tuning: &UNTUNED,
        })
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
        controller
            .open(MatchAsk {
                match_id: MatchId([9; 32]),
                tuning: &UNTUNED
            })
            .map(|_| ()),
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
    replay.round_loaded(wanted, ticks);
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
    replay.round_loaded(wanted, late);
    assert_eq!(replay.missing_round(), None, "round 1 was held all along");
    assert_eq!(dots_drawn(&replay), 4, "and it is still the one drawn");
}

#[test]
fn an_open_match_has_its_scoreboard_and_the_marks_of_the_round_it_is_in() {
    let mut replay = opened(&stored());
    assert_eq!(replay.scoreboard().len(), 4, "a line for each player");
    assert_eq!(
        replay.scoreboard()[1].kills,
        1,
        "slot 1 killed an enemy in round 1 and a teammate in round 2"
    );
    let kinds = |replay: &Replay| -> Vec<MarkerKind> {
        replay.markers().iter().map(|mark| mark.kind).collect()
    };
    assert_eq!(
        kinds(&replay),
        [
            MarkerKind::Live,
            MarkerKind::Kill(Side::Ct),
            MarkerKind::BombPlanted,
            MarkerKind::End,
            MarkerKind::Flag(Flag::UntradedDeathTeammateClose)
        ],
        "round 1's marks, with its one flag after them"
    );
    let nobodys_flags = FindingFilter {
        player: Some(PlayerSlot(0)),
        ..FindingFilter::default()
    };
    replay.show_flags(nobodys_flags);
    assert_eq!(
        kinds(&replay).len(),
        4,
        "a flag the queue's filter hides is not marked"
    );
    replay.command(PlaybackCommand::NextRound);
    assert_eq!(
        kinds(&replay),
        [MarkerKind::Live, MarkerKind::Kill(Side::T), MarkerKind::End],
        "round 2's marks once the replay is there"
    );
}

/// Round 1 runs from tick 100 to tick 149.
fn at_tick(replay: &mut Replay, tick: f32) {
    replay.command(PlaybackCommand::Scrub((tick - 100.0) / 49.0));
}

#[test]
fn a_moment_of_the_replay_has_its_roster_its_kill_feed_its_grenades_and_its_bomb() {
    let mut replay = opened(&stored());
    let mut list = DrawList::default();
    let mut roster = Vec::new();
    at_tick(&mut replay, 113.5);
    replay.fill(&ReplayPaint { view: &UNMOVED }, &mut list);
    replay.fill_roster(&mut roster);
    assert_eq!(roster.len(), 4, "four players are in the round");
    assert_eq!(replay.kill_feed().len(), 0, "nobody has died yet");
    assert!(list.grenades[0].flying, "the flash is in the air");
    assert_eq!(list.bomb, None, "no bomb lies anywhere");
    at_tick(&mut replay, 131.5);
    replay.fill(&ReplayPaint { view: &UNMOVED }, &mut list);
    replay.fill_roster(&mut roster);
    assert_eq!(replay.kill_feed().len(), 1, "the kill at tick 120 is shown");
    assert_eq!(roster.len(), 4, "the roster follows the moment");
    assert_eq!(
        list.bomb.map(|bomb| bomb.shown),
        Some(BombShown::Planted),
        "the bomb was planted at tick 130"
    );
}

#[test]
fn a_round_whose_ticks_are_missing_shows_no_roster_and_no_marks() {
    let mut replay = opened(&stored());
    replay.command(PlaybackCommand::NextRound);
    let mut list = DrawList::default();
    let mut roster = Vec::new();
    replay.fill(&ReplayPaint { view: &UNMOVED }, &mut list);
    replay.fill_roster(&mut roster);
    assert!(roster.is_empty(), "nobody is listed from the wrong round");
    assert!(
        list.grenades.is_empty() && list.bomb.is_none(),
        "and nothing of it is drawn"
    );
}

#[test]
fn ticks_read_for_another_match_are_dropped() {
    let store = stored();
    let mut replay = opened(&store);
    replay.command(PlaybackCommand::NextRound);
    let wanted = replay.missing_round().expect("round 2 is not held yet");
    let ticks = load_round(wanted, drivers_of(&store)).expect("round 2 is stored");
    let other_match = csmango_engine::RoundRequest {
        match_id: MatchId([9; 32]),
        round: 2,
    };
    replay.round_loaded(other_match, ticks);
    assert_eq!(
        replay.missing_round(),
        Some(wanted),
        "round 2 of another match is not this match's round 2"
    );
}

#[test]
fn going_to_a_flag_plays_from_a_little_before_it_in_its_round() {
    let mut replay = opened(&stored());
    replay.command(PlaybackCommand::NextRound);
    replay.go_to_flag(0);
    let playback = replay.playback();
    assert_eq!(
        (playback.round, playback.tick, playback.playing),
        (1, 100.0, true),
        "the flag at tick 120 of round 1 is played from the round's start, five seconds being more than the round has"
    );
    replay.go_to_flag(7);
    assert_eq!(
        replay.playback().round,
        1,
        "a flag the match does not have changes nothing"
    );
}

#[test]
fn going_to_a_flag_about_a_fight_shows_that_fight_and_stepping_keeps_it() {
    let store = MemoryStore::default();
    import_of(&store, duel_demo(), "1").expect("the duel is sound");
    let mut replay = opened(&store);
    assert!(
        replay.aim_view().is_none(),
        "no fight before a flag is picked"
    );
    let flags: Vec<Flag> = replay
        .open()
        .findings
        .iter()
        .map(|finding| finding.flag)
        .collect();
    assert_eq!(
        flags,
        [Flag::UntradedDeathIsolated],
        "the one who lost the duel died far from their teammate"
    );
    replay.go_to_flag(0);
    let fight = replay
        .aim_view()
        .map(|view| (view.player, view.opponent, view.end));
    assert_eq!(
        fight,
        Some((PlayerSlot(0), PlayerSlot(2), FightEnd::Lost)),
        "the fight that death ended, seen from the one who died"
    );
    replay.command(PlaybackCommand::Step(1));
    assert!(!replay.playback().playing, "a step pauses the replay");
    assert_eq!(
        replay.aim_view().map(|view| view.fight.1),
        Some(Tick(DEATH)),
        "and the fight stays on show"
    );
}

#[test]
fn going_to_a_moment_plays_from_it_and_shows_the_fight_it_names() {
    let store = MemoryStore::default();
    import_of(&store, duel_demo(), "1").expect("the duel is sound");
    let mut replay = opened(&store);
    let moment = ReplayMoment {
        round: 1,
        from: Tick(DEATH - 20),
        fight: AimAsk {
            player: PlayerSlot(0),
            tick: Tick(DEATH),
            opponent: Some(PlayerSlot(2)),
        },
    };
    replay.go_to_moment(&moment);
    let playback = replay.playback();
    assert_eq!(
        (
            playback.round,
            playback.tick.floor() as i32,
            playback.playing
        ),
        (1, DEATH - 20, true),
        "the replay plays from where the moment's clips start"
    );
    assert_eq!(
        replay.aim_view().map(|view| (view.player, view.end)),
        Some((PlayerSlot(0), FightEnd::Lost)),
        "a death needs no flag to show its fight"
    );
}

#[test]
fn a_flag_about_no_fight_shows_none() {
    let mut replay = opened(&stored());
    replay.go_to_flag(0);
    assert!(
        replay.aim_view().is_none(),
        "the T who shot the CT in the scripted demo was never shot at, and the CT never fired"
    );
}

#[test]
fn a_round_is_told_in_tags_and_sentences_once_its_ticks_are_held() {
    let replay = opened(&stored());
    let story = replay.story().expect("round 1's ticks come with the match");
    assert_eq!(
        story.tags,
        ["Pistol round", "Opening kill to T", "Planted", "Clutch 1v2"],
        "the buy, the first kill, the plant and the last CT standing"
    );
    assert_eq!(
        story.sentences,
        [
            "A pistol round.",
            "player 2 opened the round on player 3 with the AK-47, 0:00 in.",
            "The bomb went down at 0:00.",
            "player 4 was left alone against 2 and won it.",
            "The counter-terrorists won by killing every terrorist.",
        ],
        "and a sentence for each"
    );
}

#[test]
fn a_round_whose_ticks_are_not_held_yet_has_no_story() {
    let mut replay = opened(&stored());
    replay.command(PlaybackCommand::NextRound);
    assert_eq!(replay.story(), None, "round 2 is still being read");
}

/// A story with a bit of everything: the plant site and the defuser are
/// known or not together, and so is the opening gun.
fn a_story(t_buy: Buy, end: &str, known: bool) -> RoundStory {
    RoundStory {
        round: 1,
        winner: Side::Ct,
        reason: end.to_owned(),
        t_buy,
        ct_buy: Buy::Eco,
        opening: Some(Opening {
            killer: PlayerSlot(1),
            victim: PlayerSlot(2),
            side: Side::T,
            weapon: known.then(|| "AK-47".to_owned()),
            seconds: 75,
        }),
        plant: Some(Plant {
            player: known.then_some(PlayerSlot(0)),
            site: known.then_some(Site::A),
            seconds: 61,
        }),
        defuser: known.then_some(PlayerSlot(2)),
        clutch: Some(Clutch {
            player: PlayerSlot(3),
            against: 3,
        }),
    }
}

#[test]
fn every_buy_plant_and_end_a_story_can_tell_fills_its_sentences() {
    let replay = opened(&stored());
    let words = words_in(Language::English);
    let buys = [Buy::Pistol, Buy::Eco, Buy::Force, Buy::Full];
    let ends = [
        "t_killed",
        "ct_killed",
        "bomb_exploded",
        "bomb_defused",
        "time_ran_out",
        "t_surrender",
    ];
    let stories = buys.into_iter().flat_map(|buy| ends.map(|end| (buy, end)));
    for (buy, end) in stories {
        for known in [true, false] {
            let lines = story_lines(&a_story(buy, end, known), replay.open(), &words);
            let all = lines.tags.iter().chain(lines.sentences.iter());
            for line in all {
                assert!(
                    !line.contains('{'),
                    "{end}: nothing left to fill in {line:?}"
                );
            }
            assert_eq!(
                lines.sentences.len(),
                5,
                "{end}: buys, opening, plant, clutch, end"
            );
        }
    }
}
