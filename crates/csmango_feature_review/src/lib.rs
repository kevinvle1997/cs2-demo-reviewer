//! The review feature: the ranked queue of what the rules flagged in one
//! match, the evidence behind each flag, whose flags it opens on, what
//! the rules measured, and the user's word on whether a flag was right.

mod constants;
mod detail;
mod judge;
mod measures;
mod queue;
mod thresholds;
mod tune;

pub use detail::{EvidenceTile, FlagDetail, flag_detail};
pub use judge::{
    JudgeRequest, judge, judge_request, judged_line, reason_of, set_aside_findings, verdict_of,
};
pub use measures::{MetricLine, PEEK_HEADINGS, PeekLine, metric_lines, peek_counts, peek_lines};
pub use queue::{
    Pattern, QueueLine, ReviewQueue, Step, evidence_sentences, flag_after, flag_title,
    flagged_rounds, player_after, queue_line,
};
pub use thresholds::{RuleThresholds, ThresholdLine, rule_thresholds, threshold_step, value_text};
pub use tune::retuned;
