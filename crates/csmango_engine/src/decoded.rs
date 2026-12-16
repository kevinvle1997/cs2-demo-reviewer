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
    pub events: DecodedEvents,
    pub projectiles: ProjectileSamples,
}

/// Everything else that happened, each list in tick order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecodedEvents {
    pub damages: Vec<DecodedDamage>,
    pub shots: Vec<DecodedShot>,
    pub blinds: Vec<DecodedBlind>,
    pub grenades: Vec<DecodedGrenadeEvent>,
    pub bomb: Vec<DecodedBombEvent>,
    pub purchases: Vec<DecodedPurchase>,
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
    /// The assister's part was a flash, not damage.
    pub flash_assist: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedDamage {
    pub tick: Tick,
    pub victim: SteamId,
    pub attacker: Option<SteamId>,
    pub weapon: String,
    /// As the game reports it, which can be more than the victim had left.
    pub health_damage: u16,
    pub armor_damage: u16,
    /// The game's own word for where the hit landed.
    pub hit_group: String,
    pub health_left: u8,
}

/// A weapon used: a bullet fired, a knife swung, a grenade let go.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedShot {
    pub tick: Tick,
    pub shooter: SteamId,
    pub weapon: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedBlind {
    pub tick: Tick,
    pub victim: SteamId,
    pub attacker: Option<SteamId>,
    pub seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrenadeKind {
    Flash,
    He,
    Smoke,
    /// A molotov or an incendiary grenade: the demo's entities do not tell
    /// them apart.
    Fire,
    Decoy,
}

/// What a grenade did, or stopped doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrenadeMoment {
    /// It went off: a flash or HE burst, a smoke or fire or decoy started.
    Effect,
    /// A smoke, fire or decoy ended.
    Ended,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedGrenadeEvent {
    pub tick: Tick,
    pub kind: GrenadeKind,
    pub moment: GrenadeMoment,
    /// The game's number for the thing in the world. It is used again for
    /// other things later in the match.
    pub entity: i32,
    pub thrower: Option<SteamId>,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BombMoment {
    PickedUp,
    Dropped,
    PlantStarted,
    Planted,
    DefuseStarted,
    Defused,
    Exploded,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedBombEvent {
    pub tick: Tick,
    pub moment: BombMoment,
    pub player: Option<SteamId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedPurchase {
    pub tick: Tick,
    pub buyer: SteamId,
    /// The game's display name for the item.
    pub item: String,
    pub cost: u16,
    /// The item was sold back, not bought.
    pub sold: bool,
}

/// Where each thrown grenade was at each tick it was in the air or lying
/// in the world, as columns, in tick order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectileSamples {
    pub tick: Vec<Tick>,
    pub entity: Vec<i32>,
    pub kind: Vec<GrenadeKind>,
    pub thrower: Vec<SteamId>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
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
    pub pitch: Vec<f32>,
    pub velocity_x: Vec<f32>,
    pub velocity_y: Vec<f32>,
    pub velocity_z: Vec<f32>,
    pub health: Vec<u8>,
    pub armor: Vec<u8>,
    pub helmet: Vec<bool>,
    pub defuser: Vec<bool>,
    pub money: Vec<u16>,
    /// An index into `names`: the weapon in the player's hands.
    pub weapon: Vec<u16>,
    /// How long the flash that last hit the player lasts, in seconds.
    pub flash_seconds: Vec<f32>,
    pub scoped: Vec<bool>,
    /// An index into `names`: the game's name for where the player stands.
    pub place: Vec<u16>,
    pub alive: Vec<bool>,
    pub presence: Vec<Presence>,
    /// Every weapon and place name the two index columns point into. The
    /// first entry is the empty name.
    pub names: Vec<String>,
}

/// One row of `TickSamples`, for adding to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TickSample {
    pub tick: Tick,
    pub steam_id: u64,
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub velocity: [f32; 3],
    pub health: u8,
    pub armor: u8,
    pub helmet: bool,
    pub defuser: bool,
    pub money: u16,
    pub weapon: u16,
    pub flash_seconds: f32,
    pub scoped: bool,
    pub place: u16,
    pub alive: bool,
    pub presence: Presence,
}

impl TickSamples {
    pub fn push(&mut self, sample: &TickSample) {
        self.tick.push(sample.tick);
        self.steam_id.push(SteamId(sample.steam_id));
        self.x.push(sample.position[0]);
        self.y.push(sample.position[1]);
        self.z.push(sample.position[2]);
        self.yaw.push(sample.yaw);
        self.pitch.push(sample.pitch);
        self.velocity_x.push(sample.velocity[0]);
        self.velocity_y.push(sample.velocity[1]);
        self.velocity_z.push(sample.velocity[2]);
        self.health.push(sample.health);
        self.armor.push(sample.armor);
        self.helmet.push(sample.helmet);
        self.defuser.push(sample.defuser);
        self.money.push(sample.money);
        self.weapon.push(sample.weapon);
        self.flash_seconds.push(sample.flash_seconds);
        self.scoped.push(sample.scoped);
        self.place.push(sample.place);
        self.alive.push(sample.alive);
        self.presence.push(sample.presence);
    }

    /// One row, as it was added.
    pub fn sample(&self, row: usize) -> TickSample {
        TickSample {
            tick: self.tick[row],
            steam_id: self.steam_id[row].0,
            position: [self.x[row], self.y[row], self.z[row]],
            yaw: self.yaw[row],
            pitch: self.pitch[row],
            velocity: [
                self.velocity_x[row],
                self.velocity_y[row],
                self.velocity_z[row],
            ],
            health: self.health[row],
            armor: self.armor[row],
            helmet: self.helmet[row],
            defuser: self.defuser[row],
            money: self.money[row],
            weapon: self.weapon[row],
            flash_seconds: self.flash_seconds[row],
            scoped: self.scoped[row],
            place: self.place[row],
            alive: self.alive[row],
            presence: self.presence[row],
        }
    }

    /// The index of a name in `names`, added if it is new.
    pub fn name_index(&mut self, name: &str) -> u16 {
        if self.names.is_empty() {
            self.names.push(String::new());
        }
        let known = self.names.iter().position(|known| known == name);
        let index = known.unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        });
        // A demo has a few dozen weapon and place names. One past 65,535 reads as no name.
        u16::try_from(index).unwrap_or(0)
    }
}

/// One row of the decoded samples.
#[derive(Clone, Copy)]
pub struct SampleAt<'a> {
    pub samples: &'a TickSamples,
    pub index: usize,
}
