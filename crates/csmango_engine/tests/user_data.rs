mod common;

use common::store::{MemoryFile, MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    BackupPlan, ClipSwitch, DriverError, Flag, FocusPlan, FontChoice, HabitChange, HabitChangeAt,
    Habits, Judged, Judgment, Judgments, Look, MatchAsk, MatchId, Moment, NoteChange, Notes,
    OpenMatch, Problem, Reason, Settings, SettingsChange, SettingsDriver, SteamId, ThemeChoice,
    Tick, UNTUNED, UnixMillis, UtcOffset, Verdict, backup_plan, change_kept, change_settings,
    day_name, open_match, read_kept, read_settings, save_kept, settings_from_json, short_day,
};

fn imported() -> (MemoryStore, OpenMatch) {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    let open = open_match(ask, drivers_of(&store)).expect("the match opens");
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
    let kept = MemoryFile::default();
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&open, 0), Some(Verdict::Right));
    assert_eq!(
        dismissed_count(&judgments, &open),
        0,
        "right is not set aside"
    );
    judgments.judge(&judged(&open, 0), Some(Verdict::Wrong));
    save_kept(&judgments, &kept).expect("kept");
    // Every bundle and the index go; the demo is imported into an empty
    // library and its rules run again.
    let (_, rebuilt) = imported();
    let judgments = read_kept::<Judgments>(&kept).expect("read");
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
    let kept = MemoryFile::default();
    save_kept(&notes, &kept).expect("kept");
    let _rebuilt = imported();
    assert_eq!(read_kept::<Notes>(&kept), Ok(notes));
}

fn plan(habit: &str) -> FocusPlan {
    FocusPlan {
        habit: habit.to_owned(),
        cue: "when I hear steps".to_owned(),
        flag: Some(Flag::ShotWhileMoving),
        spot: None,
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
    let kept = MemoryFile::default();
    save_kept(&habits, &kept).expect("kept");
    assert_eq!(read_kept::<Habits>(&kept), Ok(habits));
}

const UTC: UtcOffset = UtcOffset(0);
const US_CENTRAL: UtcOffset = UtcOffset(-6 * 60 * 60);
const CENTRAL_EUROPE: UtcOffset = UtcOffset(60 * 60);
/// 2026-12-22 at 01:00 UTC, which is 19:00 on 2026-12-21 in US Central.
const EVENING_IN_CENTRAL: UnixMillis = UnixMillis(1_797_901_200_000);

#[test]
fn a_day_is_named_by_its_date() {
    assert_eq!(
        day_name(UnixMillis(0), UTC),
        "1970-01-01",
        "the first day of 1970"
    );
    assert_eq!(
        day_name(UnixMillis(1_797_638_400_000), UTC),
        "2026-12-19",
        "a day in 2026"
    );
    assert_eq!(
        day_name(UnixMillis(951_868_740_000), UTC),
        "2000-02-29",
        "the leap day of 2000"
    );
}

#[test]
fn a_list_names_a_day_by_its_month_and_date() {
    assert_eq!(
        short_day(UnixMillis(0), UTC),
        "Jan 1",
        "January's first day"
    );
    assert_eq!(
        short_day(UnixMillis(1_797_638_400_000), UTC),
        "Dec 19",
        "a day in December"
    );
    assert_eq!(
        short_day(UnixMillis(951_868_740_000), UTC),
        "Feb 29",
        "the leap day of 2000"
    );
}

#[test]
fn a_day_is_the_users_own_day_where_their_clock_is_not_on_utc() {
    assert_eq!(
        short_day(EVENING_IN_CENTRAL, US_CENTRAL),
        "Dec 21",
        "a match added at 19:00 in US Central is shown on that evening's day"
    );
    assert_eq!(
        day_name(EVENING_IN_CENTRAL, US_CENTRAL),
        "2026-12-21",
        "a backup made that evening is named for that evening's day"
    );
    assert_eq!(
        day_name(UnixMillis(0), US_CENTRAL),
        "1969-12-31",
        "a moment just after the epoch is still the day before west of UTC"
    );
    assert_eq!(
        short_day(UnixMillis(951_868_740_000), CENTRAL_EUROPE),
        "Mar 1",
        "23:59 UTC on the leap day is the next morning in Central Europe"
    );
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

fn file_holding(json: &str) -> MemoryFile {
    MemoryFile(std::cell::RefCell::new(Some(json.to_owned())))
}

fn kept_text(file: &MemoryFile) -> String {
    file.0.borrow().clone().expect("written")
}

#[test]
fn a_judgment_or_focus_on_a_kind_of_flag_no_longer_raised_is_left_out() {
    let judgment = |flag| Judgment {
        match_id: MatchId([7; 32]),
        flag,
        player: SteamId(1),
        round: 3,
        event: 1,
        verdict: Verdict::Right,
        evidence: Vec::new(),
        reason: None,
    };
    let judgments = Judgments {
        judged: vec![judgment(Flag::DiedFlashed), judgment(Flag::WhiffedDuel)],
    };
    let kept = MemoryFile::default();
    save_kept(&judgments, &kept).expect("kept");
    let written = kept_text(&kept);
    let older = written.replace("died_flashed", "lost_on_time");
    let read = read_kept::<Judgments>(&file_holding(&older)).expect("read");
    let flags: Vec<Flag> = read.judged.iter().map(|judgment| judgment.flag).collect();
    assert_eq!(flags, [Flag::WhiffedDuel], "the retired kind is dropped");
    let unknown = written.replace("died_flashed", "no_such_flag");
    assert!(
        read_kept::<Judgments>(&file_holding(&unknown)).is_err(),
        "a kind never known is still an error, so the file is not written over"
    );

    let mut habits = Habits::default();
    habits.change(at(HabitChange::Start(plan("buy with the team")), 10));
    let kept = MemoryFile::default();
    save_kept(&habits, &kept).expect("kept");
    let older = kept_text(&kept).replace("shot_while_moving", "forced_alone");
    let read = read_kept::<Habits>(&file_holding(&older)).expect("read");
    assert_eq!(read.current().map(|focus| focus.plan.flag), Some(None));
}

fn i_am(steam_id: u64) -> Settings {
    Settings {
        my_steam_id: Some(SteamId(steam_id)),
        ..Settings::default()
    }
}

#[test]
fn saying_who_i_am_is_kept_for_the_next_run_and_can_be_taken_back() {
    let kept = MemoryFile::default();
    let changed = change_settings(&kept, SettingsChange::Me(Some(SteamId(3)))).expect("kept");
    assert_eq!(changed, i_am(3), "the change hands back the new settings");
    assert_eq!(read_settings(&kept), Ok(i_am(3)), "the next run reads them");
    change_settings(&kept, SettingsChange::Me(None)).expect("kept");
    assert_eq!(
        read_settings(&kept),
        Ok(Settings::default()),
        "being nobody is kept too"
    );
    let not_me = change_settings(&kept, SettingsChange::NotMe).expect("kept");
    assert!(not_me.me_guess_off, "and the app stops guessing");
}

#[test]
fn recording_by_itself_and_filling_to_wide_are_on_at_first_and_each_turns_off_alone() {
    let kept = MemoryFile::default();
    let first = read_settings(&kept).expect("no file reads as the defaults");
    assert!(first.clips.record_by_itself, "on until the user says no");
    assert!(
        first.clips.fill_wide,
        "clips fill 16:9 until the user says no"
    );
    let off = SettingsChange::Clips(ClipSwitch::RecordByItself, false);
    change_settings(&kept, off).expect("kept");
    let next = read_settings(&kept).expect("the file reads back");
    assert!(!next.clips.record_by_itself, "the next run reads it");
    assert!(next.clips.fill_wide, "the other switch is left alone");
    assert_eq!(
        next.clips.idle_minutes, first.clips.idle_minutes,
        "nothing else changes"
    );
    let off = SettingsChange::Clips(ClipSwitch::FillWide, false);
    let both = change_settings(&kept, off).expect("kept");
    assert!(!both.clips.fill_wide, "the second switch turns off too");
}

#[test]
fn the_theme_and_font_chosen_are_kept_for_the_next_run() {
    let kept = MemoryFile::default();
    let first = read_settings(&kept).expect("no file reads as the defaults");
    assert_eq!(
        first.look,
        Look {
            theme: ThemeChoice::System,
            fonts: FontChoice::Figtree,
        },
        "the system's theme and Figtree until the user picks"
    );
    change_settings(&kept, SettingsChange::Theme(ThemeChoice::Night)).expect("kept");
    change_settings(&kept, SettingsChange::Fonts(FontChoice::Geist)).expect("kept");
    let next = read_settings(&kept).expect("the file reads back");
    assert_eq!(
        next.look,
        Look {
            theme: ThemeChoice::Night,
            fonts: FontChoice::Geist,
        },
        "the next run opens in the look the user picked"
    );
    assert_eq!(next.clips, first.clips, "nothing else changes");
}

#[test]
fn settings_kept_before_the_look_was_saved_still_read_whole() {
    let older = r#"{"my_steam_id": 76561199054916855, "clips": {"fill_wide": false}}"#;
    let settings = settings_from_json(older).expect("an older settings file reads");
    assert_eq!(
        settings.my_steam_id,
        Some(SteamId(76561199054916855)),
        "what the older file held is kept"
    );
    assert!(!settings.clips.fill_wide, "its switches too");
    assert_eq!(
        settings.look,
        Look::default(),
        "the look starts at the defaults"
    );
}

struct ReadOnlyFile;

impl SettingsDriver for ReadOnlyFile {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(None)
    }

    fn write(&self, _text: &str) -> Result<(), DriverError> {
        Err(DriverError {
            reason: Reason::SettingsFailed("the disk is read-only".to_owned()),
        })
    }
}

#[test]
fn a_change_that_cannot_be_written_is_a_problem_the_user_is_told() {
    assert_eq!(
        change_settings(&ReadOnlyFile, SettingsChange::Me(Some(SteamId(3)))),
        Err(Problem::SettingsNotKept),
        "a setting"
    );
    assert_eq!(
        change_kept(&ReadOnlyFile, |notes: &mut Notes| notes.change(
            NoteChange::Remove {
                match_id: MatchId([1; 32]),
                tick: Tick(1),
            }
        )),
        Err(Problem::SettingsNotKept),
        "or anything else the user keeps"
    );
}

#[test]
fn settings_that_do_not_read_are_a_problem_and_a_change_leaves_the_file_alone() {
    let broken = r#"{"my_steam_id": 76561199054916855, "watch": "#;
    let kept = MemoryFile(std::cell::RefCell::new(Some(broken.to_owned())));
    assert_eq!(
        read_settings(&kept),
        Err(Problem::SettingsNotKept),
        "a file that does not read is not the defaults"
    );
    assert_eq!(
        change_settings(&kept, SettingsChange::Me(None)),
        Err(Problem::SettingsNotKept),
        "so a change is refused"
    );
    assert_eq!(
        kept.0.borrow().as_deref(),
        Some(broken),
        "and what the user had is still there"
    );
}
