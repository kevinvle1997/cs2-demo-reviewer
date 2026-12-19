//! The clips feature: which moments of a match get clips for the player
//! the user says they are, the list the window shows of them, and the
//! run that records them in the game.

mod lines;
mod plan;
mod record;
mod record_by_itself;

pub use lines::{ClipLine, clip_lines, clip_state, clips_summary, line_state};
pub use plan::{MatchClips, PlanClipsController, PlanRequest, plan_request};
pub use record::{
    RecordClipsController, RecordRequest, WatchClipController, WatchInGame, recorded_sentence,
    unpacked_demo,
};
pub use record_by_itself::RecordByItselfController;
