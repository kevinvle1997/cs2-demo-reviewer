use crate::constants::TICKS_PER_SECOND;
use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{KILLS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, Measure, evidence, evidence_against, seconds_measure,
};
use crate::model::LostDuel;
use crate::rule::{Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding};
use crate::table::TableSpec;

/// C9: a fight in which the player shot at their killer, landed nothing
/// and died. It is what a clip is recorded for.
pub(crate) struct WhiffedDuel;

static READS: [&TableSpec; 4] = [&SHOTS, &DAMAGES, &KILLS, &TICKS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // One or two bullets that miss are a peek that went wrong. From the
    // third on the player had the time to land one.
    ThresholdSpec {
        key: "whiff_shots",
        default: 3.0,
        min: 1.0,
        max: 10.0,
        unit: Unit::Count,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "whiffed_duel",
    version: 1,
    reads: &READS,
    flags: &[Flag::WhiffedDuel],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for WhiffedDuel {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[enough] = limits else {
            return Vec::new();
        };
        let lost = input.model.lost_duels();
        lost.filter_map(|duel| whiffed(&duel, enough)).collect()
    }
}

fn whiffed(duel: &LostDuel<'_>, enough: f32) -> Option<Finding> {
    let loser = duel.loser;
    let shot_enough = f32::from(loser.shots) >= enough;
    if !shot_enough || loser.hits > 0 || duel.death.after_the_end {
        return None;
    }
    let lasted = duel.death.tick.0 - loser.first_shot?.0;
    Some(death_finding(
        Flag::WhiffedDuel,
        duel.death,
        vec![
            evidence(EvidenceKind::Killer, Measure::Player(duel.winner.player)),
            evidence_against(
                EvidenceKind::ShotsFired,
                Measure::Count(u32::from(loser.shots)),
                Measure::Count(enough.round() as u32),
            ),
            evidence(EvidenceKind::ShotsHit, Measure::Count(0)),
            evidence(
                EvidenceKind::DuelLength,
                seconds_measure((f64::from(lasted) / TICKS_PER_SECOND) as f32),
            ),
        ],
    ))
}
