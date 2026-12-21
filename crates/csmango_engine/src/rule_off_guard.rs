use crate::facts::{KILLS, NAMES, TICKS};
use crate::finding::{EvidenceKind, Finding, Flag, Measure, evidence};
use crate::model::{Death, round_ticks};
use crate::rule::{Rule, RuleInput, RuleSpec, death_finding};
use crate::table::TableSpec;
use crate::types::Tick;

/// A11: a death with a grenade in hand instead of a gun. Reloading would
/// belong here too, but a demo does not say when a player reloads.
pub(crate) struct OffGuard;

static READS: [&TableSpec; 3] = [&KILLS, &TICKS, &NAMES];

/// What the game shows in a player's hands for each grenade.
const GRENADES_IN_HAND: [&str; 6] = [
    "Flashbang",
    "High Explosive Grenade",
    "Smoke Grenade",
    "Molotov",
    "Incendiary Grenade",
    "Decoy Grenade",
];

static SPEC: RuleSpec = RuleSpec {
    key: "off_guard",
    version: 1,
    reads: &READS,
    flags: &[Flag::DiedGrenadeOut],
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
                GRENADES_IN_HAND
                    .contains(&held)
                    .then(|| finding(death, held))
            })
            .collect()
    }
}

/// What the player held the tick before the death, by its shown name.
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
