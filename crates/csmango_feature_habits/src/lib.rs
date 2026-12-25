use std::collections::BTreeMap;

use csmango_engine::{
    Flag, FlagMark, Focus, IndexDriver, Message, OpenMatch, PlayerSlot, Problem, SteamId,
    UnixMillis, UtcOffset, Words, day_name, finding_place, flag_key, spot_title,
};

/// Where each of the user's flags happened, as the index keeps it.
pub fn kept_marks(index: &dyn IndexDriver, me: SteamId) -> Result<Vec<FlagMark>, Problem> {
    index.marks_of(me).map_err(Problem::from)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusLines {
    pub habit: String,
    pub cue: String,
    pub dates: String,
    pub watches: Option<String>,
    pub spot: Option<String>,
}

/// `offset_at` is the user's UTC offset at a moment, from the OS driver,
/// so the dates are the user's own days.
pub fn focus_lines(
    focus: &Focus,
    words: &Words,
    offset_at: &dyn Fn(UnixMillis) -> UtcOffset,
) -> FocusLines {
    let day = |at: UnixMillis| day_name(at, offset_at(at));
    let started = day(focus.started);
    let dates = match focus.ended {
        None => format!("Since {started}"),
        Some(ended) => format!("{started} to {}", day(ended)),
    };
    FocusLines {
        habit: focus.plan.habit.clone(),
        cue: focus.plan.cue.clone(),
        dates,
        watches: focus.plan.flag.map(|flag| flag_name(flag, words)),
        spot: focus.plan.spot.as_ref().map(spot_title),
    }
}

pub fn flag_name(flag: Flag, words: &Words) -> String {
    words.sentence(&Message {
        key: format!("flag_{}", flag_key(flag)),
        facts: BTreeMap::new(),
    })
}

/// How many flags of the watched kind the match holds. A focus on a spot
/// counts only those there, and none in a match on another map.
pub fn slips_in(focus: &Focus, open: &OpenMatch, player: Option<PlayerSlot>) -> Option<usize> {
    let flag = focus.plan.flag?;
    let spot = focus.plan.spot.as_ref();
    if spot.is_some_and(|spot| spot.map != open.header.map) {
        return Some(0);
    }
    let at_spot = |finding: &&csmango_engine::Finding| {
        spot.is_none_or(|spot| {
            let team = open
                .players
                .get(usize::from(finding.player.0))
                .map(|player| player.team);
            let side = open
                .rounds
                .iter()
                .find(|round| round.number == finding.round)
                .zip(team)
                .map(|(round, team)| round.side_of(team));
            side == Some(spot.side) && finding_place(finding) == Some(spot.place.as_str())
        })
    };
    let slips = open
        .findings
        .iter()
        .filter(|finding| finding.flag == flag)
        .filter(|finding| player.is_none_or(|slot| finding.player == slot))
        .filter(at_spot)
        .count();
    Some(slips)
}
