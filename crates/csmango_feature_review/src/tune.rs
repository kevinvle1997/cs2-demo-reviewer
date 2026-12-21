use csmango_engine::{MatchFacts, RULES, RuleRun, Tuning, run_rules};

/// What the rules find in an open match with these thresholds. Quick
/// enough to run on every move of a slider: the rules take a few
/// milliseconds on the largest match measured.
pub fn retuned(facts: &MatchFacts, tuning: &Tuning) -> RuleRun {
    run_rules(RULES, facts, tuning)
}
