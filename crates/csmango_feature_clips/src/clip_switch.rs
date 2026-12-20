use csmango_engine::{Problem, Reply, Settings, SettingsDriver, read_settings, save_settings};

/// A clip setting the user turns on or off in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipSwitch {
    /// A new match's clips are recorded once CS2 is closed and the PC is
    /// left alone.
    RecordByItself,
    /// Clips are made to fill 16:9 after recording: bars cut, 4:3 widened.
    FillWide,
}

/// The user turns a clip setting on or off.
pub struct ClipSwitchController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl ClipSwitchController<'_> {
    /// Keeps the choice and returns the settings as they now are.
    pub fn set(&self, switch: ClipSwitch, on: bool) -> Result<Reply<Settings>, Problem> {
        // Settings have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut settings = read_settings(self.settings, &mut diagnostics)?;
        let kept = match switch {
            ClipSwitch::RecordByItself => &mut settings.clips.record_by_itself,
            ClipSwitch::FillWide => &mut settings.clips.fill_wide,
        };
        *kept = on;
        save_settings(&settings, self.settings, &mut diagnostics)?;
        Ok(Reply::of(settings))
    }
}
