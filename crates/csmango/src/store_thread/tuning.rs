use std::sync::mpsc::Sender;
use std::time::Instant;

use csmango_driver_os::open_worker_driver;
use csmango_engine::{
    IndexRequest, JobRow, JobState, LogEvent, MatchId, Problem, RULES, Settings, SettingsChange,
    catch_up_job, change_settings, demos_without_a_match, give_up_on_demo, may_fare_better,
    read_settings, run_rules, stale_in_index, stored_match, todays_analysis,
};
use csmango_feature_import::{JobRun, run_catch_up};
use csmango_feature_library::list_match;

use super::imports::{PlacesForWorker, failed_unexpectedly, failure_of};
use super::{CatchUpShown, RetunedFindings, Store, StoreEvent, StoreMessage, UserData, now};
use crate::build_identity::APP_VERSION;
use crate::log_file::append_log;

const REMADE: &str = "The damaged match was made again. Open it now.";

#[derive(Debug, Default, PartialEq)]
pub(super) struct CatchUp {
    running: Option<MatchId>,
    /// What a match made today is stamped with, as it was when the
    /// running catch-up began.
    began_for: String,
    /// The match whose catch-up just ended well, and what it began for.
    done: Option<(MatchId, String)>,
    failed: Vec<MatchId>,
    held: bool,
    shown: CatchUpShown,
    /// The stored demos left without a match, once they were looked for.
    unmatched: Option<Vec<MatchId>>,
    /// Damaged matches to make again from the library's copy of the demo,
    /// before any that only fell behind.
    repairs: Vec<MatchId>,
}

impl CatchUp {
    fn hold(&mut self) {
        self.held = true;
    }

    fn release(&mut self) {
        self.held = false;
    }

    /// Whether the match was newly asked for: one asked for already, or
    /// being made again now, is not asked for twice.
    fn repair(&mut self, match_id: MatchId) -> bool {
        let asked = self.repairs.contains(&match_id) || self.running == Some(match_id);
        if !asked {
            self.repairs.push(match_id);
        }
        !asked
    }

    fn started(&mut self, match_id: MatchId, waiting: &[MatchId], today: &str) {
        self.running = Some(match_id);
        today.clone_into(&mut self.began_for);
        self.shown = CatchUpShown {
            left: waiting.len(),
            stage: None,
        };
    }

    fn progressed(&mut self, job: &JobRow) {
        if let JobState::Running { stage } = job.state {
            self.shown.stage = stage;
        }
    }

    /// Returns the match, if it was a stored demo left without one.
    fn finished(&mut self, job: &JobRow) -> Option<MatchId> {
        let ended = self.running.take();
        self.repairs.retain(|repaired| Some(*repaired) != ended);
        self.failed.extend(failure_of(job).and(ended));
        let ended_well = ended.filter(|_| failure_of(job).is_none());
        self.done = ended_well.map(|done| (done, std::mem::take(&mut self.began_for)));
        self.shown = CatchUpShown {
            left: self.shown.left.saturating_sub(1),
            stage: None,
        };
        let unmatched = self.unmatched.as_mut()?;
        let place = unmatched.iter().position(|id| Some(*id) == ended)?;
        Some(unmatched.remove(place))
    }

    fn nothing_left(&mut self) {
        self.shown = CatchUpShown::default();
    }

    /// Whether the catch-up that just ended well left its match behind
    /// the same today's it began for. The worker and the app then do not
    /// agree on what today's is, and would go round for good: the match
    /// is left for this run of the app. A limit moved in between is
    /// another today's, and the match waits its turn as any other.
    fn changed_nothing(&mut self, stale: &[MatchId], today: &str) -> bool {
        let Some((done, began_for)) = self.done.take() else {
            return false;
        };
        let changed_nothing = began_for == today && stale.contains(&done);
        if changed_nothing {
            self.failed.push(done);
        }
        changed_nothing
    }

    #[cfg(test)]
    pub(super) fn is_left(&self, match_id: MatchId) -> bool {
        self.failed.contains(&match_id)
    }
}

impl Store {
    pub(super) fn settings_changed(&mut self, settings: Settings) {
        self.tuning.clone_from(&settings.thresholds);
        let me_changed = self.me != settings.my_steam_id;
        self.me = settings.my_steam_id;
        let playing = settings.pc.import_while_playing;
        let now_runs = playing && !self.activity.import_while_playing;
        self.activity.import_while_playing = playing;
        self.tell_premier(&settings);
        self.faceit_tick(&settings);
        self.tell(StoreEvent::Settings(Box::new(settings)));
        if me_changed {
            self.tell_marks();
        }
        if now_runs {
            // A demo that waited for CS2 to close may start now.
            self.start_a_job_if_none_runs();
            self.tell_activity();
        }
    }

    /// The settings, or None when they do not read. The user is told once,
    /// and again only after they have read in between.
    pub(super) fn settings_or_say(&mut self) -> Option<Settings> {
        let read = read_settings(self.files.settings.as_ref());
        let newly_unread = read.is_err() && !self.settings_unread_said;
        self.settings_unread_said = read.is_err();
        if newly_unread {
            self.say(&Problem::SettingsNotRead);
            self.tell(StoreEvent::UserData(UserData::SettingsNotRead));
        }
        read.ok()
    }

    /// The user chose the defaults over a file that does not read. It is
    /// kept beside, whole, in case they want what it held.
    pub(super) fn start_settings_over(&mut self) {
        if let Err(error) = self.files.settings.set_aside() {
            return self.say_failed(error);
        }
        if let Some(settings) = self.settings_or_say() {
            self.settings_changed(settings);
        }
        self.watch_tick();
    }

    pub(super) fn change_settings(&mut self, change: SettingsChange) {
        let retunes = change.retunes();
        let relists_faceit = matches!(change, SettingsChange::Faceit(_));
        let finds_me = change == SettingsChange::FindMe(true);
        match change_settings(self.files.settings.as_ref(), change) {
            Ok(settings) => self.settings_changed(settings),
            Err(problem) => {
                self.say(&problem);
                return self.tell_kept_settings();
            }
        }
        if retunes {
            self.catch_up.hold();
            self.retune_open_match();
        }
        if relists_faceit {
            self.tell_faceit_with_the_index();
        }
        if finds_me {
            self.guess_me_now();
        }
    }

    /// The window showed the change before it asked for it. Told what is
    /// kept instead, it shows that again.
    fn tell_kept_settings(&self) {
        match read_settings(self.files.settings.as_ref()) {
            Ok(kept) => self.tell(StoreEvent::Settings(Box::new(kept))),
            Err(_) => self.tell(StoreEvent::UserData(UserData::SettingsNotRead)),
        }
    }

    fn retune_open_match(&mut self) {
        let Some(match_id) = self.open.match_id else {
            return;
        };
        if self.open.facts.is_none() {
            match stored_match(match_id, self.store()) {
                Ok(facts) => self.open.facts = Some(facts),
                Err(failed) => return self.say_failed(failed),
            }
        }
        let facts = self.open.facts.as_ref().expect("the facts were just read");
        let run = run_rules(RULES, facts, &self.tuning);
        self.tell(StoreEvent::RetunedFindings(Box::new(RetunedFindings {
            match_id,
            findings: run.findings,
            metrics: run.metrics,
        })));
    }

    pub(super) fn catch_up_now(&mut self) {
        self.catch_up.release();
        self.start_a_job_if_none_runs();
    }

    /// A damaged match is made again from the library's own copy of its
    /// demo, as a match that fell behind is: the user needs no file.
    pub(super) fn repair_match(&mut self, match_id: MatchId) {
        if self.catch_up.repair(match_id) {
            self.say(&Problem::StoredMatchBeingRemade);
        }
        self.start_a_job_if_none_runs();
    }

    pub(super) fn start_a_catch_up(&mut self) {
        // A catch-up is the app's own work: it waits while CS2 runs, and
        // while limits move in Settings unless a damaged match waits.
        let held = self.catch_up.held && self.catch_up.repairs.is_empty();
        if held || self.activity.pc.game_running {
            return;
        }
        // The index keeps what each match's flags were made with, so this
        // reads no manifest: it runs after every import and every tick.
        let rows = match self.index.matches() {
            Ok(rows) => rows,
            Err(error) => return self.say_failed(error),
        };
        let today = todays_analysis(&self.tuning, self.library.as_ref());
        let stale = stale_in_index(&rows, &today);
        if self.catch_up.changed_nothing(&stale, &today) {
            // Nothing is said: the match opens with today's flags all the
            // same, and the log has that its catch-up went nowhere.
            append_log(&self.data_folder, &LogEvent::CatchUpChangedNothing);
        }
        let failed = &self.catch_up.failed;
        let mut waiting: Vec<MatchId> = self.catch_up.repairs.clone();
        waiting.extend(stale.into_iter().filter(|id| !failed.contains(id)));
        if waiting.is_empty() {
            waiting = self.unmatched_demos();
        }
        let Some(&match_id) = waiting.first() else {
            self.catch_up.nothing_left();
            return self.tell(StoreEvent::CatchUp(self.catch_up.shown));
        };
        self.catch_up.started(match_id, &waiting, &today);
        self.tell(StoreEvent::CatchUp(self.catch_up.shown));
        self.job.running = true;
        self.job.started = Instant::now();
        let (places, started) = (self.worker_places(), self.started);
        let failed = StoreMessage::CatchUpFinished(failed_unexpectedly(catch_up_job(match_id)));
        self.on_a_thread("catch-up", failed, move |work| {
            catch_up_and_report(match_id, &places, started, work);
        });
    }

    /// A demo whose bundle was lost, or never committed, is decoded again
    /// like a match that fell behind. They are looked for once, the first
    /// time nothing else waits: the look lists every folder of the library.
    fn unmatched_demos(&mut self) -> Vec<MatchId> {
        if self.catch_up.unmatched.is_none() {
            let found = demos_without_a_match(APP_VERSION, self.index_drivers());
            let found = found.unwrap_or_else(|failed| {
                self.say_failed(failed);
                Vec::new()
            });
            self.catch_up.unmatched = Some(found);
        }
        self.catch_up.unmatched.clone().unwrap_or_default()
    }

    /// Nothing is said: the user asked for nothing, and the log has the
    /// problem.
    fn demo_stays_unmatched(&self, match_id: MatchId, problem: &Problem) {
        if may_fare_better(problem) {
            return;
        }
        if let Err(problem) = give_up_on_demo(match_id, APP_VERSION, self.index.as_ref()) {
            self.say(&problem);
        }
    }

    pub(super) fn catch_up_progressed(&mut self, job: &JobRow) {
        self.catch_up.progressed(job);
        self.tell(StoreEvent::CatchUp(self.catch_up.shown));
    }

    pub(super) fn catch_up_finished(&mut self, job: &JobRow) {
        self.worker_ended();
        let running = self.catch_up.running;
        let repaired = running.filter(|id| self.catch_up.repairs.contains(id));
        let unmatched = self.catch_up.finished(job);
        let ran_ms = u32::try_from(self.job.started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let problem = failure_of(job);
        append_log(
            &self.data_folder,
            &LogEvent::CatchUpEnded { ran_ms, problem },
        );
        match (&job.state, unmatched) {
            (JobState::Failed { problem }, Some(match_id)) => {
                self.demo_stays_unmatched(match_id, problem);
            }
            (JobState::Failed { problem }, None) => self.say(problem),
            (JobState::Done { match_id, .. }, _) => self.tell_listed(*match_id),
            (JobState::Queued | JobState::Running { .. } | JobState::Waiting { .. }, _) => {}
        }
        if repaired.is_some() && failure_of(job).is_none() {
            self.tell(StoreEvent::Said(REMADE.to_owned()));
        }
        self.start_a_job_if_none_runs();
    }

    pub(super) fn tell_listed(&mut self, match_id: MatchId) {
        let request = IndexRequest {
            match_id,
            now: now(),
        };
        match list_match(request, self.index_drivers()) {
            Ok(rows) => self.tell_matches(rows),
            Err(problem) => self.say(&problem),
        }
    }
}

fn catch_up_and_report(
    match_id: MatchId,
    places: &PlacesForWorker,
    started: Instant,
    work: &Sender<StoreMessage>,
) {
    let worker = open_worker_driver(&places.program, Some(&places.kept));
    let run = JobRun {
        worker: worker.as_ref(),
        places: places.places(),
        now: &|| started.elapsed(),
    };
    let finished = run_catch_up(match_id, &run, &mut |job| {
        let _ = work.send(StoreMessage::CatchUpProgressed(job.clone()));
    });
    let _ = work.send(StoreMessage::CatchUpFinished(finished));
}
