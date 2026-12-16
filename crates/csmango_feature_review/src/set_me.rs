use csmango_engine::{
    Problem, Reply, Settings, SettingsDriver, SteamId, read_settings, save_settings,
};

/// The user says which player they are, or that they are none of them.
pub struct SetMeController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl SetMeController<'_> {
    /// Keeps the answer and returns the settings as they now are.
    pub fn set(&self, me: Option<SteamId>) -> Result<Reply<Settings>, Problem> {
        // Settings have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut settings = read_settings(self.settings, &mut diagnostics)?;
        settings.my_steam_id = me;
        save_settings(&settings, self.settings, &mut diagnostics)?;
        Ok(Reply::of(settings))
    }
}

/// The settings as the last run of the app left them.
pub fn kept_settings(settings: &dyn SettingsDriver) -> Result<Settings, Problem> {
    read_settings(settings, &mut Vec::new())
}
