use csmango_engine::{AimAsk, ClipAnchor, ClipOutcome, ClipRequest, ClipView, Tick};

use crate::plan::MatchClips;

#[derive(Clone, Debug, PartialEq)]
pub struct ClipLine {
    pub title: String,
    pub length: String,
    pub own: usize,
    pub killer: Option<usize>,
    pub round: u16,
    pub from: Tick,
    pub fight: AimAsk,
    pub kind: ClipLineKind,
}

/// Only a death's second view is the killer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipLineKind {
    Death,
    Peek,
}

/// By the anchor, not the triggers: with deaths off, a flag on a death still hangs on the kill.
fn line_kind(anchor: ClipAnchor) -> ClipLineKind {
    match anchor {
        // Every flag a clip follows is raised on a death.
        ClipAnchor::Kill(_) | ClipAnchor::Event(_) => ClipLineKind::Death,
        ClipAnchor::Peek(_) => ClipLineKind::Peek,
    }
}

fn title(clip: &ClipRequest, killer: Option<&ClipRequest>, clips: &MatchClips) -> String {
    let name = killer.and_then(|killer| {
        let player = clips.players.get(usize::from(killer.viewer.0))?;
        Some(player.name.as_str())
    });
    let Some(name) = name else {
        return format!("Round {}", clip.round);
    };
    match line_kind(clip.anchor) {
        ClipLineKind::Death => format!("Round {}, killed by {name}", clip.round),
        ClipLineKind::Peek => format!("Round {}, peek against {name}", clip.round),
    }
}

pub fn clip_lines(clips: &MatchClips) -> Vec<ClipLine> {
    let all = &clips.plan.clips;
    let own = |(place, clip): (usize, &ClipRequest)| (clip.view == ClipView::Own).then_some(place);
    let line = |place: usize| {
        let clip = all.get(place)?;
        let same_moment = |other: &&ClipRequest| {
            other.view == ClipView::Killer
                && other.round == clip.round
                && other.anchor == clip.anchor
        };
        let killer = all.get(place + 1).filter(same_moment);
        Some(ClipLine {
            title: title(clip, killer, clips),
            length: format!("{:.1} s", clip.seconds()),
            own: place,
            killer: killer.map(|_| place + 1),
            round: clip.round,
            from: clip.first,
            fight: AimAsk {
                player: clip.subject,
                tick: clip.moment,
                opponent: killer.map(|killer| killer.viewer),
            },
            kind: line_kind(clip.anchor),
        })
    };
    all.iter()
        .enumerate()
        .filter_map(own)
        .filter_map(line)
        .collect()
}

/// The clip line that shows a moment of the subject's, `from` to `to` in a
/// round: the first clip whose ticks hold all of it. A peek that ended in a
/// death is in that death's clip, so a clip is found by its ticks, not by
/// what it was planned for.
pub fn line_holding(
    lines: &[ClipLine],
    clips: &MatchClips,
    (round, from, to): (u16, Tick, Tick),
) -> Option<ClipLine> {
    lines
        .iter()
        .find(|line| {
            let clip = clips.plan.clips.get(line.own);
            line.round == round && clip.is_some_and(|clip| clip.first <= from && to <= clip.last)
        })
        .cloned()
}

pub fn clip_state(kept_bytes: Option<u64>) -> String {
    const MEGABYTE: f64 = 1024.0 * 1024.0;
    match kept_bytes {
        Some(bytes) => format!("recorded, {:.1} MB", bytes as f64 / MEGABYTE),
        None => "not recorded".to_owned(),
    }
}

pub fn line_state(line: &ClipLine, kept: &[Option<u64>]) -> String {
    let of = |clip: usize| kept.get(clip).copied().flatten();
    let (own, killer) = (of(line.own), line.killer.map(of));
    let none_yet = own.is_none() && killer.flatten().is_none();
    match killer {
        _ if none_yet => format!("{}, not recorded", line.length),
        Some(killer) => format!(
            "{}. Mine: {}. {}: {}",
            line.length,
            clip_state(own),
            second_view(line.kind),
            clip_state(killer)
        ),
        None => format!("{}. Mine: {}", line.length, clip_state(own)),
    }
}

fn second_view(kind: ClipLineKind) -> &'static str {
    match kind {
        ClipLineKind::Death => "Killer's",
        ClipLineKind::Peek => "Theirs",
    }
}

pub fn clips_summary(clips: &MatchClips, kept: &[Option<u64>]) -> String {
    let planned = clips.plan.clips.len();
    let recorded = kept.iter().flatten().count();
    let seconds: f64 = clips.plan.clips.iter().map(ClipRequest::seconds).sum();
    format!("{recorded} of {planned} clips, {seconds:.0} s")
}

pub(crate) fn tally(takes: &[ClipOutcome]) -> (usize, usize, usize) {
    let count = |wanted: fn(&ClipOutcome) -> bool| takes.iter().filter(|take| wanted(take)).count();
    (
        count(|take| matches!(take, ClipOutcome::Recorded { .. })),
        count(|take| matches!(take, ClipOutcome::Missing)),
        count(|take| matches!(take, ClipOutcome::Skipped)),
    )
}
