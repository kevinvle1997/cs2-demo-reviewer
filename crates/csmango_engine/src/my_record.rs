use crate::index::MatchRow;
use crate::judgment::{JudgedCounts, Judgments};
use crate::match_line::PlayerLine;
use crate::types::{MatchId, SteamId, Team};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchEnd {
    Won,
    Lost,
    Tied,
}

impl MatchRow {
    pub fn line_of(&self, me: Option<SteamId>) -> Option<&PlayerLine> {
        let me = me?;
        self.lines.iter().find(|line| line.steam_id == me)
    }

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

pub fn judged_in(judgments: &Judgments, match_id: MatchId, line: &PlayerLine) -> u16 {
    let judged = judgments
        .judged
        .iter()
        .filter(|judgment| judgment.match_id == match_id && judgment.player == line.steam_id);
    u16::try_from(judged.count())
        .unwrap_or(u16::MAX)
        .min(line.flags)
}

/// `judged_in` for many matches: the counts are gathered once.
fn judged_counted(counts: &JudgedCounts, match_id: MatchId, line: &PlayerLine) -> u16 {
    counts.of_player(match_id, line.steam_id).min(line.flags)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MyRecord {
    pub won: u16,
    pub lost: u16,
    pub tied: u16,
    pub ends: Vec<MatchEnd>,
    pub kills: u32,
    pub deaths: u32,
    pub damage: u32,
    pub rounds: u32,
    pub to_review: u32,
}

impl MyRecord {
    pub fn adr(&self) -> f32 {
        if self.rounds == 0 {
            return 0.0;
        }
        self.damage as f32 / self.rounds as f32
    }
}

pub fn my_record(
    rows: &[MatchRow],
    me: Option<SteamId>,
    judgments: &Judgments,
) -> Option<MyRecord> {
    let mut record = MyRecord::default();
    let counts = JudgedCounts::of(judgments);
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
        let judged = judged_counted(&counts, row.match_id, line);
        record.to_review += u32::from(line.flags.saturating_sub(judged));
    }
    (!record.ends.is_empty()).then_some(record)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpNext {
    pub row: usize,
    pub end: Option<MatchEnd>,
    pub flags_left: Option<u16>,
}

pub fn up_next(rows: &[MatchRow], me: Option<SteamId>, judgments: &Judgments) -> Option<UpNext> {
    let newest_first = {
        let mut places: Vec<usize> = (0..rows.len()).collect();
        places.sort_by_key(|place| std::cmp::Reverse(rows[*place].added));
        places
    };
    let counts = JudgedCounts::of(judgments);
    let mine = |place: &usize| {
        let row = &rows[*place];
        let line = row.line_of(me)?;
        let left = line
            .flags
            .saturating_sub(judged_counted(&counts, row.match_id, line));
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
