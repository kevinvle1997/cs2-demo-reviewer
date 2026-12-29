use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use csmango_engine::{
    Bytes, Column, DecodedDemo, DemoPacking, DemoRecord, DriverError, FileFacts, FileSeen,
    FlagMark, Groups, ImportDrivers, ImportFilter, ImportOutcome, IndexDriver, JobId, JobRow,
    LibraryDriver, Manifest, MatchAsk, MatchId, MatchRow, MatchStats, OpenMatch, Problem, Reason,
    RowGroup, SettingsDriver, StatTotal, SteamId, StoreDrivers, StoredDemo, TableDriver, TableRead,
    TableWrite, Tuning, UNTUNED, import_demo, manifest_from_json, manifest_json, open_match,
    packing_of,
};

use super::{Scripted, eventful_demo};

#[derive(Default)]
pub(crate) struct MemoryStore {
    pub(crate) demos: RefCell<Vec<MatchId>>,
    pub(crate) records: RefCell<BTreeMap<MatchId, String>>,
    /// What an import is told to keep beside the demo it stores.
    pub(crate) arriving: RefCell<Option<DemoRecord>>,
    pub(crate) manifests: RefCell<BTreeMap<MatchId, String>>,
    pub(crate) files: RefCell<BTreeMap<PathBuf, Vec<RowGroup>>>,
    pub(crate) misreads: bool,
    pub(crate) unpacked: RefCell<Vec<PathBuf>>,
    /// Every table file written, in order, so a test can say what a pass
    /// wrote and what it left alone.
    pub(crate) written: RefCell<Vec<PathBuf>>,
    /// A library that cannot put a new manifest in place.
    pub(crate) keeps_its_manifests: bool,
}

impl LibraryDriver for MemoryStore {
    fn match_id(&self, demo: &[u8]) -> MatchId {
        MatchId([demo.first().copied().unwrap_or(0); 32])
    }

    fn digest(&self, bytes: &[u8]) -> String {
        use std::hash::{DefaultHasher, Hash as _, Hasher as _};
        // Any change to the bytes changes the digest, as BLAKE3's would.
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        format!("digest {:016x}", hasher.finish())
    }

    fn stored_matches(&self) -> Result<Vec<MatchId>, DriverError> {
        Ok(self.manifests.borrow().keys().copied().collect())
    }

    fn stored_demos(&self) -> Result<Vec<MatchId>, DriverError> {
        Ok(self.demos.borrow().clone())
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

    fn keep_demo_record(&self, id: MatchId, record: &str) -> Result<(), DriverError> {
        let mut records = self.records.borrow_mut();
        records.entry(id).or_insert_with(|| record.to_owned());
        Ok(())
    }

    fn demo_record(&self, id: MatchId) -> Result<Option<String>, DriverError> {
        Ok(self.records.borrow().get(&id).cloned())
    }

    fn remove_demo(&self, id: MatchId) -> Result<(), DriverError> {
        self.demos.borrow_mut().retain(|kept| *kept != id);
        self.records.borrow_mut().remove(&id);
        Ok(())
    }

    fn remove_left_staging(&self) {}

    fn demos_without_a_record(&self) -> Result<Vec<MatchId>, DriverError> {
        let records = self.records.borrow();
        let demos = self.demos.borrow();
        let without = demos.iter().filter(|id| !records.contains_key(id));
        Ok(without.copied().collect())
    }

    fn unpack_demo(&self, _: MatchId, to: &Path) -> Result<(), DriverError> {
        self.unpacked.borrow_mut().push(to.to_path_buf());
        Ok(())
    }

    fn stored_demo(&self, id: MatchId) -> Result<Vec<u8>, DriverError> {
        let is_stored = self.demos.borrow().contains(&id);
        if !is_stored {
            return Err(DriverError {
                reason: Reason::StoredMatchDamaged("the demo is not stored".to_owned()),
            });
        }
        Ok(DEMO.to_vec())
    }

    fn unpacked(&self, file: &[u8], limit: Bytes) -> Result<Vec<u8>, DriverError> {
        let magic = match packing_of(file) {
            DemoPacking::Plain => 0,
            DemoPacking::Gzip => 2,
            DemoPacking::Bzip2 => 3,
            DemoPacking::Zstd => 4,
        };
        let demo = file.get(magic..).ok_or_else(|| DriverError {
            reason: Reason::PackedDemoBroken("shorter than its first bytes".to_owned()),
        })?;
        let kept = usize::try_from(limit.0 + 1).unwrap_or(usize::MAX);
        Ok(demo.iter().copied().take(kept).collect())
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

    fn file_facts(&self, file: &Path) -> Result<FileFacts, DriverError> {
        let files = self.files.borrow();
        let groups = files.get(file).ok_or_else(|| DriverError {
            reason: Reason::LibraryReadFailed(format!("{} is not there", file.display())),
        })?;
        Ok(FileFacts {
            bytes: groups.len() as u64,
            digest: format!("{groups:?}"),
        })
    }

    fn commit_bundle(&self, id: MatchId, manifest: &str) -> Result<PathBuf, DriverError> {
        let staged = self.staging_folder(id)?;
        let kept = self.bundle_folder(id);
        let mut files = self.files.borrow_mut();
        // The staged folder takes the place of the kept one, whole.
        files.retain(|file, _| !file.starts_with(&kept));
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

    fn replace_manifest(&self, id: MatchId, manifest: &str) -> Result<(), DriverError> {
        if self.keeps_its_manifests {
            return Err(DriverError {
                reason: Reason::LibraryWriteFailed("the manifest cannot be replaced".to_owned()),
            });
        }
        self.manifests.borrow_mut().insert(id, manifest.to_owned());
        Ok(())
    }

    fn remove_unnamed(&self, id: MatchId, named: &[String]) {
        let folder = self.bundle_folder(id);
        let is_named = |file: &Path| {
            let name = file.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| named.iter().any(|kept| kept == name))
        };
        let mut files = self.files.borrow_mut();
        files.retain(|file, _| !file.starts_with(&folder) || is_named(file));
    }
}

impl TableDriver for MemoryStore {
    fn write_table(&self, write: &TableWrite<'_>) -> Result<(), DriverError> {
        self.written.borrow_mut().push(write.file.to_owned());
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

pub(crate) const DEMO: &[u8] = b"a demo";

pub(crate) fn import(
    store: &MemoryStore,
    driver_version: &'static str,
) -> Result<ImportOutcome, Problem> {
    import_of(store, eventful_demo(), driver_version)
}

pub(crate) fn import_of(
    store: &MemoryStore,
    demo: DecodedDemo,
    driver_version: &'static str,
) -> Result<ImportOutcome, Problem> {
    import_with(
        store,
        &Scripted(demo, driver_version),
        ImportFilter::default(),
    )
}

/// The eventful demo, imported with what the user asked to skip.
pub(crate) fn import_filtered(
    store: &MemoryStore,
    filter: ImportFilter,
) -> Result<ImportOutcome, Problem> {
    import_with(store, &Scripted(eventful_demo(), "1"), filter)
}

fn import_with(
    store: &MemoryStore,
    driver: &Scripted,
    filter: ImportFilter,
) -> Result<ImportOutcome, Problem> {
    let arriving = store.arriving.borrow().clone();
    let drivers = ImportDrivers {
        demo: driver,
        store: drivers_of(store),
        now: &|| Duration::ZERO,
        stage: &|_| {},
        tuning: &UNTUNED,
        filter,
        record: arriving.as_ref(),
    };
    import_demo(DEMO, &drivers)
        .map(|imported| imported.outcome)
        .map_err(Problem::from)
}

pub(crate) fn drivers_of(store: &MemoryStore) -> StoreDrivers<'_> {
    StoreDrivers {
        library: store,
        tables: store,
    }
}

pub(crate) fn match_id(store: &MemoryStore) -> MatchId {
    store.match_id(DEMO)
}

pub(crate) fn stored_manifest(store: &MemoryStore) -> Manifest {
    let json = store.manifests.borrow().get(&match_id(store)).cloned();
    json.and_then(|json| manifest_from_json(&json).ok())
        .expect("the import wrote a manifest")
}

/// The stored match as another build or another day left it.
pub(crate) fn change_manifest(store: &MemoryStore, change: impl FnOnce(&mut Manifest)) {
    let mut manifest = stored_manifest(store);
    change(&mut manifest);
    let json = manifest_json(&manifest);
    store.manifests.borrow_mut().insert(match_id(store), json);
}

/// The names of the files in the stored match's folder.
pub(crate) fn bundle_files(store: &MemoryStore) -> Vec<String> {
    let folder = store.bundle_folder(match_id(store));
    let files = store.files.borrow();
    let in_folder = files.keys().filter(|file| file.starts_with(&folder));
    in_folder
        .filter_map(|file| Some(file.file_name()?.to_str()?.to_owned()))
        .collect()
}

pub(crate) fn open_imported(store: &MemoryStore, tuning: &Tuning) -> OpenMatch {
    let ask = MatchAsk {
        match_id: match_id(store),
        tuning,
    };
    open_match(ask, drivers_of(store)).expect("the match is stored")
}

/// Fixture 1, imported into a fresh store and opened untuned.
pub(crate) fn opened() -> OpenMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    open_imported(&store, &UNTUNED)
}

#[derive(Default)]
pub(crate) struct MemoryIndex {
    pub(crate) matches: RefCell<Vec<MatchRow>>,
    pub(crate) jobs: RefCell<Vec<JobRow>>,
    pub(crate) taken: RefCell<Vec<FileSeen>>,
    pub(crate) marks: RefCell<Vec<FlagMark>>,
    pub(crate) stats: RefCell<Vec<(MatchId, MatchStats)>>,
}

impl IndexDriver for MemoryIndex {
    fn put_match(&self, row: &MatchRow) -> Result<(), DriverError> {
        let mut matches = self.matches.borrow_mut();
        let earlier = matches
            .iter()
            .position(|held| held.match_id == row.match_id);
        match earlier {
            Some(place) => {
                let added = matches[place].added;
                matches[place] = MatchRow {
                    added,
                    ..row.clone()
                };
            }
            None => matches.push(row.clone()),
        }
        Ok(())
    }

    fn remove_match(&self, id: MatchId) -> Result<(), DriverError> {
        self.matches.borrow_mut().retain(|row| row.match_id != id);
        self.marks.borrow_mut().retain(|mark| mark.match_id != id);
        self.stats.borrow_mut().retain(|(held, _)| *held != id);
        Ok(())
    }

    fn put_stats(&self, id: MatchId, stats: &MatchStats) -> Result<(), DriverError> {
        let mut kept = self.stats.borrow_mut();
        kept.retain(|(held, _)| *held != id);
        kept.push((id, stats.clone()));
        Ok(())
    }

    /// As the index sums them: over the matches, apart by kind and by the
    /// stamp of the rule that measured the kind.
    fn stat_totals(&self, player: SteamId) -> Result<Vec<StatTotal>, DriverError> {
        let mut totals: Vec<StatTotal> = Vec::new();
        for (_, stats) in self.stats.borrow().iter() {
            let theirs = stats.measured.iter().filter(|stat| stat.steam_id == player);
            for stat in theirs {
                let made = stats.made_with.iter().find(|made| made.rule == stat.rule);
                let stamp = made.map(|made| made.stamp.clone()).unwrap_or_default();
                let same = |total: &StatTotal| total.kind == stat.kind && total.stamp == stamp;
                let at = totals.iter().position(same).unwrap_or_else(|| {
                    totals.push(StatTotal {
                        kind: stat.kind,
                        stamp,
                        part: 0,
                        whole: 0,
                        matches: 0,
                    });
                    totals.len() - 1
                });
                totals[at].part += u64::from(stat.part);
                totals[at].whole += u64::from(stat.whole);
                totals[at].matches += 1;
            }
        }
        Ok(totals)
    }

    fn put_marks(&self, id: MatchId, marks: &[FlagMark]) -> Result<(), DriverError> {
        let mut kept = self.marks.borrow_mut();
        kept.retain(|mark| mark.match_id != id);
        kept.extend(marks.iter().cloned());
        Ok(())
    }

    fn marks_of(&self, player: SteamId) -> Result<Vec<FlagMark>, DriverError> {
        let marks = self.marks.borrow();
        Ok(marks
            .iter()
            .filter(|mark| mark.steam_id == player)
            .cloned()
            .collect())
    }

    fn matches(&self) -> Result<Vec<MatchRow>, DriverError> {
        let mut rows = self.matches.borrow().clone();
        rows.sort_by_key(|row| std::cmp::Reverse(row.added));
        Ok(rows)
    }

    fn put_job(&self, job: &JobRow) -> Result<(), DriverError> {
        let mut jobs = self.jobs.borrow_mut();
        jobs.retain(|held| held.id != job.id);
        jobs.push(job.clone());
        jobs.sort_by_key(|held| held.id);
        Ok(())
    }

    fn remove_job(&self, id: JobId) -> Result<(), DriverError> {
        self.jobs.borrow_mut().retain(|held| held.id != id);
        Ok(())
    }

    fn jobs(&self) -> Result<Vec<JobRow>, DriverError> {
        Ok(self.jobs.borrow().clone())
    }

    fn taken_files(&self) -> Result<Vec<FileSeen>, DriverError> {
        Ok(self.taken.borrow().clone())
    }

    fn put_taken_file(&self, file: &FileSeen) -> Result<(), DriverError> {
        let mut taken = self.taken.borrow_mut();
        if !taken.contains(file) {
            taken.push(file.clone());
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct MemoryFile(pub(crate) RefCell<Option<String>>);

impl SettingsDriver for MemoryFile {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, text: &str) -> Result<(), DriverError> {
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }

    fn set_aside(&self) -> Result<(), DriverError> {
        *self.0.borrow_mut() = None;
        Ok(())
    }
}
