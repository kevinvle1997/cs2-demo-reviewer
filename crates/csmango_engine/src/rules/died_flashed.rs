use crate::constants::TICKS_PER_SECOND;
use crate::event_facts::{BLINDS, BlindFact};
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, evidence_against, player_evidence, seconds_measure,
};
use crate::model::Death;
use crate::round_view::of_round;
use crate::rule::{
    FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding,
};
use crate::table::TableSpec;

pub(crate) struct DiedFlashed;

static READS: [&TableSpec; 5] = [&BLINDS, &KILLS, &TICKS, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // Half a second of white is enough to lose a fight: a reaction alone
    // takes a quarter of a second.
    ThresholdSpec {
        key: "blind_left_seconds",
        default: 0.5,
        min: 0.1,
        max: 2.0,
        unit: Unit::Seconds,
        fewer_flags: FewerFlags::Higher,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "died_flashed",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(
        Flag::DiedFlashed,
        FlagTopic::Positioning,
        3.0,
    )],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for DiedFlashed {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[least] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let blinds = &input.facts.events.blinds;
        let deaths = input.model.deaths.iter();
        deaths
            .filter(|death| death.killer.is_some() && !death.after_the_end)
            .filter_map(|death| died_flashed(death, blinds, least))
            .collect()
    }
}

fn died_flashed(death: &Death, blinds: &[BlindFact], least: f32) -> Option<Finding> {
    let blind = of_round(blinds, death.round, |blind| blind.round)
        .iter()
        .filter(|blind| blind.victim == death.victim && blind.tick <= death.tick)
        .max_by_key(|blind| blind.tick)?;
    let gone = f64::from(death.tick.0 - blind.tick.0) / TICKS_PER_SECOND;
    let left = blind.seconds - gone as f32;
    if left <= least {
        return None;
    }
    let mut evidence = vec![evidence_against(
        EvidenceKind::BlindLeft,
        seconds_measure(left),
        seconds_measure(least),
    )];
    evidence.extend(
        blind
            .attacker
            .map(|thrower| player_evidence(EvidenceKind::FlashedBy, thrower)),
    );
    Some(death_finding(Flag::DiedFlashed, death, evidence))
}
