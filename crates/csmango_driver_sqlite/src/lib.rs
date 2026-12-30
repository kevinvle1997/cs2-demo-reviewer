mod failure;
mod jobs;
mod marks;
mod matches;
mod schema;
mod stats;

use std::path::{Path, PathBuf};

use csmango_engine::{
    DriverError, FileSeen, FlagMark, IndexDriver, JobId, JobRow, MatchId, MatchRow, MatchStats,
    Reason, StatTotal, SteamId,
};
use rusqlite::{Connection, OpenFlags};

use crate::failure::{failed, not_set_aside};

pub fn open_index(file: &Path) -> Result<Box<dyn IndexDriver>, DriverError> {
    let connection = Connection::open(file).map_err(|error| failed("opening the index", &error))?;
    let is_newer = schema::is_from_a_newer_build(&connection)
        .map_err(|error| failed("reading the index's version", &error))?;
    if is_newer {
        return Err(DriverError {
            reason: Reason::IndexIsNewer,
        });
    }
    schema::prepare(&connection).map_err(|error| failed("preparing the index", &error))?;
    Ok(Box::new(SqliteIndex { connection }))
}

/// Reads every page of the index once, on a connection of its own, and
/// says whether SQLite found one damaged. It reads the whole file, about
/// 470 MB at 5,000 matches, so `open_index` does not, and the app runs it
/// beside the store. It may run while the store writes: in WAL mode a
/// reader sees the index as of the last commit before it began.
pub fn check_index(file: &Path) -> Result<(), DriverError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(file, flags)
        .map_err(|error| failed("opening the index to check it", &error))?;
    schema::check_whole(&connection)
}

/// The suffix a damaged index is kept under, beside where it was, for a
/// look later. Only the latest one is kept.
const SET_ASIDE: &str = "damaged";

/// Moves a damaged index out of the way, with the journal files SQLite
/// keeps beside it, so the next open starts an empty one. The index is a
/// copy of what the library holds, and is filled again from it.
pub fn set_aside_index(file: &Path) -> Result<(), DriverError> {
    for suffix in ["", "-wal", "-shm"] {
        let from = PathBuf::from(format!("{}{suffix}", file.display()));
        let to = PathBuf::from(format!("{}.{SET_ASIDE}{suffix}", file.display()));
        match std::fs::rename(&from, &to) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(not_set_aside(&from, &error)),
        }
    }
    Ok(())
}

struct SqliteIndex {
    connection: Connection,
}

impl IndexDriver for SqliteIndex {
    fn put_match(&self, row: &MatchRow) -> Result<(), DriverError> {
        matches::put(&self.connection, row).map_err(|error| failed("writing a match", &error))
    }

    fn remove_match(&self, id: MatchId) -> Result<(), DriverError> {
        matches::remove(&self.connection, id).map_err(|error| failed("removing a match", &error))
    }

    fn matches(&self) -> Result<Vec<MatchRow>, DriverError> {
        matches::all(&self.connection).map_err(|error| failed("listing matches", &error))
    }

    fn put_marks(&self, id: MatchId, marks: &[FlagMark]) -> Result<(), DriverError> {
        marks::put(&self.connection, id, marks)
            .map_err(|error| failed("writing flag marks", &error))
    }

    fn marks_of(&self, player: SteamId) -> Result<Vec<FlagMark>, DriverError> {
        marks::of_player(&self.connection, player)
            .map_err(|error| failed("reading flag marks", &error))
    }

    fn put_stats(&self, id: MatchId, stats: &MatchStats) -> Result<(), DriverError> {
        stats::put(&self.connection, id, stats)
            .map_err(|error| failed("writing a match's measures", &error))
    }

    fn stat_totals(&self, player: SteamId) -> Result<Vec<StatTotal>, DriverError> {
        stats::totals_of_player(&self.connection, player)
            .map_err(|error| failed("summing a player's measures", &error))
    }

    fn put_job(&self, job: &JobRow) -> Result<(), DriverError> {
        jobs::put(&self.connection, job).map_err(|error| failed("writing a job", &error))
    }

    fn remove_job(&self, id: JobId) -> Result<(), DriverError> {
        jobs::remove(&self.connection, id).map_err(|error| failed("removing a job", &error))
    }

    fn jobs(&self) -> Result<Vec<JobRow>, DriverError> {
        jobs::all(&self.connection).map_err(|error| failed("listing jobs", &error))
    }

    fn taken_files(&self) -> Result<Vec<FileSeen>, DriverError> {
        jobs::taken(&self.connection).map_err(|error| failed("listing taken files", &error))
    }

    fn put_taken_file(&self, file: &FileSeen) -> Result<(), DriverError> {
        jobs::put_taken(&self.connection, file).map_err(|error| failed("noting a file", &error))
    }
}
