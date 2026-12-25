use std::path::PathBuf;

use csmango_engine::{FileSeen, JobId, JobOrigin, JobRow, job_state_from_json, job_state_json};
use rusqlite::{Connection, Row, params};

use crate::failure::not_ours;

const PUT: &str = "
    INSERT INTO jobs (id, demo, state, origin) VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT (id) DO UPDATE
    SET demo = excluded.demo, state = excluded.state, origin = excluded.origin
";

pub(crate) fn put(connection: &Connection, job: &JobRow) -> rusqlite::Result<()> {
    let id = i64::try_from(job.id.0).unwrap_or(i64::MAX);
    // A path Windows or Linux allows but Unicode does not is stored with its
    // odd characters replaced. Such a job fails later as a file that cannot
    // be opened, which is what the user is then told.
    let demo = job.demo.to_string_lossy();
    let state = job_state_json(&job.state);
    connection.execute(PUT, params![id, demo, state, origin_text(job.origin)])?;
    Ok(())
}

pub(crate) fn remove(connection: &Connection, id: JobId) -> rusqlite::Result<()> {
    let id = i64::try_from(id.0).unwrap_or(i64::MAX);
    connection.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
    Ok(())
}

pub(crate) fn all(connection: &Connection) -> rusqlite::Result<Vec<JobRow>> {
    let mut query =
        connection.prepare_cached("SELECT id, demo, state, origin FROM jobs ORDER BY id")?;
    query.query_map([], job_row)?.collect()
}

fn job_row(row: &Row<'_>) -> rusqlite::Result<JobRow> {
    let id: i64 = row.get(0)?;
    let demo: String = row.get(1)?;
    let state: String = row.get(2)?;
    let origin: String = row.get(3)?;
    Ok(JobRow {
        id: JobId(id.cast_unsigned()),
        demo: PathBuf::from(demo),
        state: job_state_from_json(&state).ok_or_else(|| not_ours(2, "not a job state"))?,
        origin: origin_of(&origin).ok_or_else(|| not_ours(3, "not a job origin"))?,
    })
}

fn origin_text(origin: JobOrigin) -> &'static str {
    match origin {
        JobOrigin::Handed => "handed",
        JobOrigin::Found => "found",
    }
}

fn origin_of(text: &str) -> Option<JobOrigin> {
    match text {
        "handed" => Some(JobOrigin::Handed),
        "found" => Some(JobOrigin::Found),
        _ => None,
    }
}

const TAKE: &str = "
    INSERT OR IGNORE INTO taken_files (path, size, changed_ms) VALUES (?1, ?2, ?3)
";

pub(crate) fn put_taken(connection: &Connection, file: &FileSeen) -> rusqlite::Result<()> {
    let path = file.path.to_string_lossy();
    let size = i64::try_from(file.size).unwrap_or(i64::MAX);
    let changed = i64::try_from(file.changed_ms).unwrap_or(i64::MAX);
    connection.execute(TAKE, params![path, size, changed])?;
    Ok(())
}

pub(crate) fn taken(connection: &Connection) -> rusqlite::Result<Vec<FileSeen>> {
    let mut query = connection.prepare_cached("SELECT path, size, changed_ms FROM taken_files")?;
    let file = |row: &Row<'_>| {
        let path: String = row.get(0)?;
        let size: i64 = row.get(1)?;
        let changed: i64 = row.get(2)?;
        Ok(FileSeen {
            path: PathBuf::from(path),
            size: size.cast_unsigned(),
            changed_ms: changed.cast_unsigned(),
        })
    };
    query.query_map([], file)?.collect()
}
