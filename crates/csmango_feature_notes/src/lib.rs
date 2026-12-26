use csmango_engine::{MatchId, Moment, NoteAt, NoteChange, Notes, OpenMatch, Tick, clock_text};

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
    /// The note as it is kept, which a change to it names.
    pub kept: NoteAt,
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
            kept: NoteAt {
                match_id: moment.match_id,
                tick: moment.tick,
                note: moment.note.clone(),
            },
        })
        .collect()
}

pub fn rewrite_note(line: &MomentLine, note: &str) -> NoteChange {
    NoteChange::Rewrite {
        was: line.kept.clone(),
        note: note.trim().to_owned(),
    }
}

pub fn marked_ticks(notes: &Notes, match_id: MatchId) -> Vec<(u16, Tick)> {
    let mut ticks: Vec<(u16, Tick)> = notes
        .of_match(match_id)
        .into_iter()
        .map(|moment| (moment.round, moment.tick))
        .collect();
    ticks.dedup();
    ticks
}

fn round_clock(open: &OpenMatch, round: u16, tick: Tick) -> String {
    let fact = open.rounds.iter().find(|fact| fact.number == round);
    let clock = fact.map_or_else(|| clock_text(0), |fact| fact.clock_at(tick));
    format!("Round {round}, {clock}")
}
