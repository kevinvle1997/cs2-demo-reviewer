use csmango_engine::{Finding, RULES, ThresholdSpec, Tuning, Unit, Words, rule_of, threshold_rows};

use crate::queue::plain;

/// One rule on the thresholds page: its name, how many flags it raised in
/// the open match, and each number it compares against.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleThresholds {
    pub rule: &'static str,
    pub title: String,
    /// `None` when no match is open.
    pub flags_in_match: Option<usize>,
    pub thresholds: Vec<ThresholdLine>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThresholdLine {
    pub spec: &'static ThresholdSpec,
    /// What the threshold decides, in the user's language.
    pub meaning: String,
    pub value: f32,
    pub value_text: String,
    pub default_text: String,
    pub moved: bool,
}

/// Every rule that has a threshold, in the rule list's order. `findings`
/// are the open match's, made with `tuning`.
pub fn rule_thresholds(
    tuning: &Tuning,
    findings: Option<&[Finding]>,
    words: &Words,
) -> Vec<RuleThresholds> {
    let rows = threshold_rows(RULES, tuning);
    let mut rules: Vec<RuleThresholds> = Vec::new();
    for row in rows {
        let line = ThresholdLine {
            spec: row.spec,
            meaning: words.sentence(&plain(format!("threshold_{}", row.spec.key))),
            value: row.value,
            value_text: value_text(row.value, row.spec.unit),
            default_text: value_text(row.spec.default, row.spec.unit),
            moved: row.value.to_bits() != row.spec.default.to_bits(),
        };
        match rules.last_mut() {
            Some(last) if last.rule == row.rule => last.thresholds.push(line),
            Some(_) | None => rules.push(RuleThresholds {
                rule: row.rule,
                title: words.sentence(&plain(format!("rule_{}", row.rule))),
                flags_in_match: findings.map(|found| flags_of(row.rule, found)),
                thresholds: vec![line],
            }),
        }
    }
    rules
}

fn flags_of(rule: &str, findings: &[Finding]) -> usize {
    let raised_by_rule = |finding: &&Finding| rule_of(finding.flag, RULES) == Some(rule);
    findings.iter().filter(raised_by_rule).count()
}

/// How far one step of a slider moves a threshold: as fine as the
/// demo's own numbers are worth reading.
pub fn threshold_step(unit: Unit) -> f32 {
    match unit {
        Unit::Seconds => 0.1,
        Unit::Units => 10.0,
        Unit::Count | Unit::Health => 1.0,
        Unit::Degrees => 0.5,
        Unit::Share => 0.01,
    }
}

pub fn value_text(value: f32, unit: Unit) -> String {
    match unit {
        Unit::Seconds => format!("{value:.1} s"),
        Unit::Units => format!("{value:.0} units"),
        Unit::Count => format!("{value:.0}"),
        Unit::Health => format!("{value:.0} health"),
        Unit::Degrees => format!("{value:.1}°"),
        Unit::Share => format!("{:.0}%", value * 100.0),
    }
}
