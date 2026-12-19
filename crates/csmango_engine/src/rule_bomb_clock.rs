use crate::constants::TICKS_PER_SECOND;
use crate::decoded::BombMoment;
use crate::event_facts::{BOMB, BombFact};
use crate::facts::{KILLS, ROUNDS, RoundFact, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, seconds_measure};
use crate::model::{Death, round_ticks};
use crate::round_view::of_round;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;
use crate::types::{PlayerSlot, Tick};

/// A10: the bomb and the round clock. A defuse begun with no kit when
/// too little was left on the bomb for one, and a round the terrorists
/// lost on time with players alive and no bomb down.
pub(crate) struct BombClock;

static READS: [&TableSpec; 4] = [&BOMB, &ROUNDS, &KILLS, &TICKS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // Two terrorists alive could still have taken a site; one alone
    // running out of time is often a lost cause already.
    ThresholdSpec {
        key: "alive_on_time",
        default: 2.0,
        min: 1.0,
        max: 5.0,
        unit: Unit::Count,
    },
];

/// The bomb's fuse in a competitive match.
const BOMB_SECONDS: f64 = 40.0;
/// A defuse with no kit.
const DEFUSE_SECONDS: f64 = 10.0;
/// What the game names a round the terrorists ran out of time in.
const TIME_RAN_OUT: &str = "time_ran_out";

impl Rule for BombClock {
    fn key(&self) -> &'static str {
        "bomb_clock"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::DefuseTooLate, Flag::LostOnTime]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[least] = limits else {
            return Vec::new();
        };
        let mut findings = Vec::new();
        for round in &input.facts.rounds {
            let bomb = of_round(&input.facts.events.bomb, round.number, |fact| fact.round);
            findings.extend(late_defuses(input, round, bomb));
            if bomb.iter().all(|fact| fact.moment != BombMoment::Planted) {
                findings.extend(lost_on_time(input, round, least));
            }
        }
        findings
    }
}

fn late_defuses(input: &RuleInput<'_>, round: &RoundFact, bomb: &[BombFact]) -> Vec<Finding> {
    let Some(planted) = bomb.iter().find(|fact| fact.moment == BombMoment::Planted) else {
        return Vec::new();
    };
    let mut flagged: Vec<PlayerSlot> = Vec::new();
    let mut findings = Vec::new();
    for (order, fact) in bomb.iter().enumerate() {
        let Some(player) = fact
            .player
            .filter(|_| fact.moment == BombMoment::DefuseStarted)
        else {
            continue;
        };
        let gone = f64::from(fact.tick.0 - planted.tick.0) / TICKS_PER_SECOND;
        let left = BOMB_SECONDS - gone;
        let late = left < DEFUSE_SECONDS && !has_kit(input, round, (player, fact.tick));
        if late && !flagged.contains(&player) {
            flagged.push(player);
            findings.push(Finding {
                flag: Flag::DefuseTooLate,
                player,
                round: round.number,
                event: u16::try_from(order).unwrap_or(u16::MAX),
                tick: fact.tick,
                severity: 0.0,
                evidence: vec![Evidence {
                    what: EvidenceKind::BombTimeLeft,
                    value: seconds_measure(left.max(0.0) as f32),
                    limit: None,
                }],
            });
        }
    }
    findings
}

fn has_kit(input: &RuleInput<'_>, round: &RoundFact, (player, at): (PlayerSlot, Tick)) -> bool {
    let Some(ticks) = round_ticks(&input.facts.ticks, round.number) else {
        return false;
    };
    let row = ticks.row(player, at);
    row.and_then(|row| ticks.defuser.get(row).copied())
        .unwrap_or(false)
}

fn lost_on_time(input: &RuleInput<'_>, round: &RoundFact, least: f32) -> Vec<Finding> {
    if round.reason != TIME_RAN_OUT {
        return Vec::new();
    }
    let deaths = of_round(&input.model.deaths, round.number, |death| death.round);
    let alive: Vec<PlayerSlot> = input
        .facts
        .players
        .iter()
        .filter(|player| player.team == round.t_team && round.played(player.slot))
        .filter(|player| !died_in_time(deaths, player.slot))
        .map(|player| player.slot)
        .collect();
    let count = u32::try_from(alive.len()).unwrap_or(u32::MAX);
    if (count as f32) < least {
        return Vec::new();
    }
    let finding = |player: PlayerSlot| Finding {
        flag: Flag::LostOnTime,
        player,
        round: round.number,
        event: 0,
        tick: round.end,
        severity: 0.0,
        evidence: vec![Evidence {
            what: EvidenceKind::PlayersAlive,
            value: Measure::Count(count),
            limit: Some(Measure::Count(least as u32)),
        }],
    };
    alive.into_iter().map(finding).collect()
}

fn died_in_time(deaths: &[Death], slot: PlayerSlot) -> bool {
    deaths
        .iter()
        .any(|death| death.victim == slot && !death.after_the_end)
}
