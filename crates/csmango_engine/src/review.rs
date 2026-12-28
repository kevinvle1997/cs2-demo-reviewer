use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::aim_view::AimAsk;
use crate::bundle::RuleStamp;
use crate::constants::{FLAG_LEAD_IN, LOST_ROUND_WEIGHT, TICKS_PER_SECOND};
use crate::facts::{MatchFacts, RoundFact};
use crate::finding::{EvidenceKind, Finding, Flag, FlagTopic, Measure, evidence};
use crate::metric::Metric;
use crate::model::match_model;
use crate::playback::share_of_round;
use crate::review_settings::{ReviewOrder, ReviewSettings};
use crate::round_view::{MarkerKind, RoundMarker};
use crate::rule::{FlagKind, FlagSpec, Rule, RuleInput, RuleSpec};
use crate::rules::RULES;
use crate::rules::peek_limits;
use crate::scoreboard::PlayerRound;
use crate::tuning::{Tuning, rule_limits};
use crate::types::{PlayerSlot, Tick};
use crate::weapons::weapons_version;

pub fn rule_stamps(rules: &[&dyn Rule], tuning: &Tuning) -> Vec<RuleStamp> {
    // A rule turned off flags nothing, so its flags stored before are
    // stale as a new version's would be.
    let stamp = |rule: &&dyn Rule| {
        let key = rule.spec().key;
        let on = tuning.is_on(key);
        RuleStamp {
            key: if on {
                key.to_owned()
            } else {
                format!("{key} off")
            },
            version: u32::from(rule.spec().version),
            limits: if on {
                rule_limits(*rule, tuning)
            } else {
                Vec::new()
            },
        }
    };
    let mut stamps: Vec<RuleStamp> = rules.iter().map(stamp).collect();
    stamps.extend(shared_stamps(tuning));
    stamps
}

/// The stamps that are no rule's: what every rule is handed, and what the
/// runner does to every flag. A change to one makes stored flags stale as
/// a rule's new version would.
fn shared_stamps(tuning: &Tuning) -> [RuleStamp; 3] {
    let peeks = peek_limits(tuning);
    let stamp = |key: &str, version: u32| RuleStamp {
        key: key.to_owned(),
        version,
        limits: Vec::new(),
    };
    [
        stamp(PLACES_STAMP, PLACES_VERSION),
        RuleStamp {
            limits: vec![peeks.wide_units, peeks.back_seconds],
            ..stamp(MODEL_STAMP, MODEL_VERSION)
        },
        stamp(WEAPONS_STAMP, weapons_version()),
    ]
}

/// Whether a stamp is one every rule answers to, and no rule's own.
pub fn is_shared_stamp(key: &str) -> bool {
    [PLACES_STAMP, MODEL_STAMP, WEAPONS_STAMP].contains(&key)
}

/// Where each flag happened, which the runner adds.
pub const PLACES_STAMP: &str = "places";
const PLACES_VERSION: u32 = 1;

/// The joins every rule is handed, and the two limits the peeks among
/// them are read with. Raised when a join gives something else for the
/// same facts. The pinned lines of the sample demo fail when this was
/// forgotten.
pub const MODEL_STAMP: &str = "model";
const MODEL_VERSION: u32 = 1;

/// The weapon table. Its version is taken from the table itself, so there
/// is nothing to raise.
pub const WEAPONS_STAMP: &str = "weapons";

pub fn rule_of(flag: Flag, rules: &[&dyn Rule]) -> Option<&'static str> {
    let raises = |rule: &&&dyn Rule| rule.spec().flag(flag).is_some();
    rules.iter().find(raises).map(|rule| rule.spec().key)
}

/// What its rule says of a flag.
pub fn flag_spec(flag: Flag) -> &'static FlagSpec {
    let declared = RULES.iter().find_map(|rule| rule.spec().flag(flag));
    declared.expect("a test holds that one rule raises every flag")
}

/// What a mistake is filed under. A good play has no topic.
pub fn flag_topic(flag: Flag) -> Option<FlagTopic> {
    match flag_spec(flag).kind {
        FlagKind::Mistake { topic, .. } => Some(topic),
        FlagKind::Highlight => None,
    }
}

/// The flags there are to review, in the order of the rules.
pub fn mistake_flags() -> impl Iterator<Item = Flag> {
    let declared = RULES.iter().flat_map(|rule| rule.spec().flags);
    declared
        .filter(|spec| is_mistake(spec))
        .map(|spec| spec.flag)
}

fn is_mistake(spec: &FlagSpec) -> bool {
    match spec.kind {
        FlagKind::Mistake { .. } => true,
        FlagKind::Highlight => false,
    }
}

/// A stored match's flags as two lists, the mistakes and the good plays,
/// each in the order it was kept in.
pub(crate) fn apart_by_kind(flagged: Vec<Finding>) -> (Vec<Finding>, Vec<Finding>) {
    let is_a_mistake = |finding: &Finding| is_mistake(flag_spec(finding.flag));
    flagged.into_iter().partition(is_a_mistake)
}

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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleRun {
    /// The mistakes. Ranked, and sorted by key, so that the same match
    /// always gives the same list.
    pub findings: Vec<Finding>,
    /// The good plays, sorted the same way. Nothing that queues, judges or
    /// counts flags reads this list.
    pub highlights: Vec<Finding>,
    pub metrics: Vec<Metric>,
    pub failed: Vec<&'static str>,
}

impl RuleRun {
    /// Every flag of the run in the order one table keeps them in.
    pub(crate) fn flagged(&self) -> Vec<Finding> {
        let both = self.findings.iter().chain(&self.highlights);
        both.cloned().collect()
    }
}

pub fn run_rules(rules: &[&dyn Rule], facts: &MatchFacts, tuning: &Tuning) -> RuleRun {
    let peeks = peek_limits(tuning);
    // The joins index into the facts as freely as a rule does, so they
    // are caught as a rule is. Without them no rule has anything to read.
    let Some(model) = caught(|| match_model(facts, peeks)) else {
        return RuleRun {
            failed: rules.iter().map(|rule| rule.spec().key).collect(),
            ..RuleRun::default()
        };
    };
    let input = RuleInput {
        facts,
        model: &model,
    };
    let mut run = RuleRun::default();
    let mut flagged = Vec::new();
    for rule in rules {
        let limits = rule_limits(*rule, tuning);
        // Caught apart: a rule that breaks while it measures keeps the
        // flags it found, and the other way round.
        // A rule turned off still measures: its numbers are stats, not
        // flags.
        let found = if tuning.is_on(rule.spec().key) {
            caught(|| rule.run(&input, &limits))
        } else {
            Some(Vec::new())
        };
        let found = found.and_then(|found| declared(rule.spec(), found));
        let measured = caught(|| rule.measure(&input, &limits));
        if found.is_none() || measured.is_none() {
            run.failed.push(rule.spec().key);
        }
        flagged.extend(found.unwrap_or_default());
        run.metrics.extend(measured.unwrap_or_default());
    }
    run.metrics.sort_unstable();
    for (spec, mut finding) in flagged {
        finding.severity = severity(spec, &finding, &model.player_rounds);
        add_place(&mut finding, facts);
        match spec.kind {
            FlagKind::Mistake { .. } => run.findings.push(finding),
            FlagKind::Highlight => run.highlights.push(finding),
        }
    }
    sort_by_key(&mut run.findings, rules);
    sort_by_key(&mut run.highlights, rules);
    run
}

fn caught<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

/// Each flag a rule raised with what the rule declares of it. A rule that
/// raises a flag it does not declare has failed, as one that panicked has:
/// nothing downstream could say what that flag is.
fn declared(
    spec: &'static RuleSpec,
    found: Vec<Finding>,
) -> Option<Vec<(&'static FlagSpec, Finding)>> {
    let with_spec = |finding: Finding| Some((spec.flag(finding.flag)?, finding));
    found.into_iter().map(with_spec).collect()
}

fn sort_by_key(findings: &mut [Finding], rules: &[&dyn Rule]) {
    findings.sort_by(|one, other| {
        let key = |finding: &Finding| (finding_key(finding, rules), finding.flag);
        key(one).cmp(&key(other))
    });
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

pub fn finding_place(finding: &Finding) -> Option<&str> {
    finding
        .evidence
        .iter()
        .find_map(|evidence| match (&evidence.what, &evidence.value) {
            (EvidenceKind::Place, Measure::Text(place)) => Some(place.as_str()),
            _ => None,
        })
}

/// A mistake in a round that was lost counts for more. A good play counts
/// the same in either.
fn severity(spec: &FlagSpec, finding: &Finding, player_rounds: &[PlayerRound]) -> f32 {
    let at = player_rounds.binary_search_by_key(&(finding.round, finding.player), |row| {
        (row.round, row.slot)
    });
    let lost = at
        .ok()
        .map(|at| &player_rounds[at])
        .is_some_and(|row| !row.won);
    let counts_more = lost && is_mistake(spec);
    spec.weight * if counts_more { LOST_ROUND_WEIGHT } else { 1.0 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindingFilter {
    pub player: Option<PlayerSlot>,
    pub flag: Option<Flag>,
    pub topic: Option<FlagTopic>,
}

pub fn shows(filter: &FindingFilter, finding: &Finding) -> bool {
    filter.player.is_none_or(|player| player == finding.player)
        && filter.flag.is_none_or(|flag| flag == finding.flag)
        && filter
            .topic
            .is_none_or(|topic| Some(topic) == flag_topic(finding.flag))
}

/// The findings a filter shows, in the order the user's review asks for.
pub fn queue_order(
    findings: &[Finding],
    filter: &FindingFilter,
    review: &ReviewSettings,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..findings.len())
        .filter(|at| shows(filter, &findings[*at]))
        .collect();
    let rule_place = |finding: &Finding| {
        RULES
            .iter()
            .position(|rule| rule.spec().flag(finding.flag).is_some())
    };
    let cost = |finding: &Finding| {
        let weight = rule_of(finding.flag, RULES).map_or(1.0, |rule| review.weight(rule).factor());
        finding.severity * weight
    };
    let costlier = |one: &Finding, other: &Finding| {
        cost(other)
            .partial_cmp(&cost(one))
            .unwrap_or(Ordering::Equal)
    };
    order.sort_by(|one, other| {
        let (one, other) = (&findings[*one], &findings[*other]);
        let in_match = one.tick.cmp(&other.tick);
        match review.order {
            ReviewOrder::CostliestFirst => costlier(one, other).then(in_match),
            ReviewOrder::MatchOrder => in_match,
            ReviewOrder::ByRule => rule_place(one)
                .cmp(&rule_place(other))
                .then(costlier(one, other))
                .then(in_match),
        }
    });
    order
}

pub fn flag_start(finding: &Finding, rounds: &[RoundFact]) -> Tick {
    let lead_in = (FLAG_LEAD_IN.as_secs_f64() * TICKS_PER_SECOND) as i32;
    let round_start = rounds
        .iter()
        .find(|round| round.number == finding.round)
        .map_or(finding.tick, |round| round.start);
    Tick((finding.tick.0 - lead_in).max(round_start.0))
}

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

/// What the aim view is asked to show for a flag: the fight it happened
/// in. A flag that is not about a fight asks for nothing.
pub fn aim_ask(finding: &Finding) -> Option<AimAsk> {
    let in_a_fight = match flag_spec(finding.flag).kind {
        FlagKind::Mistake { in_a_fight, .. } => in_a_fight,
        FlagKind::Highlight => false,
    };
    let opponent = finding.evidence.iter().find_map(|evidence| {
        let names_them = matches!(evidence.what, EvidenceKind::Killer | EvidenceKind::Target);
        match &evidence.value {
            Measure::Player(slot) if names_them => Some(*slot),
            Measure::Player(_)
            | Measure::Millis(_)
            | Measure::Units(_)
            | Measure::Count(_)
            | Measure::Health(_)
            | Measure::Text(_)
            | Measure::Rounds(_)
            | Measure::Degrees(_) => None,
        }
    });
    in_a_fight.then_some(AimAsk {
        player: finding.player,
        tick: finding.tick,
        opponent,
    })
}
