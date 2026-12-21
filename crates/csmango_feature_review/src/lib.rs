//! The review feature: the ranked queue of what the rules flagged in one
//! match, the evidence behind each flag, whose flags it opens on, what
//! the rules measured, and the user's word on whether a flag was right.

mod constants;
mod detail;
mod judge;
mod measures;
mod queue;
mod set_me;
mod thresholds;
mod tune;

pub use detail::{EvidenceTile, FlagDetail, flag_detail};
pub use judge::{
    JudgeController, JudgeRequest, judge_request, judged_line, kept_judgments, reason_of,
    set_aside_findings, verdict_of,
};
pub use measures::{MetricLine, metric_lines};
pub use queue::{
    Pattern, QueueLine, ReviewQueue, Step, evidence_sentences, flag_after, flag_title,
    flagged_rounds, player_after, queue_line,
};
pub use set_me::{SetMeController, kept_settings};
pub use thresholds::{RuleThresholds, ThresholdLine, rule_thresholds, threshold_step, value_text};
pub use tune::{Tune, TuneController, retuned};
