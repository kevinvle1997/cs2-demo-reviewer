use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::TICKS;
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, degrees_measure};
use crate::metric::{Metric, MetricKind, metric_per_player};
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::shots::Shot;
use crate::table::TableSpec;

/// C2 and C6: how often a player's first bullets and their later spray
/// bullets land, and the sprays that began on an enemy and left them.
pub(crate) struct SprayControl;

static READS: [&TableSpec; 3] = [&SHOTS, &DAMAGES, &TICKS];

/// The bullets of a spray that show whether it began on its target.
const OPENING_BULLETS: usize = 3;

static THRESHOLDS: [ThresholdSpec; 3] = [
    // The first three bullets of a rifle go nearly where the crosshair is.
    // A spray needs a couple more for the recoil to have been there to
    // control.
    ThresholdSpec {
        key: "spray_bullets",
        default: 5.0,
        min: 4.0,
        max: 12.0,
        unit: Unit::Count,
    },
    // A body is 32 units wide: 1.5 degrees to each side of its middle at
    // the 600 units of a usual rifle fight.
    ThresholdSpec {
        key: "on_target_degrees",
        default: 1.5,
        min: 0.5,
        max: 3.0,
        unit: Unit::Degrees,
    },
    // Twice as far off as on target: the bullets pass a body's width
    // beside the enemy.
    ThresholdSpec {
        key: "drift_degrees",
        default: 3.0,
        min: 1.5,
        max: 8.0,
        unit: Unit::Degrees,
    },
];

impl Rule for SprayControl {
    fn key(&self) -> &'static str {
        "spray_control"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::SprayDrift]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[long, on_target, drift] = limits else {
            return Vec::new();
        };
        let limits = Limits {
            long,
            on_target,
            drift,
        };
        let sprays = sprays(&input.model.shots);
        sprays
            .iter()
            .filter_map(|spray| drifted(spray, &limits))
            .collect()
    }

    fn metrics(&self) -> &'static [MetricKind] {
        &[MetricKind::FirstBulletHits, MetricKind::SprayHits]
    }

    fn measure(&self, input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Metric> {
        let meant = || {
            input
                .model
                .shots
                .iter()
                .filter(|shot| shot.target.is_some())
        };
        let landed = |shot: &Shot| (shot.shooter, shot.hit.is_some());
        let mut metrics = metric_per_player(
            MetricKind::FirstBulletHits,
            meant().filter(|shot| shot.spray == 0).map(landed),
        );
        metrics.extend(metric_per_player(
            MetricKind::SprayHits,
            meant().filter(|shot| shot.spray > 0).map(landed),
        ));
        metrics
    }
}

struct Limits {
    long: f32,
    on_target: f32,
    drift: f32,
}

/// Every spray of the match: the bullets one player fired without a
/// pause, in the order fired. Shots come by round, then by tick.
fn sprays(shots: &[Shot]) -> Vec<Vec<&Shot>> {
    let mut sprays: Vec<Vec<&Shot>> = Vec::new();
    for shot in shots {
        let carries_on = |spray: &&mut Vec<&Shot>| {
            spray.last().is_some_and(|last| {
                last.round == shot.round
                    && last.shooter == shot.shooter
                    && last.spray.checked_add(1) == Some(shot.spray)
            })
        };
        match sprays.iter_mut().rev().find(carries_on) {
            Some(spray) => spray.push(shot),
            None => sprays.push(vec![shot]),
        }
    }
    sprays
}

/// A long spray whose opening was on an enemy and whose later bullets,
/// none of which landed, passed wide of whom they were meant for.
fn drifted(spray: &[&Shot], limits: &Limits) -> Option<Finding> {
    let first = spray.first()?;
    let (opening, later) = spray.split_at_checked(OPENING_BULLETS)?;
    let on =
        |shot: &&&Shot| shot.hit.is_some() || shot.off.is_some_and(|off| off <= limits.on_target);
    let began_on = opening.iter().find(on)?;
    let long_enough = spray.len() as f32 >= limits.long;
    let mut wide: Vec<f32> = later.iter().filter_map(|shot| shot.off).collect();
    wide.sort_by(f32::total_cmp);
    let end = *wide.get(wide.len() / 2)?;
    let mostly_meant = wide.len() * 2 >= later.len();
    let none_landed = later.iter().all(|shot| shot.hit.is_none());
    if !(long_enough && mostly_meant && none_landed && end > limits.drift) {
        return None;
    }
    let count = |what, number: usize| Evidence {
        what,
        value: Measure::Count(u32::try_from(number).unwrap_or(u32::MAX)),
        limit: None,
    };
    let hits = spray.iter().filter(|shot| shot.hit.is_some()).count();
    Some(Finding {
        flag: Flag::SprayDrift,
        player: first.shooter,
        round: first.round,
        event: first.order,
        tick: first.tick,
        severity: 0.0,
        evidence: vec![
            Evidence {
                what: EvidenceKind::Target,
                value: Measure::Player(began_on.target?),
                limit: None,
            },
            count(EvidenceKind::SprayBullets, spray.len()),
            count(EvidenceKind::ShotsHit, hits),
            Evidence {
                what: EvidenceKind::OffAtStart,
                value: degrees_measure(began_on.off.unwrap_or(0.0)),
                limit: None,
            },
            Evidence {
                what: EvidenceKind::OffAtEnd,
                value: degrees_measure(end),
                limit: Some(degrees_measure(limits.drift)),
            },
        ],
    })
}
