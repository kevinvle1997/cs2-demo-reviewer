use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::rule::{Rule, ThresholdSpec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tuning {
    values: BTreeMap<String, f32>,
}

pub static UNTUNED: Tuning = Tuning {
    values: BTreeMap::new(),
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdOf {
    pub rule: &'static str,
    pub spec: &'static ThresholdSpec,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdRow {
    pub rule: &'static str,
    pub spec: &'static ThresholdSpec,
    pub value: f32,
}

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
    pub fn value(&self, rule: &str, spec: &ThresholdSpec) -> f32 {
        self.values
            .get(&kept_name(rule, spec.key))
            .map_or(spec.default, |value| in_range(*value, spec))
    }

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

    pub fn forget(&mut self) {
        let Self { values } = self;
        values.clear();
    }

    pub fn is_untuned(&self) -> bool {
        self.values.is_empty()
    }
}

pub fn rule_limits(rule: &dyn Rule, tuning: &Tuning) -> Vec<f32> {
    let key = rule.spec().key;
    let limit = |spec: &ThresholdSpec| tuning.value(key, spec);
    rule.spec().thresholds.iter().map(limit).collect()
}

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
