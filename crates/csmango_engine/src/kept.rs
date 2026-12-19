//! What the user writes is kept in small text files beside the settings,
//! one per kind, each read and replaced whole. None of it is worked out
//! from a demo, so nothing that rebuilds the library touches it.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::driver::{SettingsDriver, problem_from};
use crate::problem::Problem;

/// What a file holds. A file that was never written holds the default.
/// One this version cannot read is an error, since writing over it would
/// lose what the user wrote.
pub(crate) fn read_kept<T: DeserializeOwned + Default>(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<T, Problem> {
    let kept = driver
        .read()
        .map_err(|error| problem_from(error, diagnostics))?;
    let Some(json) = kept else {
        return Ok(T::default());
    };
    serde_json::from_str(&json).map_err(|error| {
        diagnostics.push(error.to_string());
        Problem::SettingsNotKept
    })
}

pub(crate) fn save_kept<T: Serialize>(
    kept: &T,
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    let json = serde_json::to_string_pretty(kept).expect("user data holds only text and numbers");
    driver
        .write(&json)
        .map_err(|error| problem_from(error, diagnostics))
}
