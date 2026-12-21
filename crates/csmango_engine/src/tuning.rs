//! The user's own thresholds. A rule declares each number it compares
//! against with a default and a range; the user may move any of them
//! inside that range, and every rule then runs with the moved value.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::rule::{Rule, ThresholdSpec};

/// The thresholds the user moved, by rule and threshold key. One left at
/// its default is not kept, so a default that changes in a later version
/// reaches everyone who never touched it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tuning {
    values: BTreeMap<String, f32>,
}

/// The tuning of someone who has moved nothing.
pub static UNTUNED: Tuning = Tuning {
    values: BTreeMap::new(),
};

/// One threshold of one rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdOf {
    pub rule: &'static str,
    pub spec: &'static ThresholdSpec,
}

/// One threshold as the thresholds page shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdRow {
    pub rule: &'static str,
    pub spec: &'static ThresholdSpec,
    /// What the rule runs with: the user's value, or the default.
    pub value: f32,
}

/// What a threshold is kept under. Keys are never renamed, so neither is this.
fn kept_name(rule: &str, threshold: &str) -> String {
    format!("{rule}.{threshold}")
}

/// A value from the file is held to the range the rule declares today: a
/// file edited by hand, or a range narrowed since, never reaches a rule.
fn in_range(value: f32, spec: &ThresholdSpec) -> f32 {
    if !value.is_finite() {
        return spec.default;
    }
    value.clamp(spec.min, spec.max)
}

impl Tuning {
    /// What a rule's threshold runs with.
    pub fn value(&self, rule: &str, spec: &ThresholdSpec) -> f32 {
        self.values
            .get(&kept_name(rule, spec.key))
            .map_or(spec.default, |value| in_range(*value, spec))
    }

    /// Moves one threshold, held to its range. Moving it back to its
    /// default forgets it.
    pub fn set(&mut self, threshold: ThresholdOf, value: f32) {
        let ThresholdOf { rule, spec } = threshold;
        let value = in_range(value, spec);
        let name = kept_name(rule, spec.key);
        let is_default = (value - spec.default).abs() <= f32::EPSILON * spec.default.abs().max(1.0);
        if is_default {
            self.values.remove(&name);
            return;
        }
        self.values.insert(name, value);
    }

    /// Puts every threshold of every rule back to its default.
    pub fn forget(&mut self) {
        let Self { values } = self;
        values.clear();
    }

    pub fn is_untuned(&self) -> bool {
        self.values.is_empty()
    }
}

/// The limits a rule runs with, one per declared threshold, in declared order.
pub fn rule_limits(rule: &dyn Rule, tuning: &Tuning) -> Vec<f32> {
    let key = rule.spec().key;
    let limit = |spec: &ThresholdSpec| tuning.value(key, spec);
    rule.spec().thresholds.iter().map(limit).collect()
}

/// Every threshold of every rule, in the rule list's order.
pub fn threshold_rows(rules: &[&'static dyn Rule], tuning: &Tuning) -> Vec<ThresholdRow> {
    let rows_of = |rule: &&'static dyn Rule| {
        let key = rule.spec().key;
        rule.spec().thresholds.iter().map(move |spec| ThresholdRow {
            rule: key,
            spec,
            value: tuning.value(key, spec),
        })
    };
    rules.iter().flat_map(rows_of).collect()
}
