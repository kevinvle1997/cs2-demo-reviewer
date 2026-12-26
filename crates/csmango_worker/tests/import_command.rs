mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use common::{NOT_A_DEMO, Ran, VALVE_FIXTURE, run_worker, scratch_folder};

fn files_under(folder: &PathBuf) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn a_file_that_is_not_a_demo_is_refused_and_nothing_is_stored() {
    let library = scratch_folder("import_not_a_demo");
    let library_argument = library.to_string_lossy();
    let ran = run_worker(&["import", "--library", &library_argument, NOT_A_DEMO]);
    assert_eq!(ran.exit, ExitCode::FAILURE, "the import fails");
    assert!(
        ran.err.contains("Cargo.toml: That's not a CS2 demo."),
        "the file is refused in a sentence, got: {}",
        ran.err
    );
    assert_eq!(
        files_under(&library),
        Vec::<PathBuf>::new(),
        "the library holds no file"
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn importing_a_demo_stores_it_once_and_importing_it_again_does_nothing() {
    let library = scratch_folder("import_fixture");
    let library_argument = library.to_string_lossy();
    let import = ["import", "--library", &library_argument, VALVE_FIXTURE];
    let ran = run_worker(&import);
    assert_eq!(
        ran.exit,
        ExitCode::SUCCESS,
        "the import succeeds: {}",
        ran.err
    );
    assert_summary_and_log(&ran);
    assert_one_demo_and_one_bundle(&library);
    assert_the_record_names(&library, Path::new(VALVE_FIXTURE));
    let again = run_worker(&import);
    assert_eq!(again.exit, ExitCode::SUCCESS, "a second import succeeds");
    assert!(
        again.out.contains("Already in the library"),
        "and says the match is already there, got:\n{}",
        again.out
    );
    assert!(
        again.err.contains(r#""event":"demo_already_imported""#)
            && again.err.contains(r#""outcome":"skipped""#),
        "the skip is logged as one, got: {}",
        again.err
    );
}

fn assert_summary_and_log(ran: &Ran) {
    for expected in [
        "Map         de_mirage",
        "Stored      13 rounds, 10 players, 78 kills, 413470 tick rows",
        "Demo        80.3 MB, kept as ",
        "Tables      ",
        "Timings     read ",
        "Read back   round 1 in ",
    ] {
        assert!(
            ran.out.contains(expected),
            "the summary shows `{expected}`, got:\n{}",
            ran.out
        );
    }
    assert!(
        ran.err.contains(r#""event":"demo_imported""#) && ran.err.contains(r#""rounds":13"#),
        "one log line records the import, got: {}",
        ran.err
    );
}

fn assert_one_demo_and_one_bundle(library: &PathBuf) {
    let stored: Vec<String> = files_under(library)
        .iter()
        .filter_map(|file| file.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    for file in [
        "manifest.json",
        "players.parquet",
        "rounds.parquet",
        "kills.parquet",
        "ticks.parquet",
        "names.parquet",
        "damages.parquet",
        "shots.parquet",
        "blinds.parquet",
        "grenades.parquet",
        "grenade_paths.parquet",
        "bomb.parquet",
        "purchases.parquet",
        "findings.parquet",
        "metrics.parquet",
    ] {
        assert!(
            stored.iter().any(|name| name == file),
            "the bundle holds {file}, got {stored:?}"
        );
    }
    assert_eq!(
        stored.len(),
        17,
        "fifteen bundle files, the stored demo and its record, with nothing left in staging: \
         {stored:?}"
    );
}

fn assert_the_record_names(library: &PathBuf, read_from: &Path) {
    let is_record = |file: &&PathBuf| {
        let beside_a_demo = file.parent().and_then(|shard| shard.parent());
        beside_a_demo.is_some_and(|folder| folder.ends_with("demos"))
            && file.extension().is_some_and(|ending| ending == "json")
    };
    let files = files_under(library);
    let record = files.iter().find(is_record).expect("a record is kept");
    let kept = fs::read_to_string(record).expect("the record reads");
    let name = read_from.file_name().expect("a file name");
    assert!(
        kept.contains(&*name.to_string_lossy()) && kept.contains(r#""file_changed":"#),
        "the record names the file the demo was read from and when it changed, got {kept}"
    );
}

#[test]
fn with_lines_a_refused_file_is_one_failed_line_on_standard_output() {
    let library = scratch_folder("import_lines_not_a_demo");
    let library_argument = library.to_string_lossy();
    let ran = run_worker(&[
        "import",
        "--lines",
        "--library",
        &library_argument,
        NOT_A_DEMO,
    ]);
    assert_eq!(ran.exit, ExitCode::FAILURE, "the import fails");
    assert_eq!(
        ran.out, "{\"line\":\"failed\",\"problem\":{\"key\":\"not_a_demo\"}}\n",
        "the app reads the problem by its key"
    );
}

#[test]
#[ignore = "needs the fixture demos: cargo xtask fixtures"]
fn with_lines_an_import_names_each_stage_and_then_the_match() {
    let library = scratch_folder("import_lines_fixture");
    let library_argument = library.to_string_lossy();
    let arguments = [
        "import",
        "--library",
        &library_argument,
        "--lines",
        VALVE_FIXTURE,
    ];
    let first = run_worker(&arguments);
    assert_eq!(first.exit, ExitCode::SUCCESS, "got: {}", first.err);
    let lines: Vec<&str> = first.out.lines().collect();
    let stages: Vec<String> = ["store", "decode", "analyze", "write", "check"]
        .iter()
        .map(|stage| format!("{{\"line\":\"stage\",\"stage\":\"{stage}\"}}"))
        .collect();
    assert_eq!(lines[..5], stages[..], "the five stages in order");
    assert!(
        lines[5].starts_with("{\"line\":\"imported\",\"match_id\":\""),
        "then the match, got: {}",
        lines[5]
    );
    assert!(
        lines[5].ends_with("\"already_there\":false}"),
        "a match new to the library, got: {}",
        lines[5]
    );
    let second = run_worker(&arguments);
    let already = lines[5].replace("\"already_there\":false", "\"already_there\":true");
    assert_eq!(
        second.out.lines().collect::<Vec<_>>(),
        [already],
        "a match already stored is named at once, as already there, with no stage run"
    );
}

fn packed_demo(library: &PathBuf) -> PathBuf {
    let is_packed = |file: &PathBuf| file.to_string_lossy().ends_with(".dem.zst");
    let packed = files_under(library).into_iter().find(is_packed);
    packed.expect("the library keeps the demo packed")
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_packed_demo_is_unpacked_and_stored_as_the_same_match() {
    let first = scratch_folder("import_packed_source");
    let first_argument = first.to_string_lossy();
    let plain = run_worker(&["import", "--library", &first_argument, VALVE_FIXTURE]);
    assert_eq!(plain.exit, ExitCode::SUCCESS, "stored: {}", plain.err);
    let packed = packed_demo(&first);
    let second = scratch_folder("import_packed");
    let (second_argument, packed_argument) = (second.to_string_lossy(), packed.to_string_lossy());
    let ran = run_worker(&["import", "--library", &second_argument, &packed_argument]);
    assert_eq!(ran.exit, ExitCode::SUCCESS, "stored: {}", ran.err);
    assert_summary_and_log(&ran);
    let match_line = |ran: &Ran| {
        ran.out
            .lines()
            .find(|line| line.contains("Match"))
            .map(str::to_owned)
    };
    assert_eq!(
        match_line(&ran),
        match_line(&plain),
        "the packed file names the match its demo names"
    );
    assert_one_demo_and_one_bundle(&second);
    assert_the_record_names(&second, &packed);
}

fn import_with_settings(test: &str, settings: &Path) -> Ran {
    let library = scratch_folder(test).join("library");
    let library_argument = library.to_string_lossy();
    let settings_argument = settings.to_string_lossy();
    run_worker(&[
        "import",
        "--lines",
        "--library",
        &library_argument,
        "--settings",
        &settings_argument,
        NOT_A_DEMO,
    ])
}

#[test]
fn a_settings_file_that_is_not_there_means_the_default_thresholds() {
    let settings = scratch_folder("import_settings_missing").join("settings.json");
    let ran = import_with_settings("import_settings_missing_run", &settings);
    assert_eq!(
        ran.out, "{\"line\":\"failed\",\"problem\":{\"key\":\"not_a_demo\"}}\n",
        "the import goes on to the demo with the default thresholds"
    );
}

#[test]
fn a_settings_file_that_does_not_read_fails_the_import_and_never_uses_the_defaults() {
    let folder = scratch_folder("import_settings_unread");
    let not_json = folder.join("not-json.json");
    fs::write(&not_json, "{ not json").expect("the settings file is written");
    let a_folder = folder.join("a-folder.json");
    fs::create_dir_all(&a_folder).expect("a folder stands where the settings file should be");
    for (settings, what) in [(&not_json, "does not parse"), (&a_folder, "cannot be read")] {
        let ran = import_with_settings("import_settings_unread_run", settings);
        assert_eq!(
            ran.exit,
            ExitCode::FAILURE,
            "a file that {what} fails the run"
        );
        assert_eq!(
            ran.out, "{\"line\":\"failed\",\"problem\":{\"key\":\"settings_not_read\"}}\n",
            "a file that {what} is the settings problem, before any demo is read"
        );
        assert!(
            !ran.err.contains("not a CS2 demo"),
            "no demo is imported with the defaults when the file {what}, got: {}",
            ran.err
        );
    }
}
