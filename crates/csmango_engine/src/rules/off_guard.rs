use crate::facts::{KILLS, NAMES, PLAYERS, ROUNDS, TICKS};
use crate::finding::{EvidenceKind, Finding, Flag, FlagTopic, Measure, evidence};
use crate::model::{Death, round_ticks};
use crate::rule::{FlagSpec, Rule, RuleInput, RuleSpec, death_finding};
use crate::rules::unused_utility::grenade_named;
use crate::table::TableSpec;
use crate::types::Tick;

/// A death with a grenade in hand instead of a gun. Reloading would
/// belong here too, but a demo does not say when a player reloads.
pub(crate) struct OffGuard;

static READS: [&TableSpec; 5] = [&KILLS, &TICKS, &NAMES, &PLAYERS, &ROUNDS];

static SPEC: RuleSpec = RuleSpec {
    key: "off_guard",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(
        Flag::DiedGrenadeOut,
        FlagTopic::Positioning,
        2.0,
    )],
    thresholds: &[],
    metrics: &[],
};

impl Rule for OffGuard {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Finding> {
        let deaths = input.model.deaths.iter();
        deaths
            .filter(|death| death.killer.is_some() && !death.after_the_end)
            .filter_map(|death| {
                let held = held_before(input, death)?;
                grenade_named(held).is_some().then(|| finding(death, held))
            })
            .collect()
    }
}

fn held_before<'a>(input: &RuleInput<'a>, death: &Death) -> Option<&'a str> {
    let ticks = round_ticks(&input.facts.ticks, death.round)?;
    let row = ticks.row(death.victim, Tick(death.tick.0 - 1))?;
    let name = input
        .facts
        .names
        .get(usize::from(*ticks.weapon.get(row)?))?;
    Some(name.as_str())
}

fn finding(death: &Death, held: &str) -> Finding {
    death_finding(
        Flag::DiedGrenadeOut,
        death,
        vec![evidence(
            EvidenceKind::Holding,
            Measure::Text(held.to_owned()),
        )],
    )
}
