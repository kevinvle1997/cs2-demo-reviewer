use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use strum::{EnumIter, IntoEnumIterator, IntoStaticStr};

use crate::facts::{PlayerFact, column, floats, ints, one_group, texts};
use crate::maps::place_title;
use crate::table::{ColumnKind, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec};
use crate::types::{PlayerSlot, Tick};
use crate::words::Message;

/// A flag is kept under its name here in snake case, in a stored match
/// and in the user's own files alike: a variant is never renamed.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    EnumIter,
    IntoStaticStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Flag {
    UntradedDeathIsolated,
    UntradedDeathTeammateClose,
    TeamFlash,
    TeamFlashDeath,
    FlashNoEffect,
    HeNoEffect,
    RepeatedDeathSpot,
    ShotWhileMoving,
    SprayDrift,
    CrosshairFar,
    WhiffedDuel,
    DiedFlashed,
    DiedWithUtility,
    DiedGrenadeOut,
}

pub fn flag_key(flag: Flag) -> &'static str {
    flag.into()
}

/// The kind a verdict names a flag by. A rule that tells one event's kind
/// by a threshold (how far the nearest teammate was, whether a flashed
/// teammate died) raises it as one kind or the other, so a retune can move
/// an event across and the verdict given on it goes along.
pub fn judged_as(flag: Flag) -> Flag {
    match flag {
        Flag::UntradedDeathIsolated | Flag::UntradedDeathTeammateClose => {
            Flag::UntradedDeathIsolated
        }
        Flag::TeamFlash | Flag::TeamFlashDeath => Flag::TeamFlash,
        Flag::FlashNoEffect => Flag::FlashNoEffect,
        Flag::HeNoEffect => Flag::HeNoEffect,
        Flag::RepeatedDeathSpot => Flag::RepeatedDeathSpot,
        Flag::ShotWhileMoving => Flag::ShotWhileMoving,
        Flag::SprayDrift => Flag::SprayDrift,
        Flag::CrosshairFar => Flag::CrosshairFar,
        Flag::WhiffedDuel => Flag::WhiffedDuel,
        Flag::DiedFlashed => Flag::DiedFlashed,
        Flag::DiedWithUtility => Flag::DiedWithUtility,
        Flag::DiedGrenadeOut => Flag::DiedGrenadeOut,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter)]
pub enum FlagTopic {
    Positioning,
    Utility,
    Aim,
}

pub fn flag_named(key: &str) -> Option<Flag> {
    Flag::iter().find(|flag| flag_key(*flag) == key)
}

/// Kinds of flag an earlier version raised and this one does not. Stored
/// matches and the user's own files may still name them: they are left
/// out when read, never taken as damage.
const RETIRED_FLAGS: [&str; 4] = [
    "forced_alone",
    "rifle_without_armor",
    "defuse_too_late",
    "lost_on_time",
];

pub(crate) fn is_retired(key: &str) -> bool {
    RETIRED_FLAGS.contains(&key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, EnumIter, IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum EvidenceKind {
    Killer,
    TeammatesAlive,
    NearestTeammate,
    TradeWindow,
    TeammatesBlinded,
    LongestBlind,
    DiedBlind,
    EnemiesBlinded,
    LongestEnemyBlind,
    EnemyDamage,
    DeathsHere,
    Place,
    Rounds,
    Target,
    ShotsFired,
    ShotsHit,
    MovingShots,
    FastestShot,
    SprayBullets,
    OffAtStart,
    OffAtEnd,
    CrosshairOff,
    DuelLength,
    BlindLeft,
    FlashedBy,
    UnusedGrenades,
    UnusedValue,
    Holding,
}

pub fn evidence_key(kind: EvidenceKind) -> &'static str {
    kind.into()
}

/// A measured value with its unit. Whole numbers only, so that a finding
/// reads back from disk exactly as it was written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    Millis(u32),
    Units(u32),
    Count(u32),
    Health(u32),
    Player(PlayerSlot),
    Text(String),
    Rounds(Vec<u16>),
    Degrees(u32),
}

pub(crate) fn seconds_measure(seconds: f32) -> Measure {
    Measure::Millis((seconds.max(0.0) * 1000.0).round() as u32)
}

pub(crate) fn degrees_measure(degrees: f32) -> Measure {
    Measure::Degrees((degrees.max(0.0) * 10.0).round() as u32)
}

pub(crate) fn units_measure(units: f32) -> Measure {
    Measure::Units(units.max(0.0).round() as u32)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub what: EvidenceKind,
    pub value: Measure,
    pub limit: Option<Measure>,
}

pub(crate) fn evidence(what: EvidenceKind, value: Measure) -> Evidence {
    Evidence {
        what,
        value,
        limit: None,
    }
}

pub(crate) fn evidence_against(what: EvidenceKind, value: Measure, limit: Measure) -> Evidence {
    Evidence {
        what,
        value,
        limit: Some(limit),
    }
}

pub(crate) fn count_measure(number: usize) -> Measure {
    Measure::Count(u32::try_from(number).unwrap_or(u32::MAX))
}

pub(crate) fn count_evidence(what: EvidenceKind, number: usize) -> Evidence {
    evidence(what, count_measure(number))
}

pub(crate) fn player_evidence(what: EvidenceKind, player: PlayerSlot) -> Evidence {
    evidence(what, Measure::Player(player))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub flag: Flag,
    pub player: PlayerSlot,
    pub round: u16,
    /// Where the event stands in the list its rule read it from. It orders
    /// a round's flags and names a clip. It does not name the flag: a list
    /// is numbered again at every decode.
    pub event: u16,
    /// The tick of the event the flag is about: the kill, the grenade
    /// going off, the first bullet. With the flag, the player and the
    /// round it names the flag for good, so a verdict finds it again.
    /// Another moment worth showing belongs in the evidence.
    pub tick: Tick,
    pub severity: f32,
    pub evidence: Vec<Evidence>,
}

pub fn evidence_message(evidence: &Evidence, players: &[PlayerFact]) -> Message {
    let mut facts = BTreeMap::new();
    let value = measure_text(&evidence.value, players);
    let value = if evidence.what == EvidenceKind::Place {
        place_title(&value)
    } else {
        value
    };
    facts.insert("value".to_owned(), value);
    if let Some(limit) = &evidence.limit {
        facts.insert("limit".to_owned(), measure_text(limit, players));
    }
    Message {
        key: format!("evidence_{}", evidence_key(evidence.what)),
        facts,
    }
}

fn measure_text(measure: &Measure, players: &[PlayerFact]) -> String {
    match measure {
        Measure::Millis(millis) => format!("{:.1}", f64::from(*millis) / 1000.0),
        Measure::Degrees(tenths) => format!("{:.1}", f64::from(*tenths) / 10.0),
        Measure::Units(number) | Measure::Count(number) | Measure::Health(number) => {
            number.to_string()
        }
        Measure::Player(slot) => players.get(usize::from(slot.0)).map_or_else(
            || format!("player {}", slot.0 + 1),
            |player| player.name.clone(),
        ),
        Measure::Text(text) => text.clone(),
        Measure::Rounds(rounds) => {
            let numbers: Vec<String> = rounds.iter().map(u16::to_string).collect();
            numbers.join(", ")
        }
    }
}

pub(crate) static FINDINGS: TableSpec = TableSpec {
    file: "findings.parquet",
    columns: &[
        column("flag", ColumnKind::Texts, Packing::Dictionary),
        column("player", ColumnKind::Ints, Packing::Plain),
        column("round", ColumnKind::Ints, Packing::Plain),
        column("event", ColumnKind::Ints, Packing::Plain),
        column("tick", ColumnKind::Ints, Packing::Plain),
        column("severity", ColumnKind::Floats, Packing::Plain),
        column("evidence", ColumnKind::Texts, Packing::Plain),
    ],
};

pub(crate) fn findings_table(findings: &[Finding]) -> StoredTable {
    let evidence_json = |finding: &Finding| {
        serde_json::to_string(&finding.evidence).expect("evidence holds only text and numbers")
    };
    let group = vec![
        texts(findings, |finding| flag_key(finding.flag).to_owned()),
        ints(findings, |finding| i32::from(finding.player.0)),
        ints(findings, |finding| i32::from(finding.round)),
        ints(findings, |finding| i32::from(finding.event)),
        ints(findings, |finding| finding.tick.0),
        floats(findings, |finding| finding.severity),
        texts(findings, evidence_json),
    ];
    one_group(&FINDINGS, group)
}

pub(crate) fn findings_from(group: RowGroup) -> Result<Vec<Finding>, Damage> {
    let mut reading = Reading::of(group);
    let flags = reading.texts()?;
    let (players, rounds) = (reading.ints()?, reading.ints()?);
    let (events, ticks) = (reading.ints()?, reading.ints()?);
    let (severities, evidence) = (reading.floats()?, reading.texts()?);
    let small = |number: i32| u16::try_from(number).map_err(|_| Damage("a finding's number"));
    (0..flags.len())
        .filter(|row| !is_retired(&flags[*row]))
        .map(|row| {
            Ok(Finding {
                flag: flag_named(&flags[row]).ok_or(Damage("a flag this version does not know"))?,
                player: PlayerSlot(
                    u8::try_from(players[row]).map_err(|_| Damage("a finding's player"))?,
                ),
                round: small(rounds[row])?,
                event: small(events[row])?,
                tick: Tick(ticks[row]),
                severity: severities[row],
                evidence: serde_json::from_str(&evidence[row])
                    .map_err(|_| Damage("a finding's evidence"))?,
            })
        })
        .collect()
}
