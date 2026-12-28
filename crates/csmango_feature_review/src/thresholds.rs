use csmango_engine::{
    Distances, Finding, METRES_PER_UNIT, RULES, ThresholdSpec, Tuning, Unit, Words, rule_of,
    threshold_rows,
};

use crate::queue::plain;

#[derive(Clone, Debug, PartialEq)]
pub struct RuleThresholds {
    pub rule: &'static str,
    pub title: String,
    pub on: bool,
    pub flags_in_match: Option<usize>,
    pub thresholds: Vec<ThresholdLine>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThresholdLine {
    pub spec: &'static ThresholdSpec,
    pub meaning: String,
    pub value: f32,
    pub value_text: String,
    pub default_text: String,
    pub moved: bool,
}

pub struct ThresholdsAsked<'a> {
    pub tuning: &'a Tuning,
    pub findings: Option<&'a [Finding]>,
    pub words: &'a Words,
    pub distances: Distances,
}

pub fn rule_thresholds(asked: &ThresholdsAsked<'_>) -> Vec<RuleThresholds> {
    let ThresholdsAsked {
        tuning,
        findings,
        words,
        distances,
    } = *asked;
    let rows = threshold_rows(RULES, tuning);
    let mut rules: Vec<RuleThresholds> = Vec::new();
    for row in rows {
        let line = ThresholdLine {
            spec: row.spec,
            meaning: words.sentence(&plain(format!("threshold_{}", row.spec.key))),
            value: row.value,
            value_text: value_text(row.value, row.spec.unit, distances),
            default_text: value_text(row.spec.default, row.spec.unit, distances),
            moved: row.value.to_bits() != row.spec.default.to_bits(),
        };
        match rules.last_mut() {
            Some(last) if last.rule == row.rule => last.thresholds.push(line),
            Some(_) | None => rules.push(RuleThresholds {
                rule: row.rule,
                title: rule_title(row.rule, words),
                on: tuning.is_on(row.rule),
                flags_in_match: findings
                    .filter(|_| raises_flags(row.rule))
                    .map(|found| flags_of(row.rule, found)),
                thresholds: vec![line],
            }),
        }
    }
    rules
}

pub fn rule_title(rule: &str, words: &Words) -> String {
    words.sentence(&plain(format!("rule_{rule}")))
}

/// A rule that only measures, as the peek rule does, has no count of
/// flags to show.
pub fn raises_flags(rule: &str) -> bool {
    let named = RULES.iter().find(|known| known.spec().key == rule);
    named.is_some_and(|known| !known.spec().flags.is_empty())
}

fn flags_of(rule: &str, findings: &[Finding]) -> usize {
    let raised_by_rule = |finding: &&Finding| rule_of(finding.flag, RULES) == Some(rule);
    findings.iter().filter(raised_by_rule).count()
}

pub fn threshold_step(unit: Unit) -> f32 {
    unit.step()
}

/// A limit as shown, which for a distance may be in metres.
fn shown(value: f32, unit: Unit, distances: Distances) -> f32 {
    match (unit, distances) {
        (Unit::Units, Distances::Metres) => value * METRES_PER_UNIT,
        (Unit::Share, _) => value * 100.0,
        (Unit::Units, Distances::GameUnits)
        | (Unit::Seconds | Unit::Count | Unit::Health | Unit::Degrees, _) => value,
    }
}

fn shows_metres(unit: Unit, distances: Distances) -> bool {
    unit == Unit::Units && distances == Distances::Metres
}

pub fn value_text(value: f32, unit: Unit, distances: Distances) -> String {
    let word = unit_word(unit, distances);
    let number = box_text(value, unit, distances);
    match unit {
        Unit::Count => number,
        Unit::Degrees | Unit::Share => format!("{number}{word}"),
        Unit::Seconds | Unit::Units | Unit::Health => format!("{number} {word}"),
    }
}

/// The number a limit's box shows, without its unit: a share as a percent.
pub fn box_text(value: f32, unit: Unit, distances: Distances) -> String {
    let value = shown(value, unit, distances);
    if shows_metres(unit, distances) {
        return format!("{value:.1}");
    }
    match unit {
        // A jiggle's three quarters of a second would round away at one
        // place, so seconds keep a second place when they need it.
        Unit::Seconds => {
            let two = format!("{value:.2}");
            two.strip_suffix('0').unwrap_or(&two).to_owned()
        }
        Unit::Degrees => format!("{value:.1}"),
        Unit::Units | Unit::Count | Unit::Health | Unit::Share => format!("{value:.0}"),
    }
}

/// What goes after the number in a limit's box.
pub fn unit_word(unit: Unit, distances: Distances) -> &'static str {
    if shows_metres(unit, distances) {
        return "m";
    }
    match unit {
        Unit::Seconds => "s",
        Unit::Units => "units",
        Unit::Count => "",
        Unit::Health => "health",
        Unit::Degrees => "°",
        Unit::Share => "%",
    }
}

/// A limit as typed in its box, within what it can be set to. A comma
/// reads as a decimal point, as it is typed on many keyboards.
pub fn typed_limit(text: &str, spec: &ThresholdSpec, distances: Distances) -> Option<f32> {
    let typed: f32 = text.trim().replace(',', ".").parse().ok()?;
    if !typed.is_finite() {
        return None;
    }
    let value = typed / shown(1.0, spec.unit, distances);
    Some(value.clamp(spec.min, spec.max))
}

/// The step of a limit's box as shown: a tenth of a metre, or the unit's.
pub fn box_step(unit: Unit, distances: Distances) -> f32 {
    if shows_metres(unit, distances) {
        return 0.1;
    }
    shown(unit.step(), unit, distances)
}
