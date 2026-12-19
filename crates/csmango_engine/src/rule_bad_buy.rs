use crate::event_facts::PURCHASES;
use crate::facts::{ROUNDS, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure};
use crate::gear::{Buy, Gear, is_pistol_round, team_buy};
use crate::model::MatchModel;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;
use crate::types::Tick;

/// A6: two buys that leave a player worse off. Spending big while the
/// rest of the team saves, so the guns fight alone; and a rifle or a
/// sniper bought with no armor to go with it. Pistol rounds are left
/// out: everyone starts with the same money.
pub(crate) struct BadBuy;

static READS: [&TableSpec; 3] = [&PURCHASES, &TICKS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // About a rifle with no armor, or an SMG with armor and grenades: past
    // this a player has bought to fight, not to save.
    ThresholdSpec {
        key: "forced_spend",
        default: 2500.0,
        min: 1000.0,
        max: 5000.0,
        unit: Unit::Count,
    },
];

impl Rule for BadBuy {
    fn key(&self) -> &'static str {
        "bad_buy"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::ForcedAlone, Flag::RifleWithoutArmor]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[least] = limits else {
            return Vec::new();
        };
        let model = input.model;
        let starts = |round: u16| {
            let fact = input.facts.rounds.iter().find(|fact| fact.number == round);
            fact.map_or(Tick(0), |fact| fact.freeze_end)
        };
        let mut findings = Vec::new();
        let bought = model
            .gear
            .iter()
            .filter(|gear| !is_pistol_round(gear.round));
        for gear in bought {
            let tick = starts(gear.round);
            findings.extend(
                forced_alone(model, gear, least)
                    .map(|evidence| finding(Flag::ForcedAlone, gear, (tick, evidence))),
            );
            findings.extend(
                rifle_without_armor(gear)
                    .map(|evidence| finding(Flag::RifleWithoutArmor, gear, (tick, evidence))),
            );
        }
        findings
    }
}

fn forced_alone(model: &MatchModel, gear: &Gear, least: f32) -> Option<Vec<Evidence>> {
    let saved = team_buy(&model.gear, gear.round, gear.side) == Buy::Eco;
    if !saved || (gear.spent as f32) < least {
        return None;
    }
    let others: Vec<i32> = model
        .gear
        .iter()
        .filter(|other| other.round == gear.round && other.side == gear.side)
        .filter(|other| other.slot != gear.slot)
        .map(|other| other.spent.max(0))
        .collect();
    let average = others.iter().sum::<i32>() / i32::try_from(others.len().max(1)).ok()?;
    Some(vec![
        Evidence {
            what: EvidenceKind::Spent,
            value: dollars(gear.spent),
            limit: Some(dollars(least as i32)),
        },
        Evidence {
            what: EvidenceKind::TeamSpent,
            value: dollars(average),
            limit: None,
        },
    ])
}

fn rifle_without_armor(gear: &Gear) -> Option<Vec<Evidence>> {
    let rifle = gear.rifle_bought.as_ref()?;
    (gear.armor == Some(0)).then(|| {
        vec![Evidence {
            what: EvidenceKind::Holding,
            value: Measure::Text(rifle.clone()),
            limit: None,
        }]
    })
}

fn dollars(amount: i32) -> Measure {
    Measure::Count(u32::try_from(amount.max(0)).unwrap_or(0))
}

/// A buy finding is about the whole round, so it is keyed on no event.
fn finding(flag: Flag, gear: &Gear, (tick, evidence): (Tick, Vec<Evidence>)) -> Finding {
    Finding {
        flag,
        player: gear.slot,
        round: gear.round,
        event: 0,
        tick,
        severity: 0.0,
        evidence,
    }
}
