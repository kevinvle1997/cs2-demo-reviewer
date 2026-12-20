use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use csmango_engine::{
    DemoDriver, ImportDrivers, ImportOutcome, ImportStage, Imported, LibraryDriver, MatchId,
    Problem, RoundRequest, StoreDrivers, TableDriver, Tuning, import_demo, stored_match,
    stored_round, unpacked_demo,
};

use crate::Console;
use crate::import_report;
use crate::parse::{Rejection, read_demo};
use crate::report;

/// The drivers an import needs, opened once for every demo on the command line.
pub(crate) struct Opened {
    pub(crate) demo: Box<dyn DemoDriver>,
    pub(crate) library: Box<dyn LibraryDriver>,
    pub(crate) tables: Box<dyn TableDriver>,
    /// The thresholds the rules run with.
    pub(crate) tuning: Tuning,
}

impl Opened {
    pub(crate) fn store(&self) -> StoreDrivers<'_> {
        StoreDrivers {
            library: self.library.as_ref(),
            tables: self.tables.as_ref(),
        }
    }
}

pub(crate) struct ImportSummary {
    pub(crate) imported: Imported,
    pub(crate) demo_bytes: u64,
    pub(crate) read_ms: u32,
    /// `None` when the library already held the match.
    pub(crate) read_back: Option<ReadBack>,
}

/// How long the stored match takes to read, as the app will read it.
#[derive(Clone, Copy)]
pub(crate) struct ReadBack {
    pub(crate) first_round: Duration,
    pub(crate) whole_match: Duration,
}

/// Whether the demo is in the library now. The summary or the failure is
/// already written.
pub(crate) fn import_one(
    path: &Path,
    opened: &Opened,
    console: &mut Console<'_>,
) -> io::Result<bool> {
    match import(path, opened, &|_| {}) {
        Ok(summary) => {
            import_report::write_import(console, path, &summary)?;
            Ok(true)
        }
        Err(rejection) => {
            report::write_rejection(console, path, &rejection)?;
            Ok(false)
        }
    }
}

/// `stage` is told each stage of the import as it starts.
pub(crate) fn import(
    path: &Path,
    opened: &Opened,
    stage: &dyn Fn(ImportStage),
) -> Result<ImportSummary, Rejection> {
    let (demo, read_ms) = read_unpacked(path, opened.library.as_ref())?;
    let demo_bytes = demo.len() as u64;
    let started = Instant::now();
    let drivers = ImportDrivers {
        demo: opened.demo.as_ref(),
        store: opened.store(),
        now: &|| started.elapsed(),
        stage,
        tuning: &opened.tuning,
    };
    let mut diagnostics = Vec::new();
    let rejected = |problem, diagnostics| Rejection {
        problem,
        demo_bytes,
        diagnostics,
    };
    let imported = match import_demo(&demo, &drivers, &mut diagnostics) {
        Ok(imported) => imported,
        Err(problem) => return Err(rejected(problem, diagnostics)),
    };
    let read_back = match imported.outcome {
        ImportOutcome::AlreadyCurrent => None,
        ImportOutcome::Stored(_) => Some(
            read_back(imported.match_id, opened, &mut diagnostics)
                .map_err(|problem| rejected(problem, diagnostics))?,
        ),
    };
    Ok(ImportSummary {
        imported,
        demo_bytes,
        read_ms,
        read_back,
    })
}

/// The file read and, if it came packed, unpacked: the demo itself.
/// Reading time covers both.
fn read_unpacked(path: &Path, library: &dyn LibraryDriver) -> Result<(Vec<u8>, u32), Rejection> {
    let started = Instant::now();
    let (file, _) = read_demo(path)?;
    let file_bytes = file.len() as u64;
    let mut diagnostics = Vec::new();
    match unpacked_demo(file, library, &mut diagnostics) {
        Ok(demo) => Ok((demo, import_report::millis(started.elapsed()))),
        Err(problem) => Err(Rejection {
            problem,
            demo_bytes: file_bytes,
            diagnostics,
        }),
    }
}

fn read_back(
    match_id: MatchId,
    opened: &Opened,
    diagnostics: &mut Vec<String>,
) -> Result<ReadBack, Problem> {
    let first_round = RoundRequest { match_id, round: 1 };
    let started = Instant::now();
    stored_round(first_round, opened.store(), diagnostics)?;
    let first_round = started.elapsed();
    let started = Instant::now();
    stored_match(match_id, opened.store(), diagnostics)?;
    Ok(ReadBack {
        first_round,
        whole_match: started.elapsed(),
    })
}
