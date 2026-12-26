mod common;

use std::time::Duration;

use common::store::{
    MemoryStore, bundle_files, change_manifest, drivers_of, import, match_id, open_imported,
    stored_manifest,
};
use common::{Scripted, eventful_demo, facts_of};
use csmango_engine::{
    CatchUpOutcome, Failed, ImportDrivers, MODEL_STAMP, MatchFacts, PLACES_STAMP, Problem, RULES,
    ThresholdOf, Tuning, UNTUNED, WEAPONS_STAMP, catch_up_match, is_shared_stamp, peek_limits,
    rule_stamps, run_rules, settings_from_json, stored_match, threshold_rows,
};

fn facts() -> MatchFacts {
    facts_of(eventful_demo()).expect("the demo passes the gate")
}

fn first_threshold() -> ThresholdOf {
    let row = threshold_rows(RULES, &UNTUNED)
        .into_iter()
        .next()
        .expect("the rules declare thresholds");
    ThresholdOf {
        rule: row.rule,
        spec: row.spec,
    }
}

fn tuning_that_changes_findings() -> Tuning {
    let facts = facts();
    let at_defaults = run_rules(RULES, &facts, &UNTUNED).findings;
    let ends = |row: &csmango_engine::ThresholdRow| {
        let threshold = ThresholdOf {
            rule: row.rule,
            spec: row.spec,
        };
        [row.spec.min, row.spec.max].map(|value| {
            let mut tuning = Tuning::default();
            tuning.set(threshold, value);
            tuning
        })
    };
    threshold_rows(RULES, &UNTUNED)
        .iter()
        .flat_map(ends)
        .find(|tuning| run_rules(RULES, &facts, tuning).findings != at_defaults)
        .expect("some threshold changes what the eventful demo flags")
}

fn try_catch_up(store: &MemoryStore, tuning: &Tuning) -> Result<CatchUpOutcome, Failed> {
    let driver = Scripted(eventful_demo(), "1");
    let drivers = ImportDrivers {
        demo: &driver,
        store: drivers_of(store),
        now: &|| Duration::ZERO,
        stage: &|_| {},
        tuning,
        record: None,
    };
    catch_up_match(match_id(store), &drivers)
}

fn catch_up(store: &MemoryStore, tuning: &Tuning) -> CatchUpOutcome {
    try_catch_up(store, tuning).expect("the match catches up")
}

/// The names of the table files written since the store was last asked.
fn written_since(store: &MemoryStore) -> Vec<String> {
    let written = std::mem::take(&mut *store.written.borrow_mut());
    let name = |file: &std::path::PathBuf| Some(file.file_name()?.to_str()?.to_owned());
    written.iter().filter_map(name).collect()
}

#[test]
fn a_moved_threshold_is_kept_inside_its_range_and_forgotten_at_its_default() {
    let threshold = first_threshold();
    let spec = threshold.spec;
    let mut tuning = Tuning::default();
    tuning.set(threshold, spec.max + 1000.0);
    assert_eq!(
        tuning.value(threshold.rule, spec),
        spec.max,
        "held to the top"
    );
    tuning.set(threshold, f32::NAN);
    assert_eq!(
        tuning.value(threshold.rule, spec),
        spec.default,
        "a value that is no number is the default"
    );
    assert!(tuning.is_untuned(), "and moving to the default forgets it");
    tuning.set(threshold, spec.min);
    assert!(!tuning.is_untuned(), "a value off the default is kept");
    tuning.forget();
    assert_eq!(
        tuning,
        Tuning::default(),
        "forgetting equals a fresh tuning"
    );
}

#[test]
fn thresholds_are_kept_in_the_settings_file_and_a_hand_edited_one_is_held_to_its_range() {
    let threshold = first_threshold();
    let json = format!(
        r#"{{"thresholds": {{"{}.{}": 1e9}}}}"#,
        threshold.rule, threshold.spec.key
    );
    let settings = settings_from_json(&json).expect("the settings read");
    assert_eq!(
        settings.thresholds.value(threshold.rule, threshold.spec),
        threshold.spec.max,
        "a hand-edited value past the top is held to the top"
    );
    let untouched = settings_from_json("{}").expect("an empty settings file reads");
    assert!(
        untouched.thresholds.is_untuned(),
        "an older settings file has none"
    );
}

#[test]
fn the_model_is_stamped_with_the_peek_limits_it_is_built_with() {
    let model_of = |tuning: &Tuning| {
        let stamps = rule_stamps(RULES, tuning);
        let model = stamps.into_iter().find(|stamp| stamp.key == MODEL_STAMP);
        model.expect("the model has a stamp")
    };
    let limits = peek_limits(&UNTUNED);
    assert_eq!(
        model_of(&UNTUNED).limits,
        [limits.wide_units, limits.back_seconds],
        "every rule reads the peeks these two limits find"
    );
    let moved = threshold_rows(RULES, &UNTUNED)
        .into_iter()
        .filter(|row| row.rule == "peeks")
        .map(|row| {
            let mut tuning = Tuning::default();
            let threshold = ThresholdOf {
                rule: row.rule,
                spec: row.spec,
            };
            tuning.set(threshold, row.spec.max);
            model_of(&tuning)
        });
    for stamp in moved {
        assert_ne!(
            stamp,
            model_of(&UNTUNED),
            "a moved peek limit is another model"
        );
    }
}

#[test]
fn the_stamps_that_are_no_rules_are_told_apart_from_the_rules() {
    let stamps = rule_stamps(RULES, &UNTUNED);
    let shared = stamps.iter().filter(|stamp| is_shared_stamp(&stamp.key));
    let shared: Vec<&str> = shared.map(|stamp| stamp.key.as_str()).collect();
    assert_eq!(shared, [PLACES_STAMP, MODEL_STAMP, WEAPONS_STAMP]);
    assert_eq!(
        stamps.len(),
        RULES.len() + shared.len(),
        "every other stamp is a rule's"
    );
}

#[test]
fn the_rule_stamps_say_which_thresholds_the_rules_ran_with() {
    let tuning = tuning_that_changes_findings();
    assert_ne!(
        rule_stamps(RULES, &tuning),
        rule_stamps(RULES, &UNTUNED),
        "a moved threshold makes stored findings stale"
    );
}

#[test]
fn a_match_opens_with_the_findings_of_the_thresholds_it_is_asked_with() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let tuning = tuning_that_changes_findings();
    let open = open_imported(&store, &tuning);
    assert_eq!(
        open.findings,
        run_rules(RULES, &facts(), &tuning).findings,
        "the findings are those of the tuned thresholds"
    );
}

#[test]
fn a_stale_match_catches_up_by_running_the_rules_again_and_is_then_current() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    assert_eq!(
        catch_up(&store, &UNTUNED),
        CatchUpOutcome::AlreadyCurrent,
        "a fresh import is current"
    );
    let tuning = tuning_that_changes_findings();
    assert!(
        matches!(catch_up(&store, &tuning), CatchUpOutcome::Analyzed(_)),
        "a moved threshold makes it stale, and with the same decode only the rules run"
    );
    assert_eq!(
        catch_up(&store, &tuning),
        CatchUpOutcome::AlreadyCurrent,
        "once caught up it is current"
    );
    let open = open_imported(&store, &tuning);
    assert_eq!(
        open.findings,
        run_rules(RULES, &facts(), &tuning).findings,
        "the rewritten bundle holds the tuned findings"
    );
}

/// A catch-up that makes the flags again, and is asserted to do only that.
fn make_the_flags_again(store: &MemoryStore, tuning: &Tuning) {
    let outcome = catch_up(store, tuning);
    assert!(
        matches!(outcome, CatchUpOutcome::Analyzed(_)),
        "the flags are made again over the stored facts, got {outcome:?}"
    );
}

#[test]
fn making_the_flags_again_writes_the_two_flag_tables_and_no_fact_table() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let facts_before = stored_match(match_id(&store), drivers_of(&store));
    written_since(&store);
    make_the_flags_again(&store, &tuning_that_changes_findings());
    assert_eq!(
        written_since(&store),
        ["findings.1.parquet", "metrics.1.parquet"],
        "the pass writes a new pair of flag tables beside the pair in use, and nothing else"
    );
    let files = bundle_files(&store);
    let manifest = stored_manifest(&store);
    let named = manifest.tables.iter();
    let named: Vec<&str> = named.map(|table| table.file.as_str()).collect();
    assert!(
        named.contains(&"findings.1.parquet") && named.contains(&"metrics.1.parquet"),
        "the manifest names the new pair, got {named:?}"
    );
    assert_eq!(
        files.len(),
        named.len(),
        "the pair it took the place of is gone: {files:?}"
    );
    assert!(
        !files.iter().any(|file| file == "findings.parquet"),
        "{files:?}"
    );
    assert_eq!(
        stored_match(match_id(&store), drivers_of(&store)),
        facts_before,
        "the facts read as before"
    );
}

#[test]
fn a_later_pass_writes_a_pair_of_its_own_and_never_over_the_pair_in_use() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    make_the_flags_again(&store, &tuning_that_changes_findings());
    written_since(&store);
    make_the_flags_again(&store, &UNTUNED);
    assert_eq!(
        written_since(&store),
        ["findings.2.parquet", "metrics.2.parquet"],
        "the second pass has its own number"
    );
    assert_eq!(
        open_imported(&store, &UNTUNED).findings,
        run_rules(RULES, &facts(), &UNTUNED).findings,
        "and the match opens from the pair of the last pass"
    );
}

#[test]
fn a_pass_that_ends_before_its_manifest_is_in_place_leaves_the_match_as_it_was() {
    let store = MemoryStore {
        keeps_its_manifests: true,
        ..MemoryStore::default()
    };
    import(&store, "1").expect("the demo is sound");
    let before = stored_manifest(&store);
    let tuning = tuning_that_changes_findings();
    assert_eq!(
        try_catch_up(&store, &tuning).map_err(|failed| failed.problem),
        Err(Problem::LibraryWriteFailed),
        "the manifest could not be put in place"
    );
    assert_eq!(
        stored_manifest(&store),
        before,
        "the match has the manifest it had"
    );
    assert!(
        bundle_files(&store).len() > before.tables.len(),
        "the new pair is left in the folder, named by nothing"
    );
    assert_eq!(
        open_imported(&store, &UNTUNED).findings,
        run_rules(RULES, &facts(), &UNTUNED).findings,
        "and it opens from the pair it names"
    );
    let mended = MemoryStore {
        keeps_its_manifests: false,
        ..store
    };
    make_the_flags_again(&mended, &tuning);
    assert_eq!(
        bundle_files(&mended).len(),
        before.tables.len(),
        "the next pass writes over what was left and leaves no file unnamed"
    );
    assert_eq!(catch_up(&mended, &tuning), CatchUpOutcome::AlreadyCurrent);
}

#[test]
fn a_match_stored_by_an_older_schema_is_decoded_again_from_its_stored_demo() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    change_manifest(&store, |manifest| manifest.schema_version -= 1);
    assert!(
        matches!(catch_up(&store, &UNTUNED), CatchUpOutcome::Decoded { .. }),
        "an older schema is stale, and its tables cannot be read, so its demo is decoded again"
    );
    assert_eq!(
        catch_up(&store, &UNTUNED),
        CatchUpOutcome::AlreadyCurrent,
        "once decoded again it is current"
    );
}

#[test]
fn a_match_another_decode_version_made_opens_as_it_is_and_is_decoded_again() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let tuning = tuning_that_changes_findings();
    assert!(matches!(
        catch_up(&store, &tuning),
        CatchUpOutcome::Analyzed(_)
    ));
    change_manifest(&store, |manifest| manifest.decode.version += 1);
    assert_eq!(
        open_imported(&store, &tuning).findings,
        run_rules(RULES, &facts(), &tuning).findings,
        "until its turn comes it opens, with today's flags over the facts it has"
    );
    assert!(
        matches!(catch_up(&store, &tuning), CatchUpOutcome::Decoded { .. }),
        "the catch-up decodes its demo again"
    );
    let manifest = stored_manifest(&store);
    assert_eq!(
        manifest.flag_pass, 0,
        "a decode writes the first pair again"
    );
    assert!(
        !bundle_files(&store)
            .iter()
            .any(|file| file == "findings.1.parquet"),
        "and nothing of the bundle before is left"
    );
    assert_eq!(catch_up(&store, &tuning), CatchUpOutcome::AlreadyCurrent);
}
