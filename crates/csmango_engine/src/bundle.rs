use serde::{Deserialize, Serialize};

use crate::constants::{DECODE_VERSION, SCHEMA_VERSION};
use crate::driver::{DriverBuild, Failed};
use crate::problem::Problem;
use crate::table::TableSpec;
use crate::types::{GameBuild, MatchId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub match_id: MatchId,
    pub map: String,
    pub decode: DecodeStamp,
    #[serde(default)]
    pub rules: Vec<RuleStamp>,
    /// How many times the flags were made again over these facts. The two
    /// flag tables carry it in their file names, so a pass writes beside
    /// the pair in use and never over it.
    #[serde(default)]
    pub flag_pass: u32,
    pub tables: Vec<TableEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleStamp {
    pub key: String,
    pub version: u32,
    // Manifests written before thresholds were stamped are on users' disks; they read as stale.
    #[serde(default)]
    pub limits: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecodeStamp {
    /// `DECODE_VERSION` when the demo was decoded: the one part that is
    /// compared. The manifests from before it was kept were decoded by 1.
    #[serde(default = "first_decode_version")]
    pub version: u32,
    // The rest is a record of what read the demo. A parser copy that only
    // learned a newer game reads an older demo as before, so none of it
    // says that a match is behind.
    pub driver_version: String,
    pub parser_commit: String,
    pub game_build: GameBuild,
}

fn first_decode_version() -> u32 {
    1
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
        version: DECODE_VERSION,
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
        flag_pass: 0,
        tables: Vec::new(),
    }
}

/// How a stored match stands against this build and the user's limits.
/// Every place that asks whether a match is up to date asks `standing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Stored as this build would store it today.
    Current,
    /// Its facts are today's. Its flags were made by other rules or limits.
    Reanalyze,
    /// It reads, but this build makes other facts of its demo.
    Redecode,
    /// Its tables have another shape than this build reads.
    Unreadable,
}

/// The parts of a manifest that say how its match stands. `standing`
/// compares these and the index keeps their digest, so the two can never
/// come to disagree about what "up to date" is.
#[derive(Serialize)]
struct Compared<'a> {
    schema_version: u32,
    decode_version: u32,
    rules: &'a [RuleStamp],
}

impl Manifest {
    /// Whether this build reads the match's tables at all.
    pub(crate) fn reads_here(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
    }

    fn compared(&self) -> Compared<'_> {
        Compared {
            schema_version: self.schema_version,
            decode_version: self.decode.version,
            rules: &self.rules,
        }
    }
}

fn compared_today(rules: &[RuleStamp]) -> Compared<'_> {
    Compared {
        schema_version: SCHEMA_VERSION,
        decode_version: DECODE_VERSION,
        rules,
    }
}

/// `rules` are today's stamps: the rules of this build with the user's
/// limits.
pub fn standing(stored: &Manifest, rules: &[RuleStamp]) -> Standing {
    let (kept, today) = (stored.compared(), compared_today(rules));
    if !stored.reads_here() {
        return Standing::Unreadable;
    }
    if kept.decode_version != today.decode_version {
        return Standing::Redecode;
    }
    if kept.rules != today.rules {
        return Standing::Reanalyze;
    }
    Standing::Current
}

fn stamp(compared: &Compared<'_>) -> String {
    serde_json::to_string(compared).expect("a stamp holds only text and numbers")
}

/// What a stored match was made with, as one text. Two matches with the
/// same text stand the same against any build.
pub(crate) fn stamp_of(stored: &Manifest) -> String {
    stamp(&stored.compared())
}

/// The text a match stored today, under these rule stamps, would have.
pub(crate) fn stamp_today(rules: &[RuleStamp]) -> String {
    stamp(&compared_today(rules))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportPlan {
    Decode,
    Keep,
}

/// An import has the demo in hand, so whatever is behind is decoded again.
pub(crate) fn plan_import(stored: Option<&Manifest>, rules: &[RuleStamp]) -> ImportPlan {
    match stored.map(|manifest| standing(manifest, rules)) {
        Some(Standing::Current) => ImportPlan::Keep,
        Some(Standing::Reanalyze | Standing::Redecode | Standing::Unreadable) | None => {
            ImportPlan::Decode
        }
    }
}

pub fn manifest_json(manifest: &Manifest) -> String {
    serde_json::to_string_pretty(manifest).expect("a Manifest holds only text and numbers")
}

pub fn manifest_from_json(json: &str) -> Result<Manifest, Failed> {
    serde_json::from_str(json)
        .map_err(|error| Failed::said(Problem::StoredMatchDamaged, error.to_string()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CatchUpPlan {
    Keep,
    Analyze,
    Decode,
}

pub(crate) fn plan_catch_up(stored: Option<&Manifest>, rules: &[RuleStamp]) -> CatchUpPlan {
    match stored.map(|manifest| standing(manifest, rules)) {
        Some(Standing::Current) => CatchUpPlan::Keep,
        Some(Standing::Reanalyze) => CatchUpPlan::Analyze,
        Some(Standing::Redecode | Standing::Unreadable) | None => CatchUpPlan::Decode,
    }
}

/// The file of one of the two flag tables after so many passes. The first
/// pair, written with the facts, has the names the tables declare.
pub(crate) fn flag_file(spec: &TableSpec, pass: u32) -> String {
    if pass == 0 {
        return spec.file.to_owned();
    }
    match spec.file.rsplit_once('.') {
        Some((name, ending)) => format!("{name}.{pass}.{ending}"),
        None => format!("{}.{pass}", spec.file),
    }
}
