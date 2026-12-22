//! Watched folders: every look lists each folder, and the demos that have
//! settled since the last look become jobs the app found by itself.

use std::path::PathBuf;

use csmango_engine::{
    FileSeen, FolderDriver, IndexDriver, JobRow, Problem, Reply, files_to_take, found_jobs,
};

pub struct WatchController<'a> {
    pub folders: &'a dyn FolderDriver,
    pub index: &'a dyn IndexDriver,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchScan {
    pub listed: Vec<FileSeen>,
    pub queued: Vec<JobRow>,
}

impl WatchController<'_> {
    pub fn look(
        &self,
        watched: &[PathBuf],
        before: &[FileSeen],
    ) -> Result<Reply<WatchScan>, Problem> {
        let listed: Vec<FileSeen> = watched
            .iter()
            .filter_map(|folder| self.folders.files_in(folder).ok())
            .flatten()
            .collect();
        let taken = self.index.taken_files()?;
        let settled = files_to_take(&listed, before, &taken);
        let known = self.index.jobs()?;
        let demos = settled.iter().map(|file| file.path.clone()).collect();
        let queued = found_jobs(demos, &known);
        for (job, file) in queued.iter().zip(&settled) {
            self.index.put_job(job)?;
            self.index.put_taken_file(file)?;
        }
        Ok(Reply::of(WatchScan { listed, queued }))
    }
}
