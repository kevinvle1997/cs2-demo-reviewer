use rusqlite::Connection;

/// Raised with every change to the tables below. An index file of another
/// version is emptied and filled again from the library.
const INDEX_VERSION: i64 = 1;

const TABLES: &str = "
    CREATE TABLE matches (
        match_id TEXT PRIMARY KEY,
        map TEXT NOT NULL,
        game_build INTEGER NOT NULL,
        rounds INTEGER NOT NULL,
        score_a INTEGER NOT NULL,
        score_b INTEGER NOT NULL,
        players INTEGER NOT NULL,
        kills INTEGER NOT NULL,
        manifest_digest TEXT NOT NULL,
        added_ms INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE jobs (
        id INTEGER PRIMARY KEY,
        demo TEXT NOT NULL,
        state TEXT NOT NULL
    ) STRICT;
";

const DROP_TABLES: &str = "
    DROP TABLE IF EXISTS matches;
    DROP TABLE IF EXISTS jobs;
";

pub(crate) fn prepare(connection: &Connection) -> rusqlite::Result<()> {
    // A write-ahead log lets a reader go on while a row is written, and a
    // crash loses at most the last write, which the library can supply again.
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == INDEX_VERSION {
        return Ok(());
    }
    connection.execute_batch(DROP_TABLES)?;
    connection.execute_batch(TABLES)?;
    connection.pragma_update(None, "user_version", INDEX_VERSION)
}
