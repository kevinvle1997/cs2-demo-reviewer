//! Bookmarks and notes: moments of a match the user marked, each with
//! what they wrote about it, if anything. They are the user's own words,
//! so they are kept apart from all that is worked out from a demo and
//! survive every rebuild of the library (NT3).

use serde::{Deserialize, Serialize};

use crate::driver::SettingsDriver;
use crate::kept::{read_kept, save_kept};
use crate::problem::Problem;
use crate::types::{MatchId, Tick};

/// One marked moment. A moment with no note is a bookmark; a note is a
/// bookmark with words. The match and the tick name it, so marking the
/// same moment again changes its note in place of adding a second one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    pub match_id: MatchId,
    pub round: u16,
    pub tick: Tick,
    #[serde(default)]
    pub note: String,
}

impl Moment {
    fn is(&self, match_id: MatchId, tick: Tick) -> bool {
        self.match_id == match_id && self.tick == tick
    }
}

/// Every moment the user marked, in every match.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notes {
    #[serde(default)]
    pub moments: Vec<Moment>,
}

/// A change the user made to their moments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteChange {
    /// Marks a moment, or writes its note anew if it is marked already.
    /// Marking with no words keeps the words the moment has.
    Mark(Moment),
    Remove {
        match_id: MatchId,
        tick: Tick,
    },
}

impl Notes {
    /// The moments of one match, earliest first.
    pub fn of_match(&self, match_id: MatchId) -> Vec<&Moment> {
        let mut moments: Vec<&Moment> = self
            .moments
            .iter()
            .filter(|moment| moment.match_id == match_id)
            .collect();
        moments.sort_by_key(|moment| moment.tick);
        moments
    }

    pub fn change(&mut self, change: NoteChange) {
        match change {
            NoteChange::Mark(moment) => self.mark(moment),
            NoteChange::Remove { match_id, tick } => {
                self.moments.retain(|kept| !kept.is(match_id, tick));
            }
        }
    }

    fn mark(&mut self, moment: Moment) {
        let place = self
            .moments
            .iter_mut()
            .find(|kept| kept.is(moment.match_id, moment.tick));
        match place {
            Some(kept) if moment.note.trim().is_empty() => kept.round = moment.round,
            Some(kept) => *kept = moment,
            None => self.moments.push(moment),
        }
    }
}

pub fn read_notes(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Notes, Problem> {
    read_kept(driver, diagnostics)
}

pub fn save_notes(
    notes: &Notes,
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    save_kept(notes, driver, diagnostics)
}
