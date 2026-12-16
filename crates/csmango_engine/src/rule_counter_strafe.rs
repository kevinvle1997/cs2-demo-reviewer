use crate::event_facts::SHOTS;
use crate::facts::{KILLS, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, units_measure};
use crate::metric::{Metric, MetricKind, metric_per_player};
use crate::model::{LostDuel, MatchModel};
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::shots::Shot;
use crate::table::TableSpec;
use crate::weapons::WeaponClass;

/// C1 and C5: how many of a player's bullets were fired slowly enough to
/// be accurate, and the lost fights in which too many were not.
pub(crate) struct CounterStrafe;

static READS: [&TableSpec; 3] = [&SHOTS, &TICKS, &KILLS];

static THRESHOLDS: [ThresholdSpec; 2] = [
    // The game adds no movement inaccuracy under 34% of the fastest a gun
    // lets its holder run, and adds more the faster they go above it.
    ThresholdSpec {
        key: "accurate_speed_share",
        default: 0.34,
        min: 0.2,
        max: 0.6,
        unit: Unit::Share,
    },
    // Half the bullets of a lost fight fired on the move is a habit of
    // that fight, where one late bullet while backing off is not.
    ThresholdSpec {
        key: "moving_share",
        default: 0.5,
        min: 0.25,
        max: 1.0,
        unit: Unit::Share,
    },
];

impl Rule for CounterStrafe {
    fn key(&self) -> &'static str {
        "counter_strafe"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::ShotWhileMoving]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[accurate, share] = limits else {
            return Vec::new();
        };
        let lost = input.model.lost_duels();
        lost.filter_map(|duel| moving_in(input.model, &duel, (accurate, share)))
            .collect()
    }

    fn metrics(&self) -> &'static [MetricKind] {
        &[MetricKind::AccurateSpeedShots]
    }

    fn measure(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Metric> {
        let Some(accurate) = limits.first() else {
            return Vec::new();
        };
        let shots = input.model.shots.iter();
        metric_per_player(
            MetricKind::AccurateSpeedShots,
            shots.map(|shot| (shot.shooter, !shot.moving(*accurate))),
        )
    }
}

/// Submachine guns and shotguns are made to be fired on the move, so a
/// bullet from one is no mistake for moving.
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
    let count = |what, number: usize| Evidence {
        what,
        value: Measure::Count(u32::try_from(number).unwrap_or(u32::MAX)),
        limit: None,
    };
    Some(Finding {
        flag: Flag::ShotWhileMoving,
        player: duel.loser.player,
        round: duel.death.round,
        event: duel.death.order,
        tick: duel.death.tick,
        severity: 0.0,
        evidence: vec![
            Evidence {
                what: EvidenceKind::Killer,
                value: Measure::Player(duel.winner.player),
                limit: None,
            },
            count(EvidenceKind::ShotsFired, bullets.len()),
            count(EvidenceKind::MovingShots, moving.len()),
            Evidence {
                what: EvidenceKind::FastestShot,
                value: units_measure(fastest.speed),
                limit: Some(units_measure(fastest.accurate_speed(accurate))),
            },
        ],
    })
}
