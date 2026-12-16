use std::io;
use std::path::Path;

use csmango_engine::{DriverError, Reason};

pub(crate) fn write_failed(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: Reason::LibraryWriteFailed(format!("writing {}: {error}", file.display())),
    }
}

pub(crate) fn read_failed(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: Reason::LibraryReadFailed(format!("reading {}: {error}", file.display())),
    }
}

pub(crate) fn damaged(file: &Path, what: &str) -> DriverError {
    DriverError {
        reason: Reason::StoredMatchDamaged(format!("{}: {what}", file.display())),
    }
}
