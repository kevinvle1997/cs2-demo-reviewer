use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Bytes(pub u64);

impl Bytes {
    pub const MEGABYTE: u64 = 1024 * 1024;
    pub const GIGABYTE: u64 = 1024 * Self::MEGABYTE;

    pub fn megabytes(self) -> u64 {
        self.0 / Self::MEGABYTE
    }

    /// For display to one decimal place, which a float holds for any real size.
    pub fn gigabytes(self) -> f64 {
        self.0 as f64 / Self::GIGABYTE as f64
    }
}

/// The CS2 build that wrote a demo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GameBuild(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SteamId(pub u64);

/// T or CT, which swaps at half time. Not a team, which stays fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    T,
    Ct,
}
