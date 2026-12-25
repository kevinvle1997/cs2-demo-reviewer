use std::fs::{self, File, TryLockError};
use std::path::Path;

use csmango_engine::{DriverError, Reason};

const LOCK_FILE: &str = "csmango.lock";

pub struct InstanceLock {
    _locked: Option<File>,
}

/// `AlreadyRunning` when another app holds the data folder: two apps on one
/// library would each restart the other's imports. A disk that cannot lock
/// files leaves the app unguarded rather than unusable.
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
