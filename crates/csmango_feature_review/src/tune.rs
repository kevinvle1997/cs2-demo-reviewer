use csmango_engine::{
    MatchFacts, Problem, RULES, Reply, RuleRun, Settings, SettingsDriver, ThresholdOf, Tuning,
    read_settings, run_rules, save_settings,
};

/// What the user does on the thresholds page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tune {
    /// Moves one threshold of one rule.
    Set { threshold: ThresholdOf, value: f32 },
    /// Puts every threshold back to its default.
    Reset,
}

/// The user moves a threshold, or puts them all back.
pub struct TuneController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl TuneController<'_> {
    /// Keeps the change and returns the settings as they now are.
    pub fn tune(&self, tune: Tune) -> Result<Reply<Settings>, Problem> {
        // Settings have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut settings = read_settings(self.settings, &mut diagnostics)?;
        match tune {
            Tune::Set { threshold, value } => settings.thresholds.set(threshold, value),
            Tune::Reset => settings.thresholds.forget(),
        }
        save_settings(&settings, self.settings, &mut diagnostics)?;
        Ok(Reply::of(settings))
    }
}

/// What the rules find in an open match with these thresholds. Quick
/// enough to run on every move of a slider: the rules take a few
/// milliseconds on the largest match measured.
pub fn retuned(facts: &MatchFacts, tuning: &Tuning) -> RuleRun {
    run_rules(RULES, facts, tuning)
}
