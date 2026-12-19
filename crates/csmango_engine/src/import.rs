use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::bundle::{
    CatchUpPlan, ImportPlan, Manifest, TableEntry, Today, decode_stamp, manifest_from_json,
    manifest_json, new_manifest, plan_catch_up, plan_import,
};
use crate::constants::SCHEMA_VERSION;
use crate::demo::DemoHeader;
use crate::driver::{
    DemoDriver, DriverError, FileFacts, Groups, LibraryDriver, Reason, StoredDemo, TableDriver,
    TableRead, TableWrite, problem_from,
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
use crate::jobs::ImportStage;
use crate::metric::{METRICS, Metric, metrics_from, metrics_table};
use crate::problem::Problem;
use crate::review::{RULES, RuleRun, rule_stamps, run_rules};
use crate::table::{Damage, RowGroup, StoredTable, TableSpec};
use crate::tuning::Tuning;
use crate::types::{Bytes, GameBuild, MatchId};

/// The drivers that reach a stored match, opened once by the shell.
#[derive(Clone, Copy)]
pub struct StoreDrivers<'a> {
    pub library: &'a dyn LibraryDriver,
    pub tables: &'a dyn TableDriver,
}

/// Everything outside the engine that an import touches.
pub struct ImportDrivers<'a> {
    pub demo: &'a dyn DemoDriver,
    pub store: StoreDrivers<'a>,
    /// The time since the shell started. The engine has no clock of its own.
    pub now: &'a dyn Fn() -> Duration,
    /// Told each stage as it starts, so whoever runs the import can show it.
    pub stage: &'a dyn Fn(ImportStage),
    /// The thresholds the rules run with.
    pub tuning: &'a Tuning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub match_id: MatchId,
    pub outcome: ImportOutcome,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportOutcome {
    /// The library already holds this match, decoded as today's build would.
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
    /// The rules that broke on this match. Their findings are missing and
    /// everything else was stored.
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

/// One import or catch-up under way: what every stage needs.
struct ImportRun<'a> {
    match_id: MatchId,
    today: Today,
    drivers: &'a ImportDrivers<'a>,
}

/// Stores a demo and its fact tables in the library, unless the library
/// already holds the match decoded as today's build would decode it. What
/// was written is read back and compared before it is kept.
pub fn import_demo(
    demo: &[u8],
    drivers: &ImportDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<Imported, Problem> {
    check_demo_size(Bytes(demo.len() as u64))?;
    let header = demo_header(demo, drivers.demo, diagnostics)?;
    let run = ImportRun {
        match_id: drivers.store.library.match_id(demo),
        today: Today {
            decode: decode_stamp(&drivers.demo.build(), header.game_build),
            rules: rule_stamps(RULES, drivers.tuning),
        },
        drivers,
    };
    let library = drivers.store.library;
    let stored = manifest_of(run.match_id, library)
        .map_err(|error| problem_from(error, diagnostics))?
        .filter(|manifest| bundle_is_whole(manifest, library));
    let outcome = match plan_import(stored.as_ref(), &run.today) {
        ImportPlan::Keep => ImportOutcome::AlreadyCurrent,
        ImportPlan::Decode => ImportOutcome::Stored(decode_and_store(&run, demo, diagnostics)?),
    };
    Ok(Imported {
        match_id: run.match_id,
        outcome,
    })
}

/// Whether every file the manifest lists is on disk with the size and the
/// digest the manifest gives it. A bundle with a file missing, cut short
/// or changed counts as no bundle, so importing its demo rebuilds it.
fn bundle_is_whole(manifest: &Manifest, library: &dyn LibraryDriver) -> bool {
    let folder = library.bundle_folder(manifest.match_id);
    manifest.tables.iter().all(|table| {
        let on_disk = library.file_facts(&folder.join(&table.file));
        on_disk.is_ok_and(|file| file.bytes == table.bytes && file.digest == table.digest)
    })
}

fn decode_and_store(
    run: &ImportRun<'_>,
    demo: &[u8],
    diagnostics: &mut Vec<String>,
) -> Result<ImportReport, Problem> {
    let mut laps = Laps::starting(run.drivers.now);
    let library = run.drivers.store.library;
    (run.drivers.stage)(ImportStage::Store);
    let stored_demo = library
        .store_demo(run.match_id, demo)
        .map_err(|error| problem_from(error, diagnostics))?;
    let store = laps.lap();
    (run.drivers.stage)(ImportStage::Decode);
    let facts = demo_facts(demo, run.drivers.demo, diagnostics)?;
    let decode = laps.lap();
    let committed = analyze_and_commit(run, &facts, diagnostics)?;
    let before = BeforeAnalysis {
        demo: stored_demo,
        store,
        decode,
    };
    Ok(import_report(&facts, &committed, before))
}

/// What storing and decoding the demo gave, before the rules ran.
struct BeforeAnalysis {
    demo: StoredDemo,
    store: Duration,
    decode: Duration,
}

/// What running the rules over a match's facts and committing its bundle gave.
struct Committed {
    findings: u32,
    rules_failed: Vec<String>,
    bundle: Bytes,
    analyze: Duration,
    write: Duration,
    check: Duration,
}

/// The rules run over the facts, then every table is written, read back
/// and committed as the match's bundle.
fn analyze_and_commit(
    run: &ImportRun<'_>,
    facts: &MatchFacts,
    diagnostics: &mut Vec<String>,
) -> Result<Committed, Problem> {
    let mut laps = Laps::starting(run.drivers.now);
    let starting = run.drivers.stage;
    starting(ImportStage::Analyze);
    let found = run_rules(RULES, facts, run.drivers.tuning);
    let analyze = laps.lap();
    starting(ImportStage::Write);
    let staged =
        write_bundle(run, facts, &found).map_err(|error| problem_from(error, diagnostics))?;
    let write = laps.lap();
    starting(ImportStage::Check);
    check_and_commit(run, &staged, diagnostics)?;
    Ok(Committed {
        findings: u32::try_from(found.findings.len()).unwrap_or(u32::MAX),
        rules_failed: found.failed.iter().map(|key| (*key).to_owned()).collect(),
        bundle: Bytes(staged.manifest.tables.iter().map(|table| table.bytes).sum()),
        analyze,
        write,
        check: laps.lap(),
    })
}

/// `before` holds how long storing and decoding the demo took.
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

/// A bundle written into staging and not yet committed.
struct Staged<'a> {
    facts: &'a MatchFacts,
    found: &'a RuleRun,
    folder: PathBuf,
    manifest: Manifest,
}

/// Writes every table into staging and lists each file as the disk has it.
fn write_bundle<'a>(
    run: &ImportRun<'_>,
    facts: &'a MatchFacts,
    found: &'a RuleRun,
) -> Result<Staged<'a>, DriverError> {
    let StoreDrivers { library, tables } = run.drivers.store;
    let folder = library.staging_folder(run.match_id)?;
    let mut manifest = new_manifest(run.match_id, &facts.header.map, run.today.decode.clone());
    manifest.rules.clone_from(&run.today.rules);
    let mut stored = fact_tables(facts);
    stored.push(findings_table(&found.findings));
    stored.push(metrics_table(&found.metrics));
    for table in stored {
        let file = folder.join(table.spec.file);
        tables.write_table(&TableWrite {
            file: &file,
            match_id: run.match_id,
            table: &table,
        })?;
        manifest
            .tables
            .push(table_entry(&table, library.file_facts(&file)?));
    }
    Ok(Staged {
        facts,
        found,
        folder,
        manifest,
    })
}

fn table_entry(table: &StoredTable, written: FileFacts) -> TableEntry {
    TableEntry {
        file: table.spec.file.to_owned(),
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

/// The staged tables are read back and must say what was decoded. Only then
/// does the manifest commit them.
fn check_and_commit(
    run: &ImportRun<'_>,
    staged: &Staged<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    let StoreDrivers { library, tables } = run.drivers.store;
    let read_back = read_facts(&staged.folder, staged.facts.header.clone(), tables)
        .map_err(|error| problem_from(error, diagnostics))?;
    let findings =
        read_findings(&staged.folder, tables).map_err(|error| problem_from(error, diagnostics))?;
    let metrics =
        read_metrics(&staged.folder, tables).map_err(|error| problem_from(error, diagnostics))?;
    let found = staged.found;
    let reads_as_written =
        read_back == *staged.facts && findings == found.findings && metrics == found.metrics;
    if !reads_as_written {
        return Err(Problem::StoredMatchDiffers);
    }
    library
        .commit_bundle(run.match_id, &manifest_json(&staged.manifest))
        .map_err(|error| problem_from(error, diagnostics))?;
    Ok(())
}

/// The fact tables of a match the library holds.
pub fn stored_match(
    match_id: MatchId,
    drivers: StoreDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<MatchFacts, Problem> {
    let read = || {
        let manifest = readable_manifest(match_id, drivers.library)?;
        let header = DemoHeader {
            map: manifest.map,
            game_build: manifest.decode.game_build,
        };
        read_facts(
            &drivers.library.bundle_folder(match_id),
            header,
            drivers.tables,
        )
    };
    read().map_err(|error| problem_from(error, diagnostics))
}

/// A stored match as it is held while open: everything but its ticks, which
/// are read a round at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenMatch {
    pub match_id: MatchId,
    pub header: DemoHeader,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub kills: Vec<KillFact>,
    pub events: EventFacts,
    /// The weapon and place names the tick columns point into.
    pub names: Vec<String>,
    /// What the rules flagged, ranked, in the order of their keys.
    pub findings: Vec<Finding>,
    /// What the rules measured, by kind, then player.
    pub metrics: Vec<Metric>,
}

/// A stored match to open, and the thresholds its findings should come from.
#[derive(Clone, Copy, Debug)]
pub struct MatchAsk<'a> {
    pub match_id: MatchId,
    pub tuning: &'a Tuning,
}

/// Opens a match the library holds. Its ticks are read only when its
/// findings come from other rules or thresholds than today's: then the
/// rules run again here, in memory, and the bundle is left as it is for
/// the library's catch-up to rewrite.
pub fn open_match(
    ask: MatchAsk<'_>,
    drivers: StoreDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<OpenMatch, Problem> {
    let MatchAsk { match_id, tuning } = ask;
    let read = || {
        let manifest = readable_manifest(match_id, drivers.library)?;
        let folder = drivers.library.bundle_folder(match_id);
        let header = DemoHeader {
            map: manifest.map,
            game_build: manifest.decode.game_build,
        };
        if manifest.rules != rule_stamps(RULES, tuning) {
            let facts = read_facts(&folder, header, drivers.tables)?;
            let found = run_rules(RULES, &facts, tuning);
            return Ok(opened(match_id, facts, found));
        }
        let events = read_events(&folder, drivers.tables)?;
        Ok(OpenMatch {
            match_id,
            header,
            players: events.players,
            rounds: events.rounds,
            kills: events.kills,
            events: events.events,
            names: events.names,
            findings: read_findings(&folder, drivers.tables)?,
            metrics: read_metrics(&folder, drivers.tables)?,
        })
    };
    read().map_err(|error| problem_from(error, diagnostics))
}

/// A match whose rules were just run, without its ticks.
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
        metrics: found.metrics,
    }
}

/// Opens a match with the findings its bundle holds, whatever made them:
/// for what does not depend on the rules.
pub(crate) fn open_stored_match(
    match_id: MatchId,
    drivers: StoreDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<OpenMatch, Problem> {
    let read = || {
        let manifest = readable_manifest(match_id, drivers.library)?;
        let folder = drivers.library.bundle_folder(match_id);
        let events = read_events(&folder, drivers.tables)?;
        Ok(OpenMatch {
            match_id,
            header: DemoHeader {
                map: manifest.map,
                game_build: manifest.decode.game_build,
            },
            players: events.players,
            rounds: events.rounds,
            kills: events.kills,
            events: events.events,
            names: events.names,
            findings: read_findings(&folder, drivers.tables)?,
            metrics: read_metrics(&folder, drivers.tables)?,
        })
    };
    read().map_err(|error| problem_from(error, diagnostics))
}

/// The stored matches whose findings did not come from today's rules and
/// thresholds, or whose tables an older version wrote, in the order stored.
/// A match with no manifest is not listed: importing its demo rebuilds it.
pub fn stale_matches(
    library: &dyn LibraryDriver,
    tuning: &Tuning,
    diagnostics: &mut Vec<String>,
) -> Result<Vec<MatchId>, Problem> {
    let rules = rule_stamps(RULES, tuning);
    let is_stale =
        |manifest: &Manifest| manifest.schema_version != SCHEMA_VERSION || manifest.rules != rules;
    let mut stale = Vec::new();
    let stored = library
        .stored_matches()
        .map_err(|error| problem_from(error, diagnostics))?;
    for match_id in stored {
        let manifest =
            manifest_of(match_id, library).map_err(|error| problem_from(error, diagnostics))?;
        if manifest.as_ref().is_some_and(is_stale) {
            stale.push(match_id);
        }
    }
    Ok(stale)
}

/// What catching one stored match up did.
#[derive(Clone, Debug, PartialEq)]
pub enum CatchUpOutcome {
    /// The bundle already holds what today's build would store.
    AlreadyCurrent,
    /// The rules ran again over the stored tables and the bundle was rewritten.
    Analyzed(Analysis),
    /// The stored demo was decoded again, as a new import would decode it.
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

/// Brings one stored match up to today's build and thresholds. A bundle
/// decoded as today's build would decode it only has its rules run again;
/// any other is rebuilt from the demo the library keeps.
pub fn catch_up_match(
    match_id: MatchId,
    drivers: &ImportDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<CatchUpOutcome, Problem> {
    let library = drivers.store.library;
    let stored = manifest_of(match_id, library)
        .map_err(|error| problem_from(error, diagnostics))?
        .filter(|manifest| bundle_is_whole(manifest, library));
    let rules = rule_stamps(RULES, drivers.tuning);
    match plan_catch_up(stored.as_ref(), &drivers.demo.build(), &rules) {
        CatchUpPlan::Keep => Ok(CatchUpOutcome::AlreadyCurrent),
        CatchUpPlan::Analyze(decode) => {
            let run = ImportRun {
                match_id,
                today: Today { decode, rules },
                drivers,
            };
            analyze_stored(&run, diagnostics).map(CatchUpOutcome::Analyzed)
        }
        CatchUpPlan::Decode => decode_stored(match_id, drivers, diagnostics),
    }
}

fn analyze_stored(run: &ImportRun<'_>, diagnostics: &mut Vec<String>) -> Result<Analysis, Problem> {
    let mut laps = Laps::starting(run.drivers.now);
    let store = run.drivers.store;
    let read = || {
        let manifest = readable_manifest(run.match_id, store.library)?;
        let header = DemoHeader {
            map: manifest.map,
            game_build: manifest.decode.game_build,
        };
        read_facts(
            &store.library.bundle_folder(run.match_id),
            header,
            store.tables,
        )
    };
    let facts = read().map_err(|error| problem_from(error, diagnostics))?;
    let read = laps.lap();
    let committed = analyze_and_commit(run, &facts, diagnostics)?;
    Ok(Analysis {
        findings: committed.findings,
        rules_failed: committed.rules_failed,
        bundle: committed.bundle,
        read,
        analyze: committed.analyze,
        write: committed.write,
        check: committed.check,
    })
}

fn decode_stored(
    match_id: MatchId,
    drivers: &ImportDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<CatchUpOutcome, Problem> {
    let demo = drivers
        .store
        .library
        .stored_demo(match_id)
        .map_err(|error| problem_from(error, diagnostics))?;
    let imported = import_demo(&demo, drivers, diagnostics)?;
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
    /// Counted from 1.
    pub round: u16,
}

/// One round's ticks, read without the rest of the match.
pub fn stored_round(
    request: RoundRequest,
    drivers: StoreDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<RoundTicks, Problem> {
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
    read().map_err(|error| problem_from(error, diagnostics))
}

fn manifest_of(
    match_id: MatchId,
    library: &dyn LibraryDriver,
) -> Result<Option<Manifest>, DriverError> {
    let json = library.manifest(match_id)?;
    Ok(json.as_deref().and_then(manifest_from_json))
}

/// A match with no manifest, or one written by another schema, cannot be
/// read: importing its demo again rebuilds it.
fn readable_manifest(
    match_id: MatchId,
    library: &dyn LibraryDriver,
) -> Result<Manifest, DriverError> {
    let folder = library.bundle_folder(match_id);
    let manifest = manifest_of(match_id, library)?
        .ok_or_else(|| damaged(&folder, Damage("the match has no readable manifest")))?;
    let is_this_schema = manifest.schema_version == SCHEMA_VERSION;
    if !is_this_schema {
        return Err(damaged(
            &folder,
            Damage("the match was stored by another schema version"),
        ));
    }
    Ok(manifest)
}

/// The tables of a match that hold a row per thing that happened.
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
    let file = folder.join(spec.file);
    let whole_table = TableRead {
        file: &file,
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

fn read_findings(folder: &Path, tables: &dyn TableDriver) -> Result<Vec<Finding>, DriverError> {
    only_group(read_all(folder, &FINDINGS, tables)?)
        .and_then(findings_from)
        .map_err(|damage| damaged(folder, damage))
}

fn read_metrics(folder: &Path, tables: &dyn TableDriver) -> Result<Vec<Metric>, DriverError> {
    only_group(read_all(folder, &METRICS, tables)?)
        .and_then(metrics_from)
        .map_err(|damage| damaged(folder, damage))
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

/// Splits the time an import takes into its stages.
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
