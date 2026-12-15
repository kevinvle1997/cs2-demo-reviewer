use std::fmt::Display;

use csmango_engine::{DriverError, Reason};

/// Every failure means the same to the user: the file did not arrive. The
/// network's or the archive's own text goes to the diagnostics.
pub(crate) fn failed(doing: &str, error: &dyn Display) -> DriverError {
    DriverError {
        reason: Reason::DownloadFailed(format!("{doing}: {error}")),
    }
}
