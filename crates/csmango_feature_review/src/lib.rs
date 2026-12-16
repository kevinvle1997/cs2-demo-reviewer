//! The review feature: the ranked queue of what the rules flagged in one
//! match, the evidence behind each flag, and whose flags it opens on.

mod queue;
mod set_me;

pub use queue::{
    QueueLine, ReviewQueue, Step, evidence_sentences, flag_after, flag_title, player_after,
    queue_line,
};
pub use set_me::{SetMeController, kept_settings};
