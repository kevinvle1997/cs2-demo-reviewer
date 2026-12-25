use serde::{Deserialize, Serialize};

use crate::constants::SCHEMA_VERSION;
use crate::driver::{DriverBuild, Failed};
use crate::problem::Problem;
use crate::types::{GameBuild, MatchId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub match_id: MatchId,
    pub map: String,
    pub decode: DecodeStamp,
    #[serde(default)]
    pub rules: Vec<RuleStamp>,
    pub tables: Vec<TableEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleStamp {
    pub key: String,
    pub version: u16,
    // Manifests written before thresholds were stamped are on users' disks; they read as stale.
    #[serde(default)]
    pub limits: Vec<f32>,
}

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

#[derive(Clone, Debug, PartialEq)]
pub struct Today {
    pub decode: DecodeStamp,
    pub rules: Vec<RuleStamp>,
}

pub fn is_current(manifest: &Manifest, today: &Today) -> bool {
    manifest.schema_version == SCHEMA_VERSION
        && manifest.decode == today.decode
        && manifest.rules == today.rules
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportPlan {
    Decode,
    Keep,
}

pub(crate) fn plan_import(stored: Option<&Manifest>, today: &Today) -> ImportPlan {
    let is_stored_and_current = stored.is_some_and(|manifest| is_current(manifest, today));
    if is_stored_and_current {
        return ImportPlan::Keep;
    }
    ImportPlan::Decode
}

pub fn manifest_json(manifest: &Manifest) -> String {
    serde_json::to_string_pretty(manifest).expect("a Manifest holds only text and numbers")
}

pub fn manifest_from_json(json: &str) -> Result<Manifest, Failed> {
    serde_json::from_str(json)
        .map_err(|error| Failed::said(Problem::StoredMatchDamaged, error.to_string()))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CatchUpPlan {
    Keep,
    Analyze(DecodeStamp),
    Decode,
}

pub(crate) fn plan_catch_up(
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
