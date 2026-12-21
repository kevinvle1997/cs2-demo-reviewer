use csmango_driver_os::steam_sign_ins;
use csmango_engine::{MatchRow, SettingsChange, guess_me, read_settings, signed_in_account};

use super::Store;

impl Store {
    pub(super) fn guess_me(&mut self, rows: &[MatchRow]) {
        let Ok(settings) = read_settings(self.files.settings.as_ref()) else {
            return;
        };
        if settings.my_steam_id.is_some() || settings.me_guess_off {
            return;
        }
        // Read only while the user is not known, which ends at the first
        // guess: a PC without Steam asks again at the next list.
        let account = steam_sign_ins().as_deref().and_then(signed_in_account);
        let Some(guess) = guess_me(&settings, account.as_ref(), rows) else {
            return;
        };
        self.change_settings(SettingsChange::MeFound(guess));
    }
}
