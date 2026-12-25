use std::time::Duration;

use serde::{Deserialize, Serialize};
use strum::EnumIter;

use crate::constants::{ROUND_LEAD_IN, TICKS_PER_SECOND};
use crate::facts::RoundFact;
use crate::types::Tick;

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

fn speed_factor(speed: Speed) -> f64 {
    match speed {
        Speed::Quarter => 0.25,
        Speed::Half => 0.5,
        Speed::Normal => 1.0,
        Speed::Double => 2.0,
        Speed::Quadruple => 4.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    pub round: u16,
    pub tick: f64,
    pub speed: Speed,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaybackCommand {
    TogglePlaying,
    SetSpeed(Speed),
    Scrub(f32),
    GoToRound(u16),
    NextRound,
    PreviousRound,
    PlayFrom { round: u16, tick: Tick },
    Step(i32),
    Skip(i32),
    Faster,
    Slower,
}

fn speed_above(speed: Speed) -> Speed {
    match speed {
        Speed::Quarter => Speed::Half,
        Speed::Half => Speed::Normal,
        Speed::Normal => Speed::Double,
        Speed::Double | Speed::Quadruple => Speed::Quadruple,
    }
}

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

pub fn round_share(playback: &Playback, rounds: &[RoundFact]) -> f32 {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return 0.0;
    };
    share_of_round(playback.tick, round)
}

pub(crate) fn share_of_round(tick: f64, round: &RoundFact) -> f32 {
    let (start, last) = (f64::from(round.start.0), f64::from(round.last.0));
    if last <= start {
        return 0.0;
    }
    (((tick - start) / (last - start)).clamp(0.0, 1.0)) as f32
}

pub fn round_time(playback: &Playback, rounds: &[RoundFact]) -> Duration {
    let Some(round) = round_numbered(playback.round, rounds) else {
        return Duration::ZERO;
    };
    let ticks = (playback.tick - f64::from(round.freeze_end.0)).max(0.0);
    Duration::from_secs_f64(ticks / TICKS_PER_SECOND)
}
