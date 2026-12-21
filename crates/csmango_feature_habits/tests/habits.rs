// The engine's in-memory doubles, shared by path.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    DriverError, FocusPlan, HabitChange, HabitChangeAt, Language, MatchAsk, OpenMatch,
    SettingsDriver, UNTUNED, UnixMillis, open_match, words_in,
};
use csmango_feature_habits::{HabitsController, focus_lines, kept_habits, slips_in};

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
fn a_focus_is_kept_in_words_and_counts_the_flags_of_its_kind() {
    let open = opened();
    let flag = open.findings[0].flag;
    let kept = MemoryFile::default();
    let controller = HabitsController { habits: &kept };
    let start = HabitChangeAt {
        change: HabitChange::Start(FocusPlan {
            habit: "Wait for a teammate".to_owned(),
            cue: "Before I peek".to_owned(),
            flag: Some(flag),
        }),
        at: UnixMillis(1_797_638_400_000),
    };
    let reply = controller.change(start).expect("kept");
    assert_eq!(kept_habits(&kept), Ok(reply.value.clone()));
    let focus = reply.value.current().expect("a focus is open");
    let words = words_in(Language::English);
    let lines = focus_lines(focus, &words);
    assert_eq!(lines.dates, "Since 2026-12-19");
    assert_eq!(lines.cue, "Before I peek");
    assert!(lines.watches.is_some());
    assert_eq!(slips_in(focus, &open, None), Some(1));
    assert_eq!(
        slips_in(focus, &open, Some(open.findings[0].player)),
        Some(1)
    );
}
