use crate::facts::MatchFacts;
use crate::finding::{Evidence, Finding, Flag, FlagTopic};
use crate::metric::{Metric, MetricKind};
use crate::model::{Death, MatchModel};
use crate::table::TableSpec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Seconds,
    Units,
    Count,
    Health,
    Degrees,
    Share,
}

impl Unit {
    /// The smallest move of a limit worth making in this unit.
    pub fn step(self) -> f32 {
        match self {
            Self::Seconds => 0.1,
            Self::Units => 10.0,
            Self::Count | Self::Health => 1.0,
            Self::Degrees => 0.5,
            Self::Share => 0.01,
        }
    }
}

/// Which way a limit moves to flag less, so a preset can loosen or tighten
/// every rule at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FewerFlags {
    Higher,
    Lower,
    /// The limit sorts what is flagged, or measures, and flags no less
    /// either way.
    Neither,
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
    pub fewer_flags: FewerFlags,
}

/// What a flag says of a play, which decides where it goes. A mistake is
/// queued for review, judged, counted and offered as a habit. A good play
/// is none of those: it is kept apart from the first list on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlagKind {
    Mistake {
        topic: FlagTopic,
        /// Whether it happened in a fight the aim view can show.
        in_a_fight: bool,
    },
    Highlight,
}

/// One flag a rule raises, with what only its rule knows of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagSpec {
    pub flag: Flag,
    /// How much it counts against the other flags of its kind: what a list
    /// of them is ordered by.
    pub weight: f32,
    pub kind: FlagKind,
}

impl FlagSpec {
    pub const fn mistake(flag: Flag, topic: FlagTopic, weight: f32) -> Self {
        let in_a_fight = false;
        Self {
            flag,
            weight,
            kind: FlagKind::Mistake { topic, in_a_fight },
        }
    }

    pub const fn in_a_fight(self) -> Self {
        let kind = match self.kind {
            FlagKind::Mistake { topic, .. } => FlagKind::Mistake {
                topic,
                in_a_fight: true,
            },
            FlagKind::Highlight => FlagKind::Highlight,
        };
        Self { kind, ..self }
    }

    pub const fn highlight(flag: Flag, weight: f32) -> Self {
        Self {
            flag,
            weight,
            kind: FlagKind::Highlight,
        }
    }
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
    pub flags: &'static [FlagSpec],
    pub thresholds: &'static [ThresholdSpec],
    pub metrics: &'static [MetricKind],
}

impl RuleSpec {
    pub fn flag(&self, flag: Flag) -> Option<&'static FlagSpec> {
        self.flags.iter().find(|spec| spec.flag == flag)
    }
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
