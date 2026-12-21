// The engine's in-memory doubles, shared by path.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    DriverError, MatchAsk, NoteChange, OpenMatch, SettingsDriver, Tick, UNTUNED, open_match,
};
use csmango_feature_notes::{
    NotesController, ReplayPosition, kept_notes, mark_here, marked_ticks, moment_lines,
};

fn opened() -> OpenMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    open_match(ask, drivers_of(&store), &mut Vec::new()).expect("the match is stored")
}

#[derive(Default)]
struct MemoryFile(RefCell<Option<String>>);

impl SettingsDriver for MemoryFile {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, text: &str) -> Result<(), DriverError> {
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }
}

#[test]
fn a_bookmark_and_a_note_are_kept_and_listed_with_their_time_in_the_round() {
    let open = opened();
    let round = &open.rounds[0];
    let here = |seconds: i32| ReplayPosition {
        match_id: open.match_id,
        round: round.number,
        tick: Tick(round.start.0 + seconds * 64),
    };
    let kept = MemoryFile::default();
    let controller = NotesController { notes: &kept };
    controller.change(mark_here(here(75), "")).expect("kept");
    let reply = controller
        .change(mark_here(here(3), "  wide peek  "))
        .expect("kept");
    let lines = moment_lines(&reply.value, &open);
    let shown: Vec<(&str, &str)> = lines
        .iter()
        .map(|line| (line.when.as_str(), line.note.as_str()))
        .collect();
    let first = format!("Round {}, 0:03", round.number);
    let second = format!("Round {}, 1:15", round.number);
    assert_eq!(
        shown,
        [(first.as_str(), "wide peek"), (second.as_str(), "Bookmark")]
    );
    assert_eq!(marked_ticks(&reply.value, open.match_id).len(), 2);
    let reply = controller
        .change(NoteChange::Remove {
            match_id: open.match_id,
            tick: here(75).tick,
        })
        .expect("kept");
    assert_eq!(kept_notes(&kept), Ok(reply.value.clone()));
    assert_eq!(moment_lines(&reply.value, &open).len(), 1);
}
