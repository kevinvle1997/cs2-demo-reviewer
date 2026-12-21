//! The weapon table: what the rules need to know about each gun. It is a
//! data file keyed by game build, so a patch that changes a gun is a new
//! block of data and no change to a rule.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::types::GameBuild;

/// The table as it ships with the app.
const WEAPONS_FILE: &str = include_str!("../data/weapons.toml");

/// What every gun's name starts with where the game names a shot.
const SHOT_NAME_PREFIX: &str = "weapon_";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponClass {
    Pistol,
    Smg,
    Rifle,
    Sniper,
    Shotgun,
    MachineGun,
}

/// One gun. Knives, grenades and the taser are not in the table: nothing
/// asks how accurately they were fired.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Gun {
    pub class: WeaponClass,
    /// How fast a player carrying it runs, in units a second.
    pub speed: f32,
    /// The same while looking down the scope, where that differs.
    pub scoped_speed: Option<f32>,
}

impl Gun {
    /// The fastest a player carrying it moves on the ground.
    pub fn top_speed(&self, scoped: bool) -> f32 {
        self.scoped_speed.filter(|_| scoped).unwrap_or(self.speed)
    }
}

#[derive(Deserialize)]
struct WeaponsFile {
    builds: Vec<BuildTable>,
}

#[derive(Deserialize)]
struct BuildTable {
    since: u32,
    guns: BTreeMap<String, Gun>,
    #[serde(default)]
    shown: BTreeMap<String, String>,
}

/// The guns of one game build, by the game's own name for each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeaponTable {
    guns: BTreeMap<String, Gun>,
    /// The name the game shows for a gun, to its name in `guns`.
    shown: BTreeMap<String, String>,
}

impl WeaponTable {
    /// A gun by the name a shot or a hit gives it. `None` for anything
    /// that is not a gun.
    pub fn gun(&self, name: &str) -> Option<&Gun> {
        let name = name.strip_prefix(SHOT_NAME_PREFIX).unwrap_or(name);
        self.guns.get(name)
    }

    /// A gun by the name the game shows for it: in a player's hands, or
    /// in the buy menu. `None` for anything that is not a gun.
    pub fn gun_shown(&self, shown: &str) -> Option<&Gun> {
        self.guns.get(self.shown.get(shown)?)
    }

    /// The name the game shows for a gun it names in a kill or a shot.
    pub fn shown_name(&self, name: &str) -> Option<&str> {
        let name = name.strip_prefix(SHOT_NAME_PREFIX).unwrap_or(name);
        let shown = self.shown.iter().find(|(_, key)| key.as_str() == name);
        shown.map(|(shown, _)| shown.as_str())
    }
}

/// The table for a game build: the newest block that is not newer than
/// the build. An empty table if the file does not read, which a test
/// keeps from shipping.
pub fn weapon_table(build: GameBuild) -> WeaponTable {
    let Ok(file) = toml::from_str::<WeaponsFile>(WEAPONS_FILE) else {
        return WeaponTable::default();
    };
    let fitting = file
        .builds
        .into_iter()
        .filter(|table| table.since <= build.0);
    fitting
        .max_by_key(|table| table.since)
        .map(|table| WeaponTable {
            guns: table.guns,
            shown: table.shown,
        })
        .unwrap_or_default()
}
