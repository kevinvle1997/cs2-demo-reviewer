mod common;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{Scripted, facts_of, two_round_demo};
use csmango_engine::{
    Bytes, Column, DecodedDemo, DemoDriver, DemoHeader, DemoOutline, DriverBuild, DriverError,
    FileFacts, Groups, ImportDrivers, ImportOutcome, LibraryDriver, MatchId, Problem, RoundRequest,
    RowGroup, StoreDrivers, StoredDemo, TableDriver, TableRead, TableWrite, import_demo,
    stored_match, stored_round,
};

/// A library and its table files, kept in memory.
#[derive(Default)]
struct MemoryStore {
    demos: RefCell<Vec<MatchId>>,
    manifests: RefCell<BTreeMap<MatchId, String>>,
    files: RefCell<BTreeMap<PathBuf, Vec<RowGroup>>>,
    /// When set, every flag column reads back inverted.
    misreads: bool,
}

impl LibraryDriver for MemoryStore {
    fn match_id(&self, demo: &[u8]) -> MatchId {
        MatchId([demo.first().copied().unwrap_or(0); 32])
    }

    fn store_demo(&self, id: MatchId, demo: &[u8]) -> Result<StoredDemo, DriverError> {
        let already_stored = self.demos.borrow().contains(&id);
        if !already_stored {
            self.demos.borrow_mut().push(id);
        }
        Ok(StoredDemo {
            size: Bytes(demo.len() as u64),
            already_stored,
        })
    }

    fn bundle_folder(&self, id: MatchId) -> PathBuf {
        Path::new("bundles").join(id.hex())
    }

    fn manifest(&self, id: MatchId) -> Result<Option<String>, DriverError> {
        Ok(self.manifests.borrow().get(&id).cloned())
    }

    fn staging_folder(&self, id: MatchId) -> Result<PathBuf, DriverError> {
        Ok(Path::new("staging").join(id.hex()))
    }

    fn file_facts(&self, _file: &Path) -> Result<FileFacts, DriverError> {
        Ok(FileFacts {
            bytes: 1000,
            digest: "00".to_owned(),
        })
    }

    fn commit_bundle(&self, id: MatchId, manifest: &str) -> Result<PathBuf, DriverError> {
        let staged = self.staging_folder(id)?;
        let kept = self.bundle_folder(id);
        let mut files = self.files.borrow_mut();
        let moved: Vec<PathBuf> = files
            .keys()
            .filter(|file| file.starts_with(&staged))
            .cloned()
            .collect();
        for file in moved {
            let groups = files.remove(&file).expect("the key was just listed");
            let name = file.file_name().expect("a table file has a name");
            files.insert(kept.join(name), groups);
        }
        self.manifests.borrow_mut().insert(id, manifest.to_owned());
        Ok(kept)
    }
}

impl TableDriver for MemoryStore {
    fn write_table(&self, write: &TableWrite<'_>) -> Result<(), DriverError> {
        self.files
            .borrow_mut()
            .insert(write.file.to_owned(), write.table.groups.clone());
        Ok(())
    }

    fn read_table(&self, read: &TableRead<'_>) -> Result<Vec<RowGroup>, DriverError> {
        let files = self.files.borrow();
        let groups = files.get(read.file).cloned().unwrap_or_default();
        let wanted = match read.groups {
            Groups::All => groups,
            Groups::One(place) => groups.into_iter().skip(place).take(1).collect(),
        };
        Ok(wanted
            .into_iter()
            .map(|group| self.as_read(group))
            .collect())
    }
}

impl MemoryStore {
    fn as_read(&self, group: RowGroup) -> RowGroup {
        if !self.misreads {
            return group;
        }
        group.into_iter().map(inverted_if_flags).collect()
    }
}

fn inverted_if_flags(column: Column) -> Column {
    match column {
        Column::Flags(flags) => Column::Flags(flags.into_iter().map(|flag| !flag).collect()),
        Column::Floats(_) | Column::Ints(_) | Column::Longs(_) | Column::Texts(_) => column,
    }
}

/// The scripted demo under a driver build of the test's choosing.
struct BuiltBy {
    demo: Scripted,
    driver_version: &'static str,
}

impl DemoDriver for BuiltBy {
    fn build(&self) -> DriverBuild {
        DriverBuild {
            driver_version: self.driver_version,
            parser_commit: "test",
        }
    }

    fn header(&self, demo: &[u8]) -> Result<DemoHeader, DriverError> {
        self.demo.header(demo)
    }

    fn outline(&self, demo: &[u8]) -> Result<DemoOutline, DriverError> {
        self.demo.outline(demo)
    }

    fn decode(&self, demo: &[u8]) -> Result<DecodedDemo, DriverError> {
        self.demo.decode(demo)
    }
}

const DEMO: &[u8] = b"a demo";

fn import(store: &MemoryStore, driver_version: &'static str) -> Result<ImportOutcome, Problem> {
    let driver = BuiltBy {
        demo: Scripted(two_round_demo()),
        driver_version,
    };
    let drivers = ImportDrivers {
        demo: &driver,
        store: drivers_of(store),
        now: &|| Duration::ZERO,
    };
    import_demo(DEMO, &drivers, &mut Vec::new()).map(|imported| imported.outcome)
}

fn drivers_of(store: &MemoryStore) -> StoreDrivers<'_> {
    StoreDrivers {
        library: store,
        tables: store,
    }
}

fn match_id(store: &MemoryStore) -> MatchId {
    store.match_id(DEMO)
}

#[test]
fn an_imported_match_reads_back_from_the_library_as_it_was_decoded() {
    let store = MemoryStore::default();
    let outcome = import(&store, "1").expect("the demo is sound");
    let ImportOutcome::Stored(report) = outcome else {
        panic!("a new demo is stored, got {outcome:?}");
    };
    assert_eq!(
        (report.rounds, report.players, report.kills),
        (2, 4, 2),
        "the report counts what was stored"
    );
    let decoded = facts_of(two_round_demo()).0.expect("the demo is sound");
    let stored = stored_match(match_id(&store), drivers_of(&store), &mut Vec::new());
    assert_eq!(
        stored,
        Ok(decoded.clone()),
        "every table reads back as decoded"
    );
    let second_round = RoundRequest {
        match_id: match_id(&store),
        round: 2,
    };
    assert_eq!(
        stored_round(second_round, drivers_of(&store), &mut Vec::new()),
        Ok(decoded.ticks[1].clone()),
        "one round is read on its own"
    );
}

#[test]
fn importing_a_match_the_library_holds_does_nothing() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    assert_eq!(
        import(&store, "1"),
        Ok(ImportOutcome::AlreadyCurrent),
        "the same demo under the same driver build is already current"
    );
}

#[test]
fn a_match_decoded_by_another_driver_build_is_decoded_again() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let again = import(&store, "2").expect("the demo is sound");
    let ImportOutcome::Stored(report) = again else {
        panic!("a new driver build decodes the match again, got {again:?}");
    };
    assert!(
        report.demo.already_stored,
        "the demo itself is not stored twice"
    );
}

#[test]
fn tables_that_do_not_read_back_as_written_are_never_committed() {
    let store = MemoryStore {
        misreads: true,
        ..MemoryStore::default()
    };
    assert_eq!(
        import(&store, "1"),
        Err(Problem::StoredMatchDiffers),
        "a kill's headshot flag reads back inverted, so the import fails"
    );
    assert_eq!(
        store.manifest(match_id(&store)),
        Ok(None),
        "no manifest was written, so the match has no bundle"
    );
}

#[test]
fn a_match_the_library_does_not_hold_is_reported_as_damaged() {
    let store = MemoryStore::default();
    let mut diagnostics = Vec::new();
    assert_eq!(
        stored_match(MatchId([9; 32]), drivers_of(&store), &mut diagnostics),
        Err(Problem::StoredMatchDamaged),
        "a match without a manifest cannot be read"
    );
    assert!(
        diagnostics.iter().any(|said| said.contains("manifest")),
        "the diagnostics say what is missing, got {diagnostics:?}"
    );
}

#[test]
fn a_round_past_the_end_of_the_match_is_reported_as_damaged() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let third_round = RoundRequest {
        match_id: match_id(&store),
        round: 3,
    };
    assert_eq!(
        stored_round(third_round, drivers_of(&store), &mut Vec::new()),
        Err(Problem::StoredMatchDamaged),
        "the match has two rounds"
    );
}
