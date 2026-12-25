use std::fs::{self, File, TryLockError};
use std::path::Path;

use csmango_engine::{DriverError, Reason};

const LOCK_FILE: &str = "csmango.lock";

pub struct InstanceLock {
    locked: Option<File>,
}

impl InstanceLock {
    pub fn is_held(&self) -> bool {
        self.locked.is_some()
    }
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
        return Ok(InstanceLock { locked: None });
    };
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock { locked: Some(file) }),
        Err(TryLockError::WouldBlock) => Err(DriverError {
            reason: Reason::AlreadyRunning,
        }),
        Err(TryLockError::Error(_)) => Ok(InstanceLock { locked: None }),
    }
}
