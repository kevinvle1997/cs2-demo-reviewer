#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use common::store::{MemoryFile, MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    MatchAsk, NoteChange, Notes, OpenMatch, TICKS_PER_SECOND, Tick, UNTUNED, change_kept,
    open_match, read_kept,
};
use csmango_feature_notes::{ReplayPosition, mark_here, marked_ticks, moment_lines};

fn opened() -> OpenMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    open_match(ask, drivers_of(&store)).expect("the match is stored")
}

fn with_freeze_time(mut open: OpenMatch) -> OpenMatch {
    let freeze_time = 15.0 * TICKS_PER_SECOND;
    open.rounds[0].freeze_end = Tick(open.rounds[0].start.0 + freeze_time as i32);
    open
}

#[test]
fn a_bookmark_and_a_note_are_kept_and_listed_with_their_time_since_freeze_time() {
    let open = with_freeze_time(opened());
    let round = &open.rounds[0];
    let here = |seconds: f64| ReplayPosition {
        match_id: open.match_id,
        round: round.number,
        tick: Tick(round.freeze_end.0 + (seconds * TICKS_PER_SECOND) as i32),
    };
    let kept = MemoryFile::default();
    let change = |change: NoteChange| {
        change_kept(&kept, |notes: &mut Notes| notes.change(change)).expect("kept")
    };
    change(mark_here(here(75.0), ""));
    let notes = change(mark_here(here(3.0), "  wide peek  "));
    let lines = moment_lines(&notes, &open);
    let shown: Vec<(&str, &str)> = lines
        .iter()
        .map(|line| (line.when.as_str(), line.note.as_str()))
        .collect();
    let first = format!("Round {}, 0:03", round.number);
    let second = format!("Round {}, 1:15", round.number);
    assert_eq!(
        shown,
        [(first.as_str(), "wide peek"), (second.as_str(), "Bookmark")],
        "each moment is listed by the round clock, which starts when freeze time ends"
    );
    assert_eq!(
        marked_ticks(&notes, open.match_id).len(),
        2,
        "both moments are marked on the timeline"
    );
    let notes = change(NoteChange::Remove {
        match_id: open.match_id,
        tick: here(75.0).tick,
    });
    assert_eq!(
        read_kept::<Notes>(&kept),
        Ok(notes.clone()),
        "what was removed is gone from the file too"
    );
    assert_eq!(moment_lines(&notes, &open).len(), 1, "one moment is left");
}
