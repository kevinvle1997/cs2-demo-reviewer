//! The subject's peeks as rows to read and step through, each with the
//! clip that shows it when one was planned.

use csmango_engine::{AimAsk, FightEnd, PeekKind, PeekOutcome, Tick};

use crate::lines::{ClipLine, clip_lines, line_holding};
use crate::plan::MatchClips;

/// The replay starts this long before a peek: a second to see where the
/// player stood.
const LEAD_TICKS: i32 = 64;
const TICKS_PER_SECOND: i32 = 64;

#[derive(Clone, Debug, PartialEq)]
pub struct PeekRow {
    pub kind: PeekKind,
    pub round: u16,
    /// "Wide swing".
    pub name: &'static str,
    /// When in the round it began, as "1:23" from the end of freeze time.
    pub time: String,
    /// "Won", "Lost" or "No kill" for a peek that began a fight.
    pub fight: Option<&'static str>,
    /// What else is known, as one line: how far out, whether an enemy
    /// fired at it, who the fight was against, whether the first shot
    /// came standing still.
    pub detail: String,
    /// Where the replay goes for it.
    pub from: Tick,
    pub moment: AimAsk,
    /// The clip line that shows it, if any.
    pub clip: Option<ClipLine>,
}

pub fn peek_name(kind: PeekKind) -> &'static str {
    match kind {
        PeekKind::Jiggle => "Jiggle peek",
        PeekKind::TightSwing => "Tight swing",
        PeekKind::WideSwing => "Wide swing",
    }
}

pub fn peek_rows(clips: &MatchClips) -> Vec<PeekRow> {
    let lines = clip_lines(clips);
    clips
        .peeks
        .iter()
        .map(|found| peek_row(found, clips, &lines))
        .collect()
}

fn peek_row(found: &PeekOutcome, clips: &MatchClips, lines: &[ClipLine]) -> PeekRow {
    let peek = found.peek;
    let opponent = found.fight.map(|fight| fight.opponent);
    let shown_till = found
        .fight
        .map_or(peek.end, |fight| fight.last.max(peek.end));
    PeekRow {
        kind: peek.kind,
        round: peek.round,
        name: peek_name(peek.kind),
        time: round_time(clips, peek.round, peek.start),
        fight: found.fight.map(|fight| match fight.end {
            FightEnd::Won => "Won",
            FightEnd::Lost => "Lost",
            FightEnd::Open => "No kill",
        }),
        detail: detail(found, clips),
        from: Tick(peek.start.0 - LEAD_TICKS),
        moment: AimAsk {
            player: peek.player,
            tick: peek.out,
            opponent,
        },
        clip: line_holding(lines, clips, (peek.round, peek.start, shown_till)),
    }
}

fn round_time(clips: &MatchClips, round: u16, tick: Tick) -> String {
    let live = clips.rounds.iter().find(|fact| fact.number == round);
    let since = live.map_or(0, |fact| (tick.0 - fact.freeze_end.0).max(0));
    let seconds = since / TICKS_PER_SECOND;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn detail(found: &PeekOutcome, clips: &MatchClips) -> String {
    let peek = found.peek;
    let mut parts = vec![format!("{:.0} units out", peek.units)];
    if peek.shakes > 1 {
        parts.push(format!("shaken {} times", peek.shakes));
    }
    if found.shot_at {
        parts.push("shot at".to_owned());
    }
    let against = found
        .fight
        .and_then(|fight| clips.players.get(usize::from(fight.opponent.0)));
    if let Some(player) = against {
        parts.push(format!("fight with {}", player.name));
    }
    match found.stopped {
        Some(true) => parts.push("first shot standing still".to_owned()),
        Some(false) => parts.push("first shot on the move".to_owned()),
        None => {}
    }
    parts.join(" \u{b7} ")
}
