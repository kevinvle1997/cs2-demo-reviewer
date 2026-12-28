mod common;

use std::time::Duration;

use common::store::{MemoryFile, MemoryIndex, opened};
use csmango_engine::{
    Accent, BackupDays, ClipChange, ClipFolder, ClipLength, ClipSwitch, Distances, DriverError,
    Flag, FlagMark, FocusPlan, FontChoice, HabitChange, HabitChangeAt, Habits, IndexDriver, Judged,
    Judgment, JudgmentFiles, Judgments, Look, LookChange, MatchId, Moment, NamesShown, NoteAt,
    NoteChange, Notes, OpenMatch, OpenOn, PcChange, Problem, Reason, ReplayChange, ReplaySettings,
    ReviewChange, ReviewOrder, RuleWeight, SessionSize, Settings, SettingsChange, SettingsDriver,
    SettingsGroup, Side, Speed, SteamId, TextSize, ThemeChoice, Tick, UnixMillis, UserFile,
    UtcOffset, Verdict, backup_plan, change_kept, change_settings, day_name, millis_typed,
    name_judgments_by_tick, read_kept, read_settings, save_kept, seconds_shown, settings_from_json,
    short_day,
};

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
        .filter(|finding| judgments.verdict(&judged(open, *finding)) == Some(Verdict::Wrong))
        .count()
}

#[test]
fn a_flag_set_aside_stays_set_aside_after_the_library_is_rebuilt() {
    let open = opened();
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
    let rebuilt = opened();
    let judgments = read_kept::<Judgments>(&kept).expect("read");
    assert_eq!(
        dismissed_count(&judgments, &rebuilt),
        1,
        "one flag is set aside"
    );
    assert_eq!(
        judgments.verdict(&judged(&rebuilt, 0)),
        Some(Verdict::Wrong),
        "the flag set aside is the same one"
    );
}

/// The match as another decode could give it: every event one further
/// on in its list and two ticks later.
fn decoded_again(open: &OpenMatch) -> OpenMatch {
    let mut again = open.clone();
    for finding in &mut again.findings {
        finding.event += 1;
        finding.tick = Tick(finding.tick.0 + 2);
    }
    again
}

#[test]
fn a_verdict_names_its_flag_by_the_tick_of_the_event_and_finds_it_after_another_decode() {
    let open = opened();
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&open, 0), Some(Verdict::Wrong));
    let again = decoded_again(&open);
    assert_eq!(
        judgments.verdict(&judged(&again, 0)),
        Some(Verdict::Wrong),
        "the same event keeps its verdict at another place in the list and two ticks off"
    );
    let mut another_moment = open.clone();
    another_moment.findings[0].tick = Tick(open.findings[0].tick.0 + 32);
    assert_eq!(
        judgments.verdict(&judged(&another_moment, 0)),
        None,
        "what stands at the old place in the list half a second later is another event"
    );
    judgments.judge(&judged(&again, 0), Some(Verdict::Right));
    assert_eq!(
        judgments.judged.len(),
        1,
        "a verdict given after the decode takes the place of the one before it"
    );
}

#[test]
fn a_verdict_stays_with_its_event_when_a_retune_moves_it_to_another_kind_of_its_rule() {
    let mut open = opened();
    open.findings[0].flag = Flag::UntradedDeathIsolated;
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&open, 0), Some(Verdict::Wrong));
    let mut retuned = open.clone();
    retuned.findings[0].flag = Flag::UntradedDeathTeammateClose;
    assert_eq!(
        judgments.verdict(&judged(&retuned, 0)),
        Some(Verdict::Wrong),
        "the death judged as alone keeps its verdict once a looser distance calls the teammate close"
    );
    let mut another_rule = open.clone();
    another_rule.findings[0].flag = Flag::DiedWithUtility;
    assert_eq!(
        judgments.verdict(&judged(&another_rule, 0)),
        None,
        "a flag of another rule on the same death is another flag"
    );
}

/// A judgment as a build from before ticks left it: named by the place
/// of the event in its list.
fn from_before_ticks(open: &OpenMatch, round: u16) -> Judgment {
    let finding = &open.findings[0];
    Judgment {
        match_id: open.match_id,
        flag: finding.flag,
        player: open.players[usize::from(finding.player.0)].steam_id,
        round,
        event: finding.event,
        tick: None,
        verdict: Verdict::Wrong,
        evidence: Vec::new(),
        reason: None,
    }
}

/// The index with the mark of the open match's first flag.
fn index_listing(open: &OpenMatch) -> MemoryIndex {
    let judgment = from_before_ticks(open, open.findings[0].round);
    let mark = FlagMark {
        match_id: judgment.match_id,
        steam_id: judgment.player,
        flag: judgment.flag,
        round: judgment.round,
        event: judgment.event,
        tick: open.findings[0].tick,
        side: Side::T,
        place: String::new(),
    };
    let index = MemoryIndex::default();
    index.put_marks(mark.match_id, &[mark]).expect("kept");
    index
}

#[test]
fn a_judgment_from_before_ticks_names_the_flag_at_its_place_in_the_list() {
    let open = opened();
    let old = Judgments::from(vec![from_before_ticks(&open, open.findings[0].round)]);
    assert_eq!(
        old.verdict(&judged(&open, 0)),
        Some(Verdict::Wrong),
        "as every build before ticks read it"
    );
    assert_eq!(
        old.verdict(&judged(&decoded_again(&open), 0)),
        None,
        "which is why another decode loses it"
    );
    let by_tick = Judgment {
        tick: Some(Tick(open.findings[0].tick.0 + 2)),
        verdict: Verdict::Right,
        ..old.judged[0].clone()
    };
    let both = Judgments::from(vec![old.judged[0].clone(), by_tick]);
    assert_eq!(
        both.verdict(&judged(&open, 0)),
        Some(Verdict::Right),
        "a verdict that names the flag by its tick is read before one that names a place"
    );
}

#[test]
fn judgments_from_before_ticks_are_given_theirs_once_after_a_copy_is_kept() {
    let open = opened();
    let round = open.findings[0].round;
    let no_longer_raised = from_before_ticks(&open, round + 20);
    let old = Judgments::from(vec![
        from_before_ticks(&open, round),
        no_longer_raised.clone(),
    ]);
    let (kept, copy, index) = (
        MemoryFile::default(),
        MemoryFile::default(),
        index_listing(&open),
    );
    save_kept(&old, &kept).expect("kept");
    let as_it_was = kept_text(&kept);
    let files = JudgmentFiles {
        judgments: &kept,
        as_they_were: &copy,
        index: &index,
    };
    let named = name_judgments_by_tick(files).expect("no driver fails");
    let named = named.expect("there is a judgment to name");
    assert_eq!((named.named, named.left), (1, 1), "the one the index lists");
    assert_eq!(kept_text(&copy), as_it_was, "the file as it was is kept");
    let read = read_kept::<Judgments>(&kept).expect("read");
    assert_eq!(read, named.judgments, "what was told is what was written");
    assert_eq!(
        read.verdict(&judged(&decoded_again(&open), 0)),
        Some(Verdict::Wrong),
        "the judgment now finds its flag after another decode"
    );
    assert_eq!(
        read.judged[1], no_longer_raised,
        "the other is left as it was"
    );
    assert_eq!(
        name_judgments_by_tick(files),
        Ok(None),
        "and it is done once"
    );
}

#[test]
fn a_rewrite_cut_short_after_its_copy_begins_again_and_keeps_the_first_copy() {
    let open = opened();
    let old = Judgments::from(vec![from_before_ticks(&open, open.findings[0].round)]);
    let (kept, copy, index) = (
        MemoryFile::default(),
        MemoryFile::default(),
        index_listing(&open),
    );
    save_kept(&old, &kept).expect("kept");
    copy.write("the file as the first try found it")
        .expect("kept");
    let files = JudgmentFiles {
        judgments: &kept,
        as_they_were: &copy,
        index: &index,
    };
    let named = name_judgments_by_tick(files).expect("no driver fails");
    assert_eq!(
        named.map(|named| (named.named, named.left)),
        Some((1, 0)),
        "a copy alone does not say the rewrite was done"
    );
    assert_eq!(
        kept_text(&copy),
        "the file as the first try found it",
        "the first copy is the one kept"
    );
    copy.0.replace(None);
    assert_eq!(
        name_judgments_by_tick(files),
        Ok(None),
        "the judgments themselves say it was done, with or without the copy"
    );
}

#[test]
fn judgments_that_all_have_their_tick_are_left_alone_and_no_copy_is_made() {
    let open = opened();
    let mut judgments = Judgments::default();
    judgments.judge(&judged(&open, 0), Some(Verdict::Wrong));
    let (kept, copy, index) = (
        MemoryFile::default(),
        MemoryFile::default(),
        index_listing(&open),
    );
    let files = JudgmentFiles {
        judgments: &kept,
        as_they_were: &copy,
        index: &index,
    };
    assert_eq!(
        name_judgments_by_tick(files),
        Ok(None),
        "no file, nothing to name"
    );
    save_kept(&judgments, &kept).expect("kept");
    let written = kept_text(&kept);
    assert_eq!(
        name_judgments_by_tick(files),
        Ok(None),
        "every judgment has its tick"
    );
    assert_eq!(
        (kept_text(&kept), copy.0.borrow().clone()),
        (written, None),
        "the file is not written and no copy is made"
    );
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
fn a_moment_is_marked_once_and_a_bare_mark_takes_the_words_given_it() {
    let open = opened();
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
        "earliest first, words fill a bare mark, and a bare mark keeps the words"
    );
    notes.change(NoteChange::Remove(NoteAt {
        match_id: id,
        tick: Tick(300),
        note: "peeked too wide".to_owned(),
    }));
    assert_eq!(notes.of_match(id).len(), 1, "the removed moment is gone");
    let kept = MemoryFile::default();
    save_kept(&notes, &kept).expect("kept");
    assert_eq!(
        read_kept::<Notes>(&kept),
        Ok(notes),
        "the notes read back as they were kept"
    );
}

fn plan(habit: &str) -> FocusPlan {
    FocusPlan {
        habit: habit.to_owned(),
        cue: "when I hear steps".to_owned(),
        flag: Some(Flag::ShotWhileMoving),
        spot: None,
        flag_of_another_build: None,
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
    assert_eq!(habits.current(), None, "no focus at first");
    habits.change(at(HabitChange::Start(plan("stop first")), 10));
    habits.change(at(HabitChange::Start(plan("check corners")), 20));
    let current = habits.current().expect("a focus is open");
    assert_eq!(
        current.plan.habit, "check corners",
        "a new focus replaces the open one"
    );
    let history: Vec<_> = habits.history().map(|focus| focus.ended).collect();
    assert_eq!(
        history,
        [Some(UnixMillis(20))],
        "the replaced focus ended when the new one began"
    );
    habits.change(at(HabitChange::End, 30));
    assert_eq!(habits.current(), None, "ending a focus leaves none open");
    let history: Vec<&str> = habits
        .history()
        .map(|focus| focus.plan.habit.as_str())
        .collect();
    assert_eq!(history, ["check corners", "stop first"], "latest first");
    let kept = MemoryFile::default();
    save_kept(&habits, &kept).expect("kept");
    assert_eq!(
        read_kept::<Habits>(&kept),
        Ok(habits),
        "the habits read back as they were kept"
    );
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

fn file_holding(json: &str) -> MemoryFile {
    MemoryFile(std::cell::RefCell::new(Some(json.to_owned())))
}

fn kept_text(file: &MemoryFile) -> String {
    file.0.borrow().clone().expect("written")
}

fn judgment_of(flag: Flag) -> Judgment {
    Judgment {
        match_id: MatchId([7; 32]),
        flag,
        player: SteamId(1),
        round: 3,
        event: 1,
        tick: Some(Tick(640)),
        verdict: Verdict::Right,
        evidence: Vec::new(),
        reason: None,
    }
}

#[test]
fn a_judgment_of_a_flag_this_build_does_not_raise_is_kept_and_written_back_as_it_was() {
    let judgments = Judgments::from(vec![
        judgment_of(Flag::DiedFlashed),
        judgment_of(Flag::WhiffedDuel),
    ]);
    let kept = MemoryFile::default();
    save_kept(&judgments, &kept).expect("kept");
    // What a build with a flag of its own leaves behind: its key, and a
    // fact about the judgment this build has never heard of.
    let of_another_build = kept_text(&kept).replace(
        "\"flag\": \"died_flashed\"",
        "\"flag\": \"seen_first\",\n      \"their_fact\": 5",
    );
    let file = file_holding(&of_another_build);
    let mut read = read_kept::<Judgments>(&file).expect("the file still reads");
    let flags: Vec<Flag> = read.judged.iter().map(|judgment| judgment.flag).collect();
    assert_eq!(
        flags,
        [Flag::WhiffedDuel],
        "the other build's judgment is not among those this build goes by"
    );
    read.judged.clear();
    save_kept(&read, &file).expect("kept");
    let written = kept_text(&file);
    assert!(
        written.contains("\"seen_first\"") && written.contains("\"their_fact\": 5"),
        "saving writes it back with everything it held, got {written}"
    );
    assert!(
        !written.contains("whiffed_duel"),
        "and a judgment of this build that was taken back is gone"
    );
    let no_verdict = kept_text(&kept).replace("\"right\"", "\"perhaps\"");
    assert!(
        read_kept::<Judgments>(&file_holding(&no_verdict)).is_err(),
        "a judgment of a known flag that does not read is an error, so the file is not written over"
    );
}

#[test]
fn a_focus_on_a_kind_of_flag_no_longer_raised_is_kept_without_its_flag() {
    let mut habits = Habits::default();
    habits.change(at(HabitChange::Start(plan("buy with the team")), 10));
    let kept = MemoryFile::default();
    save_kept(&habits, &kept).expect("kept");
    let older = kept_text(&kept).replace("shot_while_moving", "forced_alone");
    let read = read_kept::<Habits>(&file_holding(&older)).expect("read");
    assert_eq!(
        read.current().map(|focus| focus.plan.flag),
        Some(None),
        "a focus on a retired kind of flag is kept without its flag"
    );
}

#[test]
fn a_focus_on_a_flag_only_another_build_raises_is_kept_and_written_back_as_it_was() {
    let mut habits = Habits::default();
    habits.change(at(HabitChange::Start(plan("buy with the team")), 10));
    let kept = MemoryFile::default();
    save_kept(&habits, &kept).expect("kept");
    let of_another_build = kept_text(&kept).replace("shot_while_moving", "dry_peek");
    let file = file_holding(&of_another_build);
    let mut read = read_kept::<Habits>(&file).expect("the file still reads");
    let focus = read.current().expect("the focus is still the open one");
    assert_eq!(
        (focus.plan.flag, focus.plan.habit.as_str()),
        (None, "buy with the team"),
        "it is shown with its words and watches no flag of this build"
    );
    read.change(at(HabitChange::End, 20));
    save_kept(&read, &file).expect("kept");
    let written = kept_text(&file);
    assert!(
        written.contains("\"flag\": \"dry_peek\""),
        "ending it here writes it back naming the flag it was read with, got {written}"
    );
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
    let again = change_settings(&kept, SettingsChange::FindMe(true)).expect("kept");
    assert!(
        !again.me_guess_off,
        "Find me by itself turns guessing back on"
    );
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
    let off = SettingsChange::Clips(ClipChange::Switch(ClipSwitch::RecordByItself, false));
    change_settings(&kept, off).expect("kept");
    let next = read_settings(&kept).expect("the file reads back");
    assert!(!next.clips.record_by_itself, "the next run reads it");
    assert!(next.clips.fill_wide, "the other switch is left alone");
    assert_eq!(
        next.clips.idle_minutes, first.clips.idle_minutes,
        "nothing else changes"
    );
    let off = SettingsChange::Clips(ClipChange::Switch(ClipSwitch::FillWide, false));
    let both = change_settings(&kept, off).expect("kept");
    assert!(!both.clips.fill_wide, "the second switch turns off too");
}

#[test]
fn the_clip_settings_once_kept_only_in_the_file_are_changed_one_at_a_time_and_kept_in_bounds() {
    let kept = MemoryFile::default();
    let changes = [
        ClipChange::FramesPerSecond(60),
        ClipChange::Switch(ClipSwitch::KillerView, false),
        ClipChange::Trigger {
            key: "peek",
            on: false,
        },
        ClipChange::IdleMinutes(15),
        ClipChange::Folder(ClipFolder::Game, Some("D:/Steam/cs2".to_owned())),
    ];
    for change in changes {
        change_settings(&kept, SettingsChange::Clips(change)).expect("kept");
    }
    let read = read_settings(&kept).expect("the file reads back");
    assert_eq!(read.clips.frames_per_second, 60, "the frame rate is kept");
    assert!(
        !read.clips.is_on(ClipSwitch::KillerView),
        "the killer's view is off"
    );
    assert!(
        !read.clips.clips_trigger("peek"),
        "peeks are no longer clipped"
    );
    assert!(read.clips.clips_trigger("death"), "deaths still are");
    assert_eq!(read.clips.idle_minutes, 15, "the idle wait is kept");
    assert_eq!(
        read.clips.folder(ClipFolder::Game),
        Some("D:/Steam/cs2"),
        "the CS2 folder is kept"
    );
    assert_eq!(
        read.clips.folder(ClipFolder::Hlae),
        None,
        "HLAE is still found by itself"
    );
}

#[test]
fn a_clip_moment_turned_back_on_is_clipped_again_and_a_frame_rate_past_the_most_is_cut() {
    let kept = MemoryFile::default();
    let peek = |on| SettingsChange::Clips(ClipChange::Trigger { key: "peek", on });
    change_settings(&kept, peek(false)).expect("kept");
    let back_on = peek(true);
    let too_fast = SettingsChange::Clips(ClipChange::FramesPerSecond(1_000));
    change_settings(&kept, back_on).expect("kept");
    let read = change_settings(&kept, too_fast).expect("kept");
    assert!(
        read.clips.triggers_off.is_empty(),
        "a trigger turned back on is not listed twice or at all"
    );
    assert_eq!(
        read.clips.frames_per_second, 240,
        "more than the most is cut to the most"
    );
}

#[test]
fn an_undo_puts_back_the_part_a_change_touched_and_nothing_typed_is_undone() {
    let mut settings = Settings::default();
    let off = SettingsChange::Clips(ClipChange::Switch(ClipSwitch::FillWide, false));
    let before = settings
        .group_touched_by(&off)
        .expect("a switch can be undone");
    settings.change(off);
    settings.change(SettingsChange::Restore(Box::new(before)));
    assert_eq!(
        settings,
        Settings::default(),
        "the undo puts the switch back"
    );
    let typed = SettingsChange::FaceitKey("abc".to_owned());
    assert_eq!(
        settings.group_touched_by(&typed),
        None,
        "a typed key is taken back in its box"
    );
    let reset = SettingsChange::ResetThresholds;
    assert!(
        matches!(
            settings.group_touched_by(&reset),
            Some(SettingsGroup::Thresholds(_))
        ),
        "a reset of every limit can be undone"
    );
    assert!(
        SettingsChange::Restore(Box::new(SettingsGroup::Thresholds(
            settings.thresholds.clone()
        )))
        .retunes(),
        "putting limits back makes the flags again"
    );
}

#[test]
fn clip_lengths_start_at_three_and_two_seconds_and_are_kept_cut_to_the_most() {
    let kept = MemoryFile::default();
    let first = read_settings(&kept).expect("no file reads as the defaults");
    assert_eq!(
        (
            first.clips.length(ClipLength::BeforeFight),
            first.clips.length(ClipLength::AfterDeath)
        ),
        (3_000, 2_000),
        "three seconds before the fight, two after the death"
    );
    let longer = SettingsChange::Clips(ClipChange::Length(ClipLength::BeforeFight, 6_500));
    change_settings(&kept, longer).expect("kept");
    let too_long = SettingsChange::Clips(ClipChange::Length(ClipLength::AfterDeath, 60_000));
    let next = change_settings(&kept, too_long).expect("kept");
    let read = read_settings(&kept).expect("the file reads back");
    assert_eq!(read, next, "the next run reads what was set");
    assert_eq!(
        read.clips.before_duel_millis, 6_500,
        "the time before the fight is kept"
    );
    assert_eq!(
        read.clips.after_death_millis,
        ClipLength::AfterDeath.most_millis(),
        "more than the most after the death is cut to the most"
    );
}

#[test]
fn clip_numbers_changed_by_hand_out_of_bounds_read_as_the_nearest_that_can_be_set() {
    let by_hand = r#"{"clips": {"before_duel_millis": 4000000000, "after_death_millis": 99999999,
        "frames_per_second": 0, "idle_minutes": 0}}"#;
    let read = settings_from_json(by_hand).expect("the file reads");
    assert_eq!(
        (read.clips.before_duel_millis, read.clips.after_death_millis),
        (
            ClipLength::BeforeFight.most_millis(),
            ClipLength::AfterDeath.most_millis()
        ),
        "lengths past the most are cut to it, as typing them is"
    );
    assert_eq!(
        read.clips.frames_per_second, 30,
        "no recording is asked of HLAE at 0 frames a second"
    );
    assert_eq!(
        read.clips.idle_minutes, 1,
        "recording by itself waits for the PC to idle a minute at least"
    );
    let too_many = r#"{"clips": {"frames_per_second": 60000, "idle_minutes": 60000}}"#;
    let read = settings_from_json(too_many).expect("the file reads");
    assert_eq!(
        (read.clips.frames_per_second, read.clips.idle_minutes),
        (240, 120),
        "too many frames or idle minutes are cut to the most"
    );
    let as_set = settings_from_json("{}").expect("an empty file reads");
    assert_eq!(
        as_set,
        Settings::default(),
        "the numbers CsMango starts with are within bounds"
    );
}

#[test]
fn seconds_typed_read_to_a_tenth_and_anything_else_is_not_a_length() {
    let typed: Vec<Option<u32>> = ["3", " 2.5 ", "1,5", "0", "4.04", "10.96"]
        .into_iter()
        .map(millis_typed)
        .collect();
    assert_eq!(
        typed,
        [
            Some(3_000),
            Some(2_500),
            Some(1_500),
            Some(0),
            Some(4_000),
            Some(11_000)
        ],
        "whole and part seconds, a comma for the point, to the tenth"
    );
    for not_seconds in ["", "abc", "-1", "NaN", "inf", "2s"] {
        assert_eq!(
            millis_typed(not_seconds),
            None,
            "{not_seconds:?} is not a length"
        );
    }
    let shown: Vec<String> = [3_000, 2_500, 0, 12_000, 2_550]
        .into_iter()
        .map(seconds_shown)
        .collect();
    assert_eq!(
        shown,
        ["3", "2.5", "0", "12", "2.6"],
        "seconds written back with a tenth only when there is one"
    );
}

#[test]
fn the_accent_text_size_and_first_screen_are_kept_and_undone_together() {
    let kept = MemoryFile::default();
    let before = read_settings(&kept).expect("no file reads as the defaults");
    let (accent, size, screen) = (
        before.look.accent,
        before.look.text_size,
        before.look.open_on,
    );
    assert_eq!(
        (accent, size, screen),
        (Accent::Mango, TextSize::Usual, OpenOn::Home),
        "Mango, 14 px and Home until the user picks"
    );
    let undo = before
        .group_touched_by(&SettingsChange::Look(LookChange::Accent(Accent::Teal)))
        .expect("a look change can be undone");
    for change in [
        LookChange::Accent(Accent::Teal),
        LookChange::TextSize(TextSize::Larger),
        LookChange::OpenOn(OpenOn::Matches),
    ] {
        change_settings(&kept, SettingsChange::Look(change)).expect("kept");
    }
    let next = read_settings(&kept).expect("the file reads back");
    assert_eq!(
        (
            next.look.accent,
            next.look.text_size.pixels(),
            next.look.open_on
        ),
        (Accent::Teal, 16.0, OpenOn::Matches),
        "the next run opens in teal, at 16 px, on Matches"
    );
    change_settings(&kept, SettingsChange::Restore(Box::new(undo))).expect("kept");
    assert_eq!(
        read_settings(&kept).expect("reads").look,
        before.look,
        "undo puts the whole look back"
    );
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
            ..Look::default()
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
            ..Look::default()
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

    fn set_aside(&self) -> Result<(), DriverError> {
        self.write("")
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
            NoteChange::Remove(NoteAt {
                match_id: MatchId([1; 32]),
                tick: Tick(1),
                note: String::new(),
            })
        ))
        .map(|changed| changed.value),
        Err(Problem::SettingsNotKept),
        "or anything else the user keeps"
    );
}

#[test]
fn a_notes_file_that_does_not_read_is_set_aside_and_the_change_is_kept_in_a_new_one() {
    let kept = file_holding("[[[");
    let mark = NoteChange::Mark(Moment {
        match_id: MatchId([1; 32]),
        round: 1,
        tick: Tick(64),
        note: "qa note one".to_owned(),
    });
    let changed = change_kept(&kept, |notes: &mut Notes| notes.change(mark))
        .expect("a damaged file does not refuse the change");
    assert_eq!(
        changed.set_aside,
        Some(Problem::UserFileSetAside {
            file: UserFile::Notes
        }),
        "the user is told the file was set aside, and which"
    );
    assert_eq!(
        read_kept::<Notes>(&kept),
        Ok(changed.value),
        "the note typed is what the new file holds"
    );
    assert_eq!(
        read_kept::<Notes>(&file_holding("[[[")),
        Err(Problem::UserFileNotRead {
            file: UserFile::Notes
        }),
        "a read alone names the file and changes nothing"
    );
}

#[test]
fn settings_that_do_not_read_are_a_problem_and_a_change_leaves_the_file_alone() {
    let broken = r#"{"my_steam_id": 76561199054916855, "watch": "#;
    let kept = MemoryFile(std::cell::RefCell::new(Some(broken.to_owned())));
    assert_eq!(
        read_settings(&kept),
        Err(Problem::SettingsNotRead),
        "a file that does not read is not the defaults"
    );
    assert_eq!(
        change_settings(&kept, SettingsChange::Me(None)),
        Err(Problem::SettingsNotRead),
        "so a change is refused, and the user is told the file does not read"
    );
    assert_eq!(
        kept.0.borrow().as_deref(),
        Some(broken),
        "and what the user had is still there"
    );
}

#[test]
fn a_faceit_key_is_kept_without_the_spaces_pasted_round_it_and_an_empty_one_forgets_it() {
    let kept = MemoryFile::default();
    let pasted = SettingsChange::FaceitKey("  0c4b1e9e-3f2a \n".to_owned());
    change_settings(&kept, pasted).expect("kept");
    let read = read_settings(&kept).expect("the file reads back");
    assert_eq!(
        read.faceit.api_key.as_deref(),
        Some("0c4b1e9e-3f2a"),
        "the key is kept as pasted, less the spaces round it"
    );
    change_settings(&kept, SettingsChange::FaceitKey("   ".to_owned())).expect("kept");
    let read = read_settings(&kept).expect("the file reads back");
    assert_eq!(read.faceit.api_key, None, "an emptied box forgets the key");
}

#[test]
fn the_review_settings_are_kept_and_undone_and_never_make_the_flags_stale() {
    let kept = MemoryFile::default();
    let changes = [
        ReviewChange::Order(ReviewOrder::MatchOrder),
        ReviewChange::Session(SessionSize::Ten),
        ReviewChange::ShowSetAside(true),
        ReviewChange::Distances(Distances::Metres),
        ReviewChange::Weight {
            rule: "untraded_death",
            weight: RuleWeight::High,
        },
    ];
    for change in changes {
        let change = SettingsChange::Review(change);
        assert!(!change.retunes(), "{change:?} leaves the flags as they are");
        change_settings(&kept, change).expect("kept");
    }
    let read = read_settings(&kept).expect("the file reads back");
    let review = &read.review;
    assert_eq!(review.order, ReviewOrder::MatchOrder, "the order is kept");
    assert_eq!(review.session, SessionSize::Ten, "the session size is kept");
    assert!(review.show_set_aside, "set-aside flags stay shown");
    assert_eq!(
        review.distances,
        Distances::Metres,
        "distances are in metres"
    );
    assert_eq!(
        review.weight("untraded_death"),
        RuleWeight::High,
        "the weight is kept"
    );
    assert_eq!(
        review.weight("team_flash"),
        RuleWeight::Normal,
        "others count as normal"
    );
}

#[test]
fn a_review_pick_is_undone_whole_and_a_rule_turned_off_changes_the_flags() {
    let mut read = Settings::default();
    read.change(SettingsChange::Review(ReviewChange::Weight {
        rule: "untraded_death",
        weight: RuleWeight::High,
    }));
    let mut settings = read.clone();
    let back = SettingsChange::Review(ReviewChange::Weight {
        rule: "untraded_death",
        weight: RuleWeight::Normal,
    });
    let before = settings
        .group_touched_by(&back)
        .expect("a pick can be undone");
    settings.change(back);
    assert!(
        settings.review.weights.is_empty(),
        "normal is not written down"
    );
    settings.change(SettingsChange::Restore(Box::new(before)));
    assert_eq!(settings, read, "the undo puts the weight back");
    let off = SettingsChange::RuleOn {
        rule: "untraded_death",
        on: false,
    };
    assert!(off.retunes(), "a rule turned off changes the flags");
}

#[test]
fn settings_from_before_this_pc_options_keep_reports_on_and_found_demos_waiting() {
    let old = settings_from_json(r#"{"my_steam_id": 7}"#).expect("an older file reads");
    assert!(old.pc.write_reports, "reports stay on until turned off");
    assert!(
        !old.pc.import_while_playing,
        "found demos still wait for CS2 to close"
    );
    assert_eq!(
        old.pc.behind_the_game.every(),
        Duration::from_millis(33),
        "replays behind the game keep about 30 a second"
    );
    let kept = MemoryFile::default();
    change_settings(&kept, SettingsChange::Pc(PcChange::WriteReports(false))).expect("kept");
    assert!(
        !read_settings(&kept).expect("reads").pc.write_reports,
        "turned off, they stay off"
    );
}

#[test]
fn replays_draw_everything_at_1x_until_settings_say_otherwise() {
    let old = settings_from_json(r#"{"my_steam_id": 7}"#).expect("an older file reads");
    assert_eq!(
        old.replay,
        ReplaySettings {
            start_speed: Speed::Normal,
            names: NamesShown::MeAndTheFight,
            grenades: true,
            bomb: true,
        },
        "an older file opens replays as they always opened"
    );
    let kept = MemoryFile::default();
    for change in [
        ReplayChange::StartSpeed(Speed::Double),
        ReplayChange::Names(NamesShown::Everyone),
        ReplayChange::Grenades(false),
    ] {
        change_settings(&kept, SettingsChange::Replay(change)).expect("kept");
    }
    let next = read_settings(&kept).expect("reads").replay;
    assert_eq!(
        (next.start_speed, next.names, next.grenades, next.bomb),
        (Speed::Double, NamesShown::Everyone, false, true),
        "each change is kept, and only it"
    );
}

#[test]
fn backups_are_kept_for_as_many_days_as_settings_say() {
    let days: Vec<String> = (1..=20).map(|day| format!("2026-11-{day:02}")).collect();
    let week = backup_plan(&days, "2026-11-21", BackupDays::Seven);
    assert_eq!(
        week.remove.len(),
        14,
        "a week keeps the 7 newest, today's among them"
    );
    let month = backup_plan(&days, "2026-11-21", BackupDays::Thirty);
    assert!(month.remove.is_empty(), "30 days keeps all 21");
    assert_eq!(
        month.make.as_deref(),
        Some("2026-11-21"),
        "and still makes today's"
    );
}

#[test]
fn a_week_runs_monday_to_sunday_on_the_users_own_clock() {
    use csmango_engine::{UnixMillis, UtcOffset, same_week};
    const HOUR: u64 = 60 * 60 * 1000;
    // 2026-12-28 was a Monday; midnight UTC.
    let monday = UnixMillis(1_798_416_000_000);
    let utc = UtcOffset(0);
    assert!(
        same_week(
            monday,
            UnixMillis(monday.0 + 6 * 24 * HOUR + 23 * HOUR),
            utc
        ),
        "Sunday night is the same week"
    );
    assert!(
        !same_week(monday, UnixMillis(monday.0 - 1), utc),
        "the Sunday before is the last week"
    );
    let chicago = UtcOffset(-6 * 60 * 60);
    let (sunday_late, monday_early) = (
        UnixMillis(monday.0 + 5 * HOUR),
        UnixMillis(monday.0 + 7 * HOUR),
    );
    assert!(
        same_week(sunday_late, monday_early, utc),
        "5 and 7 AM UTC Monday are one week in UTC"
    );
    assert!(
        !same_week(sunday_late, monday_early, chicago),
        "but 11 PM Sunday and 1 AM Monday in Chicago"
    );
}
