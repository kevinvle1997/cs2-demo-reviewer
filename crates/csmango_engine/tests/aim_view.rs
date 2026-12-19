//! The aim view of a fight written out by hand, tick stepping, and the
//! judgments a user makes on flags.

mod common;

use std::cell::RefCell;

use common::duel::{DEATH, FIRST_SHOT, SEEN_FROM, duel_demo};
use common::facts_of;
use csmango_engine::{
    AimAnswer, AimAsk, AimRound, AimView, DriverError, Evidence, EvidenceKind, FightEnd, Finding,
    Flag, Judged, Judgments, Keys, MatchFacts, MatchId, Measure, Playback, PlaybackCommand,
    PlayerSlot, Problem, SettingsDriver, Speed, SteamId, Team, Tick, Verdict, aim_view, apply,
    read_judgments, save_judgments, weapon_table,
};

fn facts() -> MatchFacts {
    facts_of(duel_demo()).0.expect("the duel passes the gate")
}

fn view_of(facts: &MatchFacts, ask: &AimAsk) -> Option<AimView> {
    let teams: Vec<Team> = facts.players.iter().map(|player| player.team).collect();
    let round = AimRound {
        guns: &weapon_table(facts.header.game_build),
        teams: &teams,
        round: &facts.rounds[0],
        kills: &facts.kills,
        shots: &facts.events.shots,
        damages: &facts.events.damages,
        ticks: &facts.ticks[0],
    };
    aim_view(&round, ask)
}

fn asked_at(tick: i32) -> AimAsk {
    AimAsk {
        player: PlayerSlot(0),
        tick: Tick(tick),
        opponent: None,
    }
}

fn the_view() -> AimView {
    view_of(&facts(), &asked_at(DEATH)).expect("the death ended a fight")
}

fn close(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.01
}

#[test]
fn the_view_runs_from_a_second_before_the_fight_to_just_past_its_end() {
    let view = the_view();
    assert_eq!(
        (view.player, view.opponent),
        (PlayerSlot(0), PlayerSlot(2)),
        "the asked player against the one who killed them"
    );
    assert_eq!(
        (view.first, view.last),
        (Tick(SEEN_FROM - 64), Tick(DEATH + 16)),
        "a second before first sight, a quarter second past the death"
    );
    assert_eq!(view.fight, (Tick(FIRST_SHOT), Tick(DEATH)), "the fight");
    assert_eq!(view.end, FightEnd::Lost, "the player died");
    assert_eq!(view.moments.len(), 111, "one moment a tick");
    assert_eq!(
        view.reaction_ticks(),
        Some(10),
        "ten ticks from sight to shot"
    );
}

#[test]
fn each_moment_gives_the_crosshair_error_the_speed_and_the_keys() {
    let view = the_view();
    let at = |tick: i32| {
        let moment = view.moments.iter().find(|moment| moment.tick == Tick(tick));
        *moment.expect("the tick is shown")
    };
    let early = at(SEEN_FROM - 1);
    assert!(
        early.error.is_some_and(|error| close(error, 30.0)),
        "looking 30 degrees away before the turn, got {:?}",
        early.error
    );
    assert!(close(early.speed, 100.0), "running");
    assert_eq!(early.keys, Keys::FORWARD, "with forward held");
    let on = at(FIRST_SHOT + 4);
    assert!(
        on.error.is_some_and(|error| close(error, 0.0)),
        "on the head by the second bullet"
    );
    assert!(close(on.speed, 0.0), "and standing");
    assert_eq!(at(DEATH).error, None, "no error once the player is dead");
}

#[test]
fn each_bullet_is_placed_against_the_first_of_its_spray() {
    let view = the_view();
    let [first, second, third] = view.shots.as_slice() else {
        panic!("three bullets, got {:?}", view.shots);
    };
    assert!(first.moving && !second.moving, "only the first on the run");
    assert!(
        close(first.accurate_speed, 215.0 * 0.34),
        "an AK is accurate under a third of 215"
    );
    assert!(second.hit && !first.hit && !third.hit, "the second landed");
    assert!(
        first.at_opponent && second.at_opponent && third.at_opponent,
        "all three meant for the opponent"
    );
    assert_eq!((third.spray, first.spray), (2, 0), "in one spray");
    assert!(
        close(third.right, 2.0) && close(third.up, -1.0),
        "the third left 2 degrees right and 1 down, got {} and {}",
        third.right,
        third.up
    );
    let answer = AimAnswer {
        tick: Tick(DEATH),
        hit: true,
    };
    assert_eq!(view.answers, [answer], "the one bullet that came back");
}

#[test]
fn a_player_who_did_not_fight_or_not_that_opponent_has_no_view() {
    let facts = facts();
    let bystander = AimAsk {
        player: PlayerSlot(1),
        ..asked_at(DEATH)
    };
    assert!(view_of(&facts, &bystander).is_none(), "never fought");
    let someone_else = AimAsk {
        opponent: Some(PlayerSlot(3)),
        ..asked_at(DEATH)
    };
    assert!(
        view_of(&facts, &someone_else).is_none(),
        "no fight with that opponent"
    );
    let winner = AimAsk {
        player: PlayerSlot(2),
        ..asked_at(FIRST_SHOT)
    };
    let won = view_of(&facts, &winner).map(|view| view.end);
    assert_eq!(
        won,
        Some(FightEnd::Won),
        "the same fight from the other side"
    );
}

#[test]
fn a_step_moves_whole_ticks_pauses_and_stays_inside_the_round() {
    let rounds = facts().rounds;
    let playing = Playback {
        round: 1,
        tick: 150.6,
        speed: Speed::Quarter,
        playing: true,
    };
    let stepped = |from, ticks| apply(from, PlaybackCommand::Step(ticks), &rounds);
    let on = stepped(playing, 1);
    assert_eq!((on.tick, on.playing), (151.0, false), "one tick on, paused");
    assert_eq!(stepped(on, -1).tick, 150.0, "and one back");
    assert_eq!(stepped(on, -1000).tick, 10.0, "never before the round");
    assert_eq!(stepped(on, 1000).tick, 200.0, "never past it");
    assert_eq!(on.speed, Speed::Quarter, "the speed is kept");
}

#[test]
fn a_skip_moves_whole_seconds_keeps_playing_and_stays_inside_the_round() {
    let rounds = facts().rounds;
    let playing = Playback {
        round: 1,
        tick: 100.5,
        speed: Speed::Normal,
        playing: true,
    };
    let skipped = |from, seconds| apply(from, PlaybackCommand::Skip(seconds), &rounds);
    let on = skipped(playing, 1);
    assert_eq!(
        (on.tick, on.playing),
        (164.5, true),
        "one second is 64 ticks on, still playing"
    );
    assert_eq!(skipped(on, -1).tick, 100.5, "and one back");
    assert_eq!(skipped(on, -60).tick, 10.0, "never before the round");
    assert_eq!(skipped(on, 60).tick, 200.0, "never past it");
    let paused = Playback {
        playing: false,
        ..playing
    };
    assert!(!skipped(paused, 1).playing, "a paused replay stays paused");
}

#[test]
fn faster_and_slower_move_one_speed_and_stop_at_the_ends() {
    let rounds = facts().rounds;
    let at = |speed| Playback {
        round: 1,
        tick: 100.0,
        speed,
        playing: true,
    };
    let faster = |speed| apply(at(speed), PlaybackCommand::Faster, &rounds).speed;
    let slower = |speed| apply(at(speed), PlaybackCommand::Slower, &rounds).speed;
    assert_eq!(faster(Speed::Normal), Speed::Double, "one speed up");
    assert_eq!(slower(Speed::Normal), Speed::Half, "one speed down");
    assert_eq!(
        (faster(Speed::Quadruple), slower(Speed::Quarter)),
        (Speed::Quadruple, Speed::Quarter),
        "the fastest and the slowest stay where they are"
    );
    let moved = apply(at(Speed::Half), PlaybackCommand::Faster, &rounds);
    assert_eq!(
        (moved.tick, moved.playing),
        (100.0, true),
        "a change of speed moves nothing else"
    );
}

/// A settings-style file kept in memory.
#[derive(Default)]
struct Kept(RefCell<Option<String>>);

impl SettingsDriver for Kept {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, text: &str) -> Result<(), DriverError> {
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }
}

fn finding(flag: Flag, event: u16) -> Finding {
    Finding {
        flag,
        player: PlayerSlot(0),
        round: 3,
        event,
        tick: Tick(500),
        severity: 4.0,
        evidence: vec![Evidence {
            what: EvidenceKind::ShotsFired,
            value: Measure::Count(4),
            limit: Some(Measure::Count(3)),
        }],
    }
}

fn judged(finding: &Finding) -> Judged<'_> {
    Judged {
        match_id: MatchId([7; 32]),
        player: SteamId(76_561_198_000_000_001),
        finding,
    }
}

#[test]
fn a_judgment_is_kept_per_finding_and_a_new_word_replaces_the_old() {
    let (whiff, other_whiff) = (finding(Flag::WhiffedDuel, 0), finding(Flag::WhiffedDuel, 1));
    let far = finding(Flag::CrosshairFar, 0);
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&whiff), Some(Verdict::Right));
    judgments.judge(&judged(&other_whiff), Some(Verdict::Wrong));
    judgments.judge(&judged(&far), Some(Verdict::Right));
    assert_eq!(
        judgments.verdict(&judged(&whiff)),
        Some(Verdict::Right),
        "the word on the first whiff"
    );
    assert_eq!(judgments.tally(Flag::WhiffedDuel), (1, 1), "one each way");
    judgments.judge(&judged(&whiff), Some(Verdict::Wrong));
    assert_eq!(judgments.tally(Flag::WhiffedDuel), (0, 2), "a changed mind");
    assert_eq!(judgments.judged.len(), 3, "replaces and does not add");
    judgments.judge(&judged(&far), None);
    assert_eq!(judgments.verdict(&judged(&far)), None, "taken back");
    let elsewhere = Judged {
        match_id: MatchId([8; 32]),
        ..judged(&whiff)
    };
    assert_eq!(
        judgments.verdict(&elsewhere),
        None,
        "another match's finding of the same key is another finding"
    );
}

#[test]
fn judgments_read_back_as_saved_with_the_evidence_they_were_made_on() {
    let whiff = finding(Flag::WhiffedDuel, 0);
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&whiff), Some(Verdict::Right));
    let kept = Kept::default();
    assert_eq!(
        read_judgments(&kept, &mut Vec::new()),
        Ok(Judgments::default()),
        "none before the first is kept"
    );
    save_judgments(&judgments, &kept, &mut Vec::new()).expect("memory keeps anything");
    let read = read_judgments(&kept, &mut Vec::new()).expect("what was saved reads");
    assert_eq!(read, judgments, "as saved");
    assert_eq!(read.judged[0].evidence, whiff.evidence, "evidence and all");
}

#[test]
fn a_judgments_file_that_cannot_be_read_is_never_taken_for_an_empty_one() {
    let kept = Kept(RefCell::new(Some("not judgments".to_owned())));
    let mut diagnostics = Vec::new();
    assert_eq!(
        read_judgments(&kept, &mut diagnostics),
        Err(Problem::SettingsNotKept),
        "so that the next save cannot write over what the user said"
    );
    assert_eq!(diagnostics.len(), 1, "what was wrong with it is noted");
}
