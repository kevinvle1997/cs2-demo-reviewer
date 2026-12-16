use std::fs;
use std::path::PathBuf;

use csmango_driver_os::hold_instance_lock;
use csmango_engine::Reason;

#[test]
fn a_data_folder_has_one_app_at_a_time_and_is_free_again_when_that_app_ends() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("one_instance");
    let _ = fs::remove_dir_all(&folder);
    let first = hold_instance_lock(&folder).expect("the first app takes the folder");
    let second = hold_instance_lock(&folder).map(|_| ());
    assert_eq!(
        second.map_err(|error| error.reason),
        Err(Reason::AlreadyRunning),
        "a second app is told the folder is taken"
    );
    drop(first);
    assert!(
        hold_instance_lock(&folder).is_ok(),
        "once the first app is gone the folder is free"
    );
}
