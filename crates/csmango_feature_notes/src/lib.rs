//! The notes feature: bookmarks on moments of a match, and what the user
//! wrote about them (NT1 to NT3). They are the user's own words, kept
//! apart from the library, so a rebuild of every match leaves them be.

use csmango_engine::{
    MatchId, Moment, NoteChange, Notes, OpenMatch, Problem, Reply, SettingsDriver, Tick,
    read_notes, save_notes,
};

/// The user marks a moment, writes about it, or takes it away.
pub struct NotesController<'a> {
    pub notes: &'a dyn SettingsDriver,
}

impl NotesController<'_> {
    /// Keeps the change and returns every moment as they now are.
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

/// The notes as the last run of the app left them.
pub fn kept_notes(notes: &dyn SettingsDriver) -> Result<Notes, Problem> {
    read_notes(notes, &mut Vec::new())
}

/// Where the replay stands, to mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayPosition {
    pub match_id: MatchId,
    pub round: u16,
    pub tick: Tick,
}

/// Marks where the replay stands, with these words. Empty words make a
/// bookmark, or keep the words a marked moment has.
pub fn mark_here(here: ReplayPosition, note: &str) -> NoteChange {
    NoteChange::Mark(Moment {
        match_id: here.match_id,
        round: here.round,
        tick: here.tick,
        note: note.trim().to_owned(),
    })
}

/// One moment as the list of notes shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentLine {
    /// The round and the time into it, as the review queue writes it.
    pub when: String,
    /// What the user wrote, or that it is a bookmark.
    pub note: String,
    pub round: u16,
    pub tick: Tick,
}

/// The open match's moments, earliest first.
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

/// The ticks of the open match's moments in one round, for its timeline.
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
