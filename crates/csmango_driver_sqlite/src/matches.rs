use std::collections::HashMap;

use csmango_engine::{GameBuild, MatchId, MatchRow, PlayerLine, Score, SteamId, Team, UnixMillis};
use rusqlite::{Connection, Row, params};

use crate::failure::not_ours;

const PUT: &str = "
    INSERT INTO matches (match_id, map, game_build, rounds, score_a, score_b, players, kills,
                         manifest_digest, added_ms, analysis, played_ms, file_name)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
    ON CONFLICT (match_id) DO UPDATE SET
        map = excluded.map, game_build = excluded.game_build, rounds = excluded.rounds,
        score_a = excluded.score_a, score_b = excluded.score_b, players = excluded.players,
        kills = excluded.kills, manifest_digest = excluded.manifest_digest,
        analysis = excluded.analysis, played_ms = excluded.played_ms,
        file_name = excluded.file_name
";

const PUT_LINE: &str = "
    INSERT INTO match_players (match_id, slot, steam_id, team, kills, deaths, damage, rounds,
                               flags)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
";

const ALL: &str = "
    SELECT match_id, map, game_build, rounds, score_a, score_b, players, kills,
           manifest_digest, added_ms, analysis, played_ms, file_name
    FROM matches
    ORDER BY coalesce(played_ms, added_ms) DESC, match_id
";

const ALL_LINES: &str = "
    SELECT match_id, steam_id, team, kills, deaths, damage, rounds, flags
    FROM match_players
    ORDER BY match_id, slot
";

pub(crate) fn put(connection: &Connection, row: &MatchRow) -> rusqlite::Result<()> {
    let writing = connection.unchecked_transaction()?;
    let added_ms = row.added.0.cast_signed();
    writing.execute(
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
            row.analysis,
            row.played.map(|played| played.0.cast_signed()),
            row.file_name,
        ],
    )?;
    put_lines(&writing, row)?;
    writing.commit()
}

fn put_lines(connection: &Connection, row: &MatchRow) -> rusqlite::Result<()> {
    let id = row.match_id.hex();
    connection.execute("DELETE FROM match_players WHERE match_id = ?1", [&id])?;
    let mut insert = connection.prepare_cached(PUT_LINE)?;
    for (slot, line) in (0_u32..).zip(&row.lines) {
        insert.execute(params![
            id,
            slot,
            line.steam_id.0.cast_signed(),
            team_number(line.team),
            line.kills,
            line.deaths,
            line.damage,
            line.rounds,
            line.flags,
        ])?;
    }
    Ok(())
}

pub(crate) fn remove(connection: &Connection, id: MatchId) -> rusqlite::Result<()> {
    let removing = connection.unchecked_transaction()?;
    removing.execute("DELETE FROM matches WHERE match_id = ?1", [id.hex()])?;
    removing.execute("DELETE FROM match_players WHERE match_id = ?1", [id.hex()])?;
    removing.execute("DELETE FROM flag_marks WHERE match_id = ?1", [id.hex()])?;
    removing.execute("DELETE FROM match_stats WHERE match_id = ?1", [id.hex()])?;
    removing.execute("DELETE FROM match_rules WHERE match_id = ?1", [id.hex()])?;
    removing.commit()
}

pub(crate) fn all(connection: &Connection) -> rusqlite::Result<Vec<MatchRow>> {
    let mut lines = all_lines(connection)?;
    let mut query = connection.prepare_cached(ALL)?;
    let rows: rusqlite::Result<Vec<MatchRow>> = query.query_map([], match_row)?.collect();
    let mut rows = rows?;
    for row in &mut rows {
        row.lines = lines.remove(&row.match_id.hex()).unwrap_or_default();
    }
    Ok(rows)
}

fn all_lines(connection: &Connection) -> rusqlite::Result<HashMap<String, Vec<PlayerLine>>> {
    let mut query = connection.prepare_cached(ALL_LINES)?;
    let mut lines: HashMap<String, Vec<PlayerLine>> = HashMap::new();
    let mut current: Option<(String, Vec<PlayerLine>)> = None;
    let mut read = query.query([])?;
    while let Some(row) = read.next()? {
        let match_id = row.get_ref(0)?.as_str()?;
        let line = player_line(row)?;
        match &mut current {
            Some((id, kept)) if id == match_id => kept.push(line),
            Some(_) | None => {
                let next = (match_id.to_owned(), vec![line]);
                if let Some((id, kept)) = current.replace(next) {
                    lines.insert(id, kept);
                }
            }
        }
    }
    lines.extend(current);
    Ok(lines)
}

fn player_line(row: &Row<'_>) -> rusqlite::Result<PlayerLine> {
    let steam_id: i64 = row.get(1)?;
    Ok(PlayerLine {
        steam_id: SteamId(steam_id.cast_unsigned()),
        team: team_from(row.get(2)?).ok_or_else(|| not_ours(2, "not a team"))?,
        kills: row.get(3)?,
        deaths: row.get(4)?,
        damage: row.get(5)?,
        rounds: row.get(6)?,
        flags: row.get(7)?,
    })
}

fn team_number(team: Team) -> u8 {
    match team {
        Team::A => 0,
        Team::B => 1,
    }
}

fn team_from(number: u8) -> Option<Team> {
    match number {
        0 => Some(Team::A),
        1 => Some(Team::B),
        _ => None,
    }
}

fn match_row(row: &Row<'_>) -> rusqlite::Result<MatchRow> {
    let hex: String = row.get(0)?;
    let added_ms: i64 = row.get(9)?;
    let played_ms: Option<i64> = row.get(11)?;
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
        lines: Vec::new(),
        manifest_digest: row.get(8)?,
        analysis: row.get(10)?,
        added: UnixMillis(added_ms.cast_unsigned()),
        played: played_ms.map(|played| UnixMillis(played.cast_unsigned())),
        file_name: row.get(12)?,
    })
}
