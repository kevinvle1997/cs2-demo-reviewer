use crate::demo::DemoHeader;
use crate::types::{PlayerSlot, Side, SteamId, Team, Tick};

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

/// The fact tables of one match: what the demo says, shaped for storage.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchFacts {
    pub header: DemoHeader,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub kills: Vec<KillFact>,
    /// One entry per round, in round order.
    pub ticks: Vec<RoundTicks>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFact {
    pub slot: PlayerSlot,
    pub steam_id: SteamId,
    pub name: String,
    pub team: Team,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoundFact {
    /// Counted from 1.
    pub number: u16,
    pub start: Tick,
    pub freeze_end: Tick,
    pub end: Tick,
    /// The last tick that belongs to this round: the tick before the next
    /// round starts.
    pub last: Tick,
    pub winner: Side,
    /// The game's own word for how the round ended. It becomes an enum with
    /// the scoreboard, once every value the game uses has been seen.
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KillFact {
    pub round: u16,
    pub tick: Tick,
    pub victim: PlayerSlot,
    /// `None` when the world did it: a fall, the bomb.
    pub attacker: Option<PlayerSlot>,
    pub assister: Option<PlayerSlot>,
    /// The game's own name for the weapon, until the weapon table exists.
    pub weapon: String,
    pub headshot: bool,
}

/// Every tick of one round for every player, as columns. There is a row for
/// each player at each tick whether or not the player was there, sorted by
/// player then tick, so a sample is found by arithmetic: see `row`.
#[derive(Clone, Debug, PartialEq)]
pub struct RoundTicks {
    pub round: u16,
    pub first: Tick,
    pub ticks: u32,
    pub players: u8,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
    pub yaw: Vec<f32>,
    pub health: Vec<u8>,
    pub alive: Vec<bool>,
    pub presence: Vec<Presence>,
}

impl RoundTicks {
    /// A round in which nobody has been seen yet.
    pub fn absent(round: &RoundFact, players: u8) -> Self {
        let ticks = (round.last.0 - round.start.0 + 1).max(0).cast_unsigned();
        let rows = ticks as usize * usize::from(players);
        Self {
            round: round.number,
            first: round.start,
            ticks,
            players,
            x: vec![0.0; rows],
            y: vec![0.0; rows],
            z: vec![0.0; rows],
            yaw: vec![0.0; rows],
            health: vec![0; rows],
            alive: vec![false; rows],
            presence: vec![Presence::Absent; rows],
        }
    }

    /// Copies one decoded sample into a row of every column.
    pub fn put(&mut self, row: usize, sample: SampleAt<'_>) {
        let SampleAt { samples, index } = sample;
        self.x[row] = samples.x[index];
        self.y[row] = samples.y[index];
        self.z[row] = samples.z[index];
        self.yaw[row] = samples.yaw[index];
        self.health[row] = samples.health[index];
        self.alive[row] = samples.alive[index];
        self.presence[row] = samples.presence[index];
    }

    /// Where a player's sample at a tick sits in every column, or `None`
    /// outside the round.
    pub fn row(&self, slot: PlayerSlot, tick: Tick) -> Option<usize> {
        let offset = u32::try_from(tick.0 - self.first.0).ok()?;
        let inside = offset < self.ticks && slot.0 < self.players;
        inside.then(|| usize::from(slot.0) * self.ticks as usize + offset as usize)
    }
}
