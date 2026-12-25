use std::collections::BTreeMap;

use serde::Deserialize;

use crate::types::GameBuild;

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

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Gun {
    pub class: WeaponClass,
    pub speed: f32,
    pub scoped_speed: Option<f32>,
}

impl Gun {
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeaponTable {
    guns: BTreeMap<String, Gun>,
    shown: BTreeMap<String, String>,
}

impl WeaponTable {
    pub fn gun(&self, name: &str) -> Option<&Gun> {
        let name = name.strip_prefix(SHOT_NAME_PREFIX).unwrap_or(name);
        self.guns.get(name)
    }

    pub fn gun_shown(&self, shown: &str) -> Option<&Gun> {
        self.guns.get(self.shown.get(shown)?)
    }

    pub fn shown_name(&self, name: &str) -> Option<&str> {
        let name = name.strip_prefix(SHOT_NAME_PREFIX).unwrap_or(name);
        let shown = self.shown.iter().find(|(_, key)| key.as_str() == name);
        shown.map(|(shown, _)| shown.as_str())
    }
}

pub fn weapon_table(build: GameBuild) -> WeaponTable {
    let file: WeaponsFile = toml::from_str(WEAPONS_FILE)
        .expect("the weapon table is our own file, checked by its test");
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
