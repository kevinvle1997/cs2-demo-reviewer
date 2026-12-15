use std::time::Duration;

use csmango_engine::{
    DrawList, MapProjection, OpenMatch, Playback, PlaybackCommand, ReplayScene, RoundRequest,
    RoundTicks, ViewTransform, advance, apply, fill_replay_draw_list, map_projection,
    playback_at_round, projection_fitting,
};

use crate::open_match::Opened;

/// An open match being played back. This is plain state the window holds:
/// nothing here reads the disk, so a frame may call any of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    open: OpenMatch,
    playback: Playback,
    /// The ticks of one round. They are the shown round's, except for the
    /// moment after the replay moved to another round and before its ticks
    /// arrived.
    ticks: RoundTicks,
    projection: Option<MapProjection>,
}

impl Replay {
    /// `None` for a match without a first round, which the gate never lets
    /// into the library.
    pub fn new(opened: Opened) -> Option<Self> {
        let playback = playback_at_round(1, &opened.open.rounds)?;
        let projection = map_projection(&opened.open.header.map)
            .or_else(|| projection_fitting(&opened.first_round));
        Some(Self {
            open: opened.open,
            playback,
            ticks: opened.first_round,
            projection,
        })
    }

    pub fn open(&self) -> &OpenMatch {
        &self.open
    }

    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    pub fn command(&mut self, command: PlaybackCommand) {
        self.playback = apply(self.playback, command, &self.open.rounds);
    }

    /// Moves a playing replay on by `elapsed` of real time. It waits while
    /// the ticks of the round it has reached are still being read.
    pub fn advance(&mut self, elapsed: Duration) {
        if self.missing_round().is_none() {
            self.playback = advance(self.playback, elapsed, &self.open.rounds);
        }
    }

    /// The round the replay is in but does not hold the ticks of yet.
    pub fn missing_round(&self) -> Option<RoundRequest> {
        let held = self.ticks.round == self.playback.round;
        (!held).then_some(RoundRequest {
            match_id: self.open.match_id,
            round: self.playback.round,
        })
    }

    /// Takes a round's ticks once they are read. Ticks of a round the replay
    /// has since left are dropped.
    pub fn round_loaded(&mut self, ticks: RoundTicks) {
        if ticks.round != self.playback.round {
            return;
        }
        if map_projection(&self.open.header.map).is_none() {
            self.projection = projection_fitting(&ticks);
        }
        self.ticks = ticks;
    }

    /// Refills `out` with this moment's players. While a round's ticks are
    /// missing, the list holds nobody.
    pub fn fill(&self, paint: &ReplayPaint<'_>, out: &mut DrawList) {
        let ready = self.missing_round().is_none();
        let (Some(projection), true) = (&self.projection, ready) else {
            out.dots.clear();
            return;
        };
        let scene = ReplayScene {
            ticks: &self.ticks,
            tick: self.playback.tick,
            projection,
            view: paint.view,
        };
        fill_replay_draw_list(&scene, out);
    }
}

/// What a frame brings to a replay to be drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayPaint<'a> {
    pub view: &'a ViewTransform,
}
