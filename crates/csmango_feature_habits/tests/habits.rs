#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use common::store::{MemoryFile, MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    FocusPlan, HabitChange, HabitChangeAt, Habits, Language, MatchAsk, OpenMatch, UNTUNED,
    UnixMillis, UtcOffset, change_kept, open_match, read_kept, words_in,
};
use csmango_feature_habits::{focus_lines, slips_in};

fn opened() -> OpenMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    open_match(ask, drivers_of(&store)).expect("the match is stored")
}

#[test]
fn a_focus_is_kept_in_words_and_counts_the_flags_of_its_kind() {
    let open = opened();
    let flag = open.findings[0].flag;
    let kept = MemoryFile::default();
    let start = HabitChangeAt {
        change: HabitChange::Start(FocusPlan {
            habit: "Wait for a teammate".to_owned(),
            cue: "Before I peek".to_owned(),
            flag: Some(flag),
            spot: None,
        }),
        at: UnixMillis(1_797_638_400_000),
    };
    let habits = change_kept(&kept, |habits: &mut Habits| habits.change(start)).expect("kept");
    assert_eq!(read_kept::<Habits>(&kept), Ok(habits.clone()));
    let focus = habits.current().expect("a focus is open");
    let words = words_in(Language::English);
    let lines = focus_lines(focus, &words, &|_| UtcOffset(0));
    assert_eq!(lines.dates, "Since 2026-12-19");
    assert_eq!(lines.cue, "Before I peek");
    assert!(lines.watches.is_some());
    assert_eq!(slips_in(focus, &open, None), Some(1));
    assert_eq!(
        slips_in(focus, &open, Some(open.findings[0].player)),
        Some(1)
    );
}
