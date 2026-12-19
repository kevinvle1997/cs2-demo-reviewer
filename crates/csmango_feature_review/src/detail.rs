//! A flag opened in the queue: one line on why it matters, its numbers as
//! short tiles, and the rest of its evidence (who, where) as short lines.

use csmango_engine::{
    Evidence, EvidenceKind, Finding, Measure, OpenMatch, Words, evidence_key, evidence_message,
};

use crate::queue::plain;

/// One number of a flag's evidence, as a tile shows it: "777 u", "to
/// nearest mate", "limit 750 u".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceTile {
    pub value: String,
    pub label: String,
    pub limit: Option<String>,
}

/// What an opened flag shows under its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagDetail {
    /// Why the flag matters, in one sentence.
    pub why: String,
    /// Its numbers, in the order the rule gave them.
    pub tiles: Vec<EvidenceTile>,
    /// What is not a number: who killed, where, what was in hand.
    pub lines: Vec<String>,
}

pub fn flag_detail(finding: &Finding, open: &OpenMatch, words: &Words) -> FlagDetail {
    let why = words.sentence(&plain(format!("flag_{}_why", flag_key(finding))));
    let (numbers, others): (Vec<&Evidence>, Vec<&Evidence>) = finding
        .evidence
        .iter()
        .partition(|evidence| is_number(evidence));
    FlagDetail {
        why,
        tiles: numbers
            .into_iter()
            .map(|evidence| tile(evidence, open, words))
            .collect(),
        lines: others
            .into_iter()
            .map(|evidence| words.sentence(&evidence_message(evidence, &open.players)))
            .collect(),
    }
}

fn flag_key(finding: &Finding) -> &'static str {
    csmango_engine::flag_key(finding.flag)
}

/// Names, places and lists of rounds read as words, not as tiles.
fn is_number(evidence: &Evidence) -> bool {
    match evidence.value {
        Measure::Millis(_)
        | Measure::Units(_)
        | Measure::Count(_)
        | Measure::Health(_)
        | Measure::Degrees(_) => true,
        Measure::Player(_) | Measure::Text(_) | Measure::Rounds(_) => false,
    }
}

fn tile(evidence: &Evidence, open: &OpenMatch, words: &Words) -> EvidenceTile {
    let said = evidence_message(evidence, &open.players);
    let unit = unit_of(evidence);
    let with_unit = |number: &String| with_unit(number, unit);
    let label = words.sentence(&plain(format!("tile_{}", evidence_key(evidence.what))));
    EvidenceTile {
        value: said.facts.get("value").map(with_unit).unwrap_or_default(),
        label,
        limit: said
            .facts
            .get("limit")
            .map(|limit| words.sentence(&limit_message(&with_unit(limit)))),
    }
}

fn limit_message(limit: &str) -> csmango_engine::Message {
    let mut message = plain("tile_limit".to_owned());
    message.facts.insert("limit".to_owned(), limit.to_owned());
    message
}

/// The unit a tile writes after its number. Money goes before it.
#[derive(Clone, Copy)]
enum Unit {
    After(&'static str),
    /// A sign written against the number: "12.5°".
    Against(&'static str),
    Dollars,
    None,
}

fn with_unit(number: &str, unit: Unit) -> String {
    match unit {
        Unit::After(after) => format!("{number} {after}"),
        Unit::Against(sign) => format!("{number}{sign}"),
        Unit::Dollars => format!("${number}"),
        Unit::None => number.to_owned(),
    }
}

fn unit_of(evidence: &Evidence) -> Unit {
    if matches!(
        evidence.what,
        EvidenceKind::UnusedValue | EvidenceKind::Spent | EvidenceKind::TeamSpent
    ) {
        return Unit::Dollars;
    }
    match evidence.value {
        Measure::Millis(_) => Unit::After("s"),
        Measure::Units(_) if evidence.what == EvidenceKind::FastestShot => Unit::After("u/s"),
        Measure::Units(_) => Unit::After("u"),
        Measure::Health(_) => Unit::After("hp"),
        Measure::Degrees(_) => Unit::Against("°"),
        Measure::Count(_) | Measure::Player(_) | Measure::Text(_) | Measure::Rounds(_) => {
            Unit::None
        }
    }
}
