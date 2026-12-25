use std::collections::VecDeque;
use std::time::Duration;

use serde::Serialize;

use crate::check::WindowPlace;
use crate::constants::{FRAME_BUDGET_SHARE_OF_REFRESH, FRAMES_REMEMBERED};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Redraw {
    #[default]
    EveryRefresh,
    EverySecondRefresh,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FramePlan {
    pub budget: Duration,
    pub redraw: Redraw,
}

/// The frame loop passes in what it measured. Input is still handled on every
/// refresh; only the replay redraw is thinned.
pub fn plan_frames(refresh: Duration, cost_p99: Duration) -> FramePlan {
    let budget = refresh / FRAME_BUDGET_SHARE_OF_REFRESH;
    let over_budget = cost_p99 > budget;
    let redraw = if over_budget {
        Redraw::EverySecondRefresh
    } else {
        Redraw::EveryRefresh
    };
    FramePlan { budget, redraw }
}

/// A replay or clip left playing behind the game draws this often: about 30
/// times a second, still smooth to watch on a second monitor, and an eighth
/// of what a 240 Hz display asks for. It is the rate GPUI itself holds a
/// window to that is not in front, which the app turns off for when no game
/// runs.
pub const DRAW_BEHIND_THE_GAME_EVERY: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawPace {
    WithTheDisplay,
    BehindTheGame,
}

/// How often a playing replay or clip draws. The window cannot tell that
/// another one covers it, so "not in front while CS2 runs" stands for
/// "behind the game": there every frame drawn is work taken from the
/// game's graphics card. With no game running a window that is not in
/// front keeps the display's rate, for a replay watched on a second
/// monitor.
pub fn draw_pace(window: WindowPlace, game_running: bool) -> DrawPace {
    match (window, game_running) {
        (WindowPlace::Behind, true) => DrawPace::BehindTheGame,
        (WindowPlace::InFront, _) | (WindowPlace::Behind, false) => DrawPace::WithTheDisplay,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Time since the frame before it.
    pub gap: Duration,
    pub cost: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameReading {
    pub frames: u32,
    pub refresh: Duration,
    pub cost_p50: Duration,
    pub cost_p99: Duration,
}

/// The display's refresh interval: the system's figure when it reports one,
/// otherwise the usual gap between frames. That gap is two refreshes while
/// every second one is skipped on purpose.
pub fn refresh_interval(
    reported: Option<Duration>,
    reading: &FrameReading,
    redraw: Redraw,
) -> Duration {
    if let Some(reported) = reported {
        return reported;
    }
    match redraw {
        Redraw::EveryRefresh => reading.refresh,
        Redraw::EverySecondRefresh => reading.refresh / 2,
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct FrameTimes {
    frames: VecDeque<Frame>,
}

impl FrameTimes {
    pub fn note_frame(&mut self, frame: Frame) {
        if self.frames.len() == FRAMES_REMEMBERED {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    pub fn reading(&self) -> Option<FrameReading> {
        if self.frames.is_empty() {
            return None;
        }
        let gaps = sorted(self.frames.iter().map(|frame| frame.gap));
        let costs = sorted(self.frames.iter().map(|frame| frame.cost));
        Some(FrameReading {
            frames: u32::try_from(self.frames.len()).expect("bounded by FRAMES_REMEMBERED"),
            // The median gap: a missed refresh doubles one gap and leaves the median alone.
            refresh: percentile(&gaps, 50),
            cost_p50: percentile(&costs, 50),
            cost_p99: percentile(&costs, 99),
        })
    }

    pub fn forget_frames(&mut self) {
        let Self { frames } = self;
        frames.clear();
    }
}

pub(crate) fn sorted(durations: impl Iterator<Item = Duration>) -> Vec<Duration> {
    let mut sorted: Vec<Duration> = durations.collect();
    sorted.sort_unstable();
    sorted
}

pub(crate) fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let last = sorted.len() - 1;
    let rank = (sorted.len() * percent).div_ceil(100).saturating_sub(1);
    sorted[rank.min(last)]
}
