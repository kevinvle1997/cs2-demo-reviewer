// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::store::MemoryIndex;
use common::{FREE, PLAYING, job};
use csmango_engine::{
    DriverError, FileSeen, FolderDriver, ImportStage, IndexDriver, JobId, JobOrigin, JobRow,
    JobState, MatchId, Problem, Reason, RunningWorker, WorkerDriver, WorkerEvent, WorkerLine,
    WorkerPlaces, worker_line_text,
};
use csmango_feature_import::{
    ClearFailedImportsController, ImportDemosController, JobRun, StartedJob, TryAgainController,
    WatchController, WatchScan, jobs_at_start, record_job, run_import_job, start_next_job,
};

struct ScriptedWorker {
    lines: Vec<WorkerLine>,
    started_with: RefCell<Vec<OsString>>,
}

struct ScriptedRun(VecDeque<WorkerEvent>);

impl WorkerDriver for ScriptedWorker {
    fn start(&self, arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError> {
        *self.started_with.borrow_mut() = arguments.to_vec();
        let said = self
            .lines
            .iter()
            .map(worker_line_text)
            .map(WorkerEvent::Line);
        Ok(Box::new(ScriptedRun(said.collect())))
    }
}

impl RunningWorker for ScriptedRun {
    fn next_event(&mut self, _wait: Duration) -> WorkerEvent {
        self.0.pop_front().unwrap_or(WorkerEvent::Exited)
    }

    fn kill(&mut self) {
        self.0.clear();
    }
}

struct NoWorker;

impl WorkerDriver for NoWorker {
    fn start(&self, _arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError> {
        Err(DriverError {
            reason: Reason::WorkerNotStarted("no such program".to_owned()),
        })
    }
}

#[test]
fn demos_handed_over_become_queued_jobs_in_the_index() {
    let index = MemoryIndex::default();
    index.put_job(&job(3, JobState::Queued)).expect("written");
    let controller = ImportDemosController { index: &index };
    let demos = vec![PathBuf::from("a.dem"), PathBuf::from("b.dem")];
    let reply = controller.import(demos).expect("the index takes jobs");
    let ids: Vec<u64> = reply.value.iter().map(|job| job.id.0).collect();
    assert_eq!(ids, [4, 5], "numbered on from job 3");
    assert!(
        reply.value.iter().all(|job| job.state == JobState::Queued),
        "a new job waits its turn"
    );
    assert_eq!(
        index.jobs().map(|jobs| jobs.len()),
        Ok(3),
        "both new jobs are kept in the index beside the old one"
    );
}

#[test]
fn at_start_a_job_left_running_is_queued_again_in_the_index_too() {
    let index = MemoryIndex::default();
    let left_running = JobState::Running {
        stage: Some(ImportStage::Store),
    };
    index.put_job(&job(1, left_running)).expect("written");
    let jobs = jobs_at_start(&index).expect("the index is read");
    assert_eq!(jobs, [job(1, JobState::Queued)], "the job waits again");
    assert_eq!(index.jobs(), Ok(jobs), "and the index says the same");
}

#[test]
fn the_oldest_queued_job_starts_and_then_nothing_waits() {
    let index = MemoryIndex::default();
    index.put_job(&job(1, JobState::Queued)).expect("written");
    let started = start_next_job(&index, &FREE).expect("the index is read");
    let running = job(1, JobState::Running { stage: None });
    assert_eq!(
        started,
        Some(StartedJob {
            job: running.clone(),
            tries: 0
        }),
        "job 1 starts, never having failed"
    );
    assert_eq!(index.jobs(), Ok(vec![running]), "the index says it runs");
    assert_eq!(
        start_next_job(&index, &FREE),
        Ok(None),
        "nothing else waits"
    );
}

fn found(path: &str, size: u64) -> FileSeen {
    FileSeen {
        path: PathBuf::from(path),
        size,
        changed_ms: 7,
    }
}

struct Folders(Vec<(PathBuf, Vec<FileSeen>)>);

impl FolderDriver for Folders {
    fn files_in(&self, folder: &Path) -> Result<Vec<FileSeen>, DriverError> {
        let listed = self.0.iter().find(|(held, _)| held == folder);
        listed.map(|(_, files)| files.clone()).ok_or(DriverError {
            reason: Reason::LibraryReadFailed("no such folder".to_owned()),
        })
    }

    fn game_replays(&self) -> Option<PathBuf> {
        None
    }

    fn put_file(&self, _file: &Path, _contents: &[u8]) -> Result<(), DriverError> {
        Err(DriverError {
            reason: Reason::LibraryWriteFailed("a watch writes nothing".to_owned()),
        })
    }

    fn remove_file(&self, _file: &Path) -> Result<(), DriverError> {
        Ok(())
    }
}

fn looked_in(folders: &Folders, index: &MemoryIndex, before: &[FileSeen]) -> WatchScan {
    let controller = WatchController { folders, index };
    let watched = [PathBuf::from("replays"), PathBuf::from("unplugged")];
    controller
        .look(&watched, before)
        .expect("the index is read")
        .value
}

#[test]
fn a_demo_in_a_watched_folder_is_queued_once_it_has_settled_and_never_twice() {
    let index = MemoryIndex::default();
    let replays = PathBuf::from("replays");
    let growing = Folders(vec![(replays.clone(), vec![found("replays/a.dem", 10)])]);
    let grown = Folders(vec![(
        replays.clone(),
        vec![found("replays/a.dem", 20), found("replays/notes.txt", 1)],
    )]);
    let look = |folders: &Folders, before: &[FileSeen]| looked_in(folders, &index, before);
    let first = look(&growing, &[]);
    assert!(first.queued.is_empty(), "nothing is taken on a first look");
    let second = look(&grown, &first.listed);
    assert!(
        second.queued.is_empty(),
        "a demo still growing is left alone"
    );
    let third = look(&grown, &second.listed);
    let demos: Vec<(&PathBuf, JobOrigin)> = third
        .queued
        .iter()
        .map(|job| (&job.demo, job.origin))
        .collect();
    assert_eq!(
        demos,
        [(&PathBuf::from("replays/a.dem"), JobOrigin::Found)],
        "the settled demo is queued as found, and the text file is passed over"
    );
    let fourth = look(&grown, &third.listed);
    assert!(
        fourth.queued.is_empty(),
        "a file taken once is never taken again"
    );
    assert_eq!(index.jobs().map(|jobs| jobs.len()), Ok(1), "one job in all");
}

#[test]
fn a_watched_folder_that_cannot_be_listed_is_named_and_the_others_are_still_looked_in() {
    let index = MemoryIndex::default();
    let folders = Folders(vec![(
        PathBuf::from("replays"),
        vec![found("replays/a.dem", 10)],
    )]);
    let controller = WatchController {
        folders: &folders,
        index: &index,
    };
    let watched = [PathBuf::from("replays"), PathBuf::from("unplugged")];
    let look = controller.look(&watched, &[]).expect("the index is read");
    assert_eq!(
        look.value.listed.len(),
        1,
        "the folder that lists is still looked in"
    );
    assert_eq!(
        look.value.unlisted,
        [PathBuf::from("unplugged")],
        "the folder that does not list is named"
    );
    assert_eq!(
        look.sentences,
        ["Can't look in unplugged for demos. Is its drive connected?"],
        "and the user is told in a sentence, not left to wonder"
    );
}

#[test]
fn archives_in_a_watched_folder_are_not_taken_but_are_counted_aloud() {
    let index = MemoryIndex::default();
    let folders = Folders(vec![(
        PathBuf::from("replays"),
        vec![found("replays/hltv.zip", 10), found("replays/ESEA.RAR", 10)],
    )]);
    let controller = WatchController {
        folders: &folders,
        index: &index,
    };
    let watched = [PathBuf::from("replays")];
    let first = controller.look(&watched, &[]).expect("the index is read");
    let second = controller
        .look(&watched, &first.value.listed)
        .expect("the index is read");
    assert!(second.value.queued.is_empty(), "an archive is not imported");
    assert_eq!(
        second.sentences,
        [
            "Archives in watched folders aren't opened (2 now). Unpack the .dem from one to import it."
        ],
        "but the user is told they are there"
    );
}

#[test]
fn a_found_job_waits_while_cs2_runs_and_one_the_user_dropped_does_not() {
    let index = MemoryIndex::default();
    let found_one = JobRow {
        origin: JobOrigin::Found,
        ..job(1, JobState::Queued)
    };
    index.put_job(&found_one).expect("written");
    index.put_job(&job(2, JobState::Queued)).expect("written");
    let started = start_next_job(&index, &PLAYING).expect("the index is read");
    assert_eq!(
        started.map(|started| started.job.id),
        Some(JobId(2)),
        "the dropped demo runs at once, though job 1 is older"
    );
    assert_eq!(
        start_next_job(&index, &PLAYING).expect("the index is read"),
        None,
        "the found one waits for CS2 to close"
    );
    let started = start_next_job(&index, &FREE).expect("the index is read");
    assert_eq!(
        started.map(|started| started.job.id),
        Some(JobId(1)),
        "and then it runs"
    );
}

#[test]
fn a_job_runs_in_the_worker_and_ends_as_the_worker_says() {
    let worker = ScriptedWorker {
        lines: vec![
            WorkerLine::Stage {
                stage: ImportStage::Store,
            },
            WorkerLine::Stage {
                stage: ImportStage::Decode,
            },
            WorkerLine::Imported {
                match_id: MatchId([5; 32]),
                already_there: false,
            },
        ],
        started_with: RefCell::default(),
    };
    let run = JobRun {
        worker: &worker,
        places: WorkerPlaces {
            library: "the-library".as_ref(),
            settings: "settings.json".as_ref(),
            app_build: "this build",
        },
        now: &|| Duration::ZERO,
    };
    let mut stages = Vec::new();
    let finished = run_import_job(job(1, JobState::Queued), &run, &mut |job| {
        stages.push(job.state.clone());
    });
    let done = JobState::Done {
        match_id: MatchId([5; 32]),
        already_there: false,
    };
    assert_eq!(finished, job(1, done), "the job ends done");
    assert_eq!(stages.len(), 2, "each stage was passed on once");
    assert_eq!(
        worker.started_with.borrow().last(),
        Some(&OsString::from("demo-1.dem")),
        "the worker was started for the job's demo"
    );
}

#[test]
fn a_failed_job_stays_in_the_index_until_cleared_and_a_done_one_leaves_it() {
    let index = MemoryIndex::default();
    let failed = job(
        1,
        JobState::Failed {
            problem: Problem::NotADemo,
        },
    );
    let done = job(
        2,
        JobState::Done {
            match_id: MatchId([5; 32]),
            already_there: false,
        },
    );
    index.put_job(&job(2, JobState::Queued)).expect("written");
    index.put_job(&job(3, JobState::Queued)).expect("written");
    record_job(&failed, &index).expect("written");
    record_job(&done, &index).expect("written");
    assert_eq!(
        index.jobs(),
        Ok(vec![failed, job(3, JobState::Queued)]),
        "the failed job is kept to be read, and the done one is gone"
    );
    let controller = ClearFailedImportsController { index: &index };
    let left = controller.clear().expect("the index is written").value;
    assert_eq!(left, [job(3, JobState::Queued)], "the waiting job is left");
    assert_eq!(index.jobs(), Ok(left), "and the index says the same");
}

#[test]
fn a_demo_that_imports_at_last_clears_its_earlier_failed_try() {
    let index = MemoryIndex::default();
    let same_file = |id, state| JobRow {
        demo: PathBuf::from("replays/download.dem"),
        ..job(id, state)
    };
    let cut_off = same_file(
        1,
        JobState::Failed {
            problem: Problem::DemoTruncated { bytes_read: 30 },
        },
    );
    index.put_job(&cut_off).expect("written");
    index
        .put_job(&same_file(2, JobState::Queued))
        .expect("written");
    let other = job(
        3,
        JobState::Failed {
            problem: Problem::NotADemo,
        },
    );
    index.put_job(&other).expect("written");
    let done = JobState::Done {
        match_id: MatchId([5; 32]),
        already_there: false,
    };
    record_job(&same_file(2, done), &index).expect("written");
    assert_eq!(
        index.jobs(),
        Ok(vec![other]),
        "the cut-off try at the same file is answered, and another file's is not"
    );
}

#[test]
fn a_worker_that_cannot_start_fails_the_job() {
    let run = JobRun {
        worker: &NoWorker,
        places: WorkerPlaces {
            library: "the-library".as_ref(),
            settings: "settings.json".as_ref(),
            app_build: "this build",
        },
        now: &|| Duration::ZERO,
    };
    let finished = run_import_job(job(1, JobState::Queued), &run, &mut |_| {});
    let failed = JobState::Failed {
        problem: Problem::WorkerNotStarted,
    };
    assert_eq!(finished, job(1, failed), "the job says why");
}

#[test]
fn an_import_tried_again_is_queued_and_one_that_did_not_fail_is_left_alone() {
    let index = MemoryIndex::default();
    let failed = job(
        1,
        JobState::Failed {
            problem: Problem::WorkerStopped,
        },
    );
    index.put_job(&failed).expect("written");
    index
        .put_job(&job(2, JobState::Running { stage: None }))
        .expect("written");
    let controller = TryAgainController { index: &index };
    let jobs = controller
        .try_again(JobId(1))
        .expect("the index is read")
        .value;
    let jobs = controller
        .try_again(JobId(2))
        .map(|reply| (jobs, reply.value));
    assert_eq!(
        jobs,
        Ok((
            vec![
                job(1, JobState::Queued),
                job(2, JobState::Running { stage: None })
            ],
            vec![
                job(1, JobState::Queued),
                job(2, JobState::Running { stage: None })
            ],
        )),
        "the failed job waits its turn again, and the running one runs on"
    );
}
