use serde::{Deserialize, Serialize};

use crate::kept::Kept;
use crate::problem::UserFile;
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

    fn is_note(&self, of: &NoteAt) -> bool {
        self.is(of.match_id, of.tick) && self.note == of.note
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notes {
    #[serde(default)]
    pub moments: Vec<Moment>,
}

impl Kept for Notes {
    const FILE: UserFile = UserFile::Notes;
}

/// One note as it is listed: a moment can hold several, so its words
/// tell them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteAt {
    pub match_id: MatchId,
    pub tick: Tick,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteChange {
    Mark(Moment),
    Rewrite { was: NoteAt, note: String },
    Remove(NoteAt),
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
            NoteChange::Rewrite { was, note } => self.rewrite(&was, note),
            NoteChange::Remove(note) => {
                let place = self.moments.iter().position(|kept| kept.is_note(&note));
                if let Some(place) = place {
                    self.moments.remove(place);
                }
            }
        }
    }

    /// A bare mark where there is one already changes nothing, words fill
    /// a bare mark, and words where there are words already are a second
    /// note: they never write over the first.
    fn mark(&mut self, moment: Moment) {
        let at = |kept: &&mut Moment| kept.is(moment.match_id, moment.tick);
        let is_bare = moment.note.trim().is_empty();
        let mut here = self.moments.iter_mut().filter(at);
        if is_bare {
            if let Some(kept) = here.next() {
                kept.round = moment.round;
                return;
            }
            return self.moments.push(moment);
        }
        let kept: Vec<&mut Moment> = here.collect();
        if kept.iter().any(|kept| kept.note == moment.note) {
            return;
        }
        match kept.into_iter().find(|kept| kept.note.is_empty()) {
            Some(bare) => *bare = moment,
            None => self.moments.push(moment),
        }
    }

    fn rewrite(&mut self, was: &NoteAt, note: String) {
        if let Some(kept) = self.moments.iter_mut().find(|kept| kept.is_note(was)) {
            kept.note = note.trim().to_owned();
        }
    }
}
