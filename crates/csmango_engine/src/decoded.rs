use crate::demo::DemoHeader;
use crate::types::{Side, SteamId, Tick};

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedDemo {
    pub header: DemoHeader,
    pub players: Vec<DecodedPlayer>,
    pub round_events: Vec<RoundEvent>,
    pub kills: Vec<DecodedKill>,
    pub samples: TickSamples,
    pub events: DecodedEvents,
    pub projectiles: ProjectileSamples,
}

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
    pub flash_assist: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedDamage {
    pub tick: Tick,
    pub victim: SteamId,
    pub attacker: Option<SteamId>,
    pub weapon: String,
    pub health_damage: u16,
    pub armor_damage: u16,
    pub hit_group: String,
    pub health_left: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedShot {
    pub tick: Tick,
    pub shooter: SteamId,
    pub weapon: String,
    pub bullet: Option<Bullet>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bullet {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub inaccuracy: f32,
    pub recoil_index: f32,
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
    Fire,
    Decoy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrenadeMoment {
    Effect,
    Ended,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedGrenadeEvent {
    pub tick: Tick,
    pub kind: GrenadeKind,
    pub moment: GrenadeMoment,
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
    pub item: String,
    pub cost: u16,
    pub sold: bool,
}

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Absent,
    T,
    Ct,
}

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
    pub weapon: Vec<u16>,
    pub flash_seconds: Vec<f32>,
    pub scoped: Vec<bool>,
    pub place: Vec<u16>,
    pub alive: Vec<bool>,
    pub presence: Vec<Presence>,
    pub duck: Vec<u8>,
    pub airborne: Vec<bool>,
    pub walking: Vec<bool>,
    pub keys: Vec<u8>,
    pub spotted_by: Vec<u32>,
    pub names: Vec<String>,
    pub spotters: Vec<SteamId>,
}

pub struct Keys;

impl Keys {
    pub const FORWARD: u8 = 1;
    pub const BACK: u8 = 1 << 1;
    pub const LEFT: u8 = 1 << 2;
    pub const RIGHT: u8 = 1 << 3;
    pub const FIRE: u8 = 1 << 4;
    pub const JUMP: u8 = 1 << 5;
    pub const DUCK: u8 = 1 << 6;
    pub const WALK: u8 = 1 << 7;
}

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
    pub duck: u8,
    pub airborne: bool,
    pub walking: bool,
    pub keys: u8,
    pub spotted_by: u32,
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
        self.duck.push(sample.duck);
        self.airborne.push(sample.airborne);
        self.walking.push(sample.walking);
        self.keys.push(sample.keys);
        self.spotted_by.push(sample.spotted_by);
    }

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
            duck: self.duck[row],
            airborne: self.airborne[row],
            walking: self.walking[row],
            keys: self.keys[row],
            spotted_by: self.spotted_by[row],
        }
    }

    pub fn spotter_bit(&mut self, steam_id: SteamId) -> Option<u32> {
        let known = self.spotters.iter().position(|known| *known == steam_id);
        let place = known.unwrap_or_else(|| {
            self.spotters.push(steam_id);
            self.spotters.len() - 1
        });
        1_u32.checked_shl(u32::try_from(place).ok()?)
    }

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

#[derive(Clone, Copy)]
pub struct SampleAt<'a> {
    pub samples: &'a TickSamples,
    pub index: usize,
}
