use csmango_driver_os::{back_up_user_data, utc_offset_at};
use csmango_engine::{
    HabitChange, HabitChangeAt, Habits, JudgmentFiles, Judgments, LogEvent, NoteChange, Notes,
    Problem, change_kept, day_name, is_kept_text, name_judgments_by_tick, read_kept,
};

use super::{Store, StoreEvent, UserData, now};
use crate::log_file::append_log;

impl Store {
    pub(super) fn tell_user_data(&mut self) {
        match read_kept::<Judgments>(self.files.judgments.as_ref()) {
            Ok(judgments) => {
                self.judgments_to_name = !judgments.players_to_name().is_empty();
                self.tell(StoreEvent::Judgments(judgments));
            }
            Err(problem) => self.say(&problem),
        }
        match read_kept::<Notes>(self.files.notes.as_ref()) {
            Ok(notes) => self.tell(StoreEvent::UserData(UserData::Notes(notes))),
            Err(problem) => self.say(&problem),
        }
        match read_kept::<Habits>(self.files.habits.as_ref()) {
            Ok(habits) => self.tell(StoreEvent::UserData(UserData::Habits(habits))),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    /// The one rewrite of judgments that builds before ticks wrote. It
    /// reads the index's marks, so it runs once the index lists every
    /// stored match.
    pub(super) fn name_judgments_by_tick(&mut self) {
        if !std::mem::take(&mut self.judgments_to_name) {
            return;
        }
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

    pub(super) fn tell_changed<T>(
        &self,
        changed: Result<T, Problem>,
        told: impl FnOnce(T) -> StoreEvent,
    ) {
        match changed {
            Ok(value) => self.tell(told(value)),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    pub(super) fn back_up(&self) {
        let now = now();
        let today = day_name(now, utc_offset_at(now));
        if let Err(error) = back_up_user_data(&self.data_folder, &today, &is_kept_text) {
            self.say_failed(error);
        }
    }
}
