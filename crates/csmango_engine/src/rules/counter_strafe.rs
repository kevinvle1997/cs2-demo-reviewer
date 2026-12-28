use crate::constants::ACCURATE_SPEED_SHARE;
use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, count_evidence, evidence_against, player_evidence,
    units_measure,
};
use crate::metric::{Metric, MetricKind, metric_per_player};
use crate::model::{LostDuel, MatchModel};
use crate::rule::{
    FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding,
};
use crate::shots::Shot;
use crate::table::TableSpec;
use crate::weapons::WeaponClass;

pub(crate) struct CounterStrafe;

static READS: [&TableSpec; 6] = [&SHOTS, &TICKS, &KILLS, &DAMAGES, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 2] = [
    // The game adds no movement inaccuracy under 34% of the fastest a gun
    // lets its holder run, and adds more the faster they go above it.
    ThresholdSpec {
        key: "accurate_speed_share",
        default: ACCURATE_SPEED_SHARE,
        min: 0.2,
        max: 0.6,
        unit: Unit::Share,
        fewer_flags: FewerFlags::Higher,
    },
    // Half the bullets of a lost fight fired on the move is a habit of
    // that fight, where one late bullet while backing off is not.
    ThresholdSpec {
        key: "moving_share",
        default: 0.5,
        min: 0.25,
        max: 1.0,
        unit: Unit::Share,
        fewer_flags: FewerFlags::Higher,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "counter_strafe",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(Flag::ShotWhileMoving, FlagTopic::Aim, 3.0).in_a_fight()],
    thresholds: &THRESHOLDS,
    metrics: &[MetricKind::AccurateSpeedShots],
};

impl Rule for CounterStrafe {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[accurate, share] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let lost = input.model.lost_duels();
        lost.filter_map(|duel| moving_in(input.model, &duel, (accurate, share)))
            .collect()
    }

    fn measure(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Metric> {
        let &[accurate, _] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let shots = input.model.shots.iter();
        metric_per_player(
            MetricKind::AccurateSpeedShots,
            shots.map(|shot| (shot.shooter, !shot.moving(accurate))),
        )
    }
}

fn should_stand_still(shot: &Shot) -> bool {
    match shot.class {
        WeaponClass::Pistol
        | WeaponClass::Rifle
        | WeaponClass::Sniper
        | WeaponClass::MachineGun => true,
        WeaponClass::Smg | WeaponClass::Shotgun => false,
    }
}

fn moving_in(model: &MatchModel, duel: &LostDuel<'_>, limits: (f32, f32)) -> Option<Finding> {
    let (accurate, share) = limits;
    let bullets: Vec<&Shot> = model
        .bullets_at(duel.engagement, duel.loser.player)
        .filter(|shot| should_stand_still(shot))
        .collect();
    let moving: Vec<&&Shot> = bullets
        .iter()
        .filter(|shot| shot.moving(accurate))
        .collect();
    let fastest = moving
        .iter()
        .max_by(|one, other| one.speed.total_cmp(&other.speed))?;
    let enough = moving.len() as f32 >= share * bullets.len() as f32;
    if !enough || duel.death.after_the_end {
        return None;
    }
    Some(death_finding(
        Flag::ShotWhileMoving,
        duel.death,
        vec![
            player_evidence(EvidenceKind::Killer, duel.winner.player),
            count_evidence(EvidenceKind::ShotsFired, bullets.len()),
            count_evidence(EvidenceKind::MovingShots, moving.len()),
            evidence_against(
                EvidenceKind::FastestShot,
                units_measure(fastest.speed),
                units_measure(fastest.accurate_speed(accurate)),
            ),
        ],
    ))
}
