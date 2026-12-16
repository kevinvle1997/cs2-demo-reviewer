use std::fs::{self, File, TryLockError};
use std::path::Path;

use csmango_engine::{DriverError, Reason};

const LOCK_FILE: &str = "csmango.lock";

/// Held by the one app that has a data folder. The system lets go of it
/// when the app ends, however it ends.
pub struct InstanceLock {
    _locked: Option<File>,
}

/// Takes a data folder for this app. `AlreadyRunning` when another app
/// has it: two apps on one library would each restart the other's
/// imports. A disk that cannot lock files leaves the app unguarded
/// rather than unusable.
pub fn hold_instance_lock(data_folder: &Path) -> Result<InstanceLock, DriverError> {
    let opened = fs::create_dir_all(data_folder).and_then(|()| {
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(data_folder.join(LOCK_FILE))
    });
    let Ok(file) = opened else {
        return Ok(InstanceLock { _locked: None });
    };
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock {
            _locked: Some(file),
        }),
        Err(TryLockError::WouldBlock) => Err(DriverError {
            reason: Reason::AlreadyRunning,
        }),
        Err(TryLockError::Error(_)) => Ok(InstanceLock { _locked: None }),
    }
}
