//! Watched folders: every look lists each folder, and the demos that have
//! settled since the last look become jobs the app found by itself.

use std::path::PathBuf;

use csmango_engine::{
    FileSeen, FolderDriver, IndexDriver, JobRow, Problem, Reply, Settings, SettingsDriver,
    WatchChange, files_to_take, found_jobs, problem_from, read_settings, save_settings,
    watch_changed,
};

/// One look in the watched folders.
pub struct WatchController<'a> {
    pub folders: &'a dyn FolderDriver,
    pub index: &'a dyn IndexDriver,
}

/// What a look found: every file listed, to compare the next look with,
/// and the jobs it queued.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchScan {
    pub listed: Vec<FileSeen>,
    pub queued: Vec<JobRow>,
}

impl WatchController<'_> {
    /// `before` is what the last look listed. A folder that cannot be
    /// listed, gone or unplugged, is passed over until it is back.
    pub fn look(
        &self,
        watched: &[PathBuf],
        before: &[FileSeen],
    ) -> Result<Reply<WatchScan>, Problem> {
        let mut diagnostics = Vec::new();
        let listed: Vec<FileSeen> = watched
            .iter()
            .filter_map(|folder| self.folders.files_in(folder).ok())
            .flatten()
            .collect();
        let mut failed = |error| problem_from(error, &mut diagnostics);
        let taken = self.index.taken_files().map_err(&mut failed)?;
        let settled = files_to_take(&listed, before, &taken);
        let known = self.index.jobs().map_err(&mut failed)?;
        let demos = settled.iter().map(|file| file.path.clone()).collect();
        let queued = found_jobs(demos, &known);
        for (job, file) in queued.iter().zip(&settled) {
            self.index.put_job(job).map_err(&mut failed)?;
            self.index.put_taken_file(file).map_err(&mut failed)?;
        }
        Ok(Reply::of(WatchScan { listed, queued }))
    }
}

/// The user changes which folders are watched, in Settings.
pub struct WatchSettingsController<'a> {
    pub settings: &'a dyn SettingsDriver,
}

impl WatchSettingsController<'_> {
    /// Keeps the change and returns the settings as they now are.
    pub fn change(&self, change: WatchChange) -> Result<Reply<Settings>, Problem> {
        // Settings have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut settings = read_settings(self.settings, &mut diagnostics)?;
        settings.watch = watch_changed(settings.watch, change);
        save_settings(&settings, self.settings, &mut diagnostics)?;
        Ok(Reply::of(settings))
    }
}
