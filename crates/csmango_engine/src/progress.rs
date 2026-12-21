use crate::finding::Flag;
use crate::index::MatchRow;
use crate::judgment::{Judgments, Verdict};
use crate::types::{MatchId, SteamId};

const ROUNDS_PER_RATE: f32 = 10.0;
const USUAL_OVER: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagRate {
    pub match_id: MatchId,
    pub per_ten_rounds: f32,
}

pub fn flag_rates(rows: &[MatchRow], me: Option<SteamId>, last: usize) -> Vec<FlagRate> {
    let mut mine: Vec<(&MatchRow, f32)> = rows
        .iter()
        .filter_map(|row| {
            let line = row.line_of(me)?;
            (line.rounds > 0).then(|| {
                let per_round = f32::from(line.flags) / f32::from(line.rounds);
                (row, per_round * ROUNDS_PER_RATE)
            })
        })
        .collect();
    mine.sort_by_key(|(row, _)| row.added);
    let skipped = mine.len().saturating_sub(last);
    mine.into_iter()
        .skip(skipped)
        .map(|(row, per_ten_rounds)| FlagRate {
            match_id: row.match_id,
            per_ten_rounds,
        })
        .collect()
}

/// The rate the newest match is measured against: the mean of the up to
/// ten matches before it. `None` with fewer than two matches.
pub fn usual_rate(rates: &[FlagRate]) -> Option<f32> {
    let (_, before) = rates.split_last()?;
    let before = &before[before.len().saturating_sub(USUAL_OVER)..];
    if before.is_empty() {
        return None;
    }
    let sum: f32 = before.iter().map(|rate| rate.per_ten_rounds).sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "at most ten matches are averaged"
    )]
    let count = before.len() as f32;
    Some(sum / count)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MistakeCount {
    pub flag: Flag,
    pub count: u32,
}

pub fn mistakes_by_kind(
    judgments: &Judgments,
    me: SteamId,
    matches: &[MatchId],
) -> Vec<MistakeCount> {
    let mut counts: Vec<MistakeCount> = Vec::new();
    let mistakes = judgments.judged.iter().filter(|judgment| {
        judgment.player == me
            && judgment.verdict == Verdict::Right
            && matches.contains(&judgment.match_id)
    });
    for judgment in mistakes {
        match counts
            .iter_mut()
            .find(|counted| counted.flag == judgment.flag)
        {
            Some(counted) => counted.count += 1,
            None => counts.push(MistakeCount {
                flag: judgment.flag,
                count: 1,
            }),
        }
    }
    counts.sort_by_key(|counted| (std::cmp::Reverse(counted.count), counted.flag));
    counts
}
