use csmango_engine::{
    MeGuess, Problem, Reply, Settings, SettingsDriver, SteamId, read_settings, save_settings,
};

/// The user says which player they are, or that they are none of them.
pub struct SetMeController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl SetMeController<'_> {
    /// Keeps the answer and returns the settings as they now are.
    pub fn set(&self, me: Option<SteamId>) -> Result<Reply<Settings>, Problem> {
        self.change(|settings| {
            settings.my_steam_id = me;
            settings.me_found = None;
            settings.me_name = None;
        })
    }

    /// Keeps who the app worked out the user is, and how.
    pub fn found(&self, guess: MeGuess) -> Result<Reply<Settings>, Problem> {
        self.change(|settings| {
            settings.my_steam_id = Some(guess.steam_id);
            settings.me_found = Some(guess.found);
            settings.me_name = guess.name;
        })
    }

    /// The user says the app's guess is not them: it is forgotten, and the
    /// app guesses no more until the user says who they are.
    pub fn not_me(&self) -> Result<Reply<Settings>, Problem> {
        self.change(|settings| {
            settings.my_steam_id = None;
            settings.me_found = None;
            settings.me_name = None;
            settings.me_guess_off = true;
        })
    }

    fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<Reply<Settings>, Problem> {
        // Settings have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut settings = read_settings(self.settings, &mut diagnostics)?;
        change(&mut settings);
        save_settings(&settings, self.settings, &mut diagnostics)?;
        Ok(Reply::of(settings))
    }
}

/// The settings as the last run of the app left them.
pub fn kept_settings(settings: &dyn SettingsDriver) -> Result<Settings, Problem> {
    read_settings(settings, &mut Vec::new())
}
