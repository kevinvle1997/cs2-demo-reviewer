use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use csmango_driver_os::{open_machine_driver, open_worker_driver};
use csmango_engine::{
    IndexRequest, JobRow, JobState, LogEvent, MatchId, MatchRow, Problem, RULES, Settings,
    SettingsChange, change_settings, demos_without_a_match, give_up_on_demo, index_match,
    may_fare_better, next_job, plan_resources, read_settings, run_rules, stale_in_index,
    stored_match, todays_analysis,
};
use csmango_feature_import::{CatchUpCalls, CaughtUp, JobRun, run_catch_ups};
use csmango_feature_library::list_match;

use super::imports::{PlacesForWorker, failure_of};
use super::{CatchUpShown, RetunedFindings, Store, StoreEvent, StoreMessage, UserData, now};
use crate::build_identity::APP_VERSION;
use crate::log_file::append_log;
use crate::panics::JOB_THREADS;

const REMADE: &str = "The damaged match was made again. Open it now.";

/// While a catch-up goes through the library, the window is told the whole
/// list at most this often: each telling reads every row of the index and
/// the user's marks, and a catch-up of a big library ends a match every
/// few tens of milliseconds.
const LIST_EVERY: Duration = Duration::from_secs(2);

/// And at most a tenth of the store's time goes to telling it, so that a
/// click waits behind a telling one time in ten: at 5,000 matches one
/// telling takes about half a second, and the list is told every 5 s.
const LIST_TIME_SHARE: u32 = 10;

/// Matches handed to one catch-up, shared among its workers. A worker
/// takes about 100 ms to start and open the library, against 120 to
/// 250 ms to catch up one match, so 16 to a worker leaves little of that.
/// Each worker stops after the match it is on when an import or a
/// damaged match waits, so the size does not make them wait longer.
const CATCH_UPS_AT_ONCE: usize = 32;

#[derive(Debug, Default, PartialEq)]
pub(super) struct CatchUp {
    /// The matches handed to the running catch-up that have yet to end.
    running: Vec<MatchId>,
    /// What a match made today is stamped with, as it was when the
    /// running catch-up began.
    began_for: String,
    failed: Vec<MatchId>,
    held: bool,
    shown: CatchUpShown,
    /// The stored demos left without a match, once they were looked for.
    unmatched: Option<Vec<MatchId>>,
    /// Damaged matches to make again from the library's copy of the demo,
    /// before any that only fell behind.
    repairs: Vec<MatchId>,
    /// The matches the last look in the index found behind `queue_for`
    /// that have yet to start. The index is read again only once none is
    /// left or today's has changed.
    queue: Vec<MatchId>,
    queue_for: String,
    /// When the window was last told the whole list during a catch-up, how
    /// long that took, and whether a match has ended since without it
    /// being told.
    listed_at: Option<Instant>,
    list_took: Duration,
    list_owed: bool,
    stop: StopSignal,
}

/// Set to end the running catch-up's workers after the match each is on.
#[derive(Clone, Debug, Default)]
struct StopSignal(Arc<AtomicBool>);

impl StopSignal {
    fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl PartialEq for StopSignal {
    fn eq(&self, other: &Self) -> bool {
        self.is_set() == other.is_set()
    }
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
        let asked = self.repairs.contains(&match_id) || self.running.contains(&match_id);
        if !asked {
            self.repairs.push(match_id);
        }
        !asked
    }

    fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    fn runs_a_repair(&self) -> bool {
        self.running.iter().any(|id| self.repairs.contains(id))
    }

    fn repair_waits(&self) -> bool {
        self.repairs.iter().any(|id| !self.running.contains(id))
    }

    /// The matches found behind, read from the index once for a pass.
    fn queue_behind(&mut self, rows: &[MatchRow], today: &str) {
        self.queue = stale_in_index(rows, today);
        today.clone_into(&mut self.queue_for);
    }

    fn has_queue_for(&self, today: &str) -> bool {
        self.queue_for == today && !self.queue.is_empty()
    }

    /// The next matches to catch up, and how many wait in all. A damaged
    /// match goes alone: it is decoded again, which takes a whole worker.
    fn next_batch(&mut self) -> Option<(Vec<MatchId>, usize)> {
        let failed = &self.failed;
        self.queue.retain(|id| !failed.contains(id));
        let waiting = self.repairs.len() + self.queue.len();
        if let Some(&repair) = self.repairs.first() {
            return Some((vec![repair], waiting));
        }
        let taken = self.queue.len().min(CATCH_UPS_AT_ONCE);
        let batch: Vec<MatchId> = self.queue.drain(..taken).collect();
        (!batch.is_empty()).then_some((batch, waiting))
    }

    fn started(&mut self, batch: &[MatchId], waiting: usize, today: &str) -> StopSignal {
        batch.clone_into(&mut self.running);
        today.clone_into(&mut self.began_for);
        self.shown = CatchUpShown {
            left: waiting,
            stage: None,
        };
        self.stop = StopSignal::default();
        self.stop.clone()
    }

    fn stop_running(&self) {
        self.stop.set();
    }

    fn progressed(&mut self, job: &JobRow) {
        if let JobState::Running { stage } = job.state {
            self.shown.stage = stage;
        }
    }

    /// Returns the match, if it was a stored demo left without one.
    fn finished(&mut self, match_id: MatchId, job: &JobRow) -> Option<MatchId> {
        self.running.retain(|running| *running != match_id);
        self.repairs.retain(|repaired| *repaired != match_id);
        if failure_of(job).is_some() {
            self.failed.push(match_id);
        }
        self.shown = CatchUpShown {
            left: self.shown.left.saturating_sub(1),
            stage: None,
        };
        let unmatched = self.unmatched.as_mut()?;
        let place = unmatched.iter().position(|id| *id == match_id)?;
        Some(unmatched.remove(place))
    }

    /// The matches the ended catch-up handed out and never ended. They
    /// wait at the front of the queue, unless its workers panicked: then
    /// they failed, and are returned.
    fn batch_ended(&mut self, panicked: bool) -> Vec<MatchId> {
        let not_ended = std::mem::take(&mut self.running);
        if panicked {
            self.failed.extend(&not_ended);
            return not_ended;
        }
        let elsewhere = |id: &MatchId| {
            self.repairs.contains(id) || self.unmatched.as_ref().is_some_and(|ids| ids.contains(id))
        };
        let back: Vec<MatchId> = not_ended.into_iter().filter(|id| !elsewhere(id)).collect();
        self.queue.splice(0..0, back);
        Vec::new()
    }

    fn nothing_left(&mut self) {
        self.shown = CatchUpShown::default();
    }

    /// Whether the catch-up that just ended well left its match behind
    /// the same today's it began for. The worker and the app then do not
    /// agree on what today's is, and would go round for good: the match
    /// is left for this run of the app. A limit moved in between is
    /// another today's, and the match waits its turn as any other.
    fn changed_nothing(&mut self, match_id: MatchId, analysis: &str, today: &str) -> bool {
        let changed_nothing = self.began_for == today && analysis != today;
        if changed_nothing {
            self.failed.push(match_id);
        }
        changed_nothing
    }

    fn list_due(&self) -> bool {
        let every = LIST_EVERY.max(self.list_took * LIST_TIME_SHARE);
        self.listed_at.is_none_or(|at| at.elapsed() >= every)
    }

    fn listed(&mut self, took: Duration) {
        self.listed_at = Some(Instant::now());
        self.list_took = took;
        self.list_owed = false;
    }

    fn owe_list(&mut self) {
        self.list_owed = true;
    }

    fn take_owed_list(&mut self) -> bool {
        self.listed_at = None;
        std::mem::take(&mut self.list_owed)
    }

    #[cfg(test)]
    pub(super) fn is_left(&self, match_id: MatchId) -> bool {
        self.failed.contains(&match_id)
    }

    #[cfg(test)]
    pub(super) fn is_stopping(&self) -> bool {
        self.stop.is_set()
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> &[MatchId] {
        &self.queue
    }

    #[cfg(test)]
    pub(super) fn running(&self) -> &[MatchId] {
        &self.running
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
            self.stop_catch_ups_if_waited_on();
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
            return self.tell_owed_list();
        }
        let today = todays_analysis(&self.tuning, self.library.as_ref());
        // The index keeps what each match's flags were made with, so this
        // reads no manifest. It is read once for a pass over the library.
        if !self.catch_up.has_queue_for(&today) {
            match self.index.matches() {
                Ok(rows) => self.catch_up.queue_behind(&rows, &today),
                Err(error) => return self.say_failed(error),
            }
        }
        let Some((batch, waiting)) = self.catch_up.next_batch().or_else(|| self.unmatched_demo())
        else {
            self.catch_up.nothing_left();
            self.tell_owed_list();
            return self.tell(StoreEvent::CatchUp(self.catch_up.shown));
        };
        let stop = self.catch_up.started(&batch, waiting, &today);
        self.tell(StoreEvent::CatchUp(self.catch_up.shown));
        self.job.running = true;
        self.job.started = Instant::now();
        let (places, started) = (self.worker_places(), self.started);
        self.on_a_thread("catch-up", StoreMessage::CatchUpsPanicked, move |work| {
            let work_given = CatchUpWork {
                match_ids: batch,
                stop,
            };
            catch_up_and_report(&work_given, &places, started, work);
        });
    }

    /// A running catch-up ends after the match each worker is on when
    /// something waits for it: an import, a damaged match, the game, or
    /// limits that moved since it began.
    pub(super) fn stop_catch_ups_if_waited_on(&self) {
        if !self.catch_up.is_running() {
            return;
        }
        let held = self.catch_up.held && !self.catch_up.runs_a_repair();
        let today = todays_analysis(&self.tuning, self.library.as_ref());
        let limits_moved = today != self.catch_up.began_for;
        let waited_on = held
            || limits_moved
            || self.activity.pc.game_running
            || self.catch_up.repair_waits()
            || self.an_import_waits();
        if waited_on {
            self.catch_up.stop_running();
        }
    }

    fn an_import_waits(&self) -> bool {
        let conditions = self.run_conditions();
        self.index
            .jobs()
            .is_ok_and(|jobs| next_job(&jobs, &conditions).is_some())
    }

    /// A stored demo with no match, decoded again alone.
    fn unmatched_demo(&mut self) -> Option<(Vec<MatchId>, usize)> {
        let unmatched = self.unmatched_demos();
        let first = *unmatched.first()?;
        Some((vec![first], unmatched.len()))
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

    pub(super) fn catch_up_finished(&mut self, caught_up: CaughtUp) {
        let CaughtUp { match_id, job, ran } = caught_up;
        let repaired = self.catch_up.repairs.contains(&match_id);
        let unmatched = self.catch_up.finished(match_id, &job);
        let ran_ms = u32::try_from(ran.as_millis()).unwrap_or(u32::MAX);
        let problem = failure_of(&job);
        append_log(
            &self.data_folder,
            &LogEvent::CatchUpEnded { ran_ms, problem },
        );
        // The user waits for a match made again, or newly made from a
        // stored demo, so it is listed at once.
        let listed_now = repaired || unmatched.is_some();
        match (&job.state, unmatched) {
            (JobState::Failed { problem }, Some(match_id)) => {
                self.demo_stays_unmatched(match_id, problem);
            }
            (JobState::Failed { problem }, None) => self.say(problem),
            (JobState::Done { match_id, .. }, _) => self.index_caught_up(*match_id, listed_now),
            (JobState::Queued | JobState::Running { .. } | JobState::Waiting { .. }, _) => {}
        }
        if repaired && failure_of(&job).is_none() {
            self.tell(StoreEvent::Said(REMADE.to_owned()));
        }
    }

    /// The catch-up's workers have all ended.
    pub(super) fn catch_ups_ended(&mut self, panicked: bool) {
        self.worker_ended();
        let failed = self.catch_up.batch_ended(panicked);
        for _ in &failed {
            let ran_ms = u32::try_from(self.job.started.elapsed().as_millis()).unwrap_or(u32::MAX);
            let problem = Some(Problem::Unexpected);
            append_log(
                &self.data_folder,
                &LogEvent::CatchUpEnded { ran_ms, problem },
            );
        }
        if !failed.is_empty() {
            self.say(&Problem::Unexpected);
        }
        self.start_a_job_if_none_runs();
    }

    /// The match's row is written at once. The window is told the whole
    /// list only every `LIST_EVERY` or longer, and once more when the
    /// catch-up ends.
    fn index_caught_up(&mut self, match_id: MatchId, listed_now: bool) {
        let request = IndexRequest {
            match_id,
            now: now(),
        };
        let row = match index_match(request, self.index_drivers()) {
            Ok(row) => row,
            Err(failed) => return self.say_failed(failed),
        };
        let today = todays_analysis(&self.tuning, self.library.as_ref());
        if self
            .catch_up
            .changed_nothing(match_id, &row.analysis, &today)
        {
            // Nothing is said: the match opens with today's flags all the
            // same, and the log has that its catch-up went nowhere.
            append_log(&self.data_folder, &LogEvent::CatchUpChangedNothing);
        }
        if !listed_now && !self.catch_up.list_due() {
            return self.catch_up.owe_list();
        }
        let telling = Instant::now();
        self.tell_the_index();
        self.catch_up.listed(telling.elapsed());
    }

    fn tell_owed_list(&mut self) {
        if self.catch_up.take_owed_list() {
            self.tell_the_index();
        }
    }

    fn tell_the_index(&mut self) {
        match self.index.matches() {
            Ok(rows) => self.tell_matches(rows),
            Err(error) => self.say_failed(error),
        }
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

/// The matches handed to one catch-up, and what tells its workers to stop.
struct CatchUpWork {
    match_ids: Vec<MatchId>,
    stop: StopSignal,
}

/// The matches are shared among as many workers as the PC's plan has room
/// for, each a thread here that follows its worker.
fn catch_up_and_report(
    given: &CatchUpWork,
    places: &PlacesForWorker,
    started: Instant,
    work: &Sender<StoreMessage>,
) {
    let workers = catch_up_workers(&places.library).clamp(1, given.match_ids.len().max(1));
    let per_worker = given.match_ids.len().div_ceil(workers).max(1);
    let mut shares = given.match_ids.chunks(per_worker);
    let first = shares.next().unwrap_or_default();
    thread::scope(|scope| {
        for (place, share) in shares.enumerate() {
            let work = work.clone();
            let name = format!("{JOB_THREADS}catch-up {}", place + 2);
            thread::Builder::new()
                .name(name)
                .spawn_scoped(scope, move || {
                    catch_up_in_one_worker(share, &given.stop, places, started, &work);
                })
                .expect("the PC can start one more thread");
        }
        catch_up_in_one_worker(first, &given.stop, places, started, work);
    });
    let _ = work.send(StoreMessage::CatchUpsEnded);
}

/// The plan's catch-up workers, or one where the PC cannot be read.
fn catch_up_workers(library: &Path) -> usize {
    let facts = open_machine_driver().and_then(|machine| machine.facts(library));
    facts.map_or(1, |facts| {
        usize::from(plan_resources(&facts).catch_up_workers)
    })
}

fn catch_up_in_one_worker(
    match_ids: &[MatchId],
    stop: &StopSignal,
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
    let mut calls = CatchUpCalls {
        progressed: &mut |job| {
            let _ = work.send(StoreMessage::CatchUpProgressed(job.clone()));
        },
        ended: &mut |caught_up| {
            let _ = work.send(StoreMessage::CatchUpFinished(Box::new(caught_up)));
        },
        stop: &|| stop.is_set(),
    };
    // The store knows which matches it handed out and have not ended.
    let _not_ended = run_catch_ups(match_ids, &run, &mut calls);
}
