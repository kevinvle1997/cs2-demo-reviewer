//! The review of one match: the rule list, the runner that runs it, the
//! ranker that orders what the rules found, and what the queue and the
//! timeline show of it.

use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::bundle::RuleStamp;
use crate::constants::{FLAG_LEAD_IN, LOST_ROUND_WEIGHT, TICKS_PER_SECOND};
use crate::facts::{MatchFacts, RoundFact};
use crate::finding::{EvidenceKind, Finding, Flag, FlagTopic, Measure, evidence, flag_topic};
use crate::metric::Metric;
use crate::model::match_model;
use crate::playback::share_of_round;
use crate::round_view::{MarkerKind, RoundMarker};
use crate::rule::{Rule, RuleInput};
use crate::rule_bad_buy::BadBuy;
use crate::rule_bomb_clock::BombClock;
use crate::rule_counter_strafe::CounterStrafe;
use crate::rule_crosshair_far::CrosshairFar;
use crate::rule_died_flashed::DiedFlashed;
use crate::rule_no_effect_utility::NoEffectUtility;
use crate::rule_off_guard::OffGuard;
use crate::rule_repeated_death_spot::RepeatedDeathSpot;
use crate::rule_spray_control::SprayControl;
use crate::rule_team_flash::TeamFlash;
use crate::rule_untraded_death::UntradedDeath;
use crate::rule_unused_utility::UnusedUtility;
use crate::rule_whiffed_duel::WhiffedDuel;
use crate::scoreboard::PlayerRound;
use crate::tuning::{Tuning, rule_limits};
use crate::types::{PlayerSlot, Tick};

/// Every rule the app runs, one line each. A new rule is a file, a line
/// here, its flags, its words and its scenario tests.
pub static RULES: &[&dyn Rule] = &[
    &UntradedDeath,
    &TeamFlash,
    &NoEffectUtility,
    &RepeatedDeathSpot,
    &CounterStrafe,
    &SprayControl,
    &CrosshairFar,
    &WhiffedDuel,
    &DiedFlashed,
    &UnusedUtility,
    &BadBuy,
    &BombClock,
    &OffGuard,
];

/// What made a match's findings: each rule's version and the limits it ran with.
pub fn rule_stamps(rules: &[&dyn Rule], tuning: &Tuning) -> Vec<RuleStamp> {
    let stamp = |rule: &&dyn Rule| RuleStamp {
        key: rule.spec().key.to_owned(),
        version: rule.spec().version,
        limits: rule_limits(*rule, tuning),
    };
    let mut stamps: Vec<RuleStamp> = rules.iter().map(stamp).collect();
    // Not a rule: the runner adds where each flag happened. A change to
    // that makes stored flags stale as a rule's new version would.
    stamps.push(RuleStamp {
        key: PLACES_STAMP.to_owned(),
        version: PLACES_VERSION,
        limits: Vec::new(),
    });
    stamps
}

/// The stamp of the runner's own part of the flags: their places.
const PLACES_STAMP: &str = "places";
const PLACES_VERSION: u16 = 1;

/// The rule that raises a flag.
pub fn rule_of(flag: Flag, rules: &[&dyn Rule]) -> Option<&'static str> {
    let raises = |rule: &&&dyn Rule| rule.spec().flags.contains(&flag);
    rules.iter().find(raises).map(|rule| rule.spec().key)
}

/// What names a finding for good: notes and "seen" marks hang on it, so
/// it holds the event's place in its round and never a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FindingKey {
    pub rule: &'static str,
    pub player: PlayerSlot,
    pub round: u16,
    pub event: u16,
}

pub fn finding_key(finding: &Finding, rules: &[&dyn Rule]) -> Option<FindingKey> {
    Some(FindingKey {
        rule: rule_of(finding.flag, rules)?,
        player: finding.player,
        round: finding.round,
        event: finding.event,
    })
}

/// What running the rules over one match gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleRun {
    /// Ranked, and sorted by key, so that the same match always gives the
    /// same list.
    pub findings: Vec<Finding>,
    /// Sorted by kind, then player.
    pub metrics: Vec<Metric>,
    /// The rules that broke. A broken rule costs its own findings and
    /// metrics and nobody else's.
    pub failed: Vec<&'static str>,
}

/// Runs every rule with the user's thresholds. A rule that panics is named
/// in `failed` and the others still run.
pub fn run_rules(rules: &[&dyn Rule], facts: &MatchFacts, tuning: &Tuning) -> RuleRun {
    let model = match_model(facts);
    let input = RuleInput {
        facts,
        model: &model,
    };
    let mut run = RuleRun::default();
    for rule in rules {
        let limits = rule_limits(*rule, tuning);
        let both = || (rule.run(&input, &limits), rule.measure(&input, &limits));
        match catch_unwind(AssertUnwindSafe(both)) {
            Ok((found, measured)) => {
                run.findings.extend(found);
                run.metrics.extend(measured);
            }
            Err(_) => run.failed.push(rule.spec().key),
        }
    }
    run.metrics.sort_unstable();
    for finding in &mut run.findings {
        finding.severity = severity(finding, &model.player_rounds);
        add_place(finding, facts);
    }
    run.findings.sort_by(|one, other| {
        let key = |finding: &Finding| (finding_key(finding, rules), finding.flag);
        key(one).cmp(&key(other))
    });
    run
}

/// Where the player stood when it happened, as the map's callout names
/// it, so that flags in one spot can be seen together. A rule that names
/// the place itself keeps its own, and a place the game left blank is
/// left out.
fn add_place(finding: &mut Finding, facts: &MatchFacts) {
    if finding_place(finding).is_some() {
        return;
    }
    let round = facts
        .ticks
        .iter()
        .find(|ticks| ticks.round == finding.round);
    let row = round.and_then(|ticks| Some((ticks, ticks.row(finding.player, finding.tick)?)));
    let place = row
        .and_then(|(ticks, row)| ticks.place.get(row))
        .and_then(|place| facts.names.get(usize::from(*place)))
        .filter(|place| !place.is_empty());
    if let Some(place) = place {
        finding
            .evidence
            .push(evidence(EvidenceKind::Place, Measure::Text(place.clone())));
    }
}

/// The callout a finding happened at, if it knows.
pub fn finding_place(finding: &Finding) -> Option<&str> {
    finding
        .evidence
        .iter()
        .find_map(|evidence| match (&evidence.what, &evidence.value) {
            (EvidenceKind::Place, Measure::Text(place)) => Some(place.as_str()),
            _ => None,
        })
}

/// How much one flag weighs against another before anything is known
/// about the round. Dying is worse than wasting a grenade, and a death
/// nobody could have traded is worse than one a teammate stood by for.
pub fn flag_weight(flag: Flag) -> f32 {
    match flag {
        Flag::TeamFlashDeath => 5.0,
        Flag::UntradedDeathIsolated
        | Flag::RepeatedDeathSpot
        | Flag::WhiffedDuel
        | Flag::LostOnTime => 4.0,
        Flag::UntradedDeathTeammateClose
        | Flag::ShotWhileMoving
        | Flag::DiedFlashed
        | Flag::ForcedAlone
        | Flag::DefuseTooLate => 3.0,
        Flag::TeamFlash
        | Flag::CrosshairFar
        | Flag::SprayDrift
        | Flag::DiedWithUtility
        | Flag::RifleWithoutArmor
        | Flag::DiedGrenadeOut => 2.0,
        Flag::FlashNoEffect | Flag::HeNoEffect => 1.0,
    }
}

/// The first ranker: a fixed weight per flag, raised in a round the
/// player's team lost.
fn severity(finding: &Finding, player_rounds: &[PlayerRound]) -> f32 {
    let at = player_rounds.binary_search_by_key(&(finding.round, finding.player), |row| {
        (row.round, row.slot)
    });
    let lost = at
        .ok()
        .and_then(|at| player_rounds.get(at))
        .is_some_and(|row| !row.won);
    flag_weight(finding.flag) * if lost { LOST_ROUND_WEIGHT } else { 1.0 }
}

/// What the queue shows of a match's findings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindingFilter {
    /// `None` shows every player's.
    pub player: Option<PlayerSlot>,
    /// `None` shows every flag.
    pub flag: Option<Flag>,
    /// `None` shows every topic.
    pub topic: Option<FlagTopic>,
}

pub fn shows(filter: &FindingFilter, finding: &Finding) -> bool {
    filter.player.is_none_or(|player| player == finding.player)
        && filter.flag.is_none_or(|flag| flag == finding.flag)
        && filter
            .topic
            .is_none_or(|topic| topic == flag_topic(finding.flag))
}

/// The queue: the findings a filter shows, the gravest first, as places
/// in `findings`. Equal ones come in match order.
pub fn queue_order(findings: &[Finding], filter: &FindingFilter) -> Vec<usize> {
    let mut order: Vec<usize> = (0..findings.len())
        .filter(|at| {
            findings
                .get(*at)
                .is_some_and(|finding| shows(filter, finding))
        })
        .collect();
    let by = |at: &usize| {
        findings
            .get(*at)
            .map(|finding| (finding.severity, finding.tick))
    };
    order.sort_by(|one, other| match (by(one), by(other)) {
        (Some((severity, tick)), Some((other_severity, other_tick))) => other_severity
            .partial_cmp(&severity)
            .unwrap_or(Ordering::Equal)
            .then(tick.cmp(&other_tick)),
        (_, _) => Ordering::Equal,
    });
    order
}

/// Where the replay goes for a flag: a lead-in before it, and never
/// before its round starts.
pub fn flag_start(finding: &Finding, rounds: &[RoundFact]) -> Tick {
    let lead_in = (FLAG_LEAD_IN.as_secs_f64() * TICKS_PER_SECOND) as i32;
    let round_start = rounds
        .iter()
        .find(|round| round.number == finding.round)
        .map_or(finding.tick, |round| round.start);
    Tick((finding.tick.0 - lead_in).max(round_start.0))
}

/// The marks one round's flags put on its timeline.
pub fn flag_markers(
    round: &RoundFact,
    findings: &[Finding],
    filter: &FindingFilter,
) -> Vec<RoundMarker> {
    findings
        .iter()
        .filter(|finding| finding.round == round.number && shows(filter, finding))
        .map(|finding| RoundMarker {
            share: share_of_round(f64::from(finding.tick.0), round),
            kind: MarkerKind::Flag(finding.flag),
        })
        .collect()
}
