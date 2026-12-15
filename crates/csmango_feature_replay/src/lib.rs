//! The replay feature: one stored match, opened and played back.

mod open_match;
mod replay;

pub use open_match::{OpenMatchController, Opened, load_round};
pub use replay::{Replay, ReplayPaint};
