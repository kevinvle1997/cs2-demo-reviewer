use std::fmt::Display;

use csmango_engine::{DriverError, Reason};

pub(crate) fn failed(doing: &str, error: &dyn Display) -> DriverError {
    DriverError {
        reason: Reason::DownloadFailed(format!("{doing}: {error}")),
    }
}
