use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use strum::{EnumIter, IntoEnumIterator};

use crate::facts::{PlayerFact, column};
use crate::maps::place_title;
use crate::table::{
    Column, ColumnKind, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec,
};
use crate::types::{PlayerSlot, Tick};
use crate::words::Message;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, EnumIter,
)]
#[serde(rename_all = "snake_case")]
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
    ForcedAlone,
    RifleWithoutArmor,
    DefuseTooLate,
    LostOnTime,
    DiedGrenadeOut,
}

pub fn flag_key(flag: Flag) -> &'static str {
    match flag {
        Flag::UntradedDeathIsolated => "untraded_death_isolated",
        Flag::UntradedDeathTeammateClose => "untraded_death_teammate_close",
        Flag::TeamFlash => "team_flash",
        Flag::TeamFlashDeath => "team_flash_death",
        Flag::FlashNoEffect => "flash_no_effect",
        Flag::HeNoEffect => "he_no_effect",
        Flag::RepeatedDeathSpot => "repeated_death_spot",
        Flag::ShotWhileMoving => "shot_while_moving",
        Flag::SprayDrift => "spray_drift",
        Flag::CrosshairFar => "crosshair_far",
        Flag::WhiffedDuel => "whiffed_duel",
        Flag::DiedFlashed => "died_flashed",
        Flag::DiedWithUtility => "died_with_utility",
        Flag::ForcedAlone => "forced_alone",
        Flag::RifleWithoutArmor => "rifle_without_armor",
        Flag::DefuseTooLate => "defuse_too_late",
        Flag::LostOnTime => "lost_on_time",
        Flag::DiedGrenadeOut => "died_grenade_out",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter)]
pub enum FlagTopic {
    Positioning,
    Utility,
    Aim,
    Decisions,
}

pub fn flag_topic(flag: Flag) -> FlagTopic {
    match flag {
        Flag::UntradedDeathIsolated
        | Flag::UntradedDeathTeammateClose
        | Flag::RepeatedDeathSpot
        | Flag::DiedFlashed
        | Flag::DiedGrenadeOut => FlagTopic::Positioning,
        Flag::TeamFlash
        | Flag::TeamFlashDeath
        | Flag::FlashNoEffect
        | Flag::HeNoEffect
        | Flag::DiedWithUtility => FlagTopic::Utility,
        Flag::ForcedAlone | Flag::RifleWithoutArmor | Flag::DefuseTooLate | Flag::LostOnTime => {
            FlagTopic::Decisions
        }
        Flag::ShotWhileMoving | Flag::SprayDrift | Flag::CrosshairFar | Flag::WhiffedDuel => {
            FlagTopic::Aim
        }
    }
}

fn flag_named(key: &str) -> Option<Flag> {
    Flag::iter().find(|flag| flag_key(*flag) == key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, EnumIter)]
#[serde(rename_all = "snake_case")]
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
    Spent,
    TeamSpent,
    BombTimeLeft,
    PlayersAlive,
    Holding,
}

pub fn evidence_key(kind: EvidenceKind) -> &'static str {
    match kind {
        EvidenceKind::Killer => "killer",
        EvidenceKind::TeammatesAlive => "teammates_alive",
        EvidenceKind::NearestTeammate => "nearest_teammate",
        EvidenceKind::TradeWindow => "trade_window",
        EvidenceKind::TeammatesBlinded => "teammates_blinded",
        EvidenceKind::LongestBlind => "longest_blind",
        EvidenceKind::DiedBlind => "died_blind",
        EvidenceKind::EnemiesBlinded => "enemies_blinded",
        EvidenceKind::LongestEnemyBlind => "longest_enemy_blind",
        EvidenceKind::EnemyDamage => "enemy_damage",
        EvidenceKind::DeathsHere => "deaths_here",
        EvidenceKind::Place => "place",
        EvidenceKind::Rounds => "rounds",
        EvidenceKind::Target => "target",
        EvidenceKind::ShotsFired => "shots_fired",
        EvidenceKind::ShotsHit => "shots_hit",
        EvidenceKind::MovingShots => "moving_shots",
        EvidenceKind::FastestShot => "fastest_shot",
        EvidenceKind::SprayBullets => "spray_bullets",
        EvidenceKind::OffAtStart => "off_at_start",
        EvidenceKind::OffAtEnd => "off_at_end",
        EvidenceKind::CrosshairOff => "crosshair_off",
        EvidenceKind::DuelLength => "duel_length",
        EvidenceKind::BlindLeft => "blind_left",
        EvidenceKind::FlashedBy => "flashed_by",
        EvidenceKind::UnusedGrenades => "unused_grenades",
        EvidenceKind::UnusedValue => "unused_value",
        EvidenceKind::Spent => "spent",
        EvidenceKind::TeamSpent => "team_spent",
        EvidenceKind::BombTimeLeft => "bomb_time_left",
        EvidenceKind::PlayersAlive => "players_alive",
        EvidenceKind::Holding => "holding",
    }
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

pub fn seconds_measure(seconds: f32) -> Measure {
    Measure::Millis((seconds.max(0.0) * 1000.0).round() as u32)
}

pub fn degrees_measure(degrees: f32) -> Measure {
    Measure::Degrees((degrees.max(0.0) * 10.0).round() as u32)
}

pub fn units_measure(units: f32) -> Measure {
    Measure::Units(units.max(0.0).round() as u32)
}

/// One measured value behind a finding, with the threshold it was held
/// against when there was one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub what: EvidenceKind,
    pub value: Measure,
    pub limit: Option<Measure>,
}

/// A measured value as evidence, held against no limit.
pub(crate) fn evidence(what: EvidenceKind, value: Measure) -> Evidence {
    Evidence {
        what,
        value,
        limit: None,
    }
}

/// A measured value as evidence, with the threshold it was held against.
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
    pub event: u16,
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
    let ints = |value: fn(&Finding) -> i32| Column::Ints(findings.iter().map(value).collect());
    let evidence_json = |finding: &Finding| {
        serde_json::to_string(&finding.evidence).expect("evidence holds only text and numbers")
    };
    let group = vec![
        Column::Texts(
            findings
                .iter()
                .map(|finding| flag_key(finding.flag).to_owned())
                .collect(),
        ),
        ints(|finding| i32::from(finding.player.0)),
        ints(|finding| i32::from(finding.round)),
        ints(|finding| i32::from(finding.event)),
        ints(|finding| finding.tick.0),
        Column::Floats(findings.iter().map(|finding| finding.severity).collect()),
        Column::Texts(findings.iter().map(evidence_json).collect()),
    ];
    StoredTable {
        spec: &FINDINGS,
        groups: vec![group],
    }
}

pub(crate) fn findings_from(group: RowGroup) -> Result<Vec<Finding>, Damage> {
    let mut reading = Reading::of(group);
    let flags = reading.texts()?;
    let (players, rounds) = (reading.ints()?, reading.ints()?);
    let (events, ticks) = (reading.ints()?, reading.ints()?);
    let (severities, evidence) = (reading.floats()?, reading.texts()?);
    let small = |number: i32| u16::try_from(number).map_err(|_| Damage("a finding's number"));
    (0..flags.len())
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
