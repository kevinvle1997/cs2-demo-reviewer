use crate::constants::TICKS_PER_SECOND;
use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, Measure, evidence, evidence_against, seconds_measure,
};
use crate::model::LostDuel;
use crate::rule::{
    FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding,
};
use crate::table::TableSpec;

pub(crate) struct WhiffedDuel;

static READS: [&TableSpec; 6] = [&SHOTS, &DAMAGES, &KILLS, &TICKS, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 1] = [ThresholdSpec {
    key: "whiff_shots",
    default: 3.0,
    min: 1.0,
    max: 10.0,
    unit: Unit::Count,
    fewer_flags: FewerFlags::Higher,
}];

static SPEC: RuleSpec = RuleSpec {
    key: "whiffed_duel",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(Flag::WhiffedDuel, FlagTopic::Aim, 4.0).in_a_fight()],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for WhiffedDuel {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[enough] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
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
