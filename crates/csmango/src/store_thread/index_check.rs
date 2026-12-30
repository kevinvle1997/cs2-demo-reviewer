//! SQLite finds a damaged page of the index only when a query reads it.
//! Every page is read once a run, beside the store and after its start,
//! since at 5,000 matches that is 466 MB. A damaged index, found by the
//! check or by any query, is set aside and filled again from the library,
//! as one found damaged when it opens.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use csmango_driver_sqlite::{check_index, open_index, set_aside_index};
use csmango_engine::{DriverError, Failed, LogEvent, Problem, Reason};

use super::{INDEX_FILE, Store, StoreMessage, keep_its_words};
use crate::log_file::append_log;

/// From a slow hard disk the list of 5,000 matches takes 13 s to show:
/// the check's reads wait until the start's are done.
const INDEX_CHECKED_AFTER: Duration = Duration::from_secs(20);

/// Which index the store had open, counted by the times this run set one
/// aside: what is found of one set aside since says nothing of the one
/// open now.
pub(super) type IndexOpened = u8;

/// What this run found wrong with the index, and did about it.
pub(super) struct IndexDamage {
    /// What SQLite said of an index set aside as it opened, until said.
    pub(super) at_open: Option<Failed>,
    /// How many times this run set the index aside to fill it again.
    pub(super) remade: IndexOpened,
}

impl IndexDamage {
    pub(super) fn found_at_open(at_open: Option<Failed>) -> Self {
        Self {
            remade: u8::from(at_open.is_some()),
            at_open,
        }
    }
}

pub(super) struct IndexChecked {
    pub(super) checked: Result<(), DriverError>,
    pub(super) ran: Duration,
    pub(super) of_index: IndexOpened,
}

impl Store {
    pub(super) fn check_the_index_soon(&self) {
        let file = self.data_folder.join(INDEX_FILE);
        let of_index = self.index_damage.remade;
        let stopped = IndexChecked {
            checked: Err(DriverError {
                reason: Reason::IndexFailed("the index check stopped".to_owned()),
            }),
            ran: Duration::ZERO,
            of_index,
        };
        self.on_a_thread(
            "index check",
            StoreMessage::IndexChecked(stopped),
            move |work| {
                thread::sleep(INDEX_CHECKED_AFTER);
                let started = Instant::now();
                let checked = check_index(&file);
                let ran = started.elapsed();
                let check = IndexChecked {
                    checked,
                    ran,
                    of_index,
                };
                let _ = work.send(StoreMessage::IndexChecked(check));
            },
        );
    }

    pub(super) fn index_checked(&mut self, check: IndexChecked) {
        let IndexChecked {
            checked,
            ran,
            of_index,
        } = check;
        let failed = checked.err().map(Failed::from);
        let event = LogEvent::IndexChecked {
            ran_ms: u32::try_from(ran.as_millis()).unwrap_or(u32::MAX),
            problem: failed.as_ref().map(|failed| failed.problem.clone()),
        };
        append_log(&self.data_folder, &event);
        let Some(failed) = failed else {
            return;
        };
        keep_its_words(&failed, &self.data_folder);
        if failed.problem != Problem::IndexDamaged {
            // An index the check could not read through is checked again
            // at the next start: the log line above says it failed.
            return;
        }
        self.index_found_damaged(of_index);
    }

    /// The index is a copy of the library, so a damaged one is set aside
    /// and filled again from it. Once a run: one made new that is found
    /// damaged too is only said.
    pub(super) fn index_found_damaged(&mut self, of_index: IndexOpened) {
        if of_index != self.index_damage.remade {
            return;
        }
        if self.index_damage.remade > 0 {
            return self.tell_said(&Problem::IndexDamaged);
        }
        self.index_damage.remade += 1;
        if let Err(error) = self.set_aside_the_index_file() {
            return self.say_failed(error);
        }
        self.tell_said(&Problem::IndexDamaged);
        self.tell_imports();
        self.list_matches();
    }

    fn set_aside_the_index_file(&mut self) -> Result<(), DriverError> {
        let file = self.data_folder.join(INDEX_FILE);
        // Windows moves no file that is open: the store lets go of it first.
        let stand_in = open_index(Path::new(":memory:"))?;
        drop(std::mem::replace(&mut self.index, stand_in));
        let set_aside = set_aside_index(&file);
        // The damaged file again if it could not be moved, for what of it
        // still reads.
        self.index = open_index(&file)?;
        set_aside
    }
}
