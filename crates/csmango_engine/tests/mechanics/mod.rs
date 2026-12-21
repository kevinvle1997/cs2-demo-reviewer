//! The mechanics rules against fights written out by hand: slot 0 shoots
//! at slot 2 and loses to them at the tick of the death the other
//! scenarios use.

use csmango_engine::{
    Aim, Death, Engagement, Fighter, Flag, Hit, MatchModel, Metric, MetricKind, PlayerSlot,
    RuleInput, Shot, Tick, WeaponClass, match_model,
};

use super::common::{facts_of, two_round_demo};
use super::{Scenario, death, rule_named, scenario, spot};

/// A rifle bullet slot 0 fired at slot 2 standing still, the `order`th of
/// a spray, which passed close and did not land.
fn bullet(order: u8) -> Shot {
    Shot {
        round: 1,
        order: u16::from(order),
        tick: Tick(100 + i32::from(order) * 4),
        shooter: PlayerSlot(0),
        class: WeaponClass::Rifle,
        eye: spot(0.0),
        aim: Aim::default(),
        speed: 0.0,
        top_speed: 215.0,
        airborne: false,
        spray: order,
        target: Some(PlayerSlot(2)),
        off: Some(0.5),
        hit: None,
    }
}

fn at_speed(order: u8, speed: f32) -> Shot {
    Shot {
        speed,
        ..bullet(order)
    }
}

fn landed(order: u8) -> Shot {
    Shot {
        hit: Some(Hit {
            victim: PlayerSlot(2),
            head: false,
            damage: 27,
        }),
        ..bullet(order)
    }
}

fn fighter(player: u8) -> Fighter {
    Fighter {
        player: PlayerSlot(player),
        seen: None,
        crosshair_off: Some(5.0),
        first_shot: Some(Tick(100)),
        shots: 0,
        hits: 0,
        damage: 0,
    }
}

/// A fight slot 0 lost to slot 2, in which slot 0 was this fighter.
fn lost(loser: Fighter) -> Engagement {
    Engagement {
        round: 1,
        order: 0,
        first: Tick(100),
        last: Tick(120),
        fighters: [loser, fighter(2)],
        died: Some(0),
    }
}

fn too_late() -> Death {
    Death {
        after_the_end: true,
        ..death()
    }
}

fn counter_strafe_scenarios() -> Vec<Scenario> {
    let moving = |what| {
        scenario("counter_strafe", what)
            .deaths(vec![death()])
            .fight(lost(fighter(0)))
    };
    let smg = Shot {
        class: WeaponClass::Smg,
        ..at_speed(0, 200.0)
    };
    let in_the_air = Shot {
        airborne: true,
        ..bullet(0)
    };
    vec![
        moving("a bullet at the accurate speed itself")
            .shots(vec![at_speed(0, 215.0 * 0.34)])
            .under("accurate_speed_share"),
        moving("a bullet a unit a second faster")
            .shots(vec![at_speed(0, 215.0 * 0.34 + 1.0)])
            .flagged(Flag::ShotWhileMoving)
            .over("accurate_speed_share"),
        moving("one bullet of three on the move")
            .shots(vec![at_speed(0, 200.0), bullet(1), bullet(2)])
            .under("moving_share"),
        moving("one bullet of two on the move")
            .shots(vec![at_speed(0, 200.0), bullet(1)])
            .flagged(Flag::ShotWhileMoving)
            .over("moving_share"),
        moving("a bullet fired in the air")
            .shots(vec![in_the_air])
            .flagged(Flag::ShotWhileMoving),
        moving("a submachine gun is made to be fired on the move").shots(vec![smg]),
        moving("a fight after the round is decided")
            .deaths(vec![too_late()])
            .shots(vec![at_speed(0, 200.0)]),
    ]
}

/// A spray of `bullets` whose first three pass `opening` degrees from the
/// enemy and whose later ones pass `later` degrees from them.
fn spray(bullets: u8, opening: f32, later: f32) -> Vec<Shot> {
    let off = |order| if order < 3 { opening } else { later };
    let shot = |order| Shot {
        off: Some(off(order)),
        ..bullet(order)
    };
    (0..bullets).map(shot).collect()
}

fn spray_control_scenarios() -> Vec<Scenario> {
    let drift = |what| scenario("spray_control", what);
    let mut one_landed = spray(6, 0.5, 6.0);
    one_landed[4] = landed(4);
    vec![
        drift("five bullets, the last two wide")
            .shots(spray(5, 0.5, 6.0))
            .flagged(Flag::SprayDrift)
            .over("spray_bullets"),
        drift("four bullets, the last one wide")
            .shots(spray(4, 0.5, 6.0))
            .under("spray_bullets"),
        drift("the opening at the on-target angle itself")
            .shots(spray(6, 1.5, 6.0))
            .flagged(Flag::SprayDrift)
            .under("on_target_degrees"),
        drift("the opening a little past it, so never on the enemy")
            .shots(spray(6, 1.6, 6.0))
            .over("on_target_degrees"),
        drift("the later bullets at the drift angle itself")
            .shots(spray(6, 0.5, 3.0))
            .under("drift_degrees"),
        drift("the later bullets a little past it")
            .shots(spray(6, 0.5, 3.1))
            .flagged(Flag::SprayDrift)
            .over("drift_degrees"),
        drift("a later bullet landed, so the spray was not lost").shots(one_landed),
    ]
}

fn crosshair_far_scenarios() -> Vec<Scenario> {
    let far = |what, off| {
        let loser = Fighter {
            crosshair_off: off,
            ..fighter(0)
        };
        scenario("crosshair_far", what)
            .deaths(vec![death()])
            .fight(lost(loser))
    };
    vec![
        far("the crosshair at the far angle itself", Some(45.0))
            .flagged(Flag::CrosshairFar)
            .over("far_degrees"),
        far("the crosshair a little nearer", Some(44.9)).under("far_degrees"),
        far("one of the two was not alive to measure", None),
        far("a fight after the round is decided", Some(90.0)).deaths(vec![too_late()]),
    ]
}

fn whiffed_duel_scenarios() -> Vec<Scenario> {
    let whiff = |what, shots, hits| {
        let loser = Fighter {
            shots,
            hits,
            ..fighter(0)
        };
        scenario("whiffed_duel", what)
            .deaths(vec![death()])
            .fight(lost(loser))
    };
    vec![
        whiff("three bullets at the killer, none landed", 3, 0)
            .flagged(Flag::WhiffedDuel)
            .over("whiff_shots"),
        whiff("two bullets, none landed", 2, 0).under("whiff_shots"),
        whiff("five bullets, one landed", 5, 1),
        whiff("a fight after the round is decided", 5, 0).deaths(vec![too_late()]),
    ]
}

pub(crate) fn scenarios() -> Vec<Scenario> {
    let mut all = counter_strafe_scenarios();
    all.extend(spray_control_scenarios());
    all.extend(crosshair_far_scenarios());
    all.extend(whiffed_duel_scenarios());
    all
}

/// What a rule measures over these shots, at its default thresholds.
fn measured(rule: &str, shots: Vec<Shot>) -> Vec<Metric> {
    let (facts, _) = facts_of(two_round_demo());
    let facts = facts.expect("the two-round demo passes the gate");
    let model = MatchModel {
        shots,
        ..match_model(&facts)
    };
    let input = RuleInput {
        facts: &facts,
        model: &model,
    };
    let rule = rule_named(rule);
    let limits: Vec<f32> = rule
        .spec()
        .thresholds
        .iter()
        .map(|spec| spec.default)
        .collect();
    rule.measure(&input, &limits)
}

#[test]
fn bullets_fired_standing_still_are_counted_of_all_a_players_bullets() {
    let shots = vec![at_speed(0, 200.0), bullet(1), bullet(2), bullet(3)];
    let metrics = measured("counter_strafe", shots);
    let expected = Metric {
        kind: MetricKind::AccurateSpeedShots,
        player: PlayerSlot(0),
        part: 3,
        whole: 4,
    };
    assert_eq!(metrics, [expected], "three of four bullets were accurate");
    assert_eq!(expected.share(), Some(0.75), "which is three quarters");
}

#[test]
fn first_bullets_and_spray_bullets_that_landed_are_counted_apart() {
    let nobody_near = Shot {
        target: None,
        off: None,
        ..bullet(3)
    };
    let shots = vec![landed(0), bullet(1), landed(2), nobody_near];
    let metrics = measured("spray_control", shots);
    let of = |kind, part, whole| Metric {
        kind,
        player: PlayerSlot(0),
        part,
        whole,
    };
    let expected = [
        of(MetricKind::FirstBulletHits, 1, 1),
        of(MetricKind::SprayHits, 1, 2),
    ];
    assert_eq!(
        metrics, expected,
        "a bullet meant for nobody counts for neither"
    );
}

#[test]
fn every_rule_measures_only_the_metrics_it_declares_and_each_kind_has_one_rule() {
    let shots = vec![landed(0), bullet(1)];
    for kind in <MetricKind as strum::IntoEnumIterator>::iter() {
        let declaring = super::RULES
            .iter()
            .filter(|rule| rule.spec().metrics.contains(&kind));
        assert_eq!(declaring.count(), 1, "{kind:?} belongs to one rule");
    }
    for rule in super::RULES {
        let metrics = measured(rule.spec().key, shots.clone());
        assert!(
            metrics
                .iter()
                .all(|metric| rule.spec().metrics.contains(&metric.kind)),
            "{} measures what it declares",
            rule.spec().key
        );
    }
}
