use rusqlite::Connection;

/// Raised with every change to the tables below. An index file of another
/// version is emptied and filled again from the library, but for versions
/// 1 to 3, which are brought up to this one.
const INDEX_VERSION: i64 = 4;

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

/// Who asked for each job, every file a watched folder handed over, and
/// what each match's flags were made with, new in version 3. A job kept
/// by an older version was the user's own; a match kept by one is read
/// again from its bundle.
const WATCH_TABLES: &str = "
    ALTER TABLE jobs ADD COLUMN origin TEXT NOT NULL DEFAULT 'handed';
    ALTER TABLE matches ADD COLUMN analysis TEXT NOT NULL DEFAULT '';
    CREATE TABLE taken_files (
        path TEXT NOT NULL,
        size INTEGER NOT NULL,
        changed_ms INTEGER NOT NULL,
        PRIMARY KEY (path, size, changed_ms)
    ) STRICT;
";

/// Each player's line of a match, new in version 2.
const PLAYERS_TABLE: &str = "
    CREATE TABLE match_players (
        match_id TEXT NOT NULL,
        slot INTEGER NOT NULL,
        steam_id INTEGER NOT NULL,
        team INTEGER NOT NULL,
        kills INTEGER NOT NULL,
        deaths INTEGER NOT NULL,
        damage INTEGER NOT NULL,
        rounds INTEGER NOT NULL,
        flags INTEGER NOT NULL,
        PRIMARY KEY (match_id, slot)
    ) STRICT;
";

/// Where each flag of a match happened, new in version 4. Every match
/// kept by an older version is read again from its bundle to fill it.
const MARKS_TABLE: &str = "
    CREATE TABLE flag_marks (
        match_id TEXT NOT NULL,
        steam_id INTEGER NOT NULL,
        flag TEXT NOT NULL,
        round INTEGER NOT NULL,
        event INTEGER NOT NULL,
        side INTEGER NOT NULL,
        place TEXT NOT NULL
    ) STRICT;
    CREATE INDEX flag_marks_by_match ON flag_marks (match_id);
    CREATE INDEX flag_marks_by_player ON flag_marks (steam_id);
";

const DROP_TABLES: &str = "
    DROP TABLE IF EXISTS matches;
    DROP TABLE IF EXISTS match_players;
    DROP TABLE IF EXISTS flag_marks;
    DROP TABLE IF EXISTS jobs;
    DROP TABLE IF EXISTS taken_files;
";

/// Pages of the index kept in memory, in KiB as a negative number: 16 MB
/// where SQLite's own default is 2 MB. The marks of a large library are
/// read whole at every start and after every import.
const CACHE_KIB: i64 = -16_000;

/// What SQLite's documentation asks a long-lived connection to run when it
/// opens: look at every table, and gather the figures its query planner
/// lacks.
const OPTIMIZE_AT_OPEN: i64 = 0x10002;

pub(crate) fn prepare(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "cache_size", CACHE_KIB)?;
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    bring_tables_up_to_date(connection)?;
    connection.pragma_update(None, "optimize", OPTIMIZE_AT_OPEN)
}

fn bring_tables_up_to_date(connection: &Connection) -> rusqlite::Result<()> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == INDEX_VERSION {
        return Ok(());
    }
    if version == 1 {
        from_version_1(connection)?;
    }
    if version == 1 || version == 2 {
        connection.execute_batch(WATCH_TABLES)?;
    }
    if (1..=3).contains(&version) {
        connection.execute_batch(MARKS_TABLE)?;
        connection.execute("UPDATE matches SET manifest_digest = ''", [])?;
        return connection.pragma_update(None, "user_version", INDEX_VERSION);
    }
    connection.execute_batch(DROP_TABLES)?;
    connection.execute_batch(TABLES)?;
    connection.execute_batch(PLAYERS_TABLE)?;
    connection.execute_batch(WATCH_TABLES)?;
    connection.execute_batch(MARKS_TABLE)?;
    connection.pragma_update(None, "user_version", INDEX_VERSION)
}

fn from_version_1(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(PLAYERS_TABLE)?;
    connection.execute("UPDATE matches SET manifest_digest = ''", [])?;
    Ok(())
}
