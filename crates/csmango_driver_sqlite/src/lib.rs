//! The index driver: the list of matches and the job queue in one SQLite
//! file. Only the app opens it, on the one thread that writes it.

mod failure;
mod jobs;
mod matches;
mod schema;

use std::path::Path;

use csmango_engine::{DriverError, IndexDriver, JobId, JobRow, MatchId, MatchRow};
use rusqlite::Connection;

use crate::failure::failed;

/// Opens the index file, making it if it is new. An index written by another
/// schema version is emptied: its matches are listed again from the library.
pub fn open_index(file: &Path) -> Result<Box<dyn IndexDriver>, DriverError> {
    let connection = Connection::open(file).map_err(|error| failed("opening the index", &error))?;
    schema::prepare(&connection).map_err(|error| failed("preparing the index", &error))?;
    Ok(Box::new(SqliteIndex { connection }))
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

    fn put_job(&self, job: &JobRow) -> Result<(), DriverError> {
        jobs::put(&self.connection, job).map_err(|error| failed("writing a job", &error))
    }

    fn remove_job(&self, id: JobId) -> Result<(), DriverError> {
        jobs::remove(&self.connection, id).map_err(|error| failed("removing a job", &error))
    }

    fn jobs(&self) -> Result<Vec<JobRow>, DriverError> {
        jobs::all(&self.connection).map_err(|error| failed("listing jobs", &error))
    }
}
