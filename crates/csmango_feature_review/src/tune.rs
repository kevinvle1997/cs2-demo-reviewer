use csmango_engine::{
    MatchFacts, Problem, RULES, Reply, RuleRun, Settings, SettingsDriver, ThresholdOf, Tuning,
    read_settings, run_rules, save_settings,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tune {
    Set { threshold: ThresholdOf, value: f32 },
    Reset,
}

pub struct TuneController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl TuneController<'_> {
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
