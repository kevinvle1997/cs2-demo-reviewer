//! What the user's flags say across matches: the mistakes made again at
//! one spot, which one to work on next, and whether the open focus is
//! working. Only flags the user did not set aside are counted.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::finding::{Flag, flag_key};
use crate::flag_marks::FlagMark;
use crate::habits::{Focus, FocusPlan, FocusSpot};
use crate::index::MatchRow;
use crate::judgment::{Judgments, SetAside};
use crate::maps::{map_title, place_title};
use crate::types::{MatchId, Side, SteamId};
use crate::words::{Message, Words};

/// How many of the user's newest matches a habit is looked for in.
pub const HABIT_MATCHES: usize = 20;
/// A habit is this many flags of one kind at one spot...
const HABIT_TIMES: u32 = 3;
/// ...in at least this many matches, so that one bad match is not a habit.
const HABIT_IN_MATCHES: u16 = 2;
/// The matches before a focus started that its "before" rate is taken from.
const BEFORE_MATCHES: usize = 10;
/// A focus looks done when this many matches since it started...
const DONE_AFTER: usize = 5;
/// ...have a rate at most this share of the rate before.
const DONE_SHARE: f32 = 0.5;
/// A kind the user called "Not on me" this many times...
const REJECTED_AFTER: usize = 3;
/// ...and at least this many times as often as "My mistake" is not
/// suggested as a focus.
const REJECTED_RATIO: usize = 2;
const ROUNDS_PER_RATE: f32 = 10.0;

/// The user's flags across the library, as the index holds them.
#[derive(Clone, Copy)]
pub struct MyFlags<'a> {
    pub rows: &'a [MatchRow],
    pub marks: &'a [FlagMark],
    pub judgments: &'a Judgments,
    pub me: SteamId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Habit {
    pub flag: Flag,
    pub spot: FocusSpot,
    pub times: u32,
    pub matches: u16,
}

impl MyFlags<'_> {
    /// The user's matches, oldest first.
    fn my_matches(&self) -> Vec<&MatchRow> {
        let mut mine: Vec<&MatchRow> = self
            .rows
            .iter()
            .filter(|row| row.line_of(Some(self.me)).is_some())
            .collect();
        mine.sort_by_key(|row| (row.added, row.match_id));
        mine
    }

    /// The user's marks that count: those not set aside.
    fn counted(&self) -> impl Iterator<Item = &FlagMark> {
        let set_aside = SetAside::of(self.judgments);
        self.marks
            .iter()
            .filter(move |mark| mark.steam_id == self.me && !set_aside.holds(mark))
    }

    fn rounds_in(&self, row: &MatchRow) -> u32 {
        row.line_of(Some(self.me))
            .map_or(0, |line| u32::from(line.rounds))
    }
}

fn newest<'a>(rows: &[&'a MatchRow], count: usize) -> Vec<&'a MatchRow> {
    rows[rows.len().saturating_sub(count)..].to_vec()
}

#[derive(Default)]
struct Seen {
    times: u32,
    matches: BTreeSet<MatchId>,
}

/// The same kind of flag at the same spot, on the same map and side, in
/// the user's newest matches: most often first.
pub fn recurring_habits(flags: &MyFlags<'_>) -> Vec<Habit> {
    let recent: HashMap<MatchId, &MatchRow> = newest(&flags.my_matches(), HABIT_MATCHES)
        .into_iter()
        .map(|row| (row.match_id, row))
        .collect();
    let mut seen: BTreeMap<(Flag, FocusSpot), Seen> = BTreeMap::new();
    for mark in flags.counted().filter(|mark| !mark.place.is_empty()) {
        let Some(row) = recent.get(&mark.match_id) else {
            continue;
        };
        let spot = FocusSpot {
            map: row.map.clone(),
            side: mark.side,
            place: mark.place.clone(),
        };
        let seen = seen.entry((mark.flag, spot)).or_default();
        seen.times += 1;
        seen.matches.insert(mark.match_id);
    }
    let mut habits: Vec<Habit> = seen
        .into_iter()
        .map(|((flag, spot), seen)| Habit {
            flag,
            spot,
            times: seen.times,
            matches: u16::try_from(seen.matches.len()).unwrap_or(u16::MAX),
        })
        .filter(|habit| habit.times >= HABIT_TIMES && habit.matches >= HABIT_IN_MATCHES)
        .collect();
    habits.sort_by(|one, other| {
        (other.times, other.matches)
            .cmp(&(one.times, one.matches))
            .then_with(|| (one.flag, &one.spot.place).cmp(&(other.flag, &other.spot.place)))
    });
    habits
}

/// Flags per ten of the user's rounds, over some matches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusRate {
    pub per_ten_rounds: f32,
    pub matches: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FocusProgress {
    /// Over the matches just before the focus started; `None` with none.
    pub before: Option<FocusRate>,
    /// Over every match since; `None` with none yet.
    pub since: Option<FocusRate>,
    /// Each match since, oldest first.
    pub each_since: Vec<f32>,
    /// The newest matches since are well under the rate before.
    pub looks_done: bool,
}

fn watches(plan: &FocusPlan, mark: &FlagMark) -> bool {
    plan.flag == Some(mark.flag)
        && plan
            .spot
            .as_ref()
            .is_none_or(|spot| spot.side == mark.side && spot.place == mark.place)
}

/// How many counted flags the focus watches in each match.
fn watched_per_match(flags: &MyFlags<'_>, plan: &FocusPlan) -> HashMap<MatchId, usize> {
    let mut watched: HashMap<MatchId, usize> = HashMap::new();
    for mark in flags.counted().filter(|mark| watches(plan, mark)) {
        *watched.entry(mark.match_id).or_default() += 1;
    }
    watched
}

fn rate_over(
    flags: &MyFlags<'_>,
    watched: &HashMap<MatchId, usize>,
    rows: &[&MatchRow],
) -> Option<FocusRate> {
    let ids: BTreeSet<MatchId> = rows.iter().map(|row| row.match_id).collect();
    let rounds: u32 = rows.iter().map(|row| flags.rounds_in(row)).sum();
    if rounds == 0 {
        return None;
    }
    let times: usize = ids
        .iter()
        .filter_map(|match_id| watched.get(match_id))
        .sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a few thousand flags and rounds at most"
    )]
    let per_ten_rounds = times as f32 * ROUNDS_PER_RATE / rounds as f32;
    Some(FocusRate {
        per_ten_rounds,
        matches: rows.len(),
    })
}

/// How the watched flag went before the focus started and since. A focus
/// on a spot counts only the matches on its map. `None` when the focus
/// watches no flag.
pub fn focus_progress(flags: &MyFlags<'_>, focus: &Focus) -> Option<FocusProgress> {
    let plan = &focus.plan;
    plan.flag?;
    let on_map = |row: &&MatchRow| plan.spot.as_ref().is_none_or(|spot| spot.map == row.map);
    let mine: Vec<&MatchRow> = flags.my_matches().into_iter().filter(on_map).collect();
    let (before, since): (Vec<&MatchRow>, Vec<&MatchRow>) =
        mine.into_iter().partition(|row| row.added < focus.started);
    let watched = watched_per_match(flags, plan);
    let before = rate_over(flags, &watched, &newest(&before, BEFORE_MATCHES));
    let each_since = since
        .iter()
        .filter_map(|row| rate_over(flags, &watched, &[*row]))
        .map(|rate| rate.per_ten_rounds)
        .collect();
    let newest_since = rate_over(flags, &watched, &newest(&since, DONE_AFTER));
    let looks_done = match (before, newest_since) {
        (Some(before), Some(now)) => {
            since.len() >= DONE_AFTER
                && before.per_ten_rounds > 0.0
                && now.per_ten_rounds <= before.per_ten_rounds * DONE_SHARE
        }
        _ => false,
    };
    Some(FocusProgress {
        before,
        since: rate_over(flags, &watched, &since),
        each_since,
        looks_done,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusSuggestion {
    pub plan: FocusPlan,
    /// Why this one, in a sentence.
    pub why: String,
}

fn plain(key: String, words: &Words) -> String {
    words.sentence(&Message {
        key,
        facts: BTreeMap::new(),
    })
}

pub fn flag_title(flag: Flag, words: &Words) -> String {
    plain(format!("flag_{}", flag_key(flag)), words)
}

pub fn side_name(side: Side) -> &'static str {
    match side {
        Side::T => "T side",
        Side::Ct => "CT side",
    }
}

pub fn spot_title(spot: &FocusSpot) -> String {
    format!(
        "{} on {} {}",
        place_title(&spot.place),
        map_title(&spot.map),
        side_name(spot.side)
    )
}

fn mostly_rejected(flag: Flag, judgments: &Judgments) -> bool {
    let (right, wrong) = judgments.tally(flag);
    wrong >= REJECTED_AFTER && wrong >= right * REJECTED_RATIO
}

/// A focus on one kind of flag, anywhere or at one spot, with the kind's
/// own goal and cue.
pub fn focus_plan_for(flag: Flag, spot: Option<FocusSpot>, words: &Words) -> FocusPlan {
    FocusPlan {
        habit: plain(format!("focus_goal_{}", flag_key(flag)), words),
        cue: plain(format!("focus_cue_{}", flag_key(flag)), words),
        flag: Some(flag),
        spot,
    }
}

fn times_text(times: u32, matches: u16) -> String {
    let in_matches = if matches == 1 {
        "1 match".to_owned()
    } else {
        format!("{matches} matches")
    };
    format!("{times} times in {in_matches}")
}

/// The kind of flag the user has most in their newest matches, with how
/// many times and over how many matches.
fn top_kind(flags: &MyFlags<'_>, kept: impl Fn(Flag) -> bool) -> Option<(Flag, u32, usize)> {
    let recent: BTreeSet<MatchId> = newest(&flags.my_matches(), HABIT_MATCHES)
        .iter()
        .map(|row| row.match_id)
        .collect();
    let mut kinds: BTreeMap<Flag, u32> = BTreeMap::new();
    for mark in flags
        .counted()
        .filter(|mark| recent.contains(&mark.match_id))
    {
        *kinds.entry(mark.flag).or_default() += 1;
    }
    let (flag, times) = kinds
        .into_iter()
        .filter(|(flag, times)| kept(*flag) && *times >= HABIT_TIMES)
        .max_by(|(one, one_times), (other, other_times)| {
            one_times.cmp(other_times).then(other.cmp(one))
        })?;
    Some((flag, times, recent.len()))
}

/// What to work on next: the most frequent habit at one spot, or else the
/// kind of flag the user has most in their newest matches. Kinds the user
/// mostly calls "Not on me" are passed over.
pub fn suggest_focus(flags: &MyFlags<'_>, words: &Words) -> Option<FocusSuggestion> {
    let kept = |flag: Flag| !mostly_rejected(flag, flags.judgments);
    if let Some(habit) = recurring_habits(flags)
        .into_iter()
        .find(|habit| kept(habit.flag))
    {
        let why = format!(
            "{} at {}: {}.",
            flag_title(habit.flag, words),
            spot_title(&habit.spot),
            times_text(habit.times, habit.matches)
        );
        return Some(FocusSuggestion {
            plan: focus_plan_for(habit.flag, Some(habit.spot), words),
            why,
        });
    }
    let (flag, times, matches) = top_kind(flags, kept)?;
    let why = format!(
        "{}: {times} times in your last {matches} matches.",
        flag_title(flag, words),
    );
    Some(FocusSuggestion {
        plan: focus_plan_for(flag, None, words),
        why,
    })
}
