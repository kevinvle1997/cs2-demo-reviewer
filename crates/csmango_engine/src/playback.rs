use std::time::Duration;

use serde::{Deserialize, Serialize};
use strum::EnumIter;

use crate::constants::{ROUND_LEAD_IN, TICKS_PER_SECOND};
use crate::facts::RoundFact;
use crate::types::Tick;

/// How fast a replay runs against the match's own time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, EnumIter)]
#[serde(rename_all = "snake_case")]
pub enum Speed {
    Quarter,
    Half,
    #[default]
    Normal,
    Double,
    Quadruple,
}

pub fn speed_factor(speed: Speed) -> f64 {
    match speed {
        Speed::Quarter => 0.25,
        Speed::Half => 0.5,
        Speed::Normal => 1.0,
        Speed::Double => 2.0,
        Speed::Quadruple => 4.0,
    }
}

/// Where a replay is: a round, a moment in it, and how it moves on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    /// Counted from 1.
    pub round: u16,
    /// The moment shown, in ticks. The fraction is how far the moment is
    /// past that tick on the way to the next one.
    pub tick: f64,
    pub speed: Speed,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaybackCommand {
    TogglePlaying,
    SetSpeed(Speed),
    /// To a share of the round, from 0 at its start to 1 at its end.
    Scrub(f32),
    GoToRound(u16),
    NextRound,
    PreviousRound,
    /// To a tick of a round, playing from there: how a flag is gone to.
    PlayFrom {
        round: u16,
        tick: Tick,
    },
    /// A whole number of ticks on, or back when negative, and paused
    /// there: how a duel is stepped through.
    Step(i32),
    /// A whole number of seconds on, or back when negative, playing or
    /// paused as it was: how the arrow keys move through a round.
    Skip(i32),
    /// One speed up, or down. At the fastest and the slowest nothing
    /// changes.
    Faster,
    Slower,
}

/// The speed one step up, the fastest for itself.
fn speed_above(speed: Speed) -> Speed {
    match speed {
        Speed::Quarter => Speed::Half,
        Speed::Half => Speed::Normal,
        Speed::Normal => Speed::Double,
        Speed::Double | Speed::Quadruple => Speed::Quadruple,
    }
}

/// The speed one step down, the slowest for itself.
fn speed_below(speed: Speed) -> Speed {
    match speed {
        Speed::Quarter | Speed::Half => Speed::Quarter,
        Speed::Normal => Speed::Half,
        Speed::Double => Speed::Normal,
        Speed::Quadruple => Speed::Double,
    }
}

/// Where a replay enters a round: a moment before it goes live, so that the
/// buy time is there to scrub back into and not there to sit through.
fn round_opening(round: &RoundFact) -> f64 {
    let lead_in = ROUND_LEAD_IN.as_secs_f64() * TICKS_PER_SECOND;
    (f64::from(round.freeze_end.0) - lead_in).max(f64::from(round.start.0))
}

/// The opening of a round, paused. `None` if the match has no such round.
pub fn playback_at_round(round: u16, rounds: &[RoundFact]) -> Option<Playback> {
    let round = round_numbered(round, rounds)?;
    Some(Playback {
        round: round.number,
        tick: round_opening(round),
        speed: Speed::Normal,
        playing: false,
    })
}

fn round_numbered(number: u16, rounds: &[RoundFact]) -> Option<&RoundFact> {
    rounds.iter().find(|round| round.number == number)
}

/// The replay after `elapsed` of real time. A playing replay runs on into
/// the next round and stops at the end of the last one.
pub fn advance(playback: Playback, elapsed: Duration, rounds: &[RoundFact]) -> Playback {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return playback;
    };
    if !playback.playing {
        return playback;
    }
    let tick =
        playback.tick + elapsed.as_secs_f64() * TICKS_PER_SECOND * speed_factor(playback.speed);
    let last = f64::from(round.last.0);
    if tick <= last {
        return Playback { tick, ..playback };
    }
    match round_numbered(playback.round + 1, rounds) {
        Some(next) => Playback {
            round: next.number,
            tick: round_opening(next),
            ..playback
        },
        None => Playback {
            tick: last,
            playing: false,
            ..playback
        },
    }
}

pub fn apply(playback: Playback, command: PlaybackCommand, rounds: &[RoundFact]) -> Playback {
    match command {
        PlaybackCommand::TogglePlaying => Playback {
            playing: !playback.playing,
            ..playback
        },
        PlaybackCommand::SetSpeed(speed) => Playback { speed, ..playback },
        PlaybackCommand::Scrub(share) => scrubbed(playback, share, rounds),
        PlaybackCommand::GoToRound(round) => at_round(playback, round, rounds),
        PlaybackCommand::NextRound => at_round(playback, playback.round + 1, rounds),
        PlaybackCommand::PreviousRound => {
            at_round(playback, playback.round.saturating_sub(1), rounds)
        }
        PlaybackCommand::PlayFrom { round, tick } => played_from(playback, (round, tick), rounds),
        PlaybackCommand::Step(ticks) => stepped(playback, ticks, rounds),
        PlaybackCommand::Skip(seconds) => skipped(playback, seconds, rounds),
        PlaybackCommand::Faster => Playback {
            speed: speed_above(playback.speed),
            ..playback
        },
        PlaybackCommand::Slower => Playback {
            speed: speed_below(playback.speed),
            ..playback
        },
    }
}

/// Some seconds of the match away from the moment shown and inside the
/// round, playing or paused as it was.
fn skipped(playback: Playback, seconds: i32, rounds: &[RoundFact]) -> Playback {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return playback;
    };
    let tick = playback.tick + f64::from(seconds) * TICKS_PER_SECOND;
    Playback {
        tick: tick.clamp(f64::from(round.start.0), f64::from(round.last.0)),
        ..playback
    }
}

/// Paused on a whole tick, `ticks` away from the one shown and inside
/// the round.
fn stepped(playback: Playback, ticks: i32, rounds: &[RoundFact]) -> Playback {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return playback;
    };
    let shown = playback.tick.floor() as i32;
    let tick = shown
        .saturating_add(ticks)
        .clamp(round.start.0, round.last.0);
    Playback {
        tick: f64::from(tick),
        playing: false,
        ..playback
    }
}

/// A tick of a round, held inside the round, and playing. A round the
/// match does not have changes nothing.
fn played_from(playback: Playback, from: (u16, Tick), rounds: &[RoundFact]) -> Playback {
    let (round, tick) = from;
    match round_numbered(round, rounds) {
        Some(round) => Playback {
            round: round.number,
            tick: f64::from(tick.0.clamp(round.start.0, round.last.0)),
            playing: true,
            ..playback
        },
        None => playback,
    }
}

/// The opening of another round, keeping the speed and whether it plays. A
/// round the match does not have changes nothing.
fn at_round(playback: Playback, round: u16, rounds: &[RoundFact]) -> Playback {
    match round_numbered(round, rounds) {
        Some(round) => Playback {
            round: round.number,
            tick: round_opening(round),
            ..playback
        },
        None => playback,
    }
}

fn scrubbed(playback: Playback, share: f32, rounds: &[RoundFact]) -> Playback {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return playback;
    };
    let (start, last) = (f64::from(round.start.0), f64::from(round.last.0));
    let share = f64::from(share.clamp(0.0, 1.0));
    Playback {
        tick: start + (last - start) * share,
        ..playback
    }
}

/// How far through its round a replay is, from 0 to 1.
pub fn round_share(playback: &Playback, rounds: &[RoundFact]) -> f32 {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return 0.0;
    };
    share_of_round(playback.tick, round)
}

/// How far through `round` a tick is, from 0 at its start to 1 at its last
/// tick: the place of that tick on the scrub bar.
pub(crate) fn share_of_round(tick: f64, round: &RoundFact) -> f32 {
    let (start, last) = (f64::from(round.start.0), f64::from(round.last.0));
    if last <= start {
        return 0.0;
    }
    (((tick - start) / (last - start)).clamp(0.0, 1.0)) as f32
}

/// The time into the round, for a clock beside the scrub bar.
pub fn round_time(playback: &Playback, rounds: &[RoundFact]) -> Duration {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return Duration::ZERO;
    };
    let ticks = (playback.tick - f64::from(round.start.0)).max(0.0);
    Duration::from_secs_f64(ticks / TICKS_PER_SECOND)
}
