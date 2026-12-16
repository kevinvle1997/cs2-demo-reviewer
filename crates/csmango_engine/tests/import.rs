mod common;

use common::store::{MemoryStore, drivers_of, import, match_id};
use common::{eventful_demo, facts_of};
use csmango_engine::{
    ImportOutcome, LibraryDriver, MatchId, Problem, RoundRequest, stored_match, stored_round,
};

#[test]
fn an_imported_match_reads_back_from_the_library_as_it_was_decoded() {
    let store = MemoryStore::default();
    let outcome = import(&store, "1").expect("the demo is sound");
    let ImportOutcome::Stored(report) = outcome else {
        panic!("a new demo is stored, got {outcome:?}");
    };
    assert_eq!(
        (report.rounds, report.players, report.kills),
        (2, 4, 2),
        "the report counts what was stored"
    );
    let decoded = facts_of(eventful_demo()).0.expect("the demo is sound");
    assert_eq!(
        (
            decoded.events.grenades.len(),
            decoded.events.paths.tick.len()
        ),
        (1, 4),
        "the demo has a grenade with a flight, so the event tables are not empty"
    );
    let stored = stored_match(match_id(&store), drivers_of(&store), &mut Vec::new());
    assert_eq!(
        stored,
        Ok(decoded.clone()),
        "every table reads back as decoded"
    );
    let second_round = RoundRequest {
        match_id: match_id(&store),
        round: 2,
    };
    assert_eq!(
        stored_round(second_round, drivers_of(&store), &mut Vec::new()),
        Ok(decoded.ticks[1].clone()),
        "one round is read on its own"
    );
}

#[test]
fn importing_a_match_the_library_holds_does_nothing() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    assert_eq!(
        import(&store, "1"),
        Ok(ImportOutcome::AlreadyCurrent),
        "the same demo under the same driver build is already current"
    );
}

#[test]
fn a_stored_match_with_a_damaged_table_is_decoded_again_and_reads_whole() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ticks = store.bundle_folder(match_id(&store)).join("ticks.parquet");
    let second_round = store.files.borrow_mut().get_mut(&ticks).and_then(Vec::pop);
    assert!(second_round.is_some(), "the tick table loses a round");
    let again = import(&store, "1").expect("the demo is sound");
    assert!(
        matches!(again, ImportOutcome::Stored(_)),
        "a manifest whose files no longer match it does not keep the bundle, got {again:?}"
    );
    let decoded = facts_of(eventful_demo()).0.expect("the demo is sound");
    assert_eq!(
        stored_match(match_id(&store), drivers_of(&store), &mut Vec::new()),
        Ok(decoded),
        "the match is whole again"
    );
}

#[test]
fn a_match_decoded_by_another_driver_build_is_decoded_again() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let again = import(&store, "2").expect("the demo is sound");
    let ImportOutcome::Stored(report) = again else {
        panic!("a new driver build decodes the match again, got {again:?}");
    };
    assert!(
        report.demo.already_stored,
        "the demo itself is not stored twice"
    );
}

#[test]
fn tables_that_do_not_read_back_as_written_are_never_committed() {
    let store = MemoryStore {
        misreads: true,
        ..MemoryStore::default()
    };
    assert_eq!(
        import(&store, "1"),
        Err(Problem::StoredMatchDiffers),
        "a kill's headshot flag reads back inverted, so the import fails"
    );
    assert_eq!(
        store.manifest(match_id(&store)),
        Ok(None),
        "no manifest was written, so the match has no bundle"
    );
}

#[test]
fn a_match_the_library_does_not_hold_is_reported_as_damaged() {
    let store = MemoryStore::default();
    let mut diagnostics = Vec::new();
    assert_eq!(
        stored_match(MatchId([9; 32]), drivers_of(&store), &mut diagnostics),
        Err(Problem::StoredMatchDamaged),
        "a match without a manifest cannot be read"
    );
    assert!(
        diagnostics.iter().any(|said| said.contains("manifest")),
        "the diagnostics say what is missing, got {diagnostics:?}"
    );
}

#[test]
fn a_round_past_the_end_of_the_match_is_reported_as_damaged() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let third_round = RoundRequest {
        match_id: match_id(&store),
        round: 3,
    };
    assert_eq!(
        stored_round(third_round, drivers_of(&store), &mut Vec::new()),
        Err(Problem::StoredMatchDamaged),
        "the match has two rounds"
    );
}
