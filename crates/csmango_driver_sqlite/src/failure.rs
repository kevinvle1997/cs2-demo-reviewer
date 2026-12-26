use csmango_engine::{DriverError, Reason};
use rusqlite::ErrorCode;

pub(crate) fn failed(doing: &str, error: &rusqlite::Error) -> DriverError {
    let said = format!("{doing}: {error}");
    let code = error.sqlite_error_code();
    let is_damaged = matches!(
        code,
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    );
    if is_damaged {
        return DriverError {
            reason: Reason::IndexDamaged(said),
        };
    }
    if code == Some(ErrorCode::DiskFull) {
        return DriverError {
            reason: Reason::LibraryFull(said),
        };
    }
    DriverError {
        reason: Reason::IndexFailed(said),
    }
}

pub(crate) fn damaged(what: String) -> DriverError {
    DriverError {
        reason: Reason::IndexDamaged(what),
    }
}

pub(crate) fn not_set_aside(file: &std::path::Path, error: &std::io::Error) -> DriverError {
    DriverError {
        reason: Reason::IndexFailed(format!("setting {} aside: {error}", file.display())),
    }
}

pub(crate) fn not_ours(column: usize, what: &'static str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, what.into())
}
