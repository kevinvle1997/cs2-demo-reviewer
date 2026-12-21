use std::path::{Path, PathBuf};
use std::process::Command;

use csmango_engine::{DriverError, Reason};

/// The script beside the app that fetches the newest build and swaps it in.
/// It ships in `packaging/windows`.
const UPDATE_SCRIPT: &str = "Update CsMango.ps1";

/// Starts the update script beside this program in a console window of its
/// own, where it says what it finds. The script closes the app itself, and
/// only once a newer build is downloaded.
pub fn start_updater() -> Result<(), DriverError> {
    let script = script_beside_the_app()?;
    if !script.is_file() {
        return Err(not_started(&script, &"the file is not there"));
    }
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
    command.arg(&script).arg("-FromApp");
    in_a_console_window_of_its_own(&mut command);
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| not_started(&script, &error))
}

fn script_beside_the_app() -> Result<PathBuf, DriverError> {
    let app =
        std::env::current_exe().map_err(|error| not_started(Path::new(UPDATE_SCRIPT), &error))?;
    let folder = app
        .parent()
        .ok_or_else(|| not_started(Path::new(UPDATE_SCRIPT), &"the app has no folder"))?;
    Ok(folder.join(UPDATE_SCRIPT))
}

fn not_started(script: &Path, error: &dyn std::fmt::Display) -> DriverError {
    DriverError {
        reason: Reason::UpdaterNotStarted(format!("starting {}: {error}", script.display())),
    }
}

#[cfg(windows)]
fn in_a_console_window_of_its_own(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NEW_CONSOLE` from the Windows process creation flags.
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    command.creation_flags(CREATE_NEW_CONSOLE);
}

#[cfg(not(windows))]
fn in_a_console_window_of_its_own(_command: &mut Command) {}
