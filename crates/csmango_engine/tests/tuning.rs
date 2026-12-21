mod common;

use std::time::Duration;

use common::store::{BuiltBy, MemoryStore, drivers_of, import, match_id};
use common::{Scripted, eventful_demo, facts_of};
use csmango_engine::{
    CatchUpOutcome, ImportDrivers, LibraryDriver, MatchAsk, MatchFacts, RULES, ThresholdOf, Tuning,
    UNTUNED, catch_up_match, manifest_from_json, manifest_json, open_match, rule_limits,
    rule_stamps, run_rules, settings_from_json, stale_matches, threshold_rows,
};

fn facts() -> MatchFacts {
    facts_of(eventful_demo())
        .0
        .expect("the demo passes the gate")
}

/// The first threshold of the rule list.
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

/// A threshold that changes what the rules find in the eventful demo
/// when it is moved to one end of its range.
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

fn catch_up(store: &MemoryStore, tuning: &Tuning) -> CatchUpOutcome {
    let driver = BuiltBy {
        demo: Scripted(eventful_demo()),
        driver_version: "1",
    };
    let drivers = ImportDrivers {
        demo: &driver,
        store: drivers_of(store),
        now: &|| Duration::ZERO,
        stage: &|_| {},
        tuning,
    };
    catch_up_match(match_id(store), &drivers, &mut Vec::new()).expect("the match catches up")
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
    assert!(!tuning.is_untuned());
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
    let settings = settings_from_json(&json);
    assert_eq!(
        settings.thresholds.value(threshold.rule, threshold.spec),
        threshold.spec.max
    );
    let untouched = settings_from_json("{}");
    assert!(
        untouched.thresholds.is_untuned(),
        "an older settings file has none"
    );
}

#[test]
fn every_rule_runs_with_one_limit_per_threshold_and_the_stamp_says_which() {
    let tuning = tuning_that_changes_findings();
    for rule in RULES {
        assert_eq!(
            rule_limits(*rule, &tuning).len(),
            rule.spec().thresholds.len(),
            "{}",
            rule.spec().key
        );
    }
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
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &tuning,
    };
    let open = open_match(ask, drivers_of(&store), &mut Vec::new()).expect("the match opens");
    assert_eq!(open.findings, run_rules(RULES, &facts(), &tuning).findings);
}

#[test]
fn a_stale_match_catches_up_by_running_the_rules_again_and_is_then_current() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let library: &dyn LibraryDriver = &store;
    assert_eq!(
        stale_matches(library, &UNTUNED, &mut Vec::new()),
        Ok(Vec::new()),
        "a fresh import is current"
    );
    let tuning = tuning_that_changes_findings();
    assert_eq!(
        stale_matches(library, &tuning, &mut Vec::new()),
        Ok(vec![match_id(&store)]),
        "a moved threshold makes it stale"
    );
    assert!(
        matches!(catch_up(&store, &tuning), CatchUpOutcome::Analyzed(_)),
        "same decode, so only the rules run"
    );
    assert_eq!(
        stale_matches(library, &tuning, &mut Vec::new()),
        Ok(Vec::new())
    );
    assert_eq!(catch_up(&store, &tuning), CatchUpOutcome::AlreadyCurrent);
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &tuning,
    };
    let open = open_match(ask, drivers_of(&store), &mut Vec::new()).expect("the match opens");
    assert_eq!(
        open.findings,
        run_rules(RULES, &facts(), &tuning).findings,
        "the rewritten bundle holds the tuned findings"
    );
}

#[test]
fn a_match_stored_by_an_older_schema_is_decoded_again_from_its_stored_demo() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let id = match_id(&store);
    let json = store.manifests.borrow().get(&id).cloned();
    let mut manifest = json
        .and_then(|json| manifest_from_json(&json))
        .expect("the import wrote a manifest");
    manifest.schema_version -= 1;
    store
        .manifests
        .borrow_mut()
        .insert(id, manifest_json(&manifest));
    assert_eq!(
        stale_matches(&store, &UNTUNED, &mut Vec::new()),
        Ok(vec![id]),
        "it is stale"
    );
    assert!(
        matches!(catch_up(&store, &UNTUNED), CatchUpOutcome::Decoded { .. }),
        "its tables cannot be read, so its demo is decoded again"
    );
    assert_eq!(
        stale_matches(&store, &UNTUNED, &mut Vec::new()),
        Ok(Vec::new())
    );
}
