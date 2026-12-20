//! The slice 5 budget: the matches a library of 5,000 holds are listed
//! from its folders in under 50 ms, without opening a manifest.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use csmango_driver_library::open_library;
use csmango_engine::MatchId;

const MATCHES: u32 = 5_000;
const LIST_BUDGET: Duration = Duration::from_millis(50);

#[test]
#[ignore = "a timing check over 5,000 bundles: run it in release with --include-ignored"]
fn five_thousand_stored_matches_are_listed_inside_the_budget() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("big-library");
    let _ = std::fs::remove_dir_all(&root);
    let library = open_library(&root).expect("the library opens");
    for number in 0..MATCHES {
        let mut id = [0_u8; 32];
        id[..4].copy_from_slice(&number.wrapping_mul(2_654_435_761).to_be_bytes());
        let hex = MatchId(id).hex();
        // A committed bundle as the driver lays one out: its manifest is
        // what marks it whole.
        let bundle = root.join("bundles").join(&hex[..2]).join(&hex);
        std::fs::create_dir_all(&bundle).expect("the bundle folder is made");
        std::fs::write(bundle.join("manifest.json"), "{}").expect("the manifest is written");
    }
    let started = Instant::now();
    let stored = library.stored_matches().expect("the library is listed");
    let listed = started.elapsed();
    assert_eq!(stored.len(), 5_000, "every bundle is listed");
    assert!(listed < LIST_BUDGET, "listed in {listed:?}");
}
