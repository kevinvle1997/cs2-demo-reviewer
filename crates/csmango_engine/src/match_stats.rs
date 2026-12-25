//! What a match's rules measured, kept in the index beside the match's
//! row with what each rule's part of the match was made with. A measure
//! is then summed over every match without opening one, and the sum says
//! how many of those matches today's rule made.

use serde::Serialize;

use crate::bundle::{Manifest, RuleStamp};
use crate::constants::DECODE_VERSION;
use crate::driver::LibraryDriver;
use crate::import::OpenMatch;
use crate::metric::MetricKind;
use crate::review::{is_shared_stamp, rule_stamps};
use crate::rules::RULES;
use crate::tuning::Tuning;
use crate::types::SteamId;

/// One measure of one player in one match: a `Metric` that names the
/// player by who they are and not by a roster slot, so that it reads
/// outside its match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerStat {
    pub steam_id: SteamId,
    /// The rule that measures this kind: the one whose stamp says whether
    /// the measure is today's.
    pub rule: &'static str,
    pub kind: MetricKind,
    pub part: u32,
    pub whole: u32,
}

/// What one rule's part of a stored match was made with, as one text: the
/// digest of the rule's own stamp, of the stamps every rule shares and of
/// the decode version. Two matches under the same text were flagged and
/// measured by the same rule from facts read the same way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleMade {
    pub rule: String,
    pub stamp: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchStats {
    pub measured: Vec<PlayerStat>,
    pub made_with: Vec<RuleMade>,
}

/// One measure of one player summed over the matches one stamp of its
/// rule made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatTotal {
    pub kind: MetricKind,
    pub stamp: String,
    pub part: u64,
    pub whole: u64,
    pub matches: u32,
}

/// One measure of one player over the matches today's rule made, and how
/// many matches that is of all that hold the measure. The rest wait to
/// catch up, and are left out rather than mixed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeasuredOver {
    pub kind: MetricKind,
    pub part: u64,
    pub whole: u64,
    pub matches: u32,
    pub of_matches: u32,
}

#[derive(Serialize)]
struct MadeWith<'a> {
    decode_version: u32,
    shared: &'a [&'a RuleStamp],
    rule: &'a RuleStamp,
}

fn rules_made(decode: u32, stamps: &[RuleStamp], library: &dyn LibraryDriver) -> Vec<RuleMade> {
    let (shared, own): (Vec<&RuleStamp>, Vec<&RuleStamp>) =
        stamps.iter().partition(|stamp| is_shared_stamp(&stamp.key));
    let made = |rule: &RuleStamp| {
        let with = MadeWith {
            decode_version: decode,
            shared: &shared,
            rule,
        };
        let text = serde_json::to_string(&with).expect("stamps are numbers and names");
        RuleMade {
            rule: rule.key.clone(),
            stamp: library.digest(text.as_bytes()),
        }
    };
    own.into_iter().map(made).collect()
}

/// What each rule's part of a match made today would be stamped with.
pub fn rules_made_today(tuning: &Tuning, library: &dyn LibraryDriver) -> Vec<RuleMade> {
    rules_made(DECODE_VERSION, &rule_stamps(RULES, tuning), library)
}

fn rule_measuring(kind: MetricKind) -> Option<&'static str> {
    let measures = |rule: &&&dyn crate::rule::Rule| rule.spec().metrics.contains(&kind);
    RULES.iter().find(measures).map(|rule| rule.spec().key)
}

/// What the index keeps of a stored match's measures. A measure of a
/// player the match does not list, or of a kind no rule of this build
/// declares, has nothing to be kept under.
pub(crate) fn match_stats(
    open: &OpenMatch,
    stored: &Manifest,
    library: &dyn LibraryDriver,
) -> MatchStats {
    let stat = |metric: &crate::metric::Metric| {
        let player = open
            .players
            .iter()
            .find(|player| player.slot == metric.player);
        Some(PlayerStat {
            steam_id: player?.steam_id,
            rule: rule_measuring(metric.kind)?,
            kind: metric.kind,
            part: metric.part,
            whole: metric.whole,
        })
    };
    MatchStats {
        measured: open.metrics.iter().filter_map(stat).collect(),
        made_with: rules_made(stored.decode.version, &stored.rules, library),
    }
}

/// A player's measures over the matches today's rules made, by kind.
pub fn measured_today(totals: &[StatTotal], today: &[RuleMade]) -> Vec<MeasuredOver> {
    let todays_stamp = |kind: MetricKind| {
        let rule = rule_measuring(kind)?;
        let made = today.iter().find(|made| made.rule == rule)?;
        Some(made.stamp.as_str())
    };
    let mut measured: Vec<MeasuredOver> = Vec::new();
    for total in totals {
        let is_todays = todays_stamp(total.kind) == Some(total.stamp.as_str());
        let counted = u32::from(is_todays) * total.matches;
        let at = measured.iter().position(|over| over.kind == total.kind);
        let at = at.unwrap_or_else(|| {
            measured.push(MeasuredOver {
                kind: total.kind,
                part: 0,
                whole: 0,
                matches: 0,
                of_matches: 0,
            });
            measured.len() - 1
        });
        let over = &mut measured[at];
        over.part += u64::from(is_todays) * total.part;
        over.whole += u64::from(is_todays) * total.whole;
        over.matches += counted;
        over.of_matches += total.matches;
    }
    measured.sort_by_key(|over| over.kind);
    measured
}
