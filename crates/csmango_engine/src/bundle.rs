use serde::{Deserialize, Serialize};

use crate::constants::SCHEMA_VERSION;
use crate::driver::DriverBuild;
use crate::types::{GameBuild, MatchId};

/// What a stored match holds and what made it. Writing this file is the
/// commit: a bundle without one was never finished.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub match_id: MatchId,
    pub map: String,
    pub decode: DecodeStamp,
    /// The rules that made the stored findings, each with its version.
    #[serde(default)]
    pub rules: Vec<RuleStamp>,
    pub tables: Vec<TableEntry>,
}

/// Which version of a rule made a stored match's findings, and with which
/// thresholds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleStamp {
    pub key: String,
    pub version: u16,
    /// One per declared threshold, in declared order. A match stored before
    /// thresholds were stamped has none, so it reads as stale.
    #[serde(default)]
    pub limits: Vec<f32>,
}

/// What the decode stage's output depends on. A stored match whose stamp
/// differs from today's is stale and is decoded again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecodeStamp {
    pub driver_version: String,
    pub parser_commit: String,
    pub game_build: GameBuild,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableEntry {
    pub file: String,
    pub columns: Vec<String>,
    pub rows: u64,
    pub bytes: u64,
    /// BLAKE3 of the file, in hex.
    pub digest: String,
}

pub fn decode_stamp(build: &DriverBuild, game_build: GameBuild) -> DecodeStamp {
    DecodeStamp {
        driver_version: build.driver_version.to_owned(),
        parser_commit: build.parser_commit.to_owned(),
        game_build,
    }
}

pub fn new_manifest(match_id: MatchId, map: &str, decode: DecodeStamp) -> Manifest {
    Manifest {
        schema_version: SCHEMA_VERSION,
        match_id,
        map: map.to_owned(),
        decode,
        rules: Vec::new(),
        tables: Vec::new(),
    }
}

/// What today's build would stamp on a match: its decode and its rules.
#[derive(Clone, Debug, PartialEq)]
pub struct Today {
    pub decode: DecodeStamp,
    pub rules: Vec<RuleStamp>,
}

/// Whether a stored match can be used as it is. A match found by other
/// rules, or other versions of them, is analysed again like one decoded
/// by another parser.
pub fn is_current(manifest: &Manifest, today: &Today) -> bool {
    manifest.schema_version == SCHEMA_VERSION
        && manifest.decode == today.decode
        && manifest.rules == today.rules
}

/// What an import does with a demo, worked out before it does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportPlan {
    /// Store the demo if it is new, then decode it and store its tables.
    Decode,
    /// The match is stored and current: nothing to do.
    Keep,
}

pub fn plan_import(stored: Option<&Manifest>, today: &Today) -> ImportPlan {
    let is_stored_and_current = stored.is_some_and(|manifest| is_current(manifest, today));
    if is_stored_and_current {
        return ImportPlan::Keep;
    }
    ImportPlan::Decode
}

pub fn manifest_json(manifest: &Manifest) -> String {
    serde_json::to_string_pretty(manifest).expect("a Manifest holds only text and numbers")
}

/// `None` for a file that is not a manifest this version can read, which is
/// treated the same as no manifest: the match is decoded again.
pub fn manifest_from_json(json: &str) -> Option<Manifest> {
    serde_json::from_str(json).ok()
}

/// What catching a stored match up does, worked out before it does it.
#[derive(Clone, Debug, PartialEq)]
pub enum CatchUpPlan {
    Keep,
    /// The tables are as today's build would decode them; only the rules
    /// run again. Holds the decode stamp the bundle keeps.
    Analyze(DecodeStamp),
    /// Rebuild the bundle from the stored demo.
    Decode,
}

pub fn plan_catch_up(
    stored: Option<&Manifest>,
    build: &DriverBuild,
    rules: &[RuleStamp],
) -> CatchUpPlan {
    let Some(manifest) = stored else {
        return CatchUpPlan::Decode;
    };
    let today = decode_stamp(build, manifest.decode.game_build);
    let decoded_as_today = manifest.schema_version == SCHEMA_VERSION && manifest.decode == today;
    if !decoded_as_today {
        return CatchUpPlan::Decode;
    }
    if manifest.rules == rules {
        return CatchUpPlan::Keep;
    }
    CatchUpPlan::Analyze(today)
}
