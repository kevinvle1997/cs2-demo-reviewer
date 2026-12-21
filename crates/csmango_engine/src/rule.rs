//! What a rule is. A rule reads the fact tables and the model of one
//! match and returns findings, metrics or both. It holds no state and
//! reaches nothing else, so the same match always gives the same results.

use crate::facts::MatchFacts;
use crate::finding::{Evidence, Finding, Flag};
use crate::metric::{Metric, MetricKind};
use crate::model::{Death, MatchModel};
use crate::table::TableSpec;

/// What a threshold is measured in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Seconds,
    /// The game's own units of distance.
    Units,
    Count,
    Health,
    Degrees,
    /// A part of a whole, from 0 to 1.
    Share,
}

/// A number a rule compares against, declared so that it can be shown,
/// explained and later tuned without touching the rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdSpec {
    /// Never renamed: a tuned value is stored under it.
    pub key: &'static str,
    pub default: f32,
    /// The range a tuned value may take.
    pub min: f32,
    pub max: f32,
    pub unit: Unit,
}

/// Everything a rule may read.
#[derive(Clone, Copy)]
pub struct RuleInput<'a> {
    pub facts: &'a MatchFacts,
    pub model: &'a MatchModel,
}

/// What a rule is, declared once beside it: what it is called, what it
/// reads, what it can raise and measure, and what it compares against.
#[derive(Debug)]
pub struct RuleSpec {
    /// Never renamed: findings and notes are keyed on it.
    pub key: &'static str,
    /// Bumped when the rule would flag a match differently, so that stored
    /// findings are known to be stale.
    pub version: u16,
    /// The stored tables the rule reads, itself or through the model.
    pub reads: &'static [&'static TableSpec],
    /// Every flag the rule can raise.
    pub flags: &'static [Flag],
    pub thresholds: &'static [ThresholdSpec],
    /// Every metric the rule can measure. Most rules measure none.
    pub metrics: &'static [MetricKind],
}

pub trait Rule: Sync {
    fn spec(&self) -> &'static RuleSpec;
    /// `limits` holds one value per declared threshold, in declared order.
    /// The severity of what comes back is the ranker's to set.
    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding>;
    /// One metric of each kind in `metrics` for each player it has
    /// something to count for, with the same limits as `run`.
    fn measure(&self, _input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Metric> {
        Vec::new()
    }
}

/// A finding about the player who died, hung on their death.
pub(crate) fn death_finding(flag: Flag, death: &Death, evidence: Vec<Evidence>) -> Finding {
    Finding {
        flag,
        player: death.victim,
        round: death.round,
        event: death.order,
        tick: death.tick,
        severity: 0.0,
        evidence,
    }
}
