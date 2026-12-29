use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, degrees_measure, evidence_against, player_evidence,
};
use crate::model::LostDuel;
use crate::rule::{
    FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding,
};
use crate::table::TableSpec;

pub(crate) struct CrosshairFar;

static READS: [&TableSpec; 6] = [&SHOTS, &TICKS, &KILLS, &DAMAGES, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // In a professional match three quarters of the players who lost a
    // fight had their crosshair within 26 degrees of the enemy half a
    // second before it, and one in ten was 76 degrees off. Past 45 the
    // player was looking somewhere else.
    ThresholdSpec {
        key: "far_degrees",
        default: 45.0,
        min: 15.0,
        max: 120.0,
        unit: Unit::Degrees,
        fewer_flags: FewerFlags::Higher,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "crosshair_far",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(Flag::CrosshairFar, FlagTopic::Aim, 2.0).in_a_fight()],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for CrosshairFar {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[far] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let lost = input.model.lost_duels();
        lost.filter_map(|duel| far_off(&duel, far)).collect()
    }
}

fn far_off(duel: &LostDuel<'_>, far: f32) -> Option<Finding> {
    let off = duel.loser.crosshair_off?;
    if off < far || duel.death.after_the_end {
        return None;
    }
    Some(death_finding(
        Flag::CrosshairFar,
        duel.death,
        vec![
            player_evidence(EvidenceKind::Killer, duel.winner.player),
            evidence_against(
                EvidenceKind::CrosshairOff,
                degrees_measure(off),
                degrees_measure(far),
            ),
        ],
    ))
}
