use csmango_engine::{Problem, Reply, Settings, SettingsDriver, read_settings, save_settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipSwitch {
    RecordByItself,
    FillWide,
}

pub struct ClipSwitchController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl ClipSwitchController<'_> {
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
