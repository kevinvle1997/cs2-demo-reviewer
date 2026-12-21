use csmango_engine::{
    MatchId, Moment, NoteChange, Notes, OpenMatch, Problem, Reply, SettingsDriver, Tick,
    read_notes, save_notes,
};

pub struct NotesController<'a> {
    pub notes: &'a dyn SettingsDriver,
}

impl NotesController<'_> {
    pub fn change(&self, change: NoteChange) -> Result<Reply<Notes>, Problem> {
        // Notes have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut notes = read_notes(self.notes, &mut diagnostics)?;
        notes.change(change);
        save_notes(&notes, self.notes, &mut diagnostics)?;
        Ok(Reply::of(notes))
    }
}

pub fn kept_notes(notes: &dyn SettingsDriver) -> Result<Notes, Problem> {
    read_notes(notes, &mut Vec::new())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayPosition {
    pub match_id: MatchId,
    pub round: u16,
    pub tick: Tick,
}

pub fn mark_here(here: ReplayPosition, note: &str) -> NoteChange {
    NoteChange::Mark(Moment {
        match_id: here.match_id,
        round: here.round,
        tick: here.tick,
        note: note.trim().to_owned(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentLine {
    pub when: String,
    pub note: String,
    pub round: u16,
    pub tick: Tick,
}

pub fn moment_lines(notes: &Notes, open: &OpenMatch) -> Vec<MomentLine> {
    notes
        .of_match(open.match_id)
        .into_iter()
        .map(|moment| MomentLine {
            when: round_clock(open, moment.round, moment.tick),
            note: if moment.note.is_empty() {
                "Bookmark".to_owned()
            } else {
                moment.note.clone()
            },
            round: moment.round,
            tick: moment.tick,
        })
        .collect()
}

pub fn marked_ticks(notes: &Notes, match_id: MatchId) -> Vec<(u16, Tick)> {
    notes
        .of_match(match_id)
        .into_iter()
        .map(|moment| (moment.round, moment.tick))
        .collect()
}

fn round_clock(open: &OpenMatch, round: u16, tick: Tick) -> String {
    let start = open
        .rounds
        .iter()
        .find(|fact| fact.number == round)
        .map_or(tick.0, |fact| fact.start.0);
    // The game runs 64 ticks a second, on every server.
    let seconds = (tick.0 - start).max(0) / 64;
    format!("Round {round}, {}:{:02}", seconds / 60, seconds % 60)
}
