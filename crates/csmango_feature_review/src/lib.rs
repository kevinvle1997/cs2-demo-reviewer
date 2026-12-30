//! The review feature: the ranked queue of what the rules flagged in one
//! match, the evidence behind each flag, whose flags it opens on, what
//! the rules measured, and the user's word on whether a flag was right.

mod detail;
mod judge;
mod kept;
mod measures;
mod queue;
mod thresholds;

pub use detail::{EvidenceTile, FlagDetail, flag_detail};
pub use judge::{
    JudgeRequest, judge, judge_request, judged_line, reason_of, set_aside_findings, verdict_of,
};
pub use kept::{JudgmentsRead, judge_and_keep, read_judgments};
pub use measures::{MetricLine, PEEK_HEADINGS, PeekLine, metric_lines, peek_counts, peek_lines};
pub use queue::{
    Pattern, QueueLine, ReviewQueue, flag_after, flagged_rounds, player_after, queue_line,
};
pub use thresholds::{
    RuleThresholds, ThresholdLine, ThresholdsAsked, box_step, box_text, raises_flags,
    rule_thresholds, rule_title, threshold_step, typed_limit, unit_word, value_text,
};
