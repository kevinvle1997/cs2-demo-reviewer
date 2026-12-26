use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::driver::SettingsDriver;
use crate::problem::{Problem, UserFile};

/// A kind of the user's files, and what the user is told when one does not
/// read.
pub trait Kept: DeserializeOwned + Default {
    const FILE: UserFile;
}

fn not_read<T: Kept>() -> Problem {
    Problem::UserFileNotRead { file: T::FILE }
}

/// What a file of the user's holds. A file that was never written holds the
/// default. One this version cannot read is an error, since writing over it
/// would lose what the user wrote.
pub fn read_kept<T: Kept>(file: &dyn SettingsDriver) -> Result<T, Problem> {
    let text = file.read().map_err(|_| not_read::<T>())?;
    text.as_deref().map_or_else(|| Ok(T::default()), parse_kept)
}

fn parse_kept<T: Kept>(json: &str) -> Result<T, Problem> {
    serde_json::from_str(json).map_err(|_| not_read::<T>())
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeptRead<T> {
    pub value: T,
    /// Why the file was set aside on the way, for the user.
    pub set_aside: Option<Problem>,
}

/// What a file of the user's holds, with a file that is there but is not
/// JSON this version reads set aside first, whole, for an empty one.
/// Refusing every change to it would throw away all the user does next,
/// and writing over it would lose what it held.
pub fn read_kept_or_set_aside<T: Kept>(file: &dyn SettingsDriver) -> Result<KeptRead<T>, Problem> {
    let text = file.read().map_err(|_| not_read::<T>())?;
    let parsed = text.as_deref().map_or_else(|| Ok(T::default()), parse_kept);
    match parsed {
        Ok(value) => Ok(KeptRead {
            value,
            set_aside: None,
        }),
        Err(_) => {
            file.set_aside()?;
            Ok(KeptRead {
                value: T::default(),
                set_aside: Some(Problem::UserFileSetAside { file: T::FILE }),
            })
        }
    }
}

pub fn change_kept<T: Serialize + Kept>(
    file: &dyn SettingsDriver,
    change: impl FnOnce(&mut T),
) -> Result<KeptRead<T>, Problem> {
    let mut read = read_kept_or_set_aside(file)?;
    change(&mut read.value);
    save_kept(&read.value, file)?;
    Ok(read)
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
