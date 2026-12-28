use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::bundle::{
    CatchUpPlan, DecodeStamp, ImportPlan, Manifest, RuleStamp, Standing, TableEntry, decode_stamp,
    flag_file, manifest_from_json, manifest_json, new_manifest, plan_catch_up, plan_import,
    standing,
};
use crate::demo::DemoHeader;
use crate::demo_record::{DemoRecord, demo_record_json};
use crate::driver::{
    DemoDriver, DriverError, Failed, FileFacts, Groups, LibraryDriver, Reason, StoredDemo,
    TableDriver, TableRead, TableWrite,
};
use crate::engine::{check_demo_size, demo_facts, demo_header};
use crate::event_facts::{
    BLINDS, BOMB, DAMAGES, EventFacts, GRENADE_PATHS, GRENADES, PURCHASES, SHOTS, blinds_from,
    bomb_from, damages_from, grenades_from, paths_from, purchases_from, shots_from,
};
use crate::facts::{
    KILLS, KillFact, MatchFacts, NAMES, PLAYERS, PlayerFact, ROUNDS, RoundFact, RoundTicks, TICKS,
    fact_tables, kills_from, names_from, players_from, round_ticks_from, rounds_from,
};
use crate::finding::{FINDINGS, Finding, findings_from, findings_table};
use crate::import_skips::{ImportFilter, skipped};
use crate::jobs::ImportStage;
use crate::metric::{METRICS, Metric, metrics_from, metrics_table};
use crate::problem::Problem;
use crate::review::{RuleRun, apart_by_kind, rule_stamps, run_rules};
use crate::rules::RULES;
use crate::table::{Damage, RowGroup, StoredTable, TableSpec};
use crate::tuning::Tuning;
use crate::types::{Bytes, GameBuild, MatchId};

#[derive(Clone, Copy)]
pub struct StoreDrivers<'a> {
    pub library: &'a dyn LibraryDriver,
    pub tables: &'a dyn TableDriver,
}

pub struct ImportDrivers<'a> {
    pub demo: &'a dyn DemoDriver,
    pub store: StoreDrivers<'a>,
    /// The time since the shell started. The engine has no clock of its own.
    pub now: &'a dyn Fn() -> Duration,
    pub stage: &'a dyn Fn(ImportStage),
    pub tuning: &'a Tuning,
    pub filter: ImportFilter,
    /// What to keep beside the demo if this import is the one that stores
    /// it. `None` when the demo is read from the library itself.
    pub record: Option<&'a DemoRecord>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub match_id: MatchId,
    pub outcome: ImportOutcome,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportOutcome {
    AlreadyCurrent,
    Stored(ImportReport),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportReport {
    pub map: String,
    pub game_build: GameBuild,
    pub rounds: u16,
    pub players: u8,
    pub kills: u32,
    pub tick_rows: u64,
    pub findings: u32,
    pub rules_failed: Vec<String>,
    pub demo: StoredDemo,
    pub bundle: Bytes,
    pub times: StageTimes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageTimes {
    pub store: Duration,
    pub decode: Duration,
    pub analyze: Duration,
    pub write: Duration,
    pub check: Duration,
}

struct ImportRun<'a> {
    match_id: MatchId,
    decode: DecodeStamp,
    rules: Vec<RuleStamp>,
    drivers: &'a ImportDrivers<'a>,
}

pub fn import_demo(demo: &[u8], drivers: &ImportDrivers<'_>) -> Result<Imported, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    let header = demo_header(demo, drivers.demo)?;
    let run = ImportRun {
        match_id: drivers.store.library.match_id(demo),
        decode: decode_stamp(&drivers.demo.build(), header.game_build),
        rules: rule_stamps(RULES, drivers.tuning),
        drivers,
    };
    let library = drivers.store.library;
    let stored =
        manifest_of(run.match_id, library)?.filter(|manifest| bundle_is_whole(manifest, library));
    let outcome = match plan_import(stored.as_ref(), &run.rules) {
        ImportPlan::Keep => ImportOutcome::AlreadyCurrent,
        ImportPlan::Decode => ImportOutcome::Stored(decode_and_store(&run, demo)?),
    };
    Ok(Imported {
        match_id: run.match_id,
        outcome,
    })
}

fn bundle_is_whole(manifest: &Manifest, library: &dyn LibraryDriver) -> bool {
    tables_are_whole(manifest, Tables::All, library)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tables {
    All,
    /// All but the flags, which a match that is behind does not read.
    Facts,
}

fn tables_are_whole(manifest: &Manifest, which: Tables, library: &dyn LibraryDriver) -> bool {
    let folder = library.bundle_folder(manifest.match_id);
    let flag_files = [&FINDINGS, &METRICS].map(|spec| flag_file(spec, manifest.flag_pass));
    let checked = |file: &&String| match which {
        Tables::All => true,
        Tables::Facts => !flag_files.contains(file),
    };
    manifest
        .tables
        .iter()
        .filter(|table| checked(&&table.file))
        .all(|table| {
            let on_disk = library.file_facts(&folder.join(&table.file));
            on_disk.is_ok_and(|file| file.bytes == table.bytes && file.digest == table.digest)
        })
}

/// A table that changed on the disk reads as other numbers, or fails a
/// round at a time: it is caught when the match opens, once, for all.
fn check_whole(
    manifest: &Manifest,
    which: Tables,
    library: &dyn LibraryDriver,
) -> Result<(), DriverError> {
    if tables_are_whole(manifest, which, library) {
        return Ok(());
    }
    let folder = library.bundle_folder(manifest.match_id);
    Err(damaged(&folder, Damage("a table is not as it was stored")))
}

fn decode_and_store(run: &ImportRun<'_>, demo: &[u8]) -> Result<ImportReport, Failed> {
    let mut laps = Laps::starting(run.drivers.now);
    let library = run.drivers.store.library;
    // The demo is decoded while it is packed: each takes about half the
    // import and both read the same bytes, so neither waits for the other.
    // `store` is then the packing and `decode` the time the decode ran on
    // past it; together they are the time both took.
    let demo_driver = run.drivers.demo;
    let (stored_demo, store, facts) = std::thread::scope(|scope| {
        let decoding = scope.spawn(move || demo_facts(demo, demo_driver));
        (run.drivers.stage)(ImportStage::Store);
        let stored_demo = library.store_demo(run.match_id, demo);
        let store = laps.lap();
        (run.drivers.stage)(ImportStage::Decode);
        let facts = decoding
            .join()
            .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked));
        (stored_demo, store, facts)
    });
    let stored_demo = stored_demo?;
    let made = keep_record(run, &stored_demo)
        .map_err(Failed::from)
        .and(facts)
        .and_then(|facts| {
            if let Some(problem) = skipped(&facts, run.drivers.filter) {
                return Err(problem.into());
            }
            let decode = laps.lap();
            let committed = analyze_and_commit(run, &facts)?;
            Ok((facts, committed, decode))
        });
    // A demo this import stored and made no match of is not kept: the
    // user could neither see it nor remove it, and the job that failed
    // tries again from the user's own file.
    if made.is_err() && !stored_demo.already_stored {
        let _ = library.remove_demo(run.match_id);
    }
    let (facts, committed, decode) = made?;
    let before = BeforeAnalysis {
        demo: stored_demo,
        store,
        decode,
    };
    Ok(import_report(&facts, &committed, before))
}

/// A demo the library already held keeps the record it has, or gets one
/// from the index: this import does not know when it first arrived.
fn keep_record(run: &ImportRun<'_>, stored: &StoredDemo) -> Result<(), DriverError> {
    let Some(record) = run.drivers.record.filter(|_| !stored.already_stored) else {
        return Ok(());
    };
    let library = run.drivers.store.library;
    library.keep_demo_record(run.match_id, &demo_record_json(record))
}

struct BeforeAnalysis {
    demo: StoredDemo,
    store: Duration,
    decode: Duration,
}

struct Committed {
    findings: u32,
    rules_failed: Vec<String>,
    bundle: Bytes,
    analyze: Duration,
    write: Duration,
    check: Duration,
}

fn analyze_and_commit(run: &ImportRun<'_>, facts: &MatchFacts) -> Result<Committed, Failed> {
    let mut laps = Laps::starting(run.drivers.now);
    let starting = run.drivers.stage;
    starting(ImportStage::Analyze);
    let found = run_rules(RULES, facts, run.drivers.tuning);
    let analyze = laps.lap();
    starting(ImportStage::Write);
    let staged = write_bundle(run, facts, &found)?;
    let write = laps.lap();
    starting(ImportStage::Check);
    check_and_commit(run, &staged)?;
    Ok(Committed {
        findings: u32::try_from(found.findings.len()).unwrap_or(u32::MAX),
        rules_failed: found.failed.iter().map(|key| (*key).to_owned()).collect(),
        bundle: Bytes(staged.manifest.tables.iter().map(|table| table.bytes).sum()),
        analyze,
        write,
        check: laps.lap(),
    })
}

fn import_report(
    facts: &MatchFacts,
    committed: &Committed,
    before: BeforeAnalysis,
) -> ImportReport {
    let BeforeAnalysis {
        demo,
        store,
        decode,
    } = before;
    ImportReport {
        map: facts.header.map.clone(),
        game_build: facts.header.game_build,
        rounds: u16::try_from(facts.rounds.len()).unwrap_or(u16::MAX),
        players: u8::try_from(facts.players.len()).unwrap_or(u8::MAX),
        kills: u32::try_from(facts.kills.len()).unwrap_or(u32::MAX),
        tick_rows: facts.ticks.iter().map(|round| round.x.len() as u64).sum(),
        findings: committed.findings,
        rules_failed: committed.rules_failed.clone(),
        demo,
        bundle: committed.bundle,
        times: StageTimes {
            store,
            decode,
            analyze: committed.analyze,
            write: committed.write,
            check: committed.check,
        },
    }
}

struct Staged<'a> {
    facts: &'a MatchFacts,
    found: &'a RuleRun,
    folder: PathBuf,
    manifest: Manifest,
}

fn write_bundle<'a>(
    run: &ImportRun<'_>,
    facts: &'a MatchFacts,
    found: &'a RuleRun,
) -> Result<Staged<'a>, DriverError> {
    let StoreDrivers { library, tables } = run.drivers.store;
    let folder = library.staging_folder(run.match_id)?;
    let mut manifest = new_manifest(run.match_id, &facts.header.map, run.decode.clone());
    manifest.rules.clone_from(&run.rules);
    let mut stored = fact_tables(facts);
    stored.push(findings_table(&found.flagged()));
    stored.push(metrics_table(&found.metrics));
    for table in stored {
        let file = folder.join(table.spec.file);
        tables.write_table(&TableWrite {
            file: &file,
            match_id: run.match_id,
            table: &table,
        })?;
        let written = library.file_facts(&file)?;
        manifest
            .tables
            .push(table_entry(&table, table.spec.file, written));
    }
    Ok(Staged {
        facts,
        found,
        folder,
        manifest,
    })
}

fn table_entry(table: &StoredTable, file: &str, written: FileFacts) -> TableEntry {
    TableEntry {
        file: file.to_owned(),
        columns: table
            .spec
            .columns
            .iter()
            .map(|column| column.name.to_owned())
            .collect(),
        rows: table.rows(),
        bytes: written.bytes,
        digest: written.digest,
    }
}

fn check_and_commit(run: &ImportRun<'_>, staged: &Staged<'_>) -> Result<(), Failed> {
    let StoreDrivers { library, tables } = run.drivers.store;
    let read_back = read_facts(&staged.folder, staged.facts.header.clone(), tables)?;
    let flags = FlagFiles::of(&staged.folder, &staged.manifest, tables);
    let flags_read_back = flags.read_as(staged.found)?;
    let reads_as_written = read_back == *staged.facts && flags_read_back;
    if !reads_as_written {
        return Err(Problem::StoredMatchDiffers.into());
    }
    library.commit_bundle(run.match_id, &manifest_json(&staged.manifest))?;
    Ok(())
}

/// A match's two flag tables, in the files the pass of its manifest names.
#[derive(Clone, Copy)]
struct FlagFiles<'a> {
    folder: &'a Path,
    pass: u32,
    tables: &'a dyn TableDriver,
}

impl<'a> FlagFiles<'a> {
    fn of(folder: &'a Path, manifest: &Manifest, tables: &'a dyn TableDriver) -> Self {
        Self {
            folder,
            pass: manifest.flag_pass,
            tables,
        }
    }

    fn group(&self, spec: &'static TableSpec) -> Result<RowGroup, DriverError> {
        let file = self.folder.join(flag_file(spec, self.pass));
        only_group(read_file(&file, spec, self.tables)?).map_err(|damage| damaged(&file, damage))
    }

    fn findings(&self) -> Result<Vec<Finding>, DriverError> {
        findings_from(self.group(&FINDINGS)?).map_err(|damage| damaged(self.folder, damage))
    }

    fn metrics(&self) -> Result<Vec<Metric>, DriverError> {
        metrics_from(self.group(&METRICS)?).map_err(|damage| damaged(self.folder, damage))
    }

    /// Whether they read back as the run that they were written from.
    fn read_as(&self, found: &RuleRun) -> Result<bool, DriverError> {
        Ok(self.findings()? == found.flagged() && self.metrics()? == found.metrics)
    }
}

pub fn stored_match(match_id: MatchId, drivers: StoreDrivers<'_>) -> Result<MatchFacts, Failed> {
    let read = || {
        let manifest = readable_manifest(match_id, drivers.library)?;
        kept_facts(match_id, &manifest, drivers)
    };
    read().map_err(Failed::from)
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenMatch {
    pub match_id: MatchId,
    pub header: DemoHeader,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub kills: Vec<KillFact>,
    pub events: EventFacts,
    pub names: Vec<String>,
    /// The mistakes the rules flagged: what is queued, judged and counted.
    pub findings: Vec<Finding>,
    /// The good plays they flagged, which are only shown.
    pub highlights: Vec<Finding>,
    /// What the rules measured, by kind, then player.
    pub metrics: Vec<Metric>,
}

#[derive(Clone, Copy, Debug)]
pub struct MatchAsk<'a> {
    pub match_id: MatchId,
    pub tuning: &'a Tuning,
}

pub fn open_match(ask: MatchAsk<'_>, drivers: StoreDrivers<'_>) -> Result<OpenMatch, Failed> {
    let MatchAsk { match_id, tuning } = ask;
    let read = || {
        let manifest = readable_manifest(match_id, drivers.library)?;
        let is_as_kept = standing(&manifest, &rule_stamps(RULES, tuning)) == Standing::Current;
        if is_as_kept {
            check_whole(&manifest, Tables::All, drivers.library)?;
            return open_as_kept(match_id, &manifest, drivers);
        }
        // A match that is behind opens with today's flags over the facts it
        // has, until the catch-up comes to it.
        check_whole(&manifest, Tables::Facts, drivers.library)?;
        let facts = kept_facts(match_id, &manifest, drivers)?;
        let found = run_rules(RULES, &facts, tuning);
        Ok(opened(match_id, facts, found))
    };
    read().map_err(Failed::from)
}

fn opened(match_id: MatchId, facts: MatchFacts, found: RuleRun) -> OpenMatch {
    OpenMatch {
        match_id,
        header: facts.header,
        players: facts.players,
        rounds: facts.rounds,
        kills: facts.kills,
        events: facts.events,
        names: facts.names,
        findings: found.findings,
        highlights: found.highlights,
        metrics: found.metrics,
    }
}

fn open_as_kept(
    match_id: MatchId,
    manifest: &Manifest,
    drivers: StoreDrivers<'_>,
) -> Result<OpenMatch, DriverError> {
    let folder = drivers.library.bundle_folder(match_id);
    let events = read_events(&folder, drivers.tables)?;
    let flags = FlagFiles::of(&folder, manifest, drivers.tables);
    let flagged = flags.findings()?;
    let (findings, highlights) = apart_by_kind(flagged);
    Ok(OpenMatch {
        match_id,
        header: stored_header(manifest),
        players: events.players,
        rounds: events.rounds,
        kills: events.kills,
        events: events.events,
        names: events.names,
        findings,
        highlights,
        metrics: flags.metrics()?,
    })
}

fn kept_facts(
    match_id: MatchId,
    manifest: &Manifest,
    drivers: StoreDrivers<'_>,
) -> Result<MatchFacts, DriverError> {
    let folder = drivers.library.bundle_folder(match_id);
    read_facts(&folder, stored_header(manifest), drivers.tables)
}

fn stored_header(manifest: &Manifest) -> DemoHeader {
    DemoHeader {
        map: manifest.map.clone(),
        game_build: manifest.decode.game_build,
    }
}

/// Every table a stored match is made of. `SCHEMA_VERSION` is raised with
/// any change to one of them.
pub fn stored_tables() -> [&'static TableSpec; 14] {
    [
        &PLAYERS,
        &ROUNDS,
        &KILLS,
        &TICKS,
        &NAMES,
        &DAMAGES,
        &SHOTS,
        &BLINDS,
        &GRENADES,
        &GRENADE_PATHS,
        &BOMB,
        &PURCHASES,
        &FINDINGS,
        &METRICS,
    ]
}

pub(crate) fn open_stored_match(
    match_id: MatchId,
    drivers: StoreDrivers<'_>,
) -> Result<OpenMatch, Failed> {
    let read = || {
        let manifest = readable_manifest(match_id, drivers.library)?;
        open_as_kept(match_id, &manifest, drivers)
    };
    read().map_err(Failed::from)
}

#[derive(Clone, Debug, PartialEq)]
pub enum CatchUpOutcome {
    AlreadyCurrent,
    Analyzed(Analysis),
    Decoded {
        demo_bytes: u64,
        report: ImportReport,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    pub findings: u32,
    pub rules_failed: Vec<String>,
    pub bundle: Bytes,
    pub read: Duration,
    pub analyze: Duration,
    pub write: Duration,
    pub check: Duration,
}

pub fn catch_up_match(
    match_id: MatchId,
    drivers: &ImportDrivers<'_>,
) -> Result<CatchUpOutcome, Failed> {
    let library = drivers.store.library;
    let stored =
        manifest_of(match_id, library)?.filter(|manifest| bundle_is_whole(manifest, library));
    let rules = rule_stamps(RULES, drivers.tuning);
    match (plan_catch_up(stored.as_ref(), &rules), stored) {
        (CatchUpPlan::Keep, _) => Ok(CatchUpOutcome::AlreadyCurrent),
        (CatchUpPlan::Analyze, Some(stored)) => {
            let pass = FlagPass {
                stored,
                rules,
                drivers,
            };
            flags_made_again(&pass).map(CatchUpOutcome::Analyzed)
        }
        (CatchUpPlan::Decode, _) | (CatchUpPlan::Analyze, None) => decode_stored(match_id, drivers),
    }
}

/// One pass over a stored match whose facts are today's and whose flags
/// are not.
struct FlagPass<'a> {
    stored: Manifest,
    rules: Vec<RuleStamp>,
    drivers: &'a ImportDrivers<'a>,
}

/// Makes the flags again and leaves the facts as they are. The two flag
/// tables are written beside the pair in use and read back. Then the
/// manifest that names them takes the place of the old one in one step,
/// so whenever the process ends the match has one manifest and every file
/// it names. The fact tables, most of a match's bytes, are not written.
fn flags_made_again(pass: &FlagPass<'_>) -> Result<Analysis, Failed> {
    let drivers = pass.drivers;
    let StoreDrivers { library, tables } = drivers.store;
    let mut laps = Laps::starting(drivers.now);
    let match_id = pass.stored.match_id;
    let facts = kept_facts(match_id, &pass.stored, drivers.store)?;
    let read = laps.lap();
    (drivers.stage)(ImportStage::Analyze);
    let found = run_rules(RULES, &facts, drivers.tuning);
    let analyze = laps.lap();
    (drivers.stage)(ImportStage::Write);
    let next = write_flags(pass, &found)?;
    let write = laps.lap();
    (drivers.stage)(ImportStage::Check);
    let folder = library.bundle_folder(match_id);
    if !FlagFiles::of(&folder, &next, tables).read_as(&found)? {
        return Err(Problem::StoredMatchDiffers.into());
    }
    library.replace_manifest(match_id, &manifest_json(&next))?;
    let named: Vec<String> = next.tables.iter().map(|table| table.file.clone()).collect();
    library.remove_unnamed(match_id, &named);
    Ok(Analysis {
        findings: u32::try_from(found.findings.len()).unwrap_or(u32::MAX),
        rules_failed: found.failed.iter().map(|key| (*key).to_owned()).collect(),
        bundle: Bytes(next.tables.iter().map(|table| table.bytes).sum()),
        read,
        analyze,
        write,
        check: laps.lap(),
    })
}

/// Writes the next pair of flag tables into the match's folder and returns
/// the manifest that names them. Until that manifest is put in place, the
/// pair is only two files the stored match does not name.
fn write_flags(pass: &FlagPass<'_>, found: &RuleRun) -> Result<Manifest, DriverError> {
    let StoreDrivers { library, tables } = pass.drivers.store;
    let stored = &pass.stored;
    let folder = library.bundle_folder(stored.match_id);
    let in_use = [&FINDINGS, &METRICS].map(|spec| flag_file(spec, stored.flag_pass));
    let mut next = stored.clone();
    next.rules.clone_from(&pass.rules);
    next.flag_pass = stored.flag_pass + 1;
    next.tables.retain(|table| !in_use.contains(&table.file));
    for table in [
        findings_table(&found.flagged()),
        metrics_table(&found.metrics),
    ] {
        let name = flag_file(table.spec, next.flag_pass);
        let file = folder.join(&name);
        tables.write_table(&TableWrite {
            file: &file,
            match_id: stored.match_id,
            table: &table,
        })?;
        let written = library.file_facts(&file)?;
        next.tables.push(table_entry(&table, &name, written));
    }
    Ok(next)
}

fn decode_stored(match_id: MatchId, drivers: &ImportDrivers<'_>) -> Result<CatchUpOutcome, Failed> {
    let demo = drivers.store.library.stored_demo(match_id)?;
    let imported = import_demo(&demo, drivers)?;
    match imported.outcome {
        ImportOutcome::AlreadyCurrent => Ok(CatchUpOutcome::AlreadyCurrent),
        ImportOutcome::Stored(report) => Ok(CatchUpOutcome::Decoded {
            demo_bytes: demo.len() as u64,
            report,
        }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundRequest {
    pub match_id: MatchId,
    pub round: u16,
}

pub fn stored_round(
    request: RoundRequest,
    drivers: StoreDrivers<'_>,
) -> Result<RoundTicks, Failed> {
    let read = || {
        readable_manifest(request.match_id, drivers.library)?;
        let file = drivers
            .library
            .bundle_folder(request.match_id)
            .join(TICKS.file);
        let place = usize::from(request.round).saturating_sub(1);
        let one_round = TableRead {
            file: &file,
            spec: &TICKS,
            groups: Groups::One(place),
        };
        let groups = read_groups(&one_round, drivers.tables)?;
        let ticks = only_group(groups)
            .and_then(round_ticks_from)
            .map_err(|damage| damaged(&file, damage))?;
        let is_the_round = ticks.round == request.round;
        if !is_the_round {
            return Err(damaged(&file, Damage("a round is not where it belongs")));
        }
        Ok(ticks)
    };
    read().map_err(Failed::from)
}

fn manifest_of(
    match_id: MatchId,
    library: &dyn LibraryDriver,
) -> Result<Option<Manifest>, DriverError> {
    let json = library.manifest(match_id)?;
    // A manifest that doesn't read is decoded again, like a match never stored.
    Ok(json.and_then(|json| manifest_from_json(&json).ok()))
}

fn readable_manifest(
    match_id: MatchId,
    library: &dyn LibraryDriver,
) -> Result<Manifest, DriverError> {
    let folder = library.bundle_folder(match_id);
    let manifest = manifest_of(match_id, library)?
        .ok_or_else(|| damaged(&folder, Damage("the match has no readable manifest")))?;
    if !manifest.reads_here() {
        return Err(damaged(
            &folder,
            Damage("the match was stored by another schema version"),
        ));
    }
    Ok(manifest)
}

struct Events {
    players: Vec<PlayerFact>,
    rounds: Vec<RoundFact>,
    kills: Vec<KillFact>,
    events: EventFacts,
    names: Vec<String>,
}

fn read_all(
    folder: &Path,
    spec: &'static TableSpec,
    tables: &dyn TableDriver,
) -> Result<Vec<RowGroup>, DriverError> {
    read_file(&folder.join(spec.file), spec, tables)
}

fn read_file(
    file: &Path,
    spec: &'static TableSpec,
    tables: &dyn TableDriver,
) -> Result<Vec<RowGroup>, DriverError> {
    let whole_table = TableRead {
        file,
        spec,
        groups: Groups::All,
    };
    read_groups(&whole_table, tables)
}

fn read_events(folder: &Path, tables: &dyn TableDriver) -> Result<Events, DriverError> {
    let broken = |damage| damaged(folder, damage);
    let one = |spec| only_group(read_all(folder, spec, tables)?).map_err(broken);
    Ok(Events {
        players: players_from(one(&PLAYERS)?).map_err(broken)?,
        rounds: rounds_from(one(&ROUNDS)?).map_err(broken)?,
        kills: kills_from(one(&KILLS)?).map_err(broken)?,
        events: EventFacts {
            damages: damages_from(one(&DAMAGES)?).map_err(broken)?,
            shots: shots_from(one(&SHOTS)?).map_err(broken)?,
            blinds: blinds_from(one(&BLINDS)?).map_err(broken)?,
            grenades: grenades_from(one(&GRENADES)?).map_err(broken)?,
            paths: paths_from(one(&GRENADE_PATHS)?).map_err(broken)?,
            bomb: bomb_from(one(&BOMB)?).map_err(broken)?,
            purchases: purchases_from(one(&PURCHASES)?).map_err(broken)?,
        },
        names: names_from(one(&NAMES)?).map_err(broken)?,
    })
}

fn read_facts(
    folder: &Path,
    header: DemoHeader,
    tables: &dyn TableDriver,
) -> Result<MatchFacts, DriverError> {
    let events = read_events(folder, tables)?;
    let ticks = read_all(folder, &TICKS, tables)?
        .into_iter()
        .map(round_ticks_from)
        .collect::<Result<_, _>>()
        .map_err(|damage| damaged(folder, damage))?;
    Ok(MatchFacts {
        header,
        players: events.players,
        rounds: events.rounds,
        kills: events.kills,
        ticks,
        events: events.events,
        names: events.names,
    })
}

/// What the driver read, checked against the declaration, so that the code
/// that turns columns into rows can index them freely.
fn read_groups(
    read: &TableRead<'_>,
    tables: &dyn TableDriver,
) -> Result<Vec<RowGroup>, DriverError> {
    let groups = tables.read_table(read)?;
    let as_declared = groups.iter().all(|group| is_as_declared(group, read.spec));
    if !as_declared {
        return Err(damaged(
            read.file,
            Damage("the columns read are not the ones declared"),
        ));
    }
    Ok(groups)
}

fn is_as_declared(group: &RowGroup, spec: &TableSpec) -> bool {
    let rows = group.first().map_or(0, |column| column.rows());
    group.len() == spec.columns.len()
        && group
            .iter()
            .zip(spec.columns)
            .all(|(column, declared)| column.kind() == declared.kind && column.rows() == rows)
}

fn only_group(mut groups: Vec<RowGroup>) -> Result<RowGroup, Damage> {
    match (groups.pop(), groups.is_empty()) {
        (Some(group), true) => Ok(group),
        (Some(_), false) | (None, _) => Err(Damage("a table does not have exactly one row group")),
    }
}

fn damaged(file: &Path, damage: Damage) -> DriverError {
    DriverError {
        reason: Reason::StoredMatchDamaged(format!("{}: {}", file.display(), damage.0)),
    }
}

struct Laps<'a> {
    now: &'a dyn Fn() -> Duration,
    last: Duration,
}

impl<'a> Laps<'a> {
    fn starting(now: &'a dyn Fn() -> Duration) -> Self {
        Self { now, last: now() }
    }

    fn lap(&mut self) -> Duration {
        let now = (self.now)();
        let lap = now.saturating_sub(self.last);
        self.last = now;
        lap
    }
}
