use csmango_engine::{MatchId, MatchStats, StatTotal, SteamId, metric_key, metric_named};
use rusqlite::{Connection, Row, params};

const PUT: &str = "
    INSERT INTO match_stats (match_id, steam_id, rule, kind, part, whole)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6)
";

const PUT_RULE: &str = "
    INSERT INTO match_rules (match_id, rule, stamp)
    VALUES (?1, ?2, ?3)
";

/// A measure is today's when the rule that measured it made its match as
/// it would today, so each sum is apart by that rule's stamp.
const TOTALS_OF_PLAYER: &str = "
    SELECT measured.kind, made.stamp, sum(measured.part), sum(measured.whole),
           count(DISTINCT measured.match_id)
    FROM match_stats AS measured
    JOIN match_rules AS made
        ON made.match_id = measured.match_id AND made.rule = measured.rule
    WHERE measured.steam_id = ?1
    GROUP BY measured.kind, made.stamp
    ORDER BY measured.kind, made.stamp
";

pub(crate) fn put(
    connection: &Connection,
    id: MatchId,
    stats: &MatchStats,
) -> rusqlite::Result<()> {
    let writing = connection.unchecked_transaction()?;
    let hex = id.hex();
    writing.execute("DELETE FROM match_stats WHERE match_id = ?1", [&hex])?;
    writing.execute("DELETE FROM match_rules WHERE match_id = ?1", [&hex])?;
    {
        let mut insert = writing.prepare_cached(PUT)?;
        for stat in &stats.measured {
            insert.execute(params![
                hex,
                stat.steam_id.0.cast_signed(),
                stat.rule,
                metric_key(stat.kind),
                stat.part,
                stat.whole,
            ])?;
        }
        let mut insert = writing.prepare_cached(PUT_RULE)?;
        for made in &stats.made_with {
            insert.execute(params![hex, made.rule, made.stamp])?;
        }
    }
    writing.commit()
}

pub(crate) fn totals_of_player(
    connection: &Connection,
    player: SteamId,
) -> rusqlite::Result<Vec<StatTotal>> {
    let mut query = connection.prepare_cached(TOTALS_OF_PLAYER)?;
    let rows = query.query_map([player.0.cast_signed()], total)?;
    let mut totals = Vec::new();
    for row in rows {
        totals.extend(row?);
    }
    Ok(totals)
}

fn total(row: &Row<'_>) -> rusqlite::Result<Option<StatTotal>> {
    let kind: String = row.get(0)?;
    let Some(kind) = metric_named(&kind) else {
        return Ok(None);
    };
    let (part, whole): (i64, i64) = (row.get(2)?, row.get(3)?);
    Ok(Some(StatTotal {
        kind,
        stamp: row.get(1)?,
        part: part.cast_unsigned(),
        whole: whole.cast_unsigned(),
        matches: row.get(4)?,
    }))
}
