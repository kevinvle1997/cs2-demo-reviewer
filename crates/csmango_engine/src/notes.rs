use serde::{Deserialize, Serialize};

use crate::driver::SettingsDriver;
use crate::kept::{read_kept, save_kept};
use crate::problem::Problem;
use crate::types::{MatchId, Tick};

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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notes {
    #[serde(default)]
    pub moments: Vec<Moment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteChange {
    Mark(Moment),
    Remove { match_id: MatchId, tick: Tick },
}

impl Notes {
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
