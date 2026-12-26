use std::io;
use std::path::Path;

use csmango_engine::{DriverError, Reason, library_read_reason, library_write_reason};

pub(crate) fn write_failed(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: library_write_reason(error, format!("writing {}: {error}", file.display())),
    }
}

pub(crate) fn read_failed(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: library_read_reason(error, format!("reading {}: {error}", file.display())),
    }
}

/// A stored demo that is not there was removed by hand, or was never
/// stored in this library: either way, only the demo itself brings it back.
pub(crate) fn stored_demo_unread(file: &Path, error: &io::Error) -> DriverError {
    if error.kind() == io::ErrorKind::NotFound {
        return DriverError {
            reason: Reason::StoredDemoMissing(format!("reading {}: {error}", file.display())),
        };
    }
    read_failed(file, error)
}

pub(crate) fn damaged(file: &Path, what: &str) -> DriverError {
    DriverError {
        reason: Reason::StoredMatchDamaged(format!("{}: {what}", file.display())),
    }
}
