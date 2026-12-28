//! How the replay starts and what it draws, set in Settings > Replay.

use serde::{Deserialize, Serialize};

use crate::playback::Speed;

/// Whose names the map shows beside their dots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NamesShown {
    Everyone,
    /// The user and the players in the fight a flag is about.
    #[default]
    MeAndTheFight,
    Nobody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaySettings {
    /// The speed a match opens at.
    #[serde(default)]
    pub start_speed: Speed,
    #[serde(default)]
    pub names: NamesShown,
    #[serde(default = "drawn")]
    pub grenades: bool,
    #[serde(default = "drawn")]
    pub bomb: bool,
}

fn drawn() -> bool {
    true
}

impl Default for ReplaySettings {
    fn default() -> Self {
        Self {
            start_speed: Speed::default(),
            names: NamesShown::default(),
            grenades: drawn(),
            bomb: drawn(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayChange {
    StartSpeed(Speed),
    Names(NamesShown),
    Grenades(bool),
    Bomb(bool),
}

impl ReplaySettings {
    pub fn change(&mut self, change: ReplayChange) {
        match change {
            ReplayChange::StartSpeed(speed) => self.start_speed = speed,
            ReplayChange::Names(names) => self.names = names,
            ReplayChange::Grenades(on) => self.grenades = on,
            ReplayChange::Bomb(on) => self.bomb = on,
        }
    }
}
