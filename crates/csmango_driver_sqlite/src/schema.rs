use csmango_engine::DriverError;
use rusqlite::Connection;

use crate::failure::{damaged, failed};

/// Raised with every change to the tables below. An index file of one of
/// the three versions before is brought up in place, since the jobs, the
/// files taken from watched folders and the day each match was added are
/// kept nowhere else. An older one is emptied and filled again from the
/// library. One a newer build wrote is not opened at all.
const INDEX_VERSION: i64 = 7;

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
        added_ms INTEGER NOT NULL,
        analysis TEXT NOT NULL,
        played_ms INTEGER,
        file_name TEXT
    ) STRICT;
    CREATE TABLE jobs (
        id INTEGER PRIMARY KEY,
        demo TEXT NOT NULL,
        state TEXT NOT NULL,
        origin TEXT NOT NULL
    ) STRICT;
    CREATE TABLE taken_files (
        path TEXT NOT NULL,
        size INTEGER NOT NULL,
        changed_ms INTEGER NOT NULL,
        PRIMARY KEY (path, size, changed_ms)
    ) STRICT;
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

const FLAG_MARKS: &str = "
    CREATE TABLE flag_marks (
        match_id TEXT NOT NULL,
        steam_id INTEGER NOT NULL,
        flag TEXT NOT NULL,
        round INTEGER NOT NULL,
        event INTEGER NOT NULL,
        tick INTEGER NOT NULL,
        side INTEGER NOT NULL,
        place TEXT NOT NULL
    ) STRICT;
    CREATE INDEX flag_marks_by_match ON flag_marks (match_id);
    CREATE INDEX flag_marks_by_player ON flag_marks (steam_id);
";

/// What each rule measured of each player, and what each rule's part of
/// the match was made with. A sum over matches joins the two, so that it
/// can say which of the matches today's rule made.
const MATCH_STATS: &str = "
    CREATE TABLE match_stats (
        match_id TEXT NOT NULL,
        steam_id INTEGER NOT NULL,
        rule TEXT NOT NULL,
        kind TEXT NOT NULL,
        part INTEGER NOT NULL,
        whole INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX match_stats_by_match ON match_stats (match_id);
    CREATE INDEX match_stats_by_player ON match_stats (steam_id);
    CREATE TABLE match_rules (
        match_id TEXT NOT NULL,
        rule TEXT NOT NULL,
        stamp TEXT NOT NULL,
        PRIMARY KEY (match_id, rule)
    ) STRICT;
";

/// Version 5 added `tick` to a mark. No row of version 4 holds one, so
/// the marks start empty.
const FROM_VERSION_4: &str = "
    DROP TABLE flag_marks;
";

/// Version 7 added when each match was played and the name of its file,
/// which the demo's record beside it in the library holds.
const MATCH_SOURCE: &str = "
    ALTER TABLE matches ADD COLUMN played_ms INTEGER;
    ALTER TABLE matches ADD COLUMN file_name TEXT;
";

/// Lists every match as never indexed: the engine then reads each from
/// the library again and fills the tables an older version did not have,
/// and the row keeps the day it was added.
const INDEX_EVERY_MATCH_AGAIN: &str = "
    UPDATE matches SET manifest_digest = '';
";

const DROP_TABLES: &str = "
    DROP TABLE IF EXISTS matches;
    DROP TABLE IF EXISTS match_players;
    DROP TABLE IF EXISTS flag_marks;
    DROP TABLE IF EXISTS match_stats;
    DROP TABLE IF EXISTS match_rules;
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

/// Asked before anything is written to the file. A newer build's tables
/// are not this one's to read, and emptying them would lose the jobs and
/// the files taken from watched folders, which are kept nowhere else.
pub(crate) fn is_from_a_newer_build(connection: &Connection) -> rusqlite::Result<bool> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(version > INDEX_VERSION)
}

/// SQLite finds a damaged page only when a query reads it, which could be
/// long after the start. The quick check reads every page once: 27 ms of
/// CPU at 100 matches, 0.7 s at 5,000, and 9 s from a 100 MB/s disk.
pub(crate) fn check_whole(connection: &Connection) -> Result<(), DriverError> {
    let found: String = connection
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|error| failed("checking the index", &error))?;
    if found != QUICK_CHECK_PASSED {
        return Err(damaged(format!("checking the index: {found}")));
    }
    Ok(())
}

const QUICK_CHECK_PASSED: &str = "ok";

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
    // One transaction: an upgrade cut short leaves the version it began
    // with, tables and all, and begins again at the next start.
    let changing = connection.unchecked_transaction()?;
    // Version 6 added the measures and each rule's stamp.
    let steps: &[&str] = match version {
        4 => &[
            FROM_VERSION_4,
            FLAG_MARKS,
            MATCH_STATS,
            MATCH_SOURCE,
            INDEX_EVERY_MATCH_AGAIN,
        ],
        5 => &[MATCH_STATS, MATCH_SOURCE, INDEX_EVERY_MATCH_AGAIN],
        6 => &[MATCH_SOURCE, INDEX_EVERY_MATCH_AGAIN],
        _ => &[DROP_TABLES, TABLES, FLAG_MARKS, MATCH_STATS],
    };
    for step in steps {
        changing.execute_batch(step)?;
    }
    changing.pragma_update(None, "user_version", INDEX_VERSION)?;
    changing.commit()
}
