use std::collections::{HashMap, HashSet};

use crate::bundle::{RuleStamp, manifest_from_json};
use crate::constants::SCHEMA_VERSION;
use crate::driver::{DriverError, IndexDriver, LibraryDriver, problem_from};
use crate::facts::{Score, score};
use crate::import::{OpenMatch, StoreDrivers, open_stored_match};
use crate::log::UnixMillis;
use crate::match_line::{PlayerLine, player_lines};
use crate::problem::Problem;
use crate::review::{RULES, rule_stamps};
use crate::tuning::Tuning;
use crate::types::{GameBuild, MatchId};

/// One match as the library list shows it. Every field is copied from the
/// match's bundle, so the index can be thrown away and built again.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchRow {
    pub match_id: MatchId,
    pub map: String,
    pub game_build: GameBuild,
    pub rounds: u16,
    pub score: Score,
    pub players: u8,
    pub kills: u32,
    /// One line per roster slot, in slot order.
    pub lines: Vec<PlayerLine>,
    /// BLAKE3 of the bundle's manifest when the row was written. Empty
    /// for a row an older index kept, which is read again.
    pub manifest_digest: String,
    /// What the match's flags were made with, as `analysis_stamp` says it.
    /// Empty for a row an older index kept, which is read again.
    pub analysis: String,
    pub added: UnixMillis,
}

/// The drivers the index stage reaches through.
#[derive(Clone, Copy)]
pub struct IndexDrivers<'a> {
    pub store: StoreDrivers<'a>,
    pub index: &'a dyn IndexDriver,
}

/// What the index stage does, worked out before it does it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexPlan {
    /// Stored matches the index lacks or holds stale, in the order stored.
    pub add: Vec<MatchId>,
    /// Rows whose match the library no longer holds.
    pub remove: Vec<MatchId>,
}

/// What to change in the index so it lists what the library holds: the
/// stored matches it has no row for, or only a row an older index kept,
/// and the rows whose match is gone. The app writes a match's row each
/// time it writes the match's bundle, so no manifest is read for a row
/// that is there.
pub fn plan_index(stored: &[MatchId], indexed: &[MatchRow]) -> IndexPlan {
    let rows: HashMap<MatchId, &MatchRow> = indexed.iter().map(|row| (row.match_id, row)).collect();
    let is_current = |id: &MatchId| {
        rows.get(id)
            .is_some_and(|row| !row.manifest_digest.is_empty() && !row.analysis.is_empty())
    };
    let kept: HashSet<MatchId> = stored.iter().copied().collect();
    IndexPlan {
        add: stored
            .iter()
            .copied()
            .filter(|id| !is_current(id))
            .collect(),
        remove: indexed
            .iter()
            .map(|row| row.match_id)
            .filter(|id| !kept.contains(id))
            .collect(),
    }
}

/// The index after it was brought in line with the library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexRefresh {
    /// Newest first.
    pub rows: Vec<MatchRow>,
    /// Stored matches that could not be listed, each with why.
    pub left_out: Vec<(MatchId, Problem)>,
}

/// Brings the index in line with the bundles the library holds. One match
/// that cannot be read does not stop the others.
pub fn refresh_index(
    now: UnixMillis,
    drivers: IndexDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<IndexRefresh, Problem> {
    let mut failed = |error: DriverError| problem_from(error, diagnostics);
    let stored = drivers
        .store
        .library
        .stored_matches()
        .map_err(&mut failed)?;
    let indexed = drivers.index.matches().map_err(&mut failed)?;
    let plan = plan_index(&stored, &indexed);
    if plan.add.is_empty() && plan.remove.is_empty() {
        // The usual start: the index already lists the library, and is
        // not read a second time.
        return Ok(IndexRefresh {
            rows: indexed,
            left_out: Vec::new(),
        });
    }
    for match_id in &plan.remove {
        drivers.index.remove_match(*match_id).map_err(&mut failed)?;
    }
    let mut left_out = Vec::new();
    for match_id in plan.add {
        let request = IndexRequest { match_id, now };
        if let Err(problem) = index_match(request, drivers, diagnostics) {
            left_out.push((match_id, problem));
        }
    }
    let rows = drivers.index.matches();
    Ok(IndexRefresh {
        rows: rows.map_err(|error| problem_from(error, diagnostics))?,
        left_out,
    })
}

/// What a stored match's flags were made with, as one short text: the
/// schema of its bundle and each rule's version and thresholds. The index
/// keeps it on the match's row, so finding the matches to catch up reads
/// no manifest.
pub fn analysis_stamp(
    schema_version: u32,
    rules: &[RuleStamp],
    library: &dyn LibraryDriver,
) -> String {
    let json = serde_json::to_string(&(schema_version, rules))
        .expect("a rule stamp holds only text and numbers");
    library.digest(json.as_bytes())
}

/// The stamp a match imported today, with these thresholds, gets.
pub fn todays_analysis(tuning: &Tuning, library: &dyn LibraryDriver) -> String {
    analysis_stamp(SCHEMA_VERSION, &rule_stamps(RULES, tuning), library)
}

/// The indexed matches whose flags were made otherwise than today's
/// would be: they wait to catch up.
pub fn stale_in_index(rows: &[MatchRow], today: &str) -> Vec<MatchId> {
    rows.iter()
        .filter(|row| row.analysis != today)
        .map(|row| row.match_id)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexRequest {
    pub match_id: MatchId,
    /// When a match new to the index is said to have been added.
    pub now: UnixMillis,
}

/// The index stage for one match: its row is built from its bundle and put
/// in the index.
pub fn index_match(
    request: IndexRequest,
    drivers: IndexDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<MatchRow, Problem> {
    let IndexRequest { match_id, now } = request;
    let library = drivers.store.library;
    let manifest = library
        .manifest(match_id)
        .map_err(|error| problem_from(error, diagnostics))?
        .ok_or(Problem::StoredMatchDamaged)?;
    let analysis = manifest_from_json(&manifest)
        .map(|read| analysis_stamp(read.schema_version, &read.rules, library))
        .ok_or(Problem::StoredMatchDamaged)?;
    let open = open_stored_match(match_id, drivers.store, diagnostics)?;
    let stamps = RowStamps {
        manifest_digest: library.digest(manifest.as_bytes()),
        analysis,
    };
    let row = match_row(&open, stamps, now);
    drivers
        .index
        .put_match(&row)
        .map_err(|error| problem_from(error, diagnostics))?;
    Ok(row)
}

struct RowStamps {
    manifest_digest: String,
    analysis: String,
}

fn match_row(open: &OpenMatch, stamps: RowStamps, added: UnixMillis) -> MatchRow {
    let RowStamps {
        manifest_digest,
        analysis,
    } = stamps;
    MatchRow {
        match_id: open.match_id,
        map: open.header.map.clone(),
        game_build: open.header.game_build,
        rounds: u16::try_from(open.rounds.len()).unwrap_or(u16::MAX),
        score: score(&open.rounds),
        players: u8::try_from(open.players.len()).unwrap_or(u8::MAX),
        kills: u32::try_from(open.kills.len()).unwrap_or(u32::MAX),
        lines: player_lines(open),
        manifest_digest,
        analysis,
        added,
    }
}
