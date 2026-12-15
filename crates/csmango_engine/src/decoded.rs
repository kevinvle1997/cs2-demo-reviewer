use crate::demo::DemoHeader;
use crate::types::{Side, SteamId, Tick};

/// What the demo driver hands over: the demo's own rows, typed and unjudged.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedDemo {
    pub header: DemoHeader,
    pub players: Vec<DecodedPlayer>,
    /// In tick order.
    pub round_events: Vec<RoundEvent>,
    pub kills: Vec<DecodedKill>,
    pub samples: TickSamples,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedPlayer {
    pub steam_id: SteamId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoundEvent {
    pub tick: Tick,
    /// The game's own count of scored rounds when the event fired.
    pub rounds_played: u16,
    pub kind: RoundEventKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RoundEventKind {
    Start,
    FreezeEnd,
    End {
        winner: Option<Side>,
        reason: String,
    },
    OfficiallyEnded,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedKill {
    pub tick: Tick,
    pub victim: SteamId,
    pub attacker: Option<SteamId>,
    pub assister: Option<SteamId>,
    pub weapon: String,
    pub headshot: bool,
}

/// Whether a player was in the game at a tick, and on which side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    /// Not connected, or watching.
    #[default]
    Absent,
    T,
    Ct,
}

/// One row per player per tick the demo recorded, as columns, in tick order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TickSamples {
    pub tick: Vec<Tick>,
    pub steam_id: Vec<SteamId>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
    pub yaw: Vec<f32>,
    pub health: Vec<u8>,
    pub alive: Vec<bool>,
    pub presence: Vec<Presence>,
}

/// One row of the decoded samples.
#[derive(Clone, Copy)]
pub struct SampleAt<'a> {
    pub samples: &'a TickSamples,
    pub index: usize,
}
