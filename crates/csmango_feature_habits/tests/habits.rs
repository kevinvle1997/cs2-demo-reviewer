#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use common::store::{MemoryFile, opened};
use csmango_engine::{
    Flag, FocusPlan, HabitChange, HabitChangeAt, Habits, Language, UnixMillis, UtcOffset,
    change_kept, read_kept, words_in,
};
use csmango_feature_habits::{focus_lines, slips_in};

fn focus_started_on(flag: Flag) -> HabitChangeAt {
    HabitChangeAt {
        change: HabitChange::Start(FocusPlan {
            habit: "Wait for a teammate".to_owned(),
            cue: "Before I peek".to_owned(),
            flag: Some(flag),
            spot: None,
            flag_of_another_build: None,
        }),
        at: UnixMillis(1_797_638_400_000),
    }
}

#[test]
fn a_focus_is_kept_in_words_and_counts_the_flags_of_its_kind() {
    let open = opened();
    let kept = MemoryFile::default();
    let start = focus_started_on(open.findings[0].flag);
    let habits = change_kept(&kept, |habits: &mut Habits| habits.change(start))
        .expect("kept")
        .value;
    assert_eq!(
        read_kept::<Habits>(&kept),
        Ok(habits.clone()),
        "the focus is kept in the habits file"
    );
    let focus = habits.current().expect("a focus is open");
    let words = words_in(Language::English);
    let lines = focus_lines(focus, &words, &|_| UtcOffset(0));
    assert_eq!(
        lines.dates, "Since 2026-12-19",
        "an open focus says since when"
    );
    assert_eq!(lines.cue, "Before I peek", "the cue is shown as written");
    assert_eq!(
        lines.watches.as_deref(),
        Some("Untraded, teammate close"),
        "the watched flag is named by its title in the words"
    );
    let every_flag: Vec<usize> = (0..open.findings.len()).collect();
    assert_eq!(
        slips_in(focus, &open, &every_flag),
        Some(1),
        "the match holds one flag of the watched kind"
    );
    assert_eq!(
        slips_in(focus, &open, &[]),
        Some(0),
        "and none of it is counted when none of the flags is the user's"
    );
}
