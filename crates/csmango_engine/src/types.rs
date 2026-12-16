use std::fmt::Write as _;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SteamId(pub u64);

/// T or CT, which swaps at half time. Not a team, which stays fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    T,
    Ct,
}

/// A match is named by the BLAKE3 hash of its uncompressed demo, so the same
/// match arriving twice is one match, and notes keyed on it outlive a re-decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct MatchId(pub [u8; 32]);

impl MatchId {
    pub fn hex(self) -> String {
        self.0.iter().fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").expect("writing to a String cannot fail");
            hex
        })
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let is_hex = hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !is_hex {
            return None;
        }
        let mut id = [0; 32];
        for (byte, pair) in id.iter_mut().zip(hex.as_bytes().chunks(2)) {
            let pair = std::str::from_utf8(pair).ok()?;
            *byte = u8::from_str_radix(pair, 16).ok()?;
        }
        Some(Self(id))
    }
}

impl From<MatchId> for String {
    fn from(id: MatchId) -> Self {
        id.hex()
    }
}

impl TryFrom<String> for MatchId {
    type Error = String;

    fn try_from(hex: String) -> Result<Self, Self::Error> {
        Self::from_hex(&hex).ok_or_else(|| format!("not a match id: {hex}"))
    }
}

/// The unit of record. Seconds are always worked out from ticks and the
/// demo's own tick rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Tick(pub i32);

/// A player's index in the match roster. Tick columns hold this one byte in
/// place of the eight-byte Steam ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayerSlot(pub u8);

/// The five players together. A team keeps its letter through the half
/// swap; team A is the one that starts on the T side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    A,
    B,
}

impl Team {
    pub fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}
