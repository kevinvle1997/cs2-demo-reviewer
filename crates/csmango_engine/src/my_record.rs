use std::collections::HashMap;

use crate::flag_marks::FlagMark;
use crate::index::MatchRow;
use crate::judgment::{JudgedFlags, Judgments};
use crate::match_line::PlayerLine;
use crate::scoreboard::share;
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

    /// The score as every list shows it: the user's side first when they
    /// played in the match, and the winner's first when not, as a score is
    /// said.
    pub fn score_shown(&self, me: Option<SteamId>) -> (u16, u16) {
        let (a, b) = (self.score.team_a, self.score.team_b);
        match self.line_of(me).map(|line| line.team) {
            Some(Team::A) => (a, b),
            Some(Team::B) => (b, a),
            None => (a.max(b), a.min(b)),
        }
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

/// How many of each player's flags in each match have a verdict. A
/// verdict counts where it names a flag the index lists, so one whose
/// flag is no longer raised does not make a match look reviewed. Worked
/// out once for the whole library when a mark or a judgment changes: every
/// row of every list reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JudgedCounts(HashMap<(MatchId, SteamId), u16>);

impl JudgedCounts {
    pub fn of(marks: &[FlagMark], judgments: &Judgments) -> Self {
        let judged = JudgedFlags::of(judgments);
        let mut counts: HashMap<(MatchId, SteamId), u16> = HashMap::new();
        for mark in marks {
            if judged.about(&mark.name()).is_some() {
                let count = counts.entry((mark.match_id, mark.steam_id)).or_default();
                *count = count.saturating_add(1);
            }
        }
        Self(counts)
    }

    pub fn in_match(&self, match_id: MatchId, player: SteamId) -> u16 {
        self.0.get(&(match_id, player)).copied().unwrap_or_default()
    }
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
        share(self.damage, self.rounds)
    }
}

pub fn my_record(
    rows: &[MatchRow],
    me: Option<SteamId>,
    judged: &JudgedCounts,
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
        let judged = judged.in_match(row.match_id, line.steam_id);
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

pub fn up_next(rows: &[MatchRow], me: Option<SteamId>, judged: &JudgedCounts) -> Option<UpNext> {
    let newest_first = {
        let mut places: Vec<usize> = (0..rows.len()).collect();
        places.sort_by_key(|place| std::cmp::Reverse(rows[*place].listed_at()));
        places
    };
    let mine = |place: &usize| {
        let row = &rows[*place];
        let line = row.line_of(me)?;
        let left = line
            .flags
            .saturating_sub(judged.in_match(row.match_id, line.steam_id));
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
