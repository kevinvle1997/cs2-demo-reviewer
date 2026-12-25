use csmango_engine::{FlagMark, MatchId, Side, SteamId, Tick, flag_key, flag_named};
use rusqlite::{Connection, Row, params};

use crate::failure::not_ours;

const PUT: &str = "
    INSERT INTO flag_marks (match_id, steam_id, flag, round, event, tick, side, place)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
";

const OF_PLAYER: &str = "
    SELECT match_id, steam_id, flag, round, event, tick, side, place
    FROM flag_marks
    WHERE steam_id = ?1
    ORDER BY match_id, round, event
";

pub(crate) fn put(
    connection: &Connection,
    id: MatchId,
    marks: &[FlagMark],
) -> rusqlite::Result<()> {
    let writing = connection.unchecked_transaction()?;
    let hex = id.hex();
    writing.execute("DELETE FROM flag_marks WHERE match_id = ?1", [&hex])?;
    {
        let mut insert = writing.prepare_cached(PUT)?;
        for mark in marks {
            insert.execute(params![
                hex,
                mark.steam_id.0.cast_signed(),
                flag_key(mark.flag),
                mark.round,
                mark.event,
                mark.tick.0,
                side_number(mark.side),
                mark.place,
            ])?;
        }
    }
    writing.commit()
}

/// The player's marks. One of a kind this version does not raise, kept by
/// an older one, is left out.
pub(crate) fn of_player(
    connection: &Connection,
    player: SteamId,
) -> rusqlite::Result<Vec<FlagMark>> {
    let mut query = connection.prepare_cached(OF_PLAYER)?;
    let rows = query.query_map([player.0.cast_signed()], mark)?;
    let mut marks = Vec::new();
    for row in rows {
        if let Some(mark) = row? {
            marks.push(mark);
        }
    }
    Ok(marks)
}

fn mark(row: &Row<'_>) -> rusqlite::Result<Option<FlagMark>> {
    let hex: String = row.get(0)?;
    let steam_id: i64 = row.get(1)?;
    let flag: String = row.get(2)?;
    let Some(flag) = flag_named(&flag) else {
        return Ok(None);
    };
    Ok(Some(FlagMark {
        match_id: MatchId::from_hex(&hex).ok_or_else(|| not_ours(0, "not a match id"))?,
        steam_id: SteamId(steam_id.cast_unsigned()),
        flag,
        round: row.get(3)?,
        event: row.get(4)?,
        tick: Tick(row.get(5)?),
        side: side_from(row.get(6)?).ok_or_else(|| not_ours(6, "not a side"))?,
        place: row.get(7)?,
    }))
}

fn side_number(side: Side) -> u8 {
    match side {
        Side::T => 0,
        Side::Ct => 1,
    }
}

fn side_from(number: u8) -> Option<Side> {
    match number {
        0 => Some(Side::T),
        1 => Some(Side::Ct),
        _ => None,
    }
}
