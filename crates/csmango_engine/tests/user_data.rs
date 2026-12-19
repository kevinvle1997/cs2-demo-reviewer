mod common;

use std::cell::RefCell;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    BackupPlan, DriverError, Flag, FocusPlan, HabitChange, HabitChangeAt, Habits, Judged,
    Judgments, MatchAsk, MatchId, Moment, NoteChange, Notes, OpenMatch, SettingsDriver, Tick,
    UNTUNED, UnixMillis, Verdict, backup_plan, day_name, open_match, read_habits, read_judgments,
    read_notes, save_habits, save_judgments, save_notes, short_day,
};

/// A user file kept in memory, where the app keeps it on disk.
#[derive(Default)]
struct Kept(RefCell<Option<String>>);

impl SettingsDriver for Kept {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, text: &str) -> Result<(), DriverError> {
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }
}

fn imported() -> (MemoryStore, OpenMatch) {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    let open = open_match(ask, drivers_of(&store), &mut Vec::new()).expect("the match opens");
    (store, open)
}

fn judged(open: &OpenMatch, finding: usize) -> Judged<'_> {
    let finding = &open.findings[finding];
    Judged {
        match_id: open.match_id,
        player: open.players[usize::from(finding.player.0)].steam_id,
        finding,
    }
}

fn dismissed_count(judgments: &Judgments, open: &OpenMatch) -> usize {
    (0..open.findings.len())
        .filter(|finding| judgments.dismissed(&judged(open, *finding)))
        .count()
}

#[test]
fn a_flag_set_aside_stays_set_aside_after_the_library_is_rebuilt() {
    let (_, open) = imported();
    assert!(!open.findings.is_empty(), "the eventful demo has flags");
    let kept = Kept::default();
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&open, 0), Some(Verdict::Right));
    assert_eq!(
        dismissed_count(&judgments, &open),
        0,
        "right is not set aside"
    );
    judgments.judge(&judged(&open, 0), Some(Verdict::Wrong));
    save_judgments(&judgments, &kept, &mut Vec::new()).expect("kept");
    // Every bundle and the index go; the demo is imported into an empty
    // library and its rules run again.
    let (_, rebuilt) = imported();
    let judgments = read_judgments(&kept, &mut Vec::new()).expect("read");
    assert_eq!(dismissed_count(&judgments, &rebuilt), 1);
    assert!(judgments.dismissed(&judged(&rebuilt, 0)));
}

fn moment(match_id: MatchId, tick: i32, note: &str) -> Moment {
    Moment {
        match_id,
        round: 2,
        tick: Tick(tick),
        note: note.to_owned(),
    }
}

#[test]
fn a_moment_is_marked_once_and_its_note_written_over_or_kept() {
    let (_, open) = imported();
    let id = open.match_id;
    let mut notes = Notes::default();
    notes.change(NoteChange::Mark(moment(id, 900, "")));
    notes.change(NoteChange::Mark(moment(id, 300, "peeked too wide")));
    notes.change(NoteChange::Mark(moment(id, 900, "should have waited")));
    notes.change(NoteChange::Mark(moment(id, 900, "  ")));
    notes.change(NoteChange::Mark(moment(
        MatchId([7; 32]),
        100,
        "other match",
    )));
    let ticks: Vec<(i32, &str)> = notes
        .of_match(id)
        .iter()
        .map(|moment| (moment.tick.0, moment.note.as_str()))
        .collect();
    assert_eq!(
        ticks,
        [(300, "peeked too wide"), (900, "should have waited")],
        "earliest first, one per moment, a bare mark keeps the words"
    );
    notes.change(NoteChange::Remove {
        match_id: id,
        tick: Tick(300),
    });
    assert_eq!(notes.of_match(id).len(), 1);
    let kept = Kept::default();
    save_notes(&notes, &kept, &mut Vec::new()).expect("kept");
    // A rebuild of the library touches no user file.
    let _rebuilt = imported();
    assert_eq!(read_notes(&kept, &mut Vec::new()), Ok(notes));
}

fn plan(habit: &str) -> FocusPlan {
    FocusPlan {
        habit: habit.to_owned(),
        cue: "when I hear steps".to_owned(),
        flag: Some(Flag::ShotWhileMoving),
    }
}

fn at(change: HabitChange, millis: u64) -> HabitChangeAt {
    HabitChangeAt {
        change,
        at: UnixMillis(millis),
    }
}

#[test]
fn one_focus_at_a_time_and_the_ended_ones_make_the_history() {
    let mut habits = Habits::default();
    assert_eq!(habits.current(), None);
    habits.change(at(HabitChange::Start(plan("stop first")), 10));
    habits.change(at(HabitChange::Start(plan("check corners")), 20));
    let current = habits.current().expect("a focus is open");
    assert_eq!(current.plan.habit, "check corners");
    let history: Vec<_> = habits.history().map(|focus| focus.ended).collect();
    assert_eq!(history, [Some(UnixMillis(20))]);
    habits.change(at(HabitChange::End, 30));
    assert_eq!(habits.current(), None);
    let history: Vec<&str> = habits
        .history()
        .map(|focus| focus.plan.habit.as_str())
        .collect();
    assert_eq!(history, ["check corners", "stop first"], "latest first");
    let kept = Kept::default();
    save_habits(&habits, &kept, &mut Vec::new()).expect("kept");
    assert_eq!(read_habits(&kept, &mut Vec::new()), Ok(habits));
}

#[test]
fn a_day_is_named_by_its_utc_date() {
    assert_eq!(day_name(UnixMillis(0)), "1970-01-01");
    assert_eq!(day_name(UnixMillis(1_797_638_400_000)), "2026-12-19");
    assert_eq!(day_name(UnixMillis(951_868_740_000)), "2000-02-29");
}

#[test]
fn a_list_names_a_day_by_its_month_and_date() {
    assert_eq!(short_day(UnixMillis(0)), "Jan 1");
    assert_eq!(short_day(UnixMillis(1_797_638_400_000)), "Dec 19");
    assert_eq!(short_day(UnixMillis(951_868_740_000)), "Feb 29");
}

#[test]
fn one_backup_a_day_and_only_the_last_seven_days_are_kept() {
    let days = |names: &[&str]| -> Vec<String> { names.iter().map(|n| (*n).to_owned()).collect() };
    assert_eq!(
        backup_plan(&[], "2026-12-19"),
        BackupPlan {
            make: Some("2026-12-19".to_owned()),
            remove: Vec::new(),
        }
    );
    assert_eq!(
        backup_plan(&days(&["2026-12-19"]), "2026-12-19"),
        BackupPlan::default(),
        "today's copy is made once"
    );
    let week = days(&[
        "2026-12-18",
        "2026-12-12",
        "2026-12-13",
        "2026-12-14",
        "2026-12-15",
        "2026-12-16",
        "2026-12-17",
    ]);
    assert_eq!(
        backup_plan(&week, "2026-12-19"),
        BackupPlan {
            make: Some("2026-12-19".to_owned()),
            remove: days(&["2026-12-12"]),
        }
    );
}
