use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use csmango_engine::{
    DemoDriver, DemoRecord, Failed, ImportDrivers, ImportFilter, ImportOutcome, ImportStage,
    Imported, LibraryDriver, MatchId, RoundRequest, StoreDrivers, TableDriver, Tuning, import_demo,
    stored_match, stored_round, unpacked_demo,
};

use crate::Console;
use crate::import_report;
use crate::parse::{Rejection, read_demo};
use crate::report;

pub(crate) struct Opened {
    pub(crate) demo: Box<dyn DemoDriver>,
    pub(crate) library: Box<dyn LibraryDriver>,
    pub(crate) tables: Box<dyn TableDriver>,
    pub(crate) tuning: Tuning,
    pub(crate) filter: ImportFilter,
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
    pub(crate) read_back: Option<ReadBack>,
}

#[derive(Clone, Copy)]
pub(crate) struct ReadBack {
    pub(crate) first_round: Duration,
    pub(crate) whole_match: Duration,
}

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

pub(crate) fn import(
    path: &Path,
    opened: &Opened,
    stage: &dyn Fn(ImportStage),
) -> Result<ImportSummary, Rejection> {
    let (demo, read_ms) = read_unpacked(path, opened.library.as_ref())?;
    let demo_bytes = demo.len() as u64;
    let record = record_of(path);
    let started = Instant::now();
    let drivers = ImportDrivers {
        demo: opened.demo.as_ref(),
        store: opened.store(),
        now: &|| started.elapsed(),
        stage,
        tuning: &opened.tuning,
        filter: opened.filter,
        record: Some(&record),
    };
    let rejected = |failed| Rejection::of(failed, demo_bytes);
    let imported = import_demo(&demo, &drivers).map_err(rejected)?;
    let read_back = match imported.outcome {
        ImportOutcome::AlreadyCurrent => None,
        ImportOutcome::Stored(_) => Some(read_back(imported.match_id, opened).map_err(rejected)?),
    };
    Ok(ImportSummary {
        imported,
        demo_bytes,
        read_ms,
        read_back,
    })
}

/// What the library keeps of where a demo came from: nothing else knows it
/// once the file has been moved or deleted.
fn record_of(path: &Path) -> DemoRecord {
    let changed = fs::metadata(path).and_then(|facts| facts.modified());
    let name = path.file_name().map(|name| name.to_string_lossy());
    DemoRecord {
        arrived: report::now(),
        file_name: name.map(Cow::into_owned),
        file_changed: changed.ok().map(report::unix_millis),
    }
}

fn read_unpacked(path: &Path, library: &dyn LibraryDriver) -> Result<(Vec<u8>, u32), Rejection> {
    let started = Instant::now();
    let (file, _) = read_demo(path)?;
    let file_bytes = file.len() as u64;
    let demo = unpacked_demo(file, library).map_err(|failed| Rejection::of(failed, file_bytes))?;
    Ok((demo, import_report::millis(started.elapsed())))
}

fn read_back(match_id: MatchId, opened: &Opened) -> Result<ReadBack, Failed> {
    let first_round = RoundRequest { match_id, round: 1 };
    let started = Instant::now();
    stored_round(first_round, opened.store())?;
    let first_round = started.elapsed();
    let started = Instant::now();
    stored_match(match_id, opened.store())?;
    Ok(ReadBack {
        first_round,
        whole_match: started.elapsed(),
    })
}
