//! The user's own results across the list of matches: how each match
//! ended for them, and what they still have to review.

use crate::index::MatchRow;
use crate::judgment::Judgments;
use crate::match_line::PlayerLine;
use crate::types::{MatchId, SteamId, Team};

/// How a match ended for one team.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchEnd {
    Won,
    Lost,
    Tied,
}

impl MatchRow {
    /// The user's line, if the user played in this match.
    pub fn line_of(&self, me: Option<SteamId>) -> Option<&PlayerLine> {
        let me = me?;
        self.lines.iter().find(|line| line.steam_id == me)
    }

    /// How the match ended for a team.
    pub fn end_for(&self, team: Team) -> MatchEnd {
        let (ours, theirs) = match team {
            Team::A => (self.score.team_a, self.score.team_b),
            Team::B => (self.score.team_b, self.score.team_a),
        };
        match ours.cmp(&theirs) {
            std::cmp::Ordering::Greater => MatchEnd::Won,
            std::cmp::Ordering::Less => MatchEnd::Lost,
            std::cmp::Ordering::Equal => MatchEnd::Tied,
        }
    }
}

/// How many of the user's flags in a match the user has judged, right or
/// not a mistake. A judgment of a flag the rules no longer raise still
/// counts, so the count is never more than the flags.
pub fn judged_in(judgments: &Judgments, match_id: MatchId, line: &PlayerLine) -> u16 {
    let judged = judgments
        .judged
        .iter()
        .filter(|judgment| judgment.match_id == match_id && judgment.player == line.steam_id);
    u16::try_from(judged.count())
        .unwrap_or(u16::MAX)
        .min(line.flags)
}

/// The user's matches added up: what the head of the list of matches shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MyRecord {
    pub won: u16,
    pub lost: u16,
    pub tied: u16,
    /// How each match ended, newest first, as the rows are listed.
    pub ends: Vec<MatchEnd>,
    pub kills: u32,
    pub deaths: u32,
    pub damage: u32,
    pub rounds: u32,
    /// The user's flags not judged yet.
    pub to_review: u32,
}

impl MyRecord {
    /// Average damage per round over every match.
    pub fn adr(&self) -> f32 {
        if self.rounds == 0 {
            return 0.0;
        }
        self.damage as f32 / self.rounds as f32
    }
}

/// Adds up the matches the user played in. `None` when the user is not
/// known or played in none of them.
pub fn my_record(
    rows: &[MatchRow],
    me: Option<SteamId>,
    judgments: &Judgments,
) -> Option<MyRecord> {
    let mut record = MyRecord::default();
    for row in rows {
        let Some(line) = row.line_of(me) else {
            continue;
        };
        let end = row.end_for(line.team);
        match end {
            MatchEnd::Won => record.won += 1,
            MatchEnd::Lost => record.lost += 1,
            MatchEnd::Tied => record.tied += 1,
        }
        record.ends.push(end);
        record.kills += u32::from(line.kills);
        record.deaths += u32::from(line.deaths);
        record.damage += line.damage;
        record.rounds += u32::from(line.rounds);
        let judged = judged_in(judgments, row.match_id, line);
        record.to_review += u32::from(line.flags.saturating_sub(judged));
    }
    (!record.ends.is_empty()).then_some(record)
}

/// The match to look at next: the newest one with flags of the user's not
/// judged yet. While the user is not known, the newest match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpNext {
    /// Its place in the rows.
    pub row: usize,
    /// How it ended for the user. `None` while the user is not known.
    pub end: Option<MatchEnd>,
    /// The user's flags in it not judged yet. `None` while the user is
    /// not known.
    pub flags_left: Option<u16>,
}

/// `None` for an empty library, and once the user has judged every flag
/// of theirs in every match they played.
pub fn up_next(rows: &[MatchRow], me: Option<SteamId>, judgments: &Judgments) -> Option<UpNext> {
    let newest_first = {
        let mut places: Vec<usize> = (0..rows.len()).collect();
        places.sort_by_key(|place| std::cmp::Reverse(rows[*place].added));
        places
    };
    let mine = |place: &usize| {
        let row = &rows[*place];
        let line = row.line_of(me)?;
        let left = line
            .flags
            .saturating_sub(judged_in(judgments, row.match_id, line));
        (left > 0).then_some(UpNext {
            row: *place,
            end: Some(row.end_for(line.team)),
            flags_left: Some(left),
        })
    };
    let plays_in_any = rows.iter().any(|row| row.line_of(me).is_some());
    if plays_in_any {
        return newest_first.iter().find_map(mine);
    }
    newest_first.first().map(|place| UpNext {
        row: *place,
        end: None,
        flags_left: None,
    })
}
