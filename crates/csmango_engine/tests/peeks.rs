//! Peeks read from movement: each kind, what is not a peek, both sides of
//! each threshold, and what came of a peek.

use csmango_engine::{
    Aim, DecodedDemo, DecodedEvents, DecodedPlayer, DemoHeader, Engagement, FightEnd, Fighter,
    GameBuild, MatchFacts, MatchModel, MetricKind, PeekKind, PeekLimits, PeekMeasure, PeekOutcome,
    PlayerPeeks, PlayerSlot, Presence, ProjectileSamples, RULES, RoundEventKind, RuleInput, Shot,
    Side, SteamId, ThresholdOf, Tick, TickSample, TickSamples, Tuning, UNTUNED, WeaponClass,
    match_joins, match_model, match_peeks, player_peeks, rule_limits, run_rules, threshold_rows,
};

mod common;

use common::{end, event, facts_of};

const LIMITS: PeekLimits = PeekLimits {
    wide_units: 80.0,
    back_seconds: 0.75,
};

/// The round is live from tick 110 to 900.
const LIVE: i32 = 110;
const LAST: i32 = 950;

/// Sideways speeds for the peeking player, one a tick from the first live
/// tick on, then standing still. They look along +y, so +x is their right.
struct Moves {
    steps: Vec<f32>,
    weapon: &'static str,
    walking_forward: bool,
}

fn still(ticks: usize) -> Vec<f32> {
    vec![0.0; ticks]
}

fn moving(ticks: usize, speed: f32) -> Vec<f32> {
    vec![speed; ticks]
}

fn moves(parts: &[Vec<f32>]) -> Moves {
    Moves {
        steps: parts.concat(),
        weapon: "AK-47",
        walking_forward: false,
    }
}

fn demo(moves: &Moves) -> DecodedDemo {
    DecodedDemo {
        header: DemoHeader {
            map: "de_mirage".to_owned(),
            game_build: GameBuild(14169),
        },
        players: (1..=2)
            .map(|steam_id| DecodedPlayer {
                steam_id: SteamId(steam_id),
                name: format!("player {steam_id}"),
            })
            .collect(),
        round_events: vec![
            event(100, 0, RoundEventKind::Start),
            event(LIVE, 0, RoundEventKind::FreezeEnd),
            event(900, 1, end(Side::Ct)),
            event(910, 1, RoundEventKind::OfficiallyEnded),
        ],
        kills: Vec::new(),
        samples: samples(moves),
        events: DecodedEvents::default(),
        projectiles: ProjectileSamples::default(),
    }
}

/// The peeker, slot 0, moves as told; their enemy stands far up the map.
fn samples(moves: &Moves) -> TickSamples {
    let mut samples = TickSamples::default();
    let gun = samples.name_index(moves.weapon);
    let rifle = samples.name_index("AK-47");
    let mut x = 0.0_f32;
    for tick in 1..=LAST {
        let step = usize::try_from(tick - LIVE)
            .ok()
            .and_then(|at| moves.steps.get(at).copied())
            .unwrap_or_default();
        let velocity = if moves.walking_forward {
            [0.0, step, 0.0]
        } else {
            x += step / 64.0;
            [step, 0.0, 0.0]
        };
        let peeker = TickSample {
            tick: Tick(tick),
            steam_id: 1,
            position: [x, 0.0, 0.0],
            yaw: 90.0,
            velocity,
            health: 100,
            alive: true,
            presence: Presence::T,
            weapon: gun,
            ..TickSample::default()
        };
        let enemy = TickSample {
            steam_id: 2,
            position: [0.0, 2000.0, 0.0],
            yaw: -90.0,
            velocity: [0.0; 3],
            presence: Presence::Ct,
            weapon: rifle,
            ..peeker
        };
        samples.push(&peeker);
        samples.push(&enemy);
    }
    samples
}

fn facts(moves: &Moves) -> MatchFacts {
    facts_of(demo(moves)).expect("the scripted demo stores")
}

fn peeks_with(moves: &Moves, limits: PeekLimits) -> Vec<PeekOutcome> {
    let facts = facts(moves);
    match_peeks(&facts, &match_joins(&facts), limits)
}

fn kinds_with(moves: &Moves, limits: PeekLimits) -> Vec<PeekKind> {
    let peeks = peeks_with(moves, limits);
    peeks.iter().map(|found| found.peek.kind).collect()
}

fn kinds(moves: &Moves) -> Vec<PeekKind> {
    kinds_with(moves, LIMITS)
}

/// Out at 200 for 12 ticks: 37.5 units.
fn out_a_little() -> Vec<f32> {
    moving(12, 200.0)
}

#[test]
fn one_players_peeks_are_the_ones_the_match_has_for_them() {
    let jiggle = moves(&[still(40), out_a_little(), moving(12, -200.0)]);
    let facts = facts(&jiggle);
    let model = match_joins(&facts);
    let everyone = match_peeks(&facts, &model, LIMITS);
    assert_eq!(everyone.len(), 1, "one peek: {everyone:?}");
    let of = |player| PlayerPeeks {
        player: PlayerSlot(player),
        limits: LIMITS,
    };
    assert_eq!(
        player_peeks(&facts, &model, of(0)),
        everyone,
        "the one who moved has the match's one peek"
    );
    assert_eq!(
        player_peeks(&facts, &model, of(1)),
        [],
        "the one who stood still has none"
    );
}

#[test]
fn out_and_straight_back_without_a_shot_is_a_jiggle() {
    let jiggle = moves(&[still(40), out_a_little(), moving(12, -200.0)]);
    let peeks = peeks_with(&jiggle, LIMITS);
    assert_eq!(peeks.len(), 1, "one peek: {peeks:?}");
    let peek = peeks[0].peek;
    assert_eq!(peek.kind, PeekKind::Jiggle, "out and straight back");
    assert!(
        (peek.units - 37.5).abs() < 4.0,
        "it went out about 37 units, got {}",
        peek.units
    );
    assert_eq!(peek.player, PlayerSlot(0), "the one who moved peeked");
    assert!(
        peek.start < peek.out && peek.out < peek.end,
        "it starts, goes out and ends in that order: {peek:?}"
    );
    assert!(!peeks[0].shot_at, "nobody fired at it");
    assert_eq!(peeks[0].fight, None, "so it began no fight");
    assert_eq!(peeks[0].stopped, None, "no bullet, so nothing to say");
}

#[test]
fn a_jiggle_shaken_again_at_once_is_one_jiggle_peek_with_two_shakes() {
    let shake = [out_a_little(), moving(12, -200.0), still(4)];
    let twice = moves(&[vec![still(40)], shake.to_vec(), shake.to_vec()].concat());
    let peeks = peeks_with(&twice, LIMITS);
    assert_eq!(peeks.len(), 1, "one jiggle peek: {peeks:?}");
    assert_eq!(peeks[0].peek.kind, PeekKind::Jiggle, "it is a jiggle");
    assert_eq!(peeks[0].peek.shakes, 2, "shaken twice");
}

#[test]
fn out_a_little_and_staying_out_is_a_tight_swing() {
    let tight = moves(&[still(40), out_a_little()]);
    assert_eq!(
        kinds(&tight),
        [PeekKind::TightSwing],
        "a little way out, held"
    );
}

#[test]
fn out_far_and_staying_out_is_a_wide_swing() {
    // Out at 220 for 30 ticks: 103 units.
    let wide = moves(&[still(40), moving(30, 220.0)]);
    assert_eq!(kinds(&wide), [PeekKind::WideSwing], "far out, held");
}

#[test]
fn far_out_and_straight_back_is_a_wide_swing_and_coming_back_no_new_peek() {
    let given_up = moves(&[still(40), moving(30, 220.0), moving(30, -220.0)]);
    assert_eq!(
        kinds(&given_up),
        [PeekKind::WideSwing],
        "one wide swing, and coming back is not a second peek"
    );
}

#[test]
fn how_far_makes_a_swing_wide_is_its_threshold() {
    let swing = moves(&[still(40), moving(30, 220.0)]);
    let wider_limit = PeekLimits {
        wide_units: 120.0,
        ..LIMITS
    };
    assert_eq!(
        kinds_with(&swing, wider_limit),
        [PeekKind::TightSwing],
        "103 units is under a 120 unit limit"
    );
    assert_eq!(
        kinds_with(&swing, LIMITS),
        [PeekKind::WideSwing],
        "and over an 80 unit one"
    );
}

#[test]
fn how_soon_back_in_makes_a_jiggle_is_its_threshold() {
    // Out, a second out there, then back.
    let slow = moves(&[still(40), out_a_little(), still(64), moving(12, -200.0)]);
    assert_eq!(
        kinds_with(&slow, LIMITS),
        [PeekKind::TightSwing],
        "back after a second is later than three quarters of one"
    );
    let patient = PeekLimits {
        back_seconds: 1.5,
        ..LIMITS
    };
    assert_eq!(
        kinds_with(&slow, patient),
        [PeekKind::Jiggle],
        "and sooner than a second and a half"
    );
}

#[test]
fn walking_running_on_from_moving_or_holding_no_gun_is_no_peek() {
    let cases = [
        (
            "a shift-walk sideways",
            moves(&[still(40), moving(30, 125.0)]),
        ),
        ("a step too small", moves(&[still(40), moving(3, 200.0)])),
        ("running across", moves(&[still(40), moving(120, 220.0)])),
        (
            "strafing off without stopping first",
            moves(&[moving(60, 220.0)]),
        ),
        (
            "running forward",
            Moves {
                walking_forward: true,
                ..moves(&[still(40), moving(30, 220.0)])
            },
        ),
        (
            "with a knife out",
            Moves {
                weapon: "knife_t",
                ..moves(&[still(40), out_a_little(), moving(12, -200.0)])
            },
        ),
    ];
    for (what, moves) in cases {
        assert_eq!(kinds(&moves), [], "{what} is no peek");
    }
}

fn shot(shooter: u8, tick: i32, speed: f32) -> Shot {
    Shot {
        round: 1,
        order: 0,
        tick: Tick(tick),
        shooter: PlayerSlot(shooter),
        class: WeaponClass::Rifle,
        eye: Default::default(),
        aim: Aim::default(),
        speed,
        top_speed: 215.0,
        airborne: false,
        spray: 0,
        target: Some(PlayerSlot(1 - shooter)),
        off: Some(1.0),
        hit: None,
    }
}

fn fighter(player: u8, first_shot: i32) -> Fighter {
    Fighter {
        player: PlayerSlot(player),
        seen: None,
        crosshair_off: None,
        first_shot: Some(Tick(first_shot)),
        shots: 1,
        hits: 1,
        damage: 100,
    }
}

#[test]
fn a_swing_that_draws_fire_and_wins_its_fight_standing_still_says_so() {
    let swing = moves(&[still(40), moving(30, 220.0)]);
    let facts = facts(&swing);
    let mut model = match_joins(&facts);
    let stopped_at = LIVE + 40 + 30 + 4;
    model.shots = vec![shot(1, stopped_at, 0.0), shot(0, stopped_at + 2, 10.0)];
    model.engagements = vec![Engagement {
        round: 1,
        order: 0,
        first: Tick(stopped_at),
        last: Tick(stopped_at + 2),
        fighters: [fighter(0, stopped_at + 2), fighter(1, stopped_at)],
        died: Some(1),
    }];
    let peeks = match_peeks(&facts, &model, LIMITS);
    assert_eq!(peeks.len(), 1, "{peeks:?}");
    assert!(peeks[0].shot_at, "the enemy fired at the swing");
    assert_eq!(
        peeks[0].fight.map(|fight| fight.end),
        Some(FightEnd::Won),
        "and won the fight"
    );
    assert_eq!(
        peeks[0].stopped,
        Some(true),
        "the first bullet left standing still"
    );
}

#[test]
fn the_peek_rule_counts_each_kind_for_the_player_and_flags_nothing() {
    let jiggle = [out_a_little(), moving(12, -200.0), still(40)];
    let three = moves(
        &[
            vec![still(40)],
            jiggle.to_vec(),
            vec![out_a_little(), still(60), moving(12, -200.0), still(40)],
            vec![moving(30, 220.0)],
        ]
        .concat(),
    );
    assert_eq!(
        kinds(&three),
        [PeekKind::Jiggle, PeekKind::TightSwing, PeekKind::WideSwing],
        "{:#?}",
        peeks_with(&three, LIMITS)
    );
    let run = run_rules(RULES, &facts(&three), &UNTUNED);
    assert_eq!(run.findings, [], "a peek is no mistake on its own");
    let times = |kind| {
        let shot_at = MetricKind::Peek(kind, PeekMeasure::ShotAt);
        let metric = run.metrics.iter().find(|metric| metric.kind == shot_at);
        metric.map(|metric| (metric.player, metric.whole))
    };
    for kind in [PeekKind::Jiggle, PeekKind::TightSwing, PeekKind::WideSwing] {
        assert_eq!(times(kind), Some((PlayerSlot(0), 1)), "one {kind:?}");
    }
}

#[test]
fn the_peek_rule_measures_a_swing_and_only_the_kinds_it_declares() {
    let facts = facts(&moves(&[still(40), moving(30, 220.0)]));
    let model = match_model(&facts, LIMITS);
    let input = RuleInput {
        facts: &facts,
        model: &model,
    };
    let rule = RULES
        .iter()
        .find(|rule| rule.spec().key == "peeks")
        .expect("the peek rule is in the list");
    let metrics = rule.measure(&input, &rule_limits(*rule, &UNTUNED));
    assert!(!metrics.is_empty(), "a wide swing is measured");
    assert!(
        metrics
            .iter()
            .all(|metric| rule.spec().metrics.contains(&metric.kind)),
        "the peek rule measures only what it declares: {metrics:?}"
    );
}

#[test]
fn the_model_holds_every_peek_its_limits_find_and_the_joins_alone_hold_none() {
    let facts = facts(&moves(&[still(40), moving(30, 220.0)]));
    let joins = match_joins(&facts);
    assert_eq!(joins.peeks, [], "the joins alone are asked for no peek");
    let model = match_model(&facts, LIMITS);
    assert_eq!(
        model.peeks,
        match_peeks(&facts, &joins, LIMITS),
        "the model holds the match's peeks"
    );
    assert_eq!(
        MatchModel {
            peeks: Vec::new(),
            ..model
        },
        joins,
        "and nothing else of it is another"
    );
}

/// The wide swing limit moved to 120 units.
fn a_wider_limit() -> Tuning {
    let rows = threshold_rows(RULES, &UNTUNED);
    let wide = rows.iter().find(|row| row.spec.key == "wide_swing_units");
    let wide = wide.expect("the peek rule declares how far is wide");
    let mut tuning = Tuning::default();
    let threshold = ThresholdOf {
        rule: wide.rule,
        spec: wide.spec,
    };
    tuning.set(threshold, 120.0);
    tuning
}

#[test]
fn the_rules_are_handed_the_peeks_the_tuned_limits_find() {
    // 103 units out: wide at the 80 unit default, tight at 120.
    let facts = facts(&moves(&[still(40), moving(30, 220.0)]));
    let swings = |tuning: &Tuning, kind: PeekKind| {
        let shot_at = MetricKind::Peek(kind, PeekMeasure::ShotAt);
        let run = run_rules(RULES, &facts, tuning);
        let measured = run
            .metrics
            .into_iter()
            .find(|metric| metric.kind == shot_at);
        measured.map(|metric| metric.whole)
    };
    assert_eq!(swings(&UNTUNED, PeekKind::WideSwing), Some(1), "wide at 80");
    assert_eq!(swings(&UNTUNED, PeekKind::TightSwing), None);
    let wider = a_wider_limit();
    assert_eq!(
        swings(&wider, PeekKind::TightSwing),
        Some(1),
        "tight at 120"
    );
    assert_eq!(swings(&wider, PeekKind::WideSwing), None);
}
