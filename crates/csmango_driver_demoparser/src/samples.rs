use ahash::AHashMap;
use csmango_engine::{DriverError, Presence, SteamId, Tick, TickSample, TickSamples};
use parser::parse_demo::DemoOutput;
use parser::second_pass::variants::{StrDict, VarVec};

use crate::failure::unclaimed;
use crate::request::{
    AIRBORNE, ALIVE, ARMOR, DEFUSER, DUCK, FLASH_SECONDS, HEALTH, HELMET, KEYS, MONEY, PITCH,
    PLACE, SCOPED, SPOTTED_BY, TEAM, VELOCITY_X, VELOCITY_Y, VELOCITY_Z, WALKING, WEAPON, X, Y,
    YAW, Z,
};

/// demoparser2 adds these two to every tick pass, under these names.
pub(crate) const TICK: &str = "tick";
pub(crate) const STEAM_ID: &str = "steamid";

const T_TEAM: u32 = 2;
const CT_TEAM: u32 = 3;

/// The tick pass's columns as the engine's: one row per player per tick, in
/// the parser's order, which is by tick.
pub(crate) fn samples(output: &DemoOutput) -> Result<TickSamples, DriverError> {
    let mut samples = TickSamples::default();
    let columns = Columns::of(output, &mut samples)?;
    for row in 0..columns.tick.len() {
        if let Some(mut sample) = columns.sample(row) {
            sample.spotted_by = columns.spotted_by(row, &mut samples);
            samples.push(&sample);
        }
    }
    Ok(samples)
}

struct Columns<'a> {
    tick: &'a [Option<i32>],
    steam_id: &'a [Option<u64>],
    position: [&'a [Option<f32>]; 3],
    view: [&'a [Option<f32>]; 2],
    velocity: [&'a [Option<f32>]; 3],
    health: &'a [Option<i32>],
    armor: &'a [Option<i32>],
    helmet: &'a [Option<bool>],
    defuser: &'a [Option<bool>],
    money: &'a [Option<i32>],
    weapon: NameColumn<'a>,
    flash_seconds: &'a [Option<f32>],
    scoped: &'a [Option<bool>],
    place: NameColumn<'a>,
    alive: &'a [Option<bool>],
    team: &'a [Option<u32>],
    duck: &'a [Option<f32>],
    airborne: &'a [Option<bool>],
    walking: &'a [Option<bool>],
    keys: [&'a [Option<bool>]; 8],
    spotted_by: &'a [Vec<u64>],
}

impl<'a> Columns<'a> {
    fn of(output: &'a DemoOutput, samples: &mut TickSamples) -> Result<Self, DriverError> {
        let named = Named::of(output);
        Ok(Self {
            tick: named.whole_numbers(TICK)?,
            steam_id: named.steam_ids(STEAM_ID)?,
            position: [named.floats(X)?, named.floats(Y)?, named.floats(Z)?],
            view: [named.floats(YAW)?, named.floats(PITCH)?],
            velocity: [
                named.floats(VELOCITY_X)?,
                named.floats(VELOCITY_Y)?,
                named.floats(VELOCITY_Z)?,
            ],
            health: named.whole_numbers(HEALTH)?,
            armor: named.whole_numbers(ARMOR)?,
            helmet: named.flags(HELMET)?,
            defuser: named.flags(DEFUSER)?,
            money: named.whole_numbers(MONEY)?,
            weapon: named.names(WEAPON, samples)?,
            flash_seconds: named.floats(FLASH_SECONDS)?,
            scoped: named.flags(SCOPED)?,
            place: named.names(PLACE, samples)?,
            alive: named.flags(ALIVE)?,
            team: named.counts(TEAM)?,
            duck: named.floats(DUCK)?,
            airborne: named.flags(AIRBORNE)?,
            walking: named.flags(WALKING)?,
            keys: named.keys()?,
            spotted_by: named.id_lists(SPOTTED_BY)?,
        })
    }

    /// Who has the row's player on their radar, as bits of the samples'
    /// own list of spotters.
    fn spotted_by(&self, row: usize, samples: &mut TickSamples) -> u32 {
        let spotters = self.spotted_by.get(row).map_or(&[][..], Vec::as_slice);
        spotters
            .iter()
            .filter_map(|spotter| samples.spotter_bit(SteamId(*spotter)))
            .fold(0, |bits, bit| bits | bit)
    }

    /// The keys held down in a row, one bit each in the engine's order.
    fn keys(&self, row: usize) -> u8 {
        let held = |(place, key): (usize, &&[Option<bool>])| {
            at(key, row).unwrap_or(false).then_some(1_u8 << place)
        };
        let bits = self.keys.iter().enumerate().filter_map(held);
        bits.fold(0, |keys, bit| keys | bit)
    }

    /// One row as the engine's, unless the row has no tick.
    fn sample(&self, row: usize) -> Option<TickSample> {
        let position = self.position.map(|axis| at(axis, row));
        Some(TickSample {
            tick: Tick(at(self.tick, row)?),
            steam_id: at(self.steam_id, row).unwrap_or(0),
            position: position.map(Option::unwrap_or_default),
            yaw: at(self.view[0], row).unwrap_or(0.0),
            pitch: at(self.view[1], row).unwrap_or(0.0),
            velocity: self.velocity.map(|axis| at(axis, row).unwrap_or(0.0)),
            health: narrow(at(self.health, row)),
            armor: narrow(at(self.armor, row)),
            helmet: at(self.helmet, row).unwrap_or(false),
            defuser: at(self.defuser, row).unwrap_or(false),
            money: narrow(at(self.money, row)),
            weapon: self.weapon.at(row),
            flash_seconds: at(self.flash_seconds, row).unwrap_or(0.0),
            scoped: at(self.scoped, row).unwrap_or(false),
            place: self.place.at(row),
            alive: at(self.alive, row).unwrap_or(false),
            presence: presence(at(self.team, row), &position),
            duck: duck(at(self.duck, row)),
            airborne: at(self.airborne, row).unwrap_or(false),
            walking: at(self.walking, row).unwrap_or(false),
            keys: self.keys(row),
            // Set by the caller, who holds the list the bits point into.
            spotted_by: 0,
        })
    }
}

/// The game's crouch amount, from 0 to 1, as the engine's 0 to 255.
fn duck(amount: Option<f32>) -> u8 {
    (amount.unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A whole number as the narrower type the engine keeps it in. What does
/// not fit is pinned to the nearest end: health, armor and money never
/// leave their range in a sound demo.
fn narrow<T: TryFrom<i32> + Default>(number: Option<i32>) -> T {
    let number = number.unwrap_or(0).clamp(0, i32::from(u16::MAX));
    T::try_from(number)
        .or_else(|_| T::try_from(i32::from(u8::MAX)))
        .unwrap_or_default()
}

/// A column of names as indexes into the samples' own list of names.
struct NameColumn<'a> {
    codes: &'a [u32],
    /// For each of the parser's codes, the index in the samples' names.
    indexes: Vec<u16>,
}

impl NameColumn<'_> {
    /// A row without a name points at the empty name.
    fn at(&self, row: usize) -> u16 {
        let code = self.codes.get(row).copied().unwrap_or(StrDict::NONE);
        self.indexes.get(code as usize).copied().unwrap_or(0)
    }
}

pub(crate) fn at<T: Copy>(column: &[Option<T>], row: usize) -> Option<T> {
    column.get(row).copied().flatten()
}

/// A player with a side but no position has no pawn in the world yet.
fn presence(team: Option<u32>, position: &[Option<f32>; 3]) -> Presence {
    let has_position = position.iter().all(Option::is_some);
    if !has_position {
        return Presence::Absent;
    }
    match team {
        Some(T_TEAM) => Presence::T,
        Some(CT_TEAM) => Presence::Ct,
        Some(_) | None => Presence::Absent,
    }
}

/// The parser's columns by the name each was asked for. A column in which no
/// row ever had a value has no data: it reads as an empty slice here, and
/// every row of it as `None`.
pub(crate) struct Named<'a> {
    pub(crate) columns: AHashMap<&'a str, &'a VarVec>,
}

impl<'a> Named<'a> {
    pub(crate) fn of(output: &'a DemoOutput) -> Self {
        let columns = output
            .prop_controller
            .prop_infos
            .iter()
            .filter_map(|info| {
                let data = output.df.get(&info.id)?.data.as_ref()?;
                Some((info.prop_friendly_name.as_str(), data))
            })
            .collect();
        Self { columns }
    }

    pub(crate) fn floats(&self, name: &str) -> Result<&'a [Option<f32>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::F32(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }

    pub(crate) fn whole_numbers(&self, name: &str) -> Result<&'a [Option<i32>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::I32(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }

    fn counts(&self, name: &str) -> Result<&'a [Option<u32>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::U32(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }

    pub(crate) fn steam_ids(&self, name: &str) -> Result<&'a [Option<u64>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::U64(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }

    /// A text column, with each of its values given a place in the samples'
    /// list of names.
    fn names(&self, name: &str, samples: &mut TickSamples) -> Result<NameColumn<'a>, DriverError> {
        match self.columns.get(name) {
            None => Ok(NameColumn {
                codes: &[],
                indexes: Vec::new(),
            }),
            Some(VarVec::StrDict(dictionary)) => Ok(NameColumn {
                codes: &dictionary.codes,
                indexes: dictionary
                    .values
                    .iter()
                    .map(|value| samples.name_index(value))
                    .collect(),
            }),
            Some(_) => Err(wrong_type(name)),
        }
    }

    fn flags(&self, name: &str) -> Result<&'a [Option<bool>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::Bool(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }

    fn keys(&self) -> Result<[&'a [Option<bool>]; 8], DriverError> {
        let mut keys: [&'a [Option<bool>]; 8] = [&[]; 8];
        for (key, name) in keys.iter_mut().zip(KEYS) {
            *key = self.flags(name)?;
        }
        Ok(keys)
    }

    /// A column that holds a list of Steam IDs in each row.
    fn id_lists(&self, name: &str) -> Result<&'a [Vec<u64>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::U64Vec(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }
}

pub(crate) fn wrong_type(name: &str) -> DriverError {
    unclaimed(format!(
        "demoparser2 changed the type of the {name} tick column"
    ))
}
