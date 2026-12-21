use csmango_engine::{AimAsk, ClipOutcome, ClipRequest, ClipView, Tick};

use crate::plan::MatchClips;

/// One moment of the list: a death with its one or two clips.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipLine {
    /// "Round 7, killed by HObbit".
    pub title: String,
    /// "6.3 s".
    pub length: String,
    /// The clip from the player's own eyes, by its place in the plan.
    pub own: usize,
    /// The clip from the killer's eyes, when there is one.
    pub killer: Option<usize>,
    pub round: u16,
    /// Where the clips start, and where the replay of the moment does.
    pub from: Tick,
    /// The fight the Aim view shows for it.
    pub fight: AimAsk,
}

fn title(clip: &ClipRequest, killer: Option<&ClipRequest>, clips: &MatchClips) -> String {
    let name = killer.and_then(|killer| {
        let player = clips.players.get(usize::from(killer.viewer.0))?;
        Some(player.name.as_str())
    });
    match name {
        Some(name) => format!("Round {}, killed by {name}", clip.round),
        None => format!("Round {}", clip.round),
    }
}

/// The plan as the list shows it: a line per moment, in match order.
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
        })
    };
    all.iter()
        .enumerate()
        .filter_map(own)
        .filter_map(line)
        .collect()
}

/// What the list says of one clip's file: its size once it is there.
pub fn clip_state(kept_bytes: Option<u64>) -> String {
    const MEGABYTE: f64 = 1024.0 * 1024.0;
    match kept_bytes {
        Some(bytes) => format!("recorded, {:.1} MB", bytes as f64 / MEGABYTE),
        None => "not recorded".to_owned(),
    }
}

/// What the list says under a moment's title: its length, and which of
/// its clips are recorded. `kept` holds each planned clip's file size.
pub fn line_state(line: &ClipLine, kept: &[Option<u64>]) -> String {
    let of = |clip: usize| kept.get(clip).copied().flatten();
    let (own, killer) = (of(line.own), line.killer.map(of));
    let none_yet = own.is_none() && killer.flatten().is_none();
    match killer {
        _ if none_yet => format!("{}, not recorded", line.length),
        Some(killer) => format!(
            "{}. Mine: {}. Killer's: {}",
            line.length,
            clip_state(own),
            clip_state(killer)
        ),
        None => format!("{}. Mine: {}", line.length, clip_state(own)),
    }
}

/// The line over the list: how many clips there are and how many of them
/// are recorded.
pub fn clips_summary(clips: &MatchClips, kept: &[Option<u64>]) -> String {
    let planned = clips.plan.clips.len();
    let recorded = kept.iter().flatten().count();
    let seconds: f64 = clips.plan.clips.iter().map(ClipRequest::seconds).sum();
    format!("{recorded} of {planned} clips, {seconds:.0} s")
}

/// How a run came out, for a sentence: recorded, missing, skipped.
pub(crate) fn tally(takes: &[ClipOutcome]) -> (usize, usize, usize) {
    let count = |wanted: fn(&ClipOutcome) -> bool| takes.iter().filter(|take| wanted(take)).count();
    (
        count(|take| matches!(take, ClipOutcome::Recorded { .. })),
        count(|take| matches!(take, ClipOutcome::Missing)),
        count(|take| matches!(take, ClipOutcome::Skipped)),
    )
}
