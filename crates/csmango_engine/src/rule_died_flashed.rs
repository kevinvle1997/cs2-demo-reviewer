use crate::constants::TICKS_PER_SECOND;
use crate::event_facts::{BLINDS, BlindFact};
use crate::facts::KILLS;
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, seconds_measure};
use crate::model::Death;
use crate::round_view::of_round;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// A2: a death to an enemy while still blind from a flash. Whose flash
/// it was is shown, so a team flash reads differently from an enemy's.
pub(crate) struct DiedFlashed;

static READS: [&TableSpec; 2] = [&BLINDS, &KILLS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // Half a second of white is enough to lose a fight: a reaction alone
    // takes a quarter of a second.
    ThresholdSpec {
        key: "blind_left_seconds",
        default: 0.5,
        min: 0.1,
        max: 2.0,
        unit: Unit::Seconds,
    },
];

impl Rule for DiedFlashed {
    fn key(&self) -> &'static str {
        "died_flashed"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::DiedFlashed]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[least] = limits else {
            return Vec::new();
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
    let mut evidence = vec![Evidence {
        what: EvidenceKind::BlindLeft,
        value: seconds_measure(left),
        limit: Some(seconds_measure(least)),
    }];
    evidence.extend(blind.attacker.map(|thrower| Evidence {
        what: EvidenceKind::FlashedBy,
        value: Measure::Player(thrower),
        limit: None,
    }));
    Some(Finding {
        flag: Flag::DiedFlashed,
        player: death.victim,
        round: death.round,
        event: death.order,
        tick: death.tick,
        severity: 0.0,
        evidence,
    })
}
