use csmango_engine::{DriverError, Reason};

pub(crate) fn failed(doing: &str, error: &rusqlite::Error) -> DriverError {
    DriverError {
        reason: Reason::IndexFailed(format!("{doing}: {error}")),
    }
}

pub(crate) fn not_ours(column: usize, what: &'static str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, what.into())
}
