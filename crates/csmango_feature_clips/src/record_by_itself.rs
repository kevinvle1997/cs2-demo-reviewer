use csmango_engine::{Problem, Reply, Settings, SettingsDriver, read_settings, save_settings};

/// The user turns recording by itself on or off: whether a new match's
/// clips are recorded once CS2 is closed and the PC is left alone.
pub struct RecordByItselfController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl RecordByItselfController<'_> {
    /// Keeps the choice and returns the settings as they now are.
    pub fn set(&self, on: bool) -> Result<Reply<Settings>, Problem> {
        // Settings have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut settings = read_settings(self.settings, &mut diagnostics)?;
        settings.clips.record_by_itself = on;
        save_settings(&settings, self.settings, &mut diagnostics)?;
        Ok(Reply::of(settings))
    }
}
