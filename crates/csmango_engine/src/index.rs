use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::bundle::{manifest_from_json, stamp_of, stamp_today};
use crate::demo_record::demo_record;
use crate::driver::{Failed, IndexDriver, LibraryDriver};
use crate::facts::{Score, score};
use crate::flag_marks::flag_marks;
use crate::import::{StoreDrivers, open_stored_match};
use crate::log::UnixMillis;
use crate::match_line::{PlayerLine, player_lines};
use crate::match_stats::match_stats;
use crate::problem::Problem;
use crate::review::rule_stamps;
use crate::rules::RULES;
use crate::tuning::Tuning;
use crate::types::{GameBuild, MatchId};
use crate::watch::FileSeen;

#[derive(Clone, Debug, PartialEq)]
pub struct MatchRow {
    pub match_id: MatchId,
    pub map: String,
    pub game_build: GameBuild,
    pub rounds: u16,
    pub score: Score,
    pub players: u8,
    pub kills: u32,
    pub lines: Vec<PlayerLine>,
    pub manifest_digest: String,
    pub analysis: String,
    pub added: UnixMillis,
    /// When the demo's file was last written, the nearest the library
    /// knows to when the match was played. `None` when its record has no
    /// file time, such as a demo stored before records were kept.
    pub played: Option<UnixMillis>,
    /// The name of the file the demo came from, which often says where.
    pub file_name: Option<String>,
}

impl MatchRow {
    /// The day a match is listed under: when it was played if known, else
    /// when it was added.
    pub fn listed_at(&self) -> UnixMillis {
        self.played.unwrap_or(self.added)
    }
}

#[derive(Clone, Copy)]
pub struct IndexDrivers<'a> {
    pub store: StoreDrivers<'a>,
    pub index: &'a dyn IndexDriver,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexPlan {
    pub add: Vec<MatchId>,
    pub remove: Vec<MatchId>,
}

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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexRefresh {
    pub rows: Vec<MatchRow>,
    pub left_out: Vec<(MatchId, Problem)>,
}

pub fn refresh_index(now: UnixMillis, drivers: IndexDrivers<'_>) -> Result<IndexRefresh, Failed> {
    let stored = drivers.store.library.stored_matches()?;
    let indexed = drivers.index.matches()?;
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
        drivers.index.remove_match(*match_id)?;
    }
    let mut left_out = Vec::new();
    for match_id in plan.add {
        let request = IndexRequest { match_id, now };
        if let Err(failed) = index_match(request, drivers) {
            left_out.push((match_id, failed.problem));
        }
    }
    let rows = drivers.index.matches();
    Ok(IndexRefresh {
        rows: rows?,
        left_out,
    })
}

/// What a row's `analysis` would hold for a match stored today: the digest
/// of exactly what `standing` compares.
pub fn todays_analysis(tuning: &Tuning, library: &dyn LibraryDriver) -> String {
    library.digest(stamp_today(&rule_stamps(RULES, tuning)).as_bytes())
}

/// The indexed matches that are behind today's build or limits, in their
/// facts or in their flags: they wait to catch up. The index keeps what
/// each match was made with, so no manifest is read to find them.
pub fn stale_in_index(rows: &[MatchRow], today: &str) -> Vec<MatchId> {
    rows.iter()
        .filter(|row| row.analysis != today)
        .map(|row| row.match_id)
        .collect()
}

/// The demos the library keeps with no match beside them: an import that
/// ended before its bundle was committed, or a bundle lost since. Each
/// waits to be decoded again, but for those this build has given up on.
pub fn demos_without_a_match(
    app_version: &str,
    drivers: IndexDrivers<'_>,
) -> Result<Vec<MatchId>, Failed> {
    let library = drivers.store.library;
    let matches: HashSet<MatchId> = library.stored_matches()?.into_iter().collect();
    let taken: HashSet<FileSeen> = drivers.index.taken_files()?.into_iter().collect();
    let demos = library.stored_demos()?;
    Ok(demos
        .into_iter()
        .filter(|id| !matches.contains(id))
        .filter(|id| !taken.contains(&given_up(*id, app_version)))
        .collect())
}

/// Notes that this build decoded a stored demo again and made no match of
/// it, so that it does not decode it at every start.
pub fn give_up_on_demo(
    match_id: MatchId,
    app_version: &str,
    index: &dyn IndexDriver,
) -> Result<(), Problem> {
    let noted = index.put_taken_file(&given_up(match_id, app_version));
    noted.map_err(Problem::from)
}

/// The note is kept with the files taken from watched folders, under a name
/// no file has. The app version is part of the name: a newer build may read
/// what this one could not, and tries once.
fn given_up(match_id: MatchId, app_version: &str) -> FileSeen {
    FileSeen {
        path: PathBuf::from(format!("{}@{app_version}", match_id.hex())),
        size: 0,
        changed_ms: 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexRequest {
    pub match_id: MatchId,
    pub now: UnixMillis,
}

pub fn index_match(request: IndexRequest, drivers: IndexDrivers<'_>) -> Result<MatchRow, Failed> {
    let IndexRequest { match_id, now } = request;
    let library = drivers.store.library;
    let manifest = library
        .manifest(match_id)?
        .ok_or(Problem::StoredMatchDamaged)?;
    let read = manifest_from_json(&manifest)?;
    let analysis = library.digest(stamp_of(&read).as_bytes());
    let open = open_stored_match(match_id, drivers.store)?;
    // A match the index lost is listed under the day it first arrived. The
    // index keeps the day a row already has.
    let record = demo_record(match_id, library)?;
    let row = MatchRow {
        match_id: open.match_id,
        map: open.header.map.clone(),
        game_build: open.header.game_build,
        rounds: u16::try_from(open.rounds.len()).unwrap_or(u16::MAX),
        score: score(&open.rounds),
        players: u8::try_from(open.players.len()).unwrap_or(u8::MAX),
        kills: u32::try_from(open.kills.len()).unwrap_or(u32::MAX),
        lines: player_lines(&open),
        manifest_digest: library.digest(manifest.as_bytes()),
        analysis,
        added: record.as_ref().map_or(now, |record| record.arrived),
        played: record.as_ref().and_then(|record| record.file_changed),
        file_name: record.and_then(|record| record.file_name),
    };
    let index = drivers.index;
    index
        .put_match(&row)
        .and_then(|()| index.put_marks(match_id, &flag_marks(&open)))
        .and_then(|()| index.put_stats(match_id, &match_stats(&open, &read, library)))?;
    Ok(row)
}
