//! Runs the Steam helper, boiler-writter, which asks CS2's game coordinator
//! through the Steam client on this PC and writes its answer to a file.
//! While it runs, Steam counts the player as in CS2 for a few seconds.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use csmango_engine::{
    ArchiveFile, DriverError, GcAnswer, MatchCode, Reason, SteamId, SteamMatchDriver,
};

use crate::job::ends_with_the_app;
use crate::recorder::install_tools;
use crate::worker::without_a_console_window;

const HELPER_FOLDER: &str = "tools/boiler-writter";
const HELPER_PROGRAM: &str = if cfg!(windows) {
    "boiler-writter.exe"
} else {
    "boiler-writter"
};
const ANSWER_FILE: &str = "matches.info";
/// The helper waits a second before it asks and ten for the answer.
const HELPER_TIME_LIMIT: Duration = Duration::from_secs(60);
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
/// The helper's first line of output names the account it asked for.
const STEAM_ID_LINE: &str = "STEAMID:";

/// The helper's exit codes, from its `BoilerExitCode.h`.
const EXIT_DONE: i32 = 0;
const EXIT_GAME_COORDINATOR_BUSY: i32 = 4;
const EXIT_STEAM_RESTART: i32 = 5;
const EXIT_STEAM_NOT_RUNNING: i32 = 6;
const EXIT_SIGNED_OUT: i32 = 7;
const EXIT_NO_MATCHES: i32 = 8;

pub fn open_steam_match_driver(data_folder: &Path) -> Box<dyn SteamMatchDriver> {
    Box::new(SteamHelper {
        folder: data_folder.join(HELPER_FOLDER),
    })
}

struct SteamHelper {
    folder: PathBuf,
}

impl SteamMatchDriver for SteamHelper {
    fn platform(&self) -> Option<&'static str> {
        helper_platform()
    }

    fn is_installed(&self) -> bool {
        self.folder.join(HELPER_PROGRAM).is_file()
    }

    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError> {
        install_tools(&self.folder, files)?;
        may_run(&self.folder.join(HELPER_PROGRAM))
    }

    fn recent_matches(&self) -> Result<GcAnswer, DriverError> {
        self.run(&[])
    }

    fn one_match(&self, code: MatchCode) -> Result<GcAnswer, DriverError> {
        self.run(&[
            code.match_id.to_string(),
            code.outcome_id.to_string(),
            code.token.to_string(),
        ])
    }
}

impl SteamHelper {
    fn run(&self, asked: &[String]) -> Result<GcAnswer, DriverError> {
        let program = self.folder.join(HELPER_PROGRAM);
        if !program.is_file() {
            return Err(DriverError {
                reason: Reason::SteamHelperMissing,
            });
        }
        let answer = self.folder.join(ANSWER_FILE);
        let _ = fs::remove_file(&answer);
        let mut command = Command::new(&program);
        // The helper reads `steam_appid.txt` from the folder it runs in.
        command
            .arg(&answer)
            .args(asked)
            .current_dir(&self.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        without_a_console_window(&mut command);
        let mut helper = command
            .spawn()
            .map_err(|error| helper_failed(&format!("starting the Steam helper: {error}")))?;
        ends_with_the_app(&helper);
        let ended = ended_within(&mut helper, HELPER_TIME_LIMIT)?;
        let said = HelperSaid {
            exit_code: ended,
            output: output_of(&mut helper),
        };
        let end = helper_end(&said)?;
        let list = match end {
            HelperEnd::Written => fs::read(&answer)
                .map_err(|error| helper_failed(&format!("reading its answer: {error}")))?,
            HelperEnd::NoMatches => Vec::new(),
        };
        let _ = fs::remove_file(&answer);
        Ok(GcAnswer {
            steam_id: steam_id_in(&said.output),
            list,
        })
    }
}

/// The helper's exit code, or `None` when it ended with no code.
fn ended_within(helper: &mut Child, limit: Duration) -> Result<Option<i32>, DriverError> {
    let started = Instant::now();
    loop {
        let status = helper
            .try_wait()
            .map_err(|error| helper_failed(&format!("waiting for the Steam helper: {error}")))?;
        if let Some(status) = status {
            return Ok(status.code());
        }
        if started.elapsed() > limit {
            let _ = helper.kill();
            let _ = helper.wait();
            return Err(helper_failed(
                "the Steam helper ran past its time and was stopped",
            ));
        }
        thread::sleep(BETWEEN_LOOKS);
    }
}

fn output_of(helper: &mut Child) -> String {
    let mut output = String::new();
    if let Some(stdout) = helper.stdout.as_mut() {
        let _ = stdout.read_to_string(&mut output);
    }
    if let Some(stderr) = helper.stderr.as_mut() {
        let _ = stderr.read_to_string(&mut output);
    }
    output
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperSaid {
    pub exit_code: Option<i32>,
    pub output: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelperEnd {
    Written,
    NoMatches,
}

/// What the helper's exit says. Its own words, which may hold a path, go
/// only into the reason a failure carries.
pub fn helper_end(said: &HelperSaid) -> Result<HelperEnd, DriverError> {
    let reason = match said.exit_code {
        Some(EXIT_DONE) => return Ok(HelperEnd::Written),
        Some(EXIT_NO_MATCHES) => return Ok(HelperEnd::NoMatches),
        Some(EXIT_STEAM_NOT_RUNNING) => Reason::SteamNotRunning,
        Some(EXIT_SIGNED_OUT) => Reason::SteamSignedOut,
        Some(EXIT_GAME_COORDINATOR_BUSY) => Reason::GameCoordinatorBusy,
        Some(EXIT_STEAM_RESTART) => {
            Reason::SteamHelperFailed("Steam asked for the helper to be started by it".to_owned())
        }
        Some(code) => Reason::SteamHelperFailed(format!(
            "the Steam helper ended with {code}: {}",
            said.output.trim()
        )),
        None => Reason::SteamHelperFailed("the Steam helper was stopped".to_owned()),
    };
    Err(DriverError { reason })
}

pub fn steam_id_in(output: &str) -> Option<SteamId> {
    let line = output
        .lines()
        .find_map(|line| line.trim().strip_prefix(STEAM_ID_LINE))?;
    line.trim().parse().ok().map(SteamId)
}

fn helper_failed(said: &str) -> DriverError {
    DriverError {
        reason: Reason::SteamHelperFailed(said.to_owned()),
    }
}

/// The helper's build for this system, by the folder names of its package.
fn helper_platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("win32-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("macos", "x86_64") => Some("darwin-x64"),
        ("macos", "aarch64") => Some("darwin-arm64"),
        (_, _) => None,
    }
}

#[cfg(unix)]
fn may_run(program: &Path) -> Result<(), DriverError> {
    use std::os::unix::fs::PermissionsExt;
    /// Read and run for all, write for the owner.
    const RUNNABLE: u32 = 0o755;
    fs::set_permissions(program, fs::Permissions::from_mode(RUNNABLE))
        .map_err(|error| helper_failed(&format!("making the helper runnable: {error}")))
}

#[cfg(not(unix))]
fn may_run(_program: &Path) -> Result<(), DriverError> {
    Ok(())
}
