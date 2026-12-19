use crate::decoded::GrenadeKind;
use crate::event_facts::{GRENADES, GrenadeFact, PURCHASES, PurchaseFact};
use crate::facts::KILLS;
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure};
use crate::gear::real_purchases;
use crate::model::Death;
use crate::round_view::of_round;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// A4: a death with grenades still in hand that were bought this round.
/// Grenades kept from an earlier round are not known to be held, so
/// they are left out; a grenade thrown is taken off the oldest bought.
pub(crate) struct UnusedUtility;

static READS: [&TableSpec; 3] = [&PURCHASES, &GRENADES, &KILLS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // One grenade kept is often a plan (a smoke for the retake); two is
    // money that did nothing.
    ThresholdSpec {
        key: "unused_grenades",
        default: 2.0,
        min: 1.0,
        max: 4.0,
        unit: Unit::Count,
    },
];

const KINDS: [GrenadeKind; 5] = [
    GrenadeKind::Flash,
    GrenadeKind::He,
    GrenadeKind::Smoke,
    GrenadeKind::Fire,
    GrenadeKind::Decoy,
];

impl Rule for UnusedUtility {
    fn key(&self) -> &'static str {
        "unused_utility"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::DiedWithUtility]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[least] = limits else {
            return Vec::new();
        };
        let deaths = input.model.deaths.iter();
        deaths
            .filter(|death| death.killer.is_some() && !death.after_the_end)
            .filter_map(|death| {
                let unused = unused_at(input, death);
                (unused.count as f32 >= least).then(|| finding(death, &unused, least))
            })
            .collect()
    }
}

/// Grenades bought this round and not thrown, and what they cost.
struct Unused {
    count: u32,
    cost: u32,
}

fn unused_at(input: &RuleInput<'_>, death: &Death) -> Unused {
    let events = &input.facts.events;
    let bought = real_purchases(of_round(&events.purchases, death.round, |buy| buy.round));
    let thrown = of_round(&events.grenades, death.round, |grenade| grenade.round);
    let mut unused = Unused { count: 0, cost: 0 };
    for kind in KINDS {
        let mine: Vec<&PurchaseFact> = bought
            .iter()
            .filter(|buy| buy.buyer == death.victim)
            .filter(|buy| grenade_bought(&buy.item) == Some(kind))
            .copied()
            .collect();
        let used = thrown_before(thrown, death, kind);
        let left = mine.iter().skip(used).take(carried(kind));
        for buy in left {
            unused.count += 1;
            unused.cost += u32::from(buy.cost);
        }
    }
    unused
}

fn thrown_before(thrown: &[GrenadeFact], death: &Death, kind: GrenadeKind) -> usize {
    thrown
        .iter()
        .filter(|grenade| grenade.kind == kind && grenade.thrower == Some(death.victim))
        .filter(|grenade| grenade.thrown <= death.tick)
        .count()
}

/// How many of a kind a player can carry: two flashes, one of the rest.
fn carried(kind: GrenadeKind) -> usize {
    match kind {
        GrenadeKind::Flash => 2,
        GrenadeKind::He | GrenadeKind::Smoke | GrenadeKind::Fire | GrenadeKind::Decoy => 1,
    }
}

/// A grenade by the name the buy menu gives it.
pub(crate) fn grenade_bought(item: &str) -> Option<GrenadeKind> {
    match item {
        "Flashbang" => Some(GrenadeKind::Flash),
        "High Explosive Grenade" => Some(GrenadeKind::He),
        "Smoke Grenade" => Some(GrenadeKind::Smoke),
        "Molotov" | "Incendiary Grenade" => Some(GrenadeKind::Fire),
        "Decoy Grenade" => Some(GrenadeKind::Decoy),
        _ => None,
    }
}

fn finding(death: &Death, unused: &Unused, least: f32) -> Finding {
    Finding {
        flag: Flag::DiedWithUtility,
        player: death.victim,
        round: death.round,
        event: death.order,
        tick: death.tick,
        severity: 0.0,
        evidence: vec![
            Evidence {
                what: EvidenceKind::UnusedGrenades,
                value: Measure::Count(unused.count),
                limit: Some(Measure::Count(least as u32)),
            },
            Evidence {
                what: EvidenceKind::UnusedValue,
                value: Measure::Count(unused.cost),
                limit: None,
            },
        ],
    }
}
