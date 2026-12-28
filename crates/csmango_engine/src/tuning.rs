use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::rule::{FewerFlags, Rule, ThresholdSpec};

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

    /// Whether a rule runs. A rule turned off is kept in the same file as
    /// the limits, under a name no limit can have, so an older build reads
    /// it as a limit it does not know and passes it by.
    pub fn is_on(&self, rule: &str) -> bool {
        !self.values.contains_key(&kept_name(rule, OFF))
    }

    pub fn turn(&mut self, rule: &str, on: bool) {
        let name = kept_name(rule, OFF);
        if on {
            self.values.remove(&name);
        } else {
            self.values.insert(name, 1.0);
        }
    }

    /// The preset every limit of these rules stands at, if they all stand
    /// at one; otherwise the limits are the user's own.
    pub fn preset(&self, rules: &[&'static dyn Rule]) -> Option<Preset> {
        PRESETS.into_iter().find(|preset| {
            threshold_rows(rules, self).iter().all(|row| {
                (row.value - preset_value(*preset, row.spec)).abs() < row.spec.unit.step() / 2.0
            })
        })
    }

    /// Moves every limit of these rules to the preset, leaving which rules
    /// are on as it was.
    pub fn apply(&mut self, preset: Preset, rules: &[&'static dyn Rule]) {
        for rule in rules {
            let key = rule.spec().key;
            for spec in rule.spec().thresholds {
                let threshold = ThresholdOf { rule: key, spec };
                self.set(threshold, preset_value(preset, spec));
            }
        }
    }
}

/// The name a turned-off rule is kept under, beside its limits.
const OFF: &str = "off";

/// How far a preset moves a limit from its default toward the end that
/// flags less (Relaxed) or more (Strict): a quarter of the way, enough to
/// notice in a match and far from the ends where a rule stops meaning much.
const PRESET_SHARE: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Relaxed,
    Standard,
    Strict,
}

pub const PRESETS: [Preset; 3] = [Preset::Relaxed, Preset::Standard, Preset::Strict];

/// A limit under a preset, on its unit's steps so the box shows it plainly.
pub fn preset_value(preset: Preset, spec: &ThresholdSpec) -> f32 {
    let toward_fewer = match spec.fewer_flags {
        FewerFlags::Higher => spec.max,
        FewerFlags::Lower => spec.min,
        FewerFlags::Neither => return spec.default,
    };
    let toward_more = spec.min + spec.max - toward_fewer;
    let end = match preset {
        Preset::Relaxed => toward_fewer,
        Preset::Standard => return spec.default,
        Preset::Strict => toward_more,
    };
    let value = spec.default + (end - spec.default) * PRESET_SHARE;
    let step = spec.unit.step();
    let on_step = (value / step).round() * step;
    // A narrow range can round the move away; a preset still moves a step.
    let moved = if (on_step - spec.default).abs() < step / 2.0 {
        spec.default + step * (end - spec.default).signum()
    } else {
        on_step
    };
    moved.clamp(spec.min, spec.max)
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
