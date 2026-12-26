//! Watched folders: every look lists each folder, and the demos that have
//! settled since the last look become jobs the app found by itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use csmango_engine::{
    FileSeen, FolderDriver, IndexDriver, JobRow, Language, Message, Problem, Reply, files_to_take,
    found_jobs, is_archive_name, words_in,
};

pub struct WatchController<'a> {
    pub folders: &'a dyn FolderDriver,
    pub index: &'a dyn IndexDriver,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchScan {
    pub listed: Vec<FileSeen>,
    pub queued: Vec<JobRow>,
    /// Folders that could not be listed this look, such as one on a drive
    /// that is not connected. The other folders are still looked in.
    pub unlisted: Vec<PathBuf>,
}

impl WatchController<'_> {
    pub fn look(
        &self,
        watched: &[PathBuf],
        before: &[FileSeen],
    ) -> Result<Reply<WatchScan>, Problem> {
        let mut listed = Vec::new();
        let mut unlisted = Vec::new();
        for folder in watched {
            match self.folders.files_in(folder) {
                Ok(files) => listed.extend(files),
                Err(_) => unlisted.push(folder.clone()),
            }
        }
        let taken = self.index.taken_files()?;
        let settled = files_to_take(&listed, before, &taken);
        let known = self.index.jobs()?;
        let demos = settled.iter().map(|file| file.path.clone()).collect();
        let queued = found_jobs(demos, &known);
        for (job, file) in queued.iter().zip(&settled) {
            self.index.put_job(job)?;
            self.index.put_taken_file(file)?;
        }
        let unlisted_said = unlisted.iter().map(PathBuf::as_path).map(unlisted_sentence);
        let archives = listed
            .iter()
            .filter(|file| is_archive_name(&file.path))
            .count();
        let archives_said = (archives > 0).then(|| archives_sentence(archives));
        Ok(Reply {
            sentences: unlisted_said.chain(archives_said).collect(),
            value: WatchScan {
                listed,
                queued,
                unlisted,
            },
        })
    }
}

fn archives_sentence(count: usize) -> String {
    words_in(Language::English).sentence(&Message {
        key: "watched_archives_not_opened".to_owned(),
        facts: BTreeMap::from([("count".to_owned(), count.to_string())]),
    })
}

fn unlisted_sentence(folder: &Path) -> String {
    words_in(Language::English).sentence(&Message {
        key: "watched_folder_unlisted".to_owned(),
        facts: BTreeMap::from([("folder".to_owned(), folder.display().to_string())]),
    })
}
