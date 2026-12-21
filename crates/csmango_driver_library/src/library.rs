use std::path::{Path, PathBuf};
use std::time::Duration;

use csmango_engine::{
    Bytes, DriverError, FileFacts, LibraryDriver, MatchId, StoredDemo, packing_of,
};

use crate::files::{
    check_stored_demo, compress_demo, file_facts, folders_in, make_folder, move_into_place,
    read_stored_demo, remove_folder, size_if_present, text_if_present, unpack_demo, write_file,
};

const DEMOS: &str = "demos";
const BUNDLES: &str = "bundles";
const STAGING: &str = "staging";
const MANIFEST: &str = "manifest.json";

/// Staging left by a process that ended mid-import is removed once it is
/// this old. No import takes an hour, so nothing this old is still wanted.
const STALE_STAGING: Duration = Duration::from_secs(60 * 60);

/// Opens the library in a folder, making the folder if it is new. Staging is
/// inside the library so that a finished file moves into place by a rename
/// on one disk. Each process stages in a folder of its own, so two imports
/// of one demo at the same time never write the same file.
pub fn open_library(root: &Path) -> Result<Box<dyn LibraryDriver>, DriverError> {
    for part in [DEMOS, BUNDLES, STAGING] {
        make_folder(&root.join(part))?;
    }
    let staging = root.join(STAGING);
    remove_stale_staging(&staging);
    Ok(Box::new(FolderLibrary {
        root: root.to_owned(),
        staging: staging.join(std::process::id().to_string()),
    }))
}

/// Best effort: staging that cannot be listed or removed is left for the
/// next time, and costs disk space only.
fn remove_stale_staging(staging: &Path) {
    let Ok(left_behind) = std::fs::read_dir(staging) else {
        return;
    };
    for entry in left_behind.flatten() {
        let age = entry
            .metadata()
            .and_then(|facts| facts.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok());
        if age.is_some_and(|age| age > STALE_STAGING) {
            let _ = remove_folder(&entry.path());
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

struct FolderLibrary {
    root: PathBuf,
    /// This process's own folder under staging, made when first used.
    staging: PathBuf,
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

    fn staged(&self, name: &str) -> PathBuf {
        self.staging.join(name)
    }
}

fn demo_name(id: MatchId) -> String {
    format!("{}.dem.zst", id.hex())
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
            for bundle in folders_in(&shard)? {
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
        compress_demo(demo, &arriving)?;
        check_stored_demo(&arriving, id)?;
        move_into_place(&arriving, &kept)?;
        Ok(StoredDemo {
            size: size_if_present(&kept)?.unwrap_or_default(),
            already_stored: false,
        })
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
        write_file(&staged.join(MANIFEST), manifest.as_bytes())?;
        // An older bundle is replaced whole. Between the two steps the match
        // has no bundle, which reads as not decoded yet, never as half of one.
        remove_folder(&kept)?;
        let moved = move_into_place(&staged, &kept);
        // Another process importing the same demo may have committed between
        // the two steps. Its bundle is of the same match, so it stands.
        let someone_else_committed = moved.is_err() && kept.join(MANIFEST).is_file();
        if someone_else_committed {
            remove_folder(&staged)?;
            return Ok(kept);
        }
        moved?;
        Ok(kept)
    }
}
