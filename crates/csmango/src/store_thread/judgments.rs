//! The judgments, read once and held by the store. A verdict changes them
//! here and keeps one line in the judgment changes. The whole file is
//! written again on a thread of its own once no verdict has come for a
//! moment, and at quit, so that it holds every verdict again: an older
//! build reads the whole file alone.

use std::time::{Duration, Instant};

use csmango_driver_os::open_judgments_driver;
use csmango_engine::{Judgments, KeptRead, Problem, save_kept};
use csmango_feature_review::{JudgeRequest, JudgmentsRead, judge_and_keep, read_judgments};

use super::{Store, StoreEvent, StoreMessage};

/// How long the store waits after the last verdict before it writes the
/// whole file again. A run of verdicts, as "mark all" sends, is written
/// once, and an older build started a little later reads them all.
pub(super) const JUDGMENTS_WRITTEN_AFTER: Duration = Duration::from_secs(2);

#[derive(Default, PartialEq)]
pub(super) struct HeldJudgments {
    /// `None` until read, and after a change that may or may not have
    /// reached the disk, so that the next verdict reads what it holds.
    judgments: Option<Judgments>,
    /// Lines of the judgment changes the whole file does not hold yet.
    lines: usize,
    /// The lines the whole write on its own thread holds, while it runs.
    being_written: Option<usize>,
    /// When the whole file became due. `None` after a whole write that
    /// failed, so that it is not tried again before the next verdict.
    due_since: Option<Instant>,
}

impl HeldJudgments {
    /// How long until the whole file is due, if it is.
    pub(super) fn whole_write_in(&self) -> Option<Duration> {
        let is_due = self.lines > 0 && self.being_written.is_none() && self.judgments.is_some();
        let since = self.due_since.filter(|_| is_due)?.elapsed();
        Some(JUDGMENTS_WRITTEN_AFTER.saturating_sub(since))
    }

    fn hold_read(&mut self, read: &JudgmentsRead) {
        self.judgments = Some(read.judgments.clone());
        self.lines = read.given_again;
        self.due_since = Some(Instant::now());
    }

    /// Judgments another step wrote whole, with no line after them.
    pub(super) fn hold(&mut self, judgments: Judgments) {
        self.judgments = Some(judgments);
        self.lines = 0;
    }

    fn let_go(&mut self) {
        self.judgments = None;
    }

    fn line_kept(&mut self) {
        self.lines += 1;
        self.due_since = Some(Instant::now());
    }

    fn whole_written(&mut self, lines_held: usize) {
        self.lines = self.lines.saturating_sub(lines_held);
    }

    fn whole_not_written(&mut self) {
        self.due_since = None;
    }

    /// The judgments numbered as the next whole write, and a copy of them
    /// to write.
    fn copy_for_a_whole_write(&mut self) -> Option<Judgments> {
        let judgments = self.judgments.as_mut()?;
        judgments.number_the_next_write();
        Some(judgments.clone())
    }

    fn is_being_written(&self) -> bool {
        self.being_written.is_some()
    }
}

impl Store {
    /// The judgments as kept, read again. Says why a file was set aside on
    /// the way, if one was.
    pub(super) fn read_judgments_again(&mut self) -> Result<KeptRead<Judgments>, Problem> {
        let read = read_judgments(
            self.files.judgments.as_ref(),
            self.files.judgment_changes.as_ref(),
        )?;
        for problem in &read.set_aside {
            self.say(problem);
        }
        self.judgments.hold_read(&read);
        Ok(KeptRead {
            value: read.judgments,
            set_aside: None,
        })
    }

    /// The window is told the one verdict, which it gives its own copy, and
    /// the whole judgments only when they were read again.
    pub(super) fn judge(&mut self, request: &JudgeRequest) {
        let read_again = self.judgments.judgments.is_none();
        if read_again && let Err(problem) = self.read_judgments_again() {
            return self.say(&problem);
        }
        let kept = self.give_verdict(request);
        if read_again {
            if let Some(judgments) = self.judgments.judgments.clone() {
                self.tell(StoreEvent::Judgments(judgments));
            }
        } else if kept {
            self.tell(StoreEvent::Judged(Box::new(request.clone())));
        }
        self.back_up();
    }

    /// Whether the verdict was kept. One that was not is said, and the
    /// judgments are read again at the next verdict.
    fn give_verdict(&mut self, request: &JudgeRequest) -> bool {
        let never_numbered = self
            .judgments
            .judgments
            .as_ref()
            .is_some_and(|judgments| judgments.write_number().is_none());
        // Lines after a file no build that keeps lines wrote are set aside
        // when read: the file is numbered first.
        if never_numbered && !self.write_judgments_whole() {
            self.judgments.let_go();
            return false;
        }
        let judgments = self.judgments.judgments.as_mut();
        let judgments = judgments.expect("the judgments are read before a verdict");
        let kept = judge_and_keep(judgments, request, self.files.judgment_changes.as_ref());
        if let Err(problem) = kept {
            self.judgments.let_go();
            self.say(&problem);
            return false;
        }
        self.judgments.line_kept();
        true
    }

    /// Writes the whole file here and now, and empties the lines it then
    /// holds. Says why it did not, and leaves it to a write already under
    /// way on its own thread: two writes of one file would cross.
    pub(super) fn write_judgments_whole(&mut self) -> bool {
        if self.judgments.is_being_written() {
            return false;
        }
        let Some(copy) = self.judgments.copy_for_a_whole_write() else {
            return false;
        };
        let written = save_kept(&copy, self.files.judgments.as_ref());
        let emptied = written.and_then(|()| {
            let changes = self.files.judgment_changes.as_ref();
            changes.write("").map_err(Problem::from)
        });
        match emptied {
            Ok(()) => {
                self.judgments.hold(copy);
                true
            }
            Err(problem) => {
                self.say(&problem);
                false
            }
        }
    }

    /// Writes the whole file on a thread of its own, from a copy: at
    /// 100,000 judgments that is two seconds the store goes on answering
    /// through.
    pub(super) fn write_judgments_whole_beside(&mut self) {
        let Some(copy) = self.judgments.copy_for_a_whole_write() else {
            return;
        };
        self.judgments.being_written = Some(self.judgments.lines);
        let data_folder = self.data_folder.clone();
        let if_it_panics = StoreMessage::JudgmentsWritten(Err(Problem::Unexpected));
        self.on_a_thread("judgments write", if_it_panics, move |work| {
            let written = save_kept(&copy, open_judgments_driver(&data_folder).as_ref());
            let _ = work.send(StoreMessage::JudgmentsWritten(written));
        });
    }

    /// Lines given since the copy was made stay: they follow the write
    /// just made, and the next one takes them in.
    pub(super) fn judgments_written(&mut self, written: Result<(), Problem>) {
        let lines_held = self.judgments.being_written.take().unwrap_or_default();
        if let Err(problem) = written {
            self.judgments.whole_not_written();
            return self.say(&problem);
        }
        self.judgments.whole_written(lines_held);
        if self.judgments.lines == 0 {
            let emptied = self.files.judgment_changes.write("");
            if let Err(error) = emptied {
                self.say(&Problem::from(error));
            }
        }
        self.name_judgments_by_tick();
    }

    /// Whether the whole file holds every verdict, written now if it can
    /// be.
    pub(super) fn judgments_are_whole(&mut self) -> bool {
        if self.judgments.is_being_written() {
            return false;
        }
        self.judgments.lines == 0 || self.write_judgments_whole()
    }

    /// The app is quitting: the whole file is left holding every verdict.
    pub(super) fn write_judgments_before_quitting(&mut self) {
        if self.judgments.lines > 0 {
            self.write_judgments_whole();
        }
    }
}
