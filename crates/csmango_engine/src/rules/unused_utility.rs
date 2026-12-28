use crate::decoded::GrenadeKind;
use crate::event_facts::{GRENADES, GrenadeFact, PURCHASES, PurchaseFact};
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{EvidenceKind, Finding, Flag, FlagTopic, Measure, evidence, evidence_against};
use crate::gear::real_purchases;
use crate::model::Death;
use crate::round_view::of_round;
use crate::rule::{
    FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding,
};
use crate::table::TableSpec;

pub(crate) struct UnusedUtility;

static READS: [&TableSpec; 6] = [&PURCHASES, &GRENADES, &KILLS, &TICKS, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // One grenade kept is often a plan (a smoke for the retake); two is
    // money that did nothing.
    ThresholdSpec {
        key: "unused_grenades",
        default: 2.0,
        min: 1.0,
        max: 4.0,
        unit: Unit::Count,
        fewer_flags: FewerFlags::Higher,
    },
];

const KINDS: [GrenadeKind; 5] = [
    GrenadeKind::Flash,
    GrenadeKind::He,
    GrenadeKind::Smoke,
    GrenadeKind::Fire,
    GrenadeKind::Decoy,
];

static SPEC: RuleSpec = RuleSpec {
    key: "unused_utility",
    version: 1,
    reads: &READS,
    flags: &[FlagSpec::mistake(
        Flag::DiedWithUtility,
        FlagTopic::Utility,
        2.0,
    )],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for UnusedUtility {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[least] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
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
            .filter(|buy| grenade_named(&buy.item) == Some(kind))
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

fn carried(kind: GrenadeKind) -> usize {
    match kind {
        GrenadeKind::Flash => 2,
        GrenadeKind::He | GrenadeKind::Smoke | GrenadeKind::Fire | GrenadeKind::Decoy => 1,
    }
}

pub(crate) fn grenade_named(item: &str) -> Option<GrenadeKind> {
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
    death_finding(
        Flag::DiedWithUtility,
        death,
        vec![
            evidence_against(
                EvidenceKind::UnusedGrenades,
                Measure::Count(unused.count),
                Measure::Count(least as u32),
            ),
            evidence(EvidenceKind::UnusedValue, Measure::Count(unused.cost)),
        ],
    )
}
