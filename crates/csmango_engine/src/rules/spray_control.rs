use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, count_evidence, degrees_measure, evidence,
    evidence_against, player_evidence,
};
use crate::metric::{Metric, MetricKind, metric_per_player};
use crate::rule::{FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit};
use crate::shots::Shot;
use crate::table::TableSpec;

pub(crate) struct SprayControl;

static READS: [&TableSpec; 5] = [&SHOTS, &DAMAGES, &TICKS, &PLAYERS, &ROUNDS];

const OPENING_BULLETS: usize = 3;

static THRESHOLDS: [ThresholdSpec; 3] = [
    ThresholdSpec {
        key: "spray_bullets",
        default: 5.0,
        min: 4.0,
        max: 12.0,
        unit: Unit::Count,
        fewer_flags: FewerFlags::Higher,
    },
    // A body is 32 units wide: 1.5 degrees to each side of its middle at
    // the 600 units of a usual rifle fight.
    ThresholdSpec {
        key: "on_target_degrees",
        default: 1.5,
        min: 0.5,
        max: 3.0,
        unit: Unit::Degrees,
        fewer_flags: FewerFlags::Lower,
    },
    // Twice as far off as on target: the bullets pass a body's width
    // beside the enemy.
    ThresholdSpec {
        key: "drift_degrees",
        default: 3.0,
        min: 1.5,
        max: 8.0,
        unit: Unit::Degrees,
        fewer_flags: FewerFlags::Higher,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "spray_control",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(Flag::SprayDrift, FlagTopic::Aim, 2.0).in_a_fight()],
    thresholds: &THRESHOLDS,
    metrics: &[MetricKind::FirstBulletHits, MetricKind::SprayHits],
};

impl Rule for SprayControl {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[long, on_target, drift] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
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
    let hits = spray.iter().filter(|shot| shot.hit.is_some()).count();
    Some(Finding {
        flag: Flag::SprayDrift,
        player: first.shooter,
        round: first.round,
        event: first.order,
        tick: first.tick,
        severity: 0.0,
        evidence: vec![
            player_evidence(EvidenceKind::Target, began_on.target?),
            count_evidence(EvidenceKind::SprayBullets, spray.len()),
            count_evidence(EvidenceKind::ShotsHit, hits),
            evidence(
                EvidenceKind::OffAtStart,
                degrees_measure(began_on.off.unwrap_or(0.0)),
            ),
            evidence_against(
                EvidenceKind::OffAtEnd,
                degrees_measure(end),
                degrees_measure(limits.drift),
            ),
        ],
    })
}
