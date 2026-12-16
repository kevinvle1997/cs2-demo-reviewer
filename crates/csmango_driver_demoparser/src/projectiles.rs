use csmango_engine::{DriverError, GrenadeKind, ProjectileSamples, SteamId, Tick};
use parser::parse_demo::DemoOutput;
use parser::second_pass::variants::{StrDict, VarVec};

use crate::samples::{Named, STEAM_ID, TICK, at, wrong_type};

/// demoparser2's names for the projectile pass's own columns.
const ENTITY: &str = "grenade_entity_id";
const KIND: &str = "grenade_type";
const X: &str = "x";
const Y: &str = "y";
const Z: &str = "z";

/// The projectile pass's rows as the engine's: every thrown grenade at
/// every tick it has a position. The fire a grenade lights is reported
/// without one and is known from its events instead.
pub(crate) fn projectiles(output: &DemoOutput) -> Result<ProjectileSamples, DriverError> {
    let named = Named::of(output);
    let (tick, entity) = (named.whole_numbers(TICK)?, named.whole_numbers(ENTITY)?);
    let thrower = named.steam_ids(STEAM_ID)?;
    let position = [named.floats(X)?, named.floats(Y)?, named.floats(Z)?];
    let kinds = Kinds::of(&named)?;
    let mut samples = ProjectileSamples::default();
    for row in 0..tick.len() {
        let [Some(x), Some(y), Some(z)] = position.map(|axis| at(axis, row)) else {
            continue;
        };
        let (Some(tick), Some(entity), Some(kind)) =
            (at(tick, row), at(entity, row), kinds.at(row))
        else {
            continue;
        };
        samples.tick.push(Tick(tick));
        samples.entity.push(entity);
        samples.kind.push(kind);
        samples.thrower.push(SteamId(at(thrower, row).unwrap_or(0)));
        samples.x.push(x);
        samples.y.push(y);
        samples.z.push(z);
    }
    Ok(samples)
}

/// The kind of thing in each row, from the game's class name for it.
struct Kinds<'a> {
    codes: &'a [u32],
    kinds: Vec<Option<GrenadeKind>>,
}

impl<'a> Kinds<'a> {
    fn of(named: &Named<'a>) -> Result<Self, DriverError> {
        match named.columns.get(KIND) {
            None => Ok(Self {
                codes: &[],
                kinds: Vec::new(),
            }),
            Some(VarVec::StrDict(dictionary)) => Ok(Self {
                codes: &dictionary.codes,
                kinds: dictionary
                    .values
                    .iter()
                    .map(|class| kind_of(class))
                    .collect(),
            }),
            Some(_) => Err(wrong_type(KIND)),
        }
    }

    fn at(&self, row: usize) -> Option<GrenadeKind> {
        let code = self.codes.get(row).copied().unwrap_or(StrDict::NONE);
        self.kinds.get(code as usize).copied().flatten()
    }
}

/// A class that is not a thrown grenade, such as the fire itself, has no kind.
fn kind_of(class: &str) -> Option<GrenadeKind> {
    match class {
        "CFlashbangProjectile" => Some(GrenadeKind::Flash),
        "CHEGrenadeProjectile" => Some(GrenadeKind::He),
        "CSmokeGrenadeProjectile" => Some(GrenadeKind::Smoke),
        "CMolotovProjectile" => Some(GrenadeKind::Fire),
        "CDecoyProjectile" => Some(GrenadeKind::Decoy),
        _ => None,
    }
}
