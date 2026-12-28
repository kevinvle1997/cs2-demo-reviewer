use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use csmango_engine::{
    Bytes, DriverError, FileFacts, LibraryDriver, MatchId, PackLevel, StoredDemo, packing_of,
};

use crate::failure::damaged;
use crate::files::{
    check_stored_demo, compress_demo, file_facts, folders_in, make_folder, move_into_place,
    names_in, read_stored_demo, remove_file, remove_folder, size_if_present, text_if_present,
    unpack_demo, write_file,
};

const DEMOS: &str = "demos";
const BUNDLES: &str = "bundles";
const STAGING: &str = "staging";
const MANIFEST: &str = "manifest.json";
const DEMO_ENDING: &str = ".dem.zst";
/// The ending of the record beside a stored demo.
const RECORD_ENDING: &str = ".json";
/// The ending of a bundle folder's name while a newer bundle takes its
/// place. A match ID has no dot, so the folder is not listed as a match.
const SET_ASIDE: &str = "old";
/// The ending of a manifest's name until it takes the place of the one
/// in use.
const ARRIVING: &str = "new";

/// Staging left by a process that ended mid-import is removed once it is
/// this old. No import takes an hour, so nothing this old is still wanted.
const STALE_STAGING: Duration = Duration::from_secs(60 * 60);

/// Once the app's worker has ended, staging untouched this long is left
/// over: an import writes its files without a pause that long.
const LEFT_STAGING: Duration = Duration::from_secs(60);

/// Opens the library in a folder, making the folder if it is new. Staging is
/// inside the library so that a finished file moves into place by a rename
/// on one disk. Each process stages in a folder of its own, so two imports
/// of one demo at the same time never write the same file.
pub fn open_library(root: &Path) -> Result<Box<dyn LibraryDriver>, DriverError> {
    open_library_packing(root, PackLevel::default())
}

/// The library, packing new demos at the level Settings asks for.
pub fn open_library_packing(
    root: &Path,
    pack_level: PackLevel,
) -> Result<Box<dyn LibraryDriver>, DriverError> {
    for part in [DEMOS, BUNDLES, STAGING] {
        make_folder(&root.join(part))?;
    }
    let staging = root.join(STAGING);
    let own = staging.join(std::process::id().to_string());
    remove_stale_staging(&staging, STALE_STAGING, &own);
    Ok(Box::new(FolderLibrary {
        root: root.to_owned(),
        staging: own,
        pack_level,
    }))
}

fn remove_stale_staging(staging: &Path, older_than: Duration, own: &Path) {
    let Ok(left_behind) = std::fs::read_dir(staging) else {
        return;
    };
    for entry in left_behind.flatten() {
        let path = entry.path();
        let age = last_changed(&path).and_then(|changed| changed.elapsed().ok());
        if path != own && age.is_some_and(|age| age > older_than) {
            let _ = remove_folder(&path);
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// When anything in a process's staging last changed: the folder, the
/// files in it, and those of a bundle staged in it.
fn last_changed(path: &Path) -> Option<SystemTime> {
    let changed = std::fs::metadata(path)
        .and_then(|facts| facts.modified())
        .ok();
    let inside = std::fs::read_dir(path).into_iter().flatten().flatten();
    inside
        .filter_map(|entry| last_changed(&entry.path()))
        .chain(changed)
        .max()
}

struct FolderLibrary {
    root: PathBuf,
    staging: PathBuf,
    pack_level: PackLevel,
}

impl FolderLibrary {
    /// Files are spread over 256 folders by the first byte of the match ID,
    /// so that no folder grows to thousands of entries.
    fn shard(&self, part: &str, id: MatchId) -> PathBuf {
        let hex = id.hex();
        self.root.join(part).join(&hex[..2])
    }

    fn demo_file(&self, id: MatchId) -> PathBuf {
        self.shard(DEMOS, id).join(demo_name(id))
    }

    fn record_file(&self, id: MatchId) -> PathBuf {
        self.shard(DEMOS, id).join(record_name(id))
    }

    fn staged(&self, name: &str) -> PathBuf {
        self.staging.join(name)
    }
}

fn record_name(id: MatchId) -> String {
    format!("{}{RECORD_ENDING}", id.hex())
}

/// The demos of one shard that have no record beside them.
fn without_a_record(names: &[String]) -> Vec<MatchId> {
    let ids_ending =
        |ending: &'static str| names.iter().filter_map(move |name| id_of(name, ending));
    let recorded: HashSet<MatchId> = ids_ending(RECORD_ENDING).collect();
    ids_ending(DEMO_ENDING)
        .filter(|id| !recorded.contains(id))
        .collect()
}

fn id_of(name: &str, ending: &str) -> Option<MatchId> {
    name.strip_suffix(ending).and_then(MatchId::from_hex)
}

fn demo_name(id: MatchId) -> String {
    format!("{}{DEMO_ENDING}", id.hex())
}

/// The bundle folders of one shard. A replace that ended midway is ended
/// here, where every bundle folder is looked at anyway, and not in a walk
/// of its own each time a process opens the library.
fn bundles_in(shard: &Path) -> Result<Vec<PathBuf>, DriverError> {
    let folders = folders_in(shard)?;
    let set_aside: Vec<&PathBuf> = folders
        .iter()
        .filter(|folder| is_set_aside(folder))
        .collect();
    if set_aside.is_empty() {
        return Ok(folders);
    }
    for older in set_aside {
        end_replace(older);
    }
    folders_in(shard)
}

fn is_set_aside(folder: &Path) -> bool {
    let stem = folder.file_stem().and_then(|stem| stem.to_str());
    let is_of_a_match = stem.and_then(MatchId::from_hex).is_some();
    is_of_a_match && folder.extension().is_some_and(|ending| ending == SET_ASIDE)
}

/// With the newer bundle in its place, the older one is only left over.
/// Without, the older one goes back: a rename never replaces a folder that
/// holds anything, so a bundle another process has just committed stands.
fn end_replace(older: &Path) {
    let kept = older.with_extension("");
    let newer_is_in_place = kept.join(MANIFEST).is_file();
    if newer_is_in_place {
        let _ = remove_folder(older);
        return;
    }
    let _ = std::fs::rename(older, kept);
}

impl LibraryDriver for FolderLibrary {
    fn match_id(&self, demo: &[u8]) -> MatchId {
        MatchId(*blake3::hash(demo).as_bytes())
    }

    fn digest(&self, bytes: &[u8]) -> String {
        blake3::hash(bytes).to_hex().to_string()
    }

    fn stored_matches(&self) -> Result<Vec<MatchId>, DriverError> {
        let mut matches = Vec::new();
        for shard in folders_in(&self.root.join(BUNDLES))? {
            for bundle in bundles_in(&shard)? {
                let name = bundle.file_name().and_then(|name| name.to_str());
                let id = name.and_then(MatchId::from_hex);
                let committed = bundle.join(MANIFEST).is_file();
                // Anything else in the folder is not ours to list.
                matches.extend(id.filter(|_| committed));
            }
        }
        matches.sort_unstable();
        Ok(matches)
    }

    fn stored_demos(&self) -> Result<Vec<MatchId>, DriverError> {
        let mut demos = Vec::new();
        for shard in folders_in(&self.root.join(DEMOS))? {
            let names = names_in(&shard)?;
            demos.extend(names.iter().filter_map(|name| id_of(name, DEMO_ENDING)));
        }
        demos.sort_unstable();
        Ok(demos)
    }

    fn store_demo(&self, id: MatchId, demo: &[u8]) -> Result<StoredDemo, DriverError> {
        let kept = self.demo_file(id);
        if let Some(size) = size_if_present(&kept)? {
            return Ok(StoredDemo {
                size,
                already_stored: true,
            });
        }
        let arriving = self.staged(&demo_name(id));
        make_folder(&self.staging)?;
        let placed = compress_demo(demo, &arriving, self.pack_level)
            .and_then(|()| check_stored_demo(&arriving, id))
            .and_then(|()| move_into_place(&arriving, &kept));
        if placed.is_err() {
            // Most often the disk filled: what was written is given back.
            let _ = std::fs::remove_file(&arriving);
        }
        placed?;
        let size = size_if_present(&kept)?.ok_or_else(|| {
            damaged(
                &kept,
                "the stored demo is gone once it was moved into place",
            )
        })?;
        Ok(StoredDemo {
            size,
            already_stored: false,
        })
    }

    fn keep_demo_record(&self, id: MatchId, record: &str) -> Result<(), DriverError> {
        let kept = self.record_file(id);
        if size_if_present(&kept)?.is_some() {
            return Ok(());
        }
        // Written whole in staging and renamed into place, so a record is
        // never found half written.
        let arriving = self.staged(&record_name(id));
        make_folder(&self.staging)?;
        let placed = write_file(&arriving, record.as_bytes())
            .and_then(|()| move_into_place(&arriving, &kept));
        if placed.is_err() {
            let _ = std::fs::remove_file(&arriving);
        }
        placed
    }

    fn demo_record(&self, id: MatchId) -> Result<Option<String>, DriverError> {
        text_if_present(&self.record_file(id))
    }

    fn remove_demo(&self, id: MatchId) -> Result<(), DriverError> {
        remove_file(&self.demo_file(id))?;
        remove_file(&self.record_file(id))
    }

    fn remove_left_staging(&self) {
        remove_stale_staging(&self.root.join(STAGING), LEFT_STAGING, &self.staging);
    }

    fn demos_without_a_record(&self) -> Result<Vec<MatchId>, DriverError> {
        let mut demos = Vec::new();
        for shard in folders_in(&self.root.join(DEMOS))? {
            demos.extend(without_a_record(&names_in(&shard)?));
        }
        demos.sort_unstable();
        Ok(demos)
    }

    fn unpack_demo(&self, id: MatchId, to: &Path) -> Result<(), DriverError> {
        unpack_demo(&self.demo_file(id), to)
    }

    fn stored_demo(&self, id: MatchId) -> Result<Vec<u8>, DriverError> {
        read_stored_demo(&self.demo_file(id))
    }

    fn unpacked(&self, file: &[u8], limit: Bytes) -> Result<Vec<u8>, DriverError> {
        crate::unpack::unpacked(packing_of(file), file, limit)
    }

    fn bundle_folder(&self, id: MatchId) -> PathBuf {
        self.shard(BUNDLES, id).join(id.hex())
    }

    fn manifest(&self, id: MatchId) -> Result<Option<String>, DriverError> {
        text_if_present(&self.bundle_folder(id).join(MANIFEST))
    }

    fn staging_folder(&self, id: MatchId) -> Result<PathBuf, DriverError> {
        let folder = self.staged(&id.hex());
        remove_folder(&folder)?;
        make_folder(&folder)?;
        Ok(folder)
    }

    fn file_facts(&self, file: &Path) -> Result<FileFacts, DriverError> {
        file_facts(file)
    }

    fn commit_bundle(&self, id: MatchId, manifest: &str) -> Result<PathBuf, DriverError> {
        let staged = self.staged(&id.hex());
        let kept = self.bundle_folder(id);
        let older = kept.with_extension(SET_ASIDE);
        write_file(&staged.join(MANIFEST), manifest.as_bytes())?;
        // An older bundle is replaced whole. It is moved aside, and removed
        // only once the new one is in its place: whenever the process ends,
        // one whole bundle of the match is left, and `end_replace` puts it
        // where it belongs.
        let replaces = kept.is_dir();
        if replaces {
            remove_folder(&older)?;
            move_into_place(&kept, &older)?;
        }
        let moved = move_into_place(&staged, &kept);
        // Another process importing the same demo may have committed between
        // the two steps. Its bundle is of the same match, so it stands.
        let someone_else_committed = moved.is_err() && kept.join(MANIFEST).is_file();
        if someone_else_committed {
            remove_folder(&staged)?;
        } else if let Err(not_moved) = moved {
            if replaces {
                let _ = move_into_place(&older, &kept);
            }
            return Err(not_moved);
        }
        let _ = remove_folder(&older);
        Ok(kept)
    }

    fn replace_manifest(&self, id: MatchId, manifest: &str) -> Result<(), DriverError> {
        let kept = self.bundle_folder(id).join(MANIFEST);
        // Written whole beside the one in use, then renamed over it: a
        // rename puts one file in the place of another in one step.
        let arriving = kept.with_extension(ARRIVING);
        write_file(&arriving, manifest.as_bytes())?;
        move_into_place(&arriving, &kept)
    }

    fn remove_unnamed(&self, id: MatchId, named: &[String]) {
        let folder = self.bundle_folder(id);
        let Ok(names) = names_in(&folder) else {
            return;
        };
        let is_kept = |name: &String| name == MANIFEST || named.contains(name);
        for name in names.iter().filter(|name| !is_kept(name)) {
            let _ = std::fs::remove_file(folder.join(name));
        }
    }
}
