use std::path::{Path, PathBuf};

use csmango_engine::{DriverError, FileFacts, LibraryDriver, MatchId, StoredDemo};

use crate::files::{
    check_stored_demo, compress_demo, file_facts, folders_in, make_folder, move_into_place,
    remove_folder, size_if_present, text_if_present, write_file,
};

const DEMOS: &str = "demos";
const BUNDLES: &str = "bundles";
const STAGING: &str = "staging";
const MANIFEST: &str = "manifest.json";

/// Opens the library in a folder, making the folder if it is new. Staging is
/// inside the library so that a finished file moves into place by a rename
/// on one disk.
pub fn open_library(root: &Path) -> Result<Box<dyn LibraryDriver>, DriverError> {
    for part in [DEMOS, BUNDLES, STAGING] {
        make_folder(&root.join(part))?;
    }
    Ok(Box::new(FolderLibrary {
        root: root.to_owned(),
    }))
}

struct FolderLibrary {
    root: PathBuf,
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
        self.root.join(STAGING).join(name)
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
        compress_demo(demo, &arriving)?;
        check_stored_demo(&arriving, id)?;
        move_into_place(&arriving, &kept)?;
        Ok(StoredDemo {
            size: size_if_present(&kept)?.unwrap_or_default(),
            already_stored: false,
        })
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
        move_into_place(&staged, &kept)?;
        Ok(kept)
    }
}
