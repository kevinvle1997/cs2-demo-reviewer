use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::driver::SettingsDriver;
use crate::problem::Problem;

/// What a file of the user's holds. A file that was never written holds the
/// default. One this version cannot read is an error, since writing over it
/// would lose what the user wrote.
pub fn read_kept<T: DeserializeOwned + Default>(file: &dyn SettingsDriver) -> Result<T, Problem> {
    read_with(file, |json| {
        serde_json::from_str(json).map_err(|_| Problem::SettingsNotKept)
    })
}

pub fn change_kept<T: Serialize + DeserializeOwned + Default>(
    file: &dyn SettingsDriver,
    change: impl FnOnce(&mut T),
) -> Result<T, Problem> {
    let mut value = read_kept(file)?;
    change(&mut value);
    save_kept(&value, file)?;
    Ok(value)
}

pub(crate) fn read_with<T: Default>(
    file: &dyn SettingsDriver,
    parse: impl FnOnce(&str) -> Result<T, Problem>,
) -> Result<T, Problem> {
    let text = file.read()?;
    text.as_deref().map_or_else(|| Ok(T::default()), parse)
}

pub fn save_kept<T: Serialize>(value: &T, file: &dyn SettingsDriver) -> Result<(), Problem> {
    let json = serde_json::to_string_pretty(value).expect("user data holds only text and numbers");
    file.write(&json).map_err(Problem::from)
}

/// Whether a file of the user's still holds what some version wrote. Any
/// JSON does; a file a crash cut short or filled with zeros does not.
pub fn is_kept_text(text: &str) -> bool {
    serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
}
