use crate::facts::{KILLS, NAMES, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure};
use crate::model::{Death, round_ticks};
use crate::rule::{Rule, RuleInput, ThresholdSpec};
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

impl Rule for OffGuard {
    fn key(&self) -> &'static str {
        "off_guard"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::DiedGrenadeOut]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &[]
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
    Finding {
        flag: Flag::DiedGrenadeOut,
        player: death.victim,
        round: death.round,
        event: death.order,
        tick: death.tick,
        severity: 0.0,
        evidence: vec![Evidence {
            what: EvidenceKind::Holding,
            value: Measure::Text(held.to_owned()),
            limit: None,
        }],
    }
}
