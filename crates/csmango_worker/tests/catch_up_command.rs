mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

use common::{Ran, VALVE_FIXTURE, run_worker, scratch_folder};
use csmango_engine::{WorkerLine, worker_line_from};

fn match_id_in(out: &str) -> String {
    out.lines()
        .find_map(|line| line.trim().strip_prefix("Match"))
        .map(|id| id.trim().to_owned())
        .expect("the import names the match")
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_moved_threshold_makes_a_stored_match_catch_up_once() {
    let folder = scratch_folder("catch_up_fixture");
    let library = folder.join("library");
    let library = library.to_string_lossy();
    let settings = folder.join("settings.json");
    let settings_argument = settings.to_string_lossy();
    let import = ["import", "--library", &library, VALVE_FIXTURE];
    let imported = run_worker(&import);
    assert_eq!(imported.exit, ExitCode::SUCCESS, "{}", imported.err);
    let match_id = match_id_in(&imported.out);
    let catch_up = [
        "catch-up",
        "--library",
        &library,
        "--settings",
        &settings_argument,
        &match_id,
    ];
    let current = run_worker(&catch_up);
    assert!(
        current.out.contains("Already current"),
        "no settings file means the defaults the import used, got:\n{}",
        current.out
    );
    fs::write(
        &settings,
        r#"{"thresholds": {"untraded_death.trade_window": 2.0}}"#,
    )
    .expect("the settings file is written");
    let match_folder = match_folder_in(&folder.join("library"), &match_id);
    let before = files_in(&match_folder);
    assert_rules_ran_again(&run_worker(&catch_up));
    assert_only_the_flags_were_written(&before, &files_in(&match_folder));
    let again = run_worker(&catch_up);
    assert!(again.out.contains("Already current"), "got:\n{}", again.out);
}

/// The folder of the one match the library holds.
fn match_folder_in(library: &Path, match_id: &str) -> PathBuf {
    let shards = fs::read_dir(library.join("bundles")).expect("the library keeps its matches");
    let shards = shards.map(|shard| shard.expect("a folder is listed").path());
    let folder = shards.map(|shard| shard.join(match_id));
    let mut folder = folder.filter(|folder| folder.is_dir());
    folder.next().expect("the match has a folder")
}

/// Each file of a folder with its size and when it was last written.
fn files_in(folder: &Path) -> BTreeMap<String, (u64, SystemTime)> {
    let listed = fs::read_dir(folder).expect("the match's folder is listed");
    let file = |entry: std::io::Result<fs::DirEntry>| {
        let entry = entry.expect("a file is listed");
        let facts = entry.metadata().expect("a file has its facts");
        let written = facts.modified().expect("a file says when it was written");
        let name = entry.file_name().to_string_lossy().into_owned();
        (name, (facts.len(), written))
    };
    listed.map(file).collect()
}

/// A catch-up for moved limits writes the two flag tables beside the pair
/// in use and a manifest, and no table of facts.
fn assert_only_the_flags_were_written(
    before: &BTreeMap<String, (u64, SystemTime)>,
    after: &BTreeMap<String, (u64, SystemTime)>,
) {
    let of_the_pass = ["findings.1.parquet", "metrics.1.parquet"];
    let of_the_import = ["findings.parquet", "metrics.parquet"];
    for (name, written) in before {
        let is_a_fact_table = !of_the_import.contains(&name.as_str()) && name != "manifest.json";
        if is_a_fact_table {
            assert_eq!(
                after.get(name),
                Some(written),
                "{name} holds facts, and was written or removed"
            );
        }
    }
    let names: Vec<&str> = after.keys().map(String::as_str).collect();
    let new: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !before.contains_key(*name))
        .collect();
    assert_eq!(
        new, of_the_pass,
        "the pass writes its two tables and nothing else"
    );
    assert!(
        of_the_import.iter().all(|name| !names.contains(name)),
        "the pair the import wrote is removed once the manifest names the new one: {names:?}"
    );
    assert!(
        before.len() > 4,
        "the match has its fact tables: {before:?}"
    );
}

fn assert_rules_ran_again(ran: &Ran) {
    assert_eq!(ran.exit, ExitCode::SUCCESS, "{}", ran.err);
    assert!(
        ran.out.contains("Rules ran again over the stored tables"),
        "got:\n{}",
        ran.out
    );
    assert!(
        ran.err.contains(r#""event":"match_analyzed_again""#),
        "got: {}",
        ran.err
    );
}

#[test]
fn a_worker_given_many_matches_says_how_each_ended_in_order_and_one_failure_stops_none() {
    let folder = scratch_folder("catch_up_many");
    let library = folder.join("library");
    let library = library.to_string_lossy();
    let not_stored = "ab".repeat(32);
    let catch_up = [
        "catch-up",
        "--lines",
        "--library",
        &library,
        "not-a-match-id",
        &not_stored,
        &not_stored,
    ];
    let ran = run_worker(&catch_up);
    let verdicts: Vec<WorkerLine> = ran
        .out
        .lines()
        .filter_map(worker_line_from)
        .filter(|line| {
            matches!(
                line,
                WorkerLine::Imported { .. } | WorkerLine::Failed { .. }
            )
        })
        .collect();
    assert_eq!(
        verdicts.len(),
        3,
        "one verdict for each match, after a first that failed:\n{}",
        ran.out
    );
    assert_eq!(
        ran.exit,
        ExitCode::FAILURE,
        "a run where a match failed ends as failed"
    );
}
