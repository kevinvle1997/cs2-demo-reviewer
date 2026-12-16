use csmango_engine::{DriverError, Reason};

/// Every SQLite failure means the same to the user: the index cannot be
/// used. SQLite's own text goes to the diagnostics.
pub(crate) fn failed(doing: &str, error: &rusqlite::Error) -> DriverError {
    DriverError {
        reason: Reason::IndexFailed(format!("{doing}: {error}")),
    }
}

/// A stored value that is not what this driver writes.
pub(crate) fn not_ours(column: usize, what: &'static str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, what.into())
}
