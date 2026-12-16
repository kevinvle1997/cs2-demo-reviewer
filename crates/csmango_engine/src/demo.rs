use crate::types::{GameBuild, SteamId};

#[derive(Clone, Debug, PartialEq)]
pub struct DemoHeader {
    pub map: String,
    pub game_build: GameBuild,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DemoPlayer {
    pub name: String,
    pub steam_id: SteamId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DemoOutline {
    pub rounds: u16,
    pub players: Vec<DemoPlayer>,
}
