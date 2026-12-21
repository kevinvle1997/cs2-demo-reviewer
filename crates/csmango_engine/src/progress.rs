//! How the user is doing over their recent matches, as the Home screen
//! draws it: their flags per ten rounds, match by match, and the kinds
//! of flag they agreed were their mistake.

use crate::finding::Flag;
use crate::index::MatchRow;
use crate::judgment::{Judgments, Verdict};
use crate::types::{MatchId, SteamId};

/// Rounds the rate of flags is counted per: a number a player can hold
/// in their head ("two flags every ten rounds").
const ROUNDS_PER_RATE: f32 = 10.0;
/// The matches before the newest one that make up the user's usual rate.
const USUAL_OVER: usize = 10;

/// One match the user played, as a step of their trend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagRate {
    pub match_id: MatchId,
    /// The user's flags in it for every ten rounds they played.
    pub per_ten_rounds: f32,
}

/// The user's flag rate in the newest `last` matches they played, the
/// oldest first. A match they were in for no rounds is left out.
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

/// One kind of flag the user said was their mistake, and how often.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MistakeCount {
    pub flag: Flag,
    pub count: u32,
}

/// The kinds of flag the user judged "my mistake" in the given matches,
/// the most frequent first; kinds as often as each other keep the order
/// the rules list them in.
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
