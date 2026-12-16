use csmango_engine::{GameBuild, MatchId, MatchRow, Score, UnixMillis};
use rusqlite::{Connection, Row, params};

use crate::failure::not_ours;

/// A match already listed keeps the time it was first added.
const PUT: &str = "
    INSERT INTO matches (match_id, map, game_build, rounds, score_a, score_b, players, kills,
                         manifest_digest, added_ms)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
    ON CONFLICT (match_id) DO UPDATE SET
        map = excluded.map, game_build = excluded.game_build, rounds = excluded.rounds,
        score_a = excluded.score_a, score_b = excluded.score_b, players = excluded.players,
        kills = excluded.kills, manifest_digest = excluded.manifest_digest
";

const ALL: &str = "
    SELECT match_id, map, game_build, rounds, score_a, score_b, players, kills,
           manifest_digest, added_ms
    FROM matches
    ORDER BY added_ms DESC, match_id
";

pub(crate) fn put(connection: &Connection, row: &MatchRow) -> rusqlite::Result<()> {
    let added_ms = i64::try_from(row.added.0).unwrap_or(i64::MAX);
    connection.execute(
        PUT,
        params![
            row.match_id.hex(),
            row.map,
            row.game_build.0,
            row.rounds,
            row.score.team_a,
            row.score.team_b,
            row.players,
            row.kills,
            row.manifest_digest,
            added_ms,
        ],
    )?;
    Ok(())
}

pub(crate) fn remove(connection: &Connection, id: MatchId) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM matches WHERE match_id = ?1", [id.hex()])?;
    Ok(())
}

pub(crate) fn all(connection: &Connection) -> rusqlite::Result<Vec<MatchRow>> {
    let mut query = connection.prepare(ALL)?;
    query.query_map([], match_row)?.collect()
}

fn match_row(row: &Row<'_>) -> rusqlite::Result<MatchRow> {
    let hex: String = row.get(0)?;
    let added_ms: i64 = row.get(9)?;
    Ok(MatchRow {
        match_id: MatchId::from_hex(&hex).ok_or_else(|| not_ours(0, "not a match id"))?,
        map: row.get(1)?,
        game_build: GameBuild(row.get(2)?),
        rounds: row.get(3)?,
        score: Score {
            team_a: row.get(4)?,
            team_b: row.get(5)?,
        },
        players: row.get(6)?,
        kills: row.get(7)?,
        manifest_digest: row.get(8)?,
        added: UnixMillis(added_ms.cast_unsigned()),
    })
}
