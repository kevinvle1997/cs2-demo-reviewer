use csmango_driver_os::{back_up_user_data, utc_offset_at};
use csmango_engine::{
    HabitChange, HabitChangeAt, Habits, NoteChange, Notes, Problem, change_kept, day_name,
    is_kept_text, read_kept,
};

use super::{Store, StoreEvent, UserData, now};

impl Store {
    pub(super) fn tell_user_data(&self) {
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
            self.say(&Problem::from(error));
        }
    }
}
