//! How hard a demo is packed in the library, set in Settings > Library.

use serde::{Deserialize, Serialize};

/// Packing is the largest share of an import's work: Fast imports
/// sooner, Smallest leaves the most disk. Every level reads back the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackLevel {
    Fast,
    #[default]
    Balanced,
    Smallest,
}

pub const PACK_LEVELS: [PackLevel; 3] = [PackLevel::Fast, PackLevel::Balanced, PackLevel::Smallest];
