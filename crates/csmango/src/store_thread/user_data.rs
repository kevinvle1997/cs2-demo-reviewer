use csmango_driver_os::{BackupAsk, back_up_user_data, utc_offset_at};
use csmango_engine::{
    HabitChange, HabitChangeAt, Habits, JudgmentFiles, KeptRead, LogEvent, NoteChange, Notes,
    Problem, change_kept, day_name, is_kept_text, name_judgments_by_tick, read_kept_or_set_aside,
    read_settings,
};

use super::{Store, StoreEvent, UserData, now};
use crate::log_file::append_log;

impl Store {
    pub(super) fn tell_user_data(&mut self) {
        // The backup is made first: it carries on the last copy that read in
        // place of a file that does not, which is then set aside.
        self.back_up();
        let judgments = self.read_judgments_again();
        if let Ok(read) = &judgments {
            self.judgments_to_name = !read.value.players_to_name().is_empty();
        }
        self.tell_changed(judgments, StoreEvent::Judgments);
        let notes = read_kept_or_set_aside(self.files.notes.as_ref());
        self.tell_changed(notes, |notes| StoreEvent::UserData(UserData::Notes(notes)));
        let habits = read_kept_or_set_aside(self.files.habits.as_ref());
        self.tell_changed(habits, |habits| {
            StoreEvent::UserData(UserData::Habits(habits))
        });
    }

    /// The one rewrite of judgments that builds before ticks wrote. It
    /// reads the index's marks, so it runs once the index lists every
    /// stored match.
    pub(super) fn name_judgments_by_tick(&mut self) {
        if !self.judgments_to_name {
            return;
        }
        // The rewrite reads the whole file, which must hold every verdict
        // first. When it cannot yet, it is tried again once it does.
        if !self.judgments_are_whole() {
            return;
        }
        self.judgments_to_name = false;
        let files = JudgmentFiles {
            judgments: self.files.judgments.as_ref(),
            as_they_were: self.files.judgments_before_ticks.as_ref(),
            index: self.index.as_ref(),
        };
        match name_judgments_by_tick(files) {
            Ok(Some(named)) => {
                let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
                let event = LogEvent::JudgmentsNamed {
                    named: count(named.named),
                    left: count(named.left),
                };
                append_log(&self.data_folder, &event);
                self.judgments.hold(named.judgments.clone());
                self.tell(StoreEvent::Judgments(named.judgments));
            }
            Ok(None) => {}
            Err(problem) => self.say(&problem),
        }
    }

    pub(super) fn note(&self, change: NoteChange) {
        let notes = change_kept(self.files.notes.as_ref(), |notes: &mut Notes| {
            notes.change(change)
        });
        self.tell_changed(notes, |notes| StoreEvent::UserData(UserData::Notes(notes)));
    }

    pub(super) fn change_habit(&self, change: HabitChange) {
        let change = HabitChangeAt { change, at: now() };
        let habits = change_kept(self.files.habits.as_ref(), |habits: &mut Habits| {
            habits.change(change)
        });
        self.tell_changed(habits, |habits| {
            StoreEvent::UserData(UserData::Habits(habits))
        });
    }

    /// Tells what a file of the user's holds now, and says why it was set
    /// aside on the way if it was.
    pub(super) fn tell_changed<T>(
        &self,
        changed: Result<KeptRead<T>, Problem>,
        told: impl FnOnce(T) -> StoreEvent,
    ) {
        match changed {
            Ok(KeptRead { value, set_aside }) => {
                if let Some(problem) = set_aside {
                    self.say(&problem);
                }
                self.tell(told(value));
            }
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    pub(super) fn back_up(&self) {
        let now = now();
        let today = day_name(now, utc_offset_at(now));
        // Settings that do not read keep a week, as before the setting.
        let kept = read_settings(self.files.settings.as_ref())
            .map(|settings| settings.backup_days)
            .unwrap_or_default();
        let ask = BackupAsk {
            today: &today,
            kept,
            reads: &is_kept_text,
        };
        if let Err(error) = back_up_user_data(&self.data_folder, &ask) {
            self.say_failed(error);
        }
    }
}
