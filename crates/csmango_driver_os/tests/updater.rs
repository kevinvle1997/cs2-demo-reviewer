use std::path::Path;

use csmango_driver_os::start_updater;
use csmango_engine::Reason;

#[test]
fn without_its_script_beside_the_program_the_updater_says_it_is_missing() {
    let started = start_updater().map_err(|error| error.reason);
    assert_eq!(
        started,
        Err(Reason::UpdaterMissing),
        "a missing script is reported as missing, not as one that failed to start"
    );
}

#[test]
fn the_windows_build_carries_the_script_the_app_starts() {
    let packed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging/windows")
        .join("Update CsMango.ps1");
    assert!(
        packed.is_file(),
        "CI copies packaging/windows next to csmango.exe, so the script must be there"
    );
}
