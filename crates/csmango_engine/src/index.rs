use crate::driver::{DriverError, IndexDriver, problem_from};
use crate::facts::{Score, score};
use crate::import::{OpenMatch, StoreDrivers, open_stored_match};
use crate::log::UnixMillis;
use crate::match_line::{PlayerLine, player_lines};
use crate::problem::Problem;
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
    /// BLAKE3 of the bundle's manifest. A row whose digest is not its
    /// bundle's is stale.
    pub manifest_digest: String,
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

/// A stored match and the digest of its manifest today.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredStamp {
    pub match_id: MatchId,
    pub manifest_digest: String,
}

pub fn plan_index(stored: &[StoredStamp], indexed: &[MatchRow]) -> IndexPlan {
    let is_current = |stamp: &StoredStamp| {
        indexed.iter().any(|row| {
            row.match_id == stamp.match_id && row.manifest_digest == stamp.manifest_digest
        })
    };
    let is_stored = |row: &MatchRow| stored.iter().any(|stamp| stamp.match_id == row.match_id);
    IndexPlan {
        add: stored
            .iter()
            .filter(|stamp| !is_current(stamp))
            .map(|stamp| stamp.match_id)
            .collect(),
        remove: indexed
            .iter()
            .filter(|row| !is_stored(row))
            .map(|row| row.match_id)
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
    let stored = stored_stamps(drivers.store).map_err(&mut failed)?;
    let indexed = drivers.index.matches().map_err(&mut failed)?;
    let plan = plan_index(&stored, &indexed);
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

fn stored_stamps(store: StoreDrivers<'_>) -> Result<Vec<StoredStamp>, DriverError> {
    let mut stamps = Vec::new();
    for match_id in store.library.stored_matches()? {
        if let Some(manifest) = store.library.manifest(match_id)? {
            stamps.push(StoredStamp {
                match_id,
                manifest_digest: store.library.digest(manifest.as_bytes()),
            });
        }
    }
    Ok(stamps)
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
    let open = open_stored_match(match_id, drivers.store, diagnostics)?;
    let row = match_row(&open, library.digest(manifest.as_bytes()), now);
    drivers
        .index
        .put_match(&row)
        .map_err(|error| problem_from(error, diagnostics))?;
    Ok(row)
}

fn match_row(open: &OpenMatch, manifest_digest: String, added: UnixMillis) -> MatchRow {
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
        added,
    }
}
