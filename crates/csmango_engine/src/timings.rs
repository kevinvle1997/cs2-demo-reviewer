use std::collections::BTreeMap;
use std::time::Duration;

use serde::Serialize;

use crate::constants::TIMES_KEPT_PER_KIND;
use crate::frames::percentile;
use crate::types::Bytes;

/// What a measured time was spent on. `of` beside it says which screen or
/// request, in words the program wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Timed {
    /// Window-thread time spent drawing one frame, by screen.
    #[default]
    Frame,
    /// From the first change that asked for a frame to that frame drawn:
    /// how long a click or a store reply waited to show, by screen.
    FrameWait,
    /// Store-thread time spent answering one request, by request.
    StoreRequest,
    /// How long a request waited in the store's queue before its answer
    /// began, by request.
    StoreWait,
    /// One clip frame turned from JPEG into a picture, off the window thread.
    ClipDecode,
    /// From a clip asked for to its first frame read.
    ClipFirstFrame,
}

/// One measured time, and what it was spent on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeTaken {
    pub what: Timed,
    pub of: &'static str,
    pub took: Duration,
}

/// One kind's times over one period, in microseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct TimesSummary {
    pub what: Timed,
    pub of: &'static str,
    pub count: u32,
    pub total: Duration,
    pub p50: Duration,
    pub p90: Duration,
    pub p99: Duration,
    pub max: Duration,
}

#[derive(Debug, Default, PartialEq)]
struct KindTimes {
    /// The first `TIMES_KEPT_PER_KIND` of the period, for the percentiles.
    kept: Vec<Duration>,
    count: u32,
    total: Duration,
    max: Duration,
}

/// Times noted since the last summary, by kind. The count, total and worst
/// stay exact past the bound; the percentiles come from the times kept.
#[derive(Debug, Default, PartialEq)]
pub struct TimeTally {
    kinds: BTreeMap<(Timed, &'static str), KindTimes>,
}

impl TimeTally {
    pub fn note(&mut self, time: TimeTaken) {
        let TimeTaken { what, of, took } = time;
        let kind = self.kinds.entry((what, of)).or_default();
        if kind.kept.len() < TIMES_KEPT_PER_KIND {
            kind.kept.push(took);
        }
        kind.count = kind.count.saturating_add(1);
        kind.total = kind.total.saturating_add(took);
        kind.max = kind.max.max(took);
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    /// Every kind noted since the last call, and forgets them.
    pub fn take_summaries(&mut self) -> Vec<TimesSummary> {
        let Self { kinds } = self;
        std::mem::take(kinds)
            .into_iter()
            .map(|((what, of), times)| summary_of(what, of, times))
            .collect()
    }
}

fn summary_of(what: Timed, of: &'static str, mut times: KindTimes) -> TimesSummary {
    times.kept.sort_unstable();
    TimesSummary {
        what,
        of,
        count: times.count,
        total: times.total,
        p50: percentile_or_zero(&times.kept, 50),
        p90: percentile_or_zero(&times.kept, 90),
        p99: percentile_or_zero(&times.kept, 99),
        max: times.max,
    }
}

fn percentile_or_zero(sorted: &[Duration], percent: usize) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    percentile(sorted, percent)
}

/// What the program itself has used: its memory now and its processor time
/// since it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramUse {
    pub memory: Bytes,
    pub cpu_time: Duration,
}
