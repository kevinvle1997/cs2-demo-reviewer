//! What the user writes, on the store thread: bookmarks and notes, the
//! focus habit, and the daily copy of every user file.

use csmango_driver_os::back_up_user_data;
use csmango_engine::{HabitChange, HabitChangeAt, NoteChange, day_name, problem_from};
use csmango_feature_habits::{HabitsController, kept_habits};
use csmango_feature_notes::{NotesController, kept_notes};

use super::{Store, StoreEvent, UserData, now};

impl Store {
    /// The notes and habits as kept, told once at the start, and today's
    /// copy of the user files made if it is not there yet.
    pub(super) fn tell_user_data(&self) {
        match kept_notes(self.notes.as_ref()) {
            Ok(notes) => self.tell(StoreEvent::UserData(UserData::Notes(notes))),
            Err(problem) => self.say(&problem),
        }
        match kept_habits(self.habits.as_ref()) {
            Ok(habits) => self.tell(StoreEvent::UserData(UserData::Habits(habits))),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    pub(super) fn note(&self, change: NoteChange) {
        let controller = NotesController {
            notes: self.notes.as_ref(),
        };
        match controller.change(change) {
            Ok(reply) => self.tell(StoreEvent::UserData(UserData::Notes(reply.value))),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    pub(super) fn change_habit(&self, change: HabitChange) {
        let controller = HabitsController {
            habits: self.habits.as_ref(),
        };
        match controller.change(HabitChangeAt { change, at: now() }) {
            Ok(reply) => self.tell(StoreEvent::UserData(UserData::Habits(reply.value))),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    /// Makes today's copy of the user files, once a day. The app may run
    /// past midnight, so every change the user makes asks again; a day
    /// with a copy costs one look at the folder.
    pub(super) fn back_up(&self) {
        if let Err(error) = back_up_user_data(&self.data_folder, &day_name(now())) {
            self.say(&problem_from(error, &mut Vec::new()));
        }
    }
}
