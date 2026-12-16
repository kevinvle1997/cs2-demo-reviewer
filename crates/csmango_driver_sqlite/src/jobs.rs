use std::path::PathBuf;

use csmango_engine::{JobId, JobRow, job_state_from_json, job_state_json};
use rusqlite::{Connection, Row, params};

use crate::failure::not_ours;

const PUT: &str = "
    INSERT INTO jobs (id, demo, state) VALUES (?1, ?2, ?3)
    ON CONFLICT (id) DO UPDATE SET demo = excluded.demo, state = excluded.state
";

pub(crate) fn put(connection: &Connection, job: &JobRow) -> rusqlite::Result<()> {
    let id = i64::try_from(job.id.0).unwrap_or(i64::MAX);
    // A path Windows or Linux allows but Unicode does not is stored with its
    // odd characters replaced. Such a job fails later as a file that cannot
    // be opened, which is what the user is then told.
    let demo = job.demo.to_string_lossy();
    connection.execute(PUT, params![id, demo, job_state_json(&job.state)])?;
    Ok(())
}

pub(crate) fn remove(connection: &Connection, id: JobId) -> rusqlite::Result<()> {
    let id = i64::try_from(id.0).unwrap_or(i64::MAX);
    connection.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
    Ok(())
}

pub(crate) fn all(connection: &Connection) -> rusqlite::Result<Vec<JobRow>> {
    let mut query = connection.prepare("SELECT id, demo, state FROM jobs ORDER BY id")?;
    query.query_map([], job_row)?.collect()
}

fn job_row(row: &Row<'_>) -> rusqlite::Result<JobRow> {
    let id: i64 = row.get(0)?;
    let demo: String = row.get(1)?;
    let state: String = row.get(2)?;
    Ok(JobRow {
        id: JobId(id.cast_unsigned()),
        demo: PathBuf::from(demo),
        state: job_state_from_json(&state).ok_or_else(|| not_ours(2, "not a job state"))?,
    })
}
