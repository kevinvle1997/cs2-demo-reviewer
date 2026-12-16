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
    pub tables: Vec<TableEntry>,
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
        tables: Vec::new(),
    }
}

/// Whether a stored match can be used as it is.
pub fn is_current(manifest: &Manifest, today: &DecodeStamp) -> bool {
    manifest.schema_version == SCHEMA_VERSION && manifest.decode == *today
}

/// What an import does with a demo, worked out before it does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportPlan {
    /// Store the demo if it is new, then decode it and store its tables.
    Decode,
    /// The match is stored and current: nothing to do.
    Keep,
}

pub fn plan_import(stored: Option<&Manifest>, today: &DecodeStamp) -> ImportPlan {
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
