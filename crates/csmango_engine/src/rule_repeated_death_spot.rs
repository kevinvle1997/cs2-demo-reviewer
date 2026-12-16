use crate::facts::{KILLS, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure};
use crate::model::Death;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// A12: a player dying in the same spot to the same angle again and again
/// on one side. Deaths are grouped by where the player stood together
/// with where the killer stood, so that holding one spot against two
/// different angles is not one habit.
pub(crate) struct RepeatedDeathSpot;

static READS: [&TableSpec; 2] = [&KILLS, &TICKS];

static THRESHOLDS: [ThresholdSpec; 3] = [
    // A doorway is about 100 units wide and a player 32: within 250 units
    // is the same position, played a step left or right.
    ThresholdSpec {
        key: "spot_distance",
        default: 250.0,
        min: 100.0,
        max: 600.0,
        unit: Unit::Units,
    },
    // The killer may hold the angle from a little nearer or farther each
    // time, so the killer's spot is given more room than the victim's.
    ThresholdSpec {
        key: "killer_distance",
        default: 400.0,
        min: 100.0,
        max: 1000.0,
        unit: Unit::Units,
    },
    // Twice happens to everyone in a half of twelve rounds. Three times
    // is a habit the other team has read.
    ThresholdSpec {
        key: "repeat_deaths",
        default: 3.0,
        min: 2.0,
        max: 6.0,
        unit: Unit::Count,
    },
];

impl Rule for RepeatedDeathSpot {
    fn key(&self) -> &'static str {
        "repeated_death_spot"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::RepeatedDeathSpot]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[near, killer_near, repeats] = limits else {
            return Vec::new();
        };
        let limits = SpotLimits {
            near,
            killer_near,
            repeats: repeats.round() as usize,
        };
        let mut left: Vec<&Death> = input.model.deaths.iter().collect();
        let mut findings = Vec::new();
        while let Some(seed) = left.first().copied() {
            let (group, rest) = left
                .into_iter()
                .partition(|death| same_habit(seed, death, &limits));
            left = rest;
            findings.extend(habit(&group, &input.facts.names, &limits));
        }
        findings
    }
}

struct SpotLimits {
    near: f32,
    killer_near: f32,
    repeats: usize,
}

/// Whether a death repeats the seed's: the same player on the same side,
/// standing near where the seed stood, killed from near where the seed's
/// killer stood. The seed repeats itself, so every group has its seed.
fn same_habit(seed: &Death, death: &Death, limits: &SpotLimits) -> bool {
    let is_the_seed = std::ptr::eq(seed, death);
    let (Some(seed_killer), Some(killer)) = (seed.killer_spot, death.killer_spot) else {
        return is_the_seed;
    };
    is_the_seed
        || (seed.victim == death.victim
            && seed.side == death.side
            && seed.spot.distance(death.spot) <= limits.near
            && seed_killer.distance(killer) <= limits.killer_near)
}

/// One finding for a group that is large enough, hung on its latest death.
fn habit(group: &[&Death], names: &[String], limits: &SpotLimits) -> Option<Finding> {
    let latest = group.last().filter(|_| group.len() >= limits.repeats)?;
    let count = |number: usize| Measure::Count(u32::try_from(number).unwrap_or(u32::MAX));
    let place = names
        .get(usize::from(latest.place))
        .cloned()
        .unwrap_or_default();
    let mut rounds: Vec<u16> = group.iter().map(|death| death.round).collect();
    rounds.dedup();
    let plain = |what, value| Evidence {
        what,
        value,
        limit: None,
    };
    Some(Finding {
        flag: Flag::RepeatedDeathSpot,
        player: latest.victim,
        round: latest.round,
        event: latest.order,
        tick: latest.tick,
        severity: 0.0,
        evidence: vec![
            Evidence {
                what: EvidenceKind::DeathsHere,
                value: count(group.len()),
                limit: Some(count(limits.repeats)),
            },
            plain(EvidenceKind::Place, Measure::Text(place)),
            plain(EvidenceKind::Rounds, Measure::Rounds(rounds)),
        ],
    })
}
