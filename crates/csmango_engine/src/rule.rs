use crate::facts::MatchFacts;
use crate::finding::{Evidence, Finding, Flag};
use crate::metric::{Metric, MetricKind};
use crate::model::{Death, MatchModel};
use crate::table::TableSpec;

/// What a threshold is measured in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Seconds,
    Units,
    Count,
    Health,
    Degrees,
    Share,
}

/// A number a rule compares against, declared so that it can be shown,
/// explained and later tuned without touching the rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdSpec {
    pub key: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
    pub unit: Unit,
}

#[derive(Clone, Copy)]
pub struct RuleInput<'a> {
    pub facts: &'a MatchFacts,
    pub model: &'a MatchModel,
}

#[derive(Debug)]
pub struct RuleSpec {
    pub key: &'static str,
    /// Bumped when the rule would flag a match differently, so that stored
    /// findings are known to be stale.
    pub version: u16,
    pub reads: &'static [&'static TableSpec],
    pub flags: &'static [Flag],
    pub thresholds: &'static [ThresholdSpec],
    pub metrics: &'static [MetricKind],
}

pub trait Rule: Sync {
    fn spec(&self) -> &'static RuleSpec;
    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding>;
    fn measure(&self, _input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Metric> {
        Vec::new()
    }
}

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
