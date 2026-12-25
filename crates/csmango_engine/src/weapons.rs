use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::types::GameBuild;

const WEAPONS_FILE: &str = include_str!("../data/weapons.toml");

/// What every gun's name starts with where the game names a shot.
const SHOT_NAME_PREFIX: &str = "weapon_";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponClass {
    Pistol,
    Smg,
    Rifle,
    Sniper,
    Shotgun,
    MachineGun,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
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

#[derive(Deserialize, Serialize)]
struct WeaponsFile {
    builds: Vec<BuildTable>,
}

#[derive(Deserialize, Serialize)]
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

fn weapons_file() -> WeaponsFile {
    toml::from_str(WEAPONS_FILE).expect("the weapon table is our own file, checked by its test")
}

/// A number for what a weapon file says: another one whenever it says
/// something else, and the same on every system. Stored flags are stamped
/// with the number of this build's file, so that a change to the table
/// makes them again. A comment in the file changes nothing. `None` for
/// text that is no weapon file.
pub fn weapon_file_version(file: &str) -> Option<u32> {
    let said: WeaponsFile = toml::from_str(file).ok()?;
    let said = serde_json::to_string(&said).ok()?;
    Some(text_number(&said))
}

pub(crate) fn weapons_version() -> u32 {
    static VERSION: OnceLock<u32> = OnceLock::new();
    *VERSION.get_or_init(|| {
        weapon_file_version(WEAPONS_FILE)
            .expect("the weapon table is our own file, checked by its test")
    })
}

/// FNV-1a over a text: a number that is another one when the text is, and
/// the same on every system and under every toolchain. For telling that
/// something changed, not for naming what is stored: that is the
/// library's digest.
pub fn text_number(text: &str) -> u32 {
    const OFFSET: u32 = 0x811c_9dc5;
    const PRIME: u32 = 0x0100_0193;
    let mixed = |hash: u32, byte: u8| (hash ^ u32::from(byte)).wrapping_mul(PRIME);
    text.bytes().fold(OFFSET, mixed)
}

pub fn weapon_table(build: GameBuild) -> WeaponTable {
    let file = weapons_file();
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
