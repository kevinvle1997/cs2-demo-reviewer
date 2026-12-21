//! Who the user is: worked out from Steam or the library at the start and
//! after each list of matches, until the user says who they are.

use csmango_driver_os::steam_sign_ins;
use csmango_engine::{MatchRow, guess_me, signed_in_account};
use csmango_feature_review::{SetMeController, kept_settings};

use super::Store;

impl Store {
    /// Takes the user to be the account signed in to Steam, or the one
    /// player in every match, while they have not said who they are.
    pub(super) fn guess_me(&mut self, rows: &[MatchRow]) {
        let Ok(settings) = kept_settings(self.settings.as_ref()) else {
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
        let controller = SetMeController {
            settings: self.settings.as_ref(),
        };
        match controller.found(guess) {
            Ok(reply) => self.settings_changed(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    /// The user says the app's guess is not them.
    pub(super) fn not_me(&mut self) {
        let controller = SetMeController {
            settings: self.settings.as_ref(),
        };
        match controller.not_me() {
            Ok(reply) => self.settings_changed(reply.value),
            Err(problem) => self.say(&problem),
        }
    }
}
