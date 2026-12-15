use ahash::AHashMap;
use csmango_engine::{DriverError, Presence, SteamId, Tick, TickSamples};
use parser::parse_demo::DemoOutput;
use parser::second_pass::variants::VarVec;

use crate::failure::unclaimed;
use crate::request::{ALIVE, HEALTH, TEAM, X, Y, YAW, Z};

/// demoparser2 adds these two to every tick pass, under these names.
const TICK: &str = "tick";
const STEAM_ID: &str = "steamid";

const T_TEAM: u32 = 2;
const CT_TEAM: u32 = 3;

/// The tick pass's columns as the engine's: one row per player per tick, in
/// the parser's order, which is by tick.
pub(crate) fn samples(output: &DemoOutput) -> Result<TickSamples, DriverError> {
    let columns = Columns::of(output)?;
    let mut samples = TickSamples::default();
    for row in 0..columns.tick.len() {
        columns.push_row(row, &mut samples);
    }
    Ok(samples)
}

struct Columns<'a> {
    tick: &'a [Option<i32>],
    steam_id: &'a [Option<u64>],
    x: &'a [Option<f32>],
    y: &'a [Option<f32>],
    z: &'a [Option<f32>],
    yaw: &'a [Option<f32>],
    health: &'a [Option<i32>],
    alive: &'a [Option<bool>],
    team: &'a [Option<u32>],
}

impl<'a> Columns<'a> {
    fn of(output: &'a DemoOutput) -> Result<Self, DriverError> {
        let named = Named::of(output);
        Ok(Self {
            tick: named.whole_numbers(TICK)?,
            steam_id: named.steam_ids(STEAM_ID)?,
            x: named.floats(X)?,
            y: named.floats(Y)?,
            z: named.floats(Z)?,
            yaw: named.floats(YAW)?,
            health: named.whole_numbers(HEALTH)?,
            alive: named.flags(ALIVE)?,
            team: named.counts(TEAM)?,
        })
    }

    /// Adds one row to every column, unless the row has no tick.
    fn push_row(&self, row: usize, samples: &mut TickSamples) {
        let Some(tick) = at(self.tick, row) else {
            return;
        };
        let position = [at(self.x, row), at(self.y, row), at(self.z, row)];
        let health = at(self.health, row).unwrap_or(0).clamp(0, 255);
        samples.tick.push(Tick(tick));
        samples
            .steam_id
            .push(SteamId(at(self.steam_id, row).unwrap_or(0)));
        samples.x.push(position[0].unwrap_or(0.0));
        samples.y.push(position[1].unwrap_or(0.0));
        samples.z.push(position[2].unwrap_or(0.0));
        samples.yaw.push(at(self.yaw, row).unwrap_or(0.0));
        samples.health.push(u8::try_from(health).unwrap_or(0));
        samples.alive.push(at(self.alive, row).unwrap_or(false));
        samples
            .presence
            .push(presence(at(self.team, row), &position));
    }
}

fn at<T: Copy>(column: &[Option<T>], row: usize) -> Option<T> {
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
struct Named<'a> {
    columns: AHashMap<&'a str, &'a VarVec>,
}

impl<'a> Named<'a> {
    fn of(output: &'a DemoOutput) -> Self {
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

    fn floats(&self, name: &str) -> Result<&'a [Option<f32>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::F32(values)) => Ok(values),
            Some(_) => Err(wrong_type(name)),
        }
    }

    fn whole_numbers(&self, name: &str) -> Result<&'a [Option<i32>], DriverError> {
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

    fn steam_ids(&self, name: &str) -> Result<&'a [Option<u64>], DriverError> {
        match self.columns.get(name) {
            None => Ok(&[]),
            Some(VarVec::U64(values)) => Ok(values),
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
}

fn wrong_type(name: &str) -> DriverError {
    unclaimed(format!(
        "demoparser2 changed the type of the {name} tick column"
    ))
}
