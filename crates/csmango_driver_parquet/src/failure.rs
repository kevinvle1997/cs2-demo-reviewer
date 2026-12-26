use std::io;
use std::path::Path;

use csmango_engine::{DriverError, Reason, library_read_reason, library_write_reason};
use parquet::errors::ParquetError;

/// What a Parquet error means while writing: the disk refused, since the
/// columns were checked against the declaration before the first byte.
pub(crate) fn write_failure(file: &Path, error: &ParquetError) -> DriverError {
    let said = format!("writing {}: {error}", file.display());
    // A write the disk refused reaches the codec as the OS's own error.
    if let ParquetError::External(cause) = error
        && let Some(refused) = cause.downcast_ref::<io::Error>()
    {
        return DriverError {
            reason: library_write_reason(refused, said),
        };
    }
    let reason = Reason::LibraryWriteFailed(said);
    DriverError { reason }
}

pub(crate) fn read_failure(file: &Path, error: &ParquetError) -> DriverError {
    DriverError {
        reason: Reason::StoredMatchDamaged(format!("reading {}: {error}", file.display())),
    }
}

pub(crate) fn not_created(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: library_write_reason(error, format!("creating {}: {error}", file.display())),
    }
}

pub(crate) fn not_opened(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: library_read_reason(error, format!("opening {}: {error}", file.display())),
    }
}

/// A table handed over with columns other than the ones it declares is a
/// bug in the engine, not a failing disk.
pub(crate) fn not_as_declared(file: &Path) -> DriverError {
    DriverError {
        reason: Reason::Unclaimed(format!(
            "the table for {} does not hold the columns it declares",
            file.display()
        )),
    }
}

pub(crate) fn damage(what: &str) -> ParquetError {
    ParquetError::General(what.to_owned())
}
