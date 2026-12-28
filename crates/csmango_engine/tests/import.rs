mod common;

use common::store::{
    MemoryStore, change_manifest, drivers_of, import, import_filtered, import_of, match_id,
    stored_manifest,
};
use common::{eventful_demo, facts_of};
use csmango_engine::{
    ImportChange, ImportFilter, ImportOutcome, ImportSkips, LibraryDriver, MatchAsk, MatchId,
    Problem, RoundRequest, SCHEMA_VERSION, SteamId, TableSpec, UNTUNED, open_match, stored_match,
    stored_round, stored_tables, text_number,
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
    let decoded = facts_of(eventful_demo()).expect("the demo is sound");
    assert_eq!(
        (
            decoded.events.grenades.len(),
            decoded.events.paths.tick.len()
        ),
        (1, 4),
        "the demo has a grenade with a flight, so the event tables are not empty"
    );
    let stored = stored_match(match_id(&store), drivers_of(&store));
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
        stored_round(second_round, drivers_of(&store)),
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
    let decoded = facts_of(eventful_demo()).expect("the demo is sound");
    assert_eq!(
        stored_match(match_id(&store), drivers_of(&store)),
        Ok(decoded),
        "the match is whole again"
    );
}

#[test]
fn a_match_another_decode_version_made_is_decoded_again() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    change_manifest(&store, |manifest| manifest.decode.version += 1);
    let again = import(&store, "1").expect("the demo is sound");
    let ImportOutcome::Stored(report) = again else {
        panic!("facts of another decode version are decoded again, got {again:?}");
    };
    assert!(
        report.demo.already_stored,
        "the demo itself is not stored twice"
    );
}

#[test]
fn a_match_another_driver_build_decoded_the_same_way_is_kept() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    assert_eq!(
        import(&store, "2"),
        Ok(ImportOutcome::AlreadyCurrent),
        "the driver's own version is a record: it does not say the facts would differ"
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
    let failed = stored_match(MatchId([9; 32]), drivers_of(&store)).expect_err("nothing is stored");
    assert_eq!(
        failed.problem,
        Problem::StoredMatchDamaged,
        "a match without a manifest cannot be read"
    );
    let said = failed.said.unwrap_or_default();
    assert!(
        said.contains("manifest"),
        "the system's text says what is missing, got {said:?}"
    );
}

#[test]
fn a_table_changed_on_the_disk_is_found_when_the_match_opens() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    assert!(
        open_match(ask, drivers_of(&store)).is_ok(),
        "the match opens as stored"
    );
    let mut files = store.files.borrow_mut();
    let (_, groups) = files.iter_mut().next().expect("a table is stored");
    groups.pop();
    drop(files);
    assert_eq!(
        open_match(ask, drivers_of(&store))
            .map(|_| ())
            .map_err(|failed| failed.problem),
        Err(Problem::StoredMatchDamaged),
        "a table that no longer has its digest is damage, not other numbers read as facts"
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
        stored_round(third_round, drivers_of(&store)).map_err(|failed| failed.problem),
        Err(Problem::StoredMatchDamaged),
        "the match has two rounds"
    );
}

/// The stored tables as they are declared: each file, and each column's
/// name, kind and packing.
fn declared_tables() -> String {
    let declared = |spec: &&TableSpec| format!("{} {:?}", spec.file, spec.columns);
    let tables: Vec<String> = stored_tables().iter().map(declared).collect();
    tables.join("\n")
}

#[test]
fn the_schema_version_is_raised_with_every_change_to_a_stored_table() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let named = stored_manifest(&store).tables;
    let named: Vec<String> = named.into_iter().map(|table| table.file).collect();
    let listed: Vec<&str> = stored_tables().iter().map(|spec| spec.file).collect();
    assert_eq!(
        named, listed,
        "every table of a stored match is in the list this test reads"
    );
    let now = (SCHEMA_VERSION, text_number(&declared_tables()));
    assert_eq!(
        now,
        (4, 254_478_070),
        "a stored table is declared otherwise than under this schema version. Raise \
         SCHEMA_VERSION in constants.rs, so that every stored match is decoded again, and put \
         the new pair here: {now:?}"
    );
}

#[test]
fn a_demo_this_import_stored_and_made_no_match_of_is_not_kept() {
    let store = MemoryStore::default();
    let mut demo = eventful_demo();
    demo.round_events.clear();
    let refused = import_of(&store, demo, "1");
    assert_eq!(
        refused,
        Err(Problem::DemoFailedChecks),
        "the gate refuses it"
    );
    assert!(
        store.demos.borrow().is_empty() && store.records.borrow().is_empty(),
        "the copy it stored is removed, so no hidden demo takes the disk"
    );
}

#[test]
fn a_demo_shorter_than_asked_or_without_me_is_skipped_and_not_kept() {
    let store = MemoryStore::default();
    let rounds = facts_of(eventful_demo()).expect("sound").rounds.len();
    let least_rounds = u16::try_from(rounds).expect("few") + 1;
    let short = ImportFilter {
        least_rounds,
        ..ImportFilter::default()
    };
    assert!(
        matches!(
            import_filtered(&store, short),
            Err(Problem::DemoTooShort { .. })
        ),
        "a match shorter than asked is skipped"
    );
    assert!(store.demos.borrow().is_empty(), "and its copy is not kept");
    let stranger = ImportFilter {
        only: Some(SteamId(76_561_190_000_000_000)),
        ..ImportFilter::default()
    };
    assert_eq!(
        import_filtered(&store, stranger),
        Err(Problem::DemoWithoutMe),
        "a match the user is not in is skipped"
    );
    let me = facts_of(eventful_demo()).expect("sound").players[0].steam_id;
    let mine = ImportFilter {
        only: Some(me),
        ..ImportFilter::default()
    };
    assert!(
        import_filtered(&store, mine).is_ok(),
        "a match the user played is imported"
    );
}

#[test]
fn skipping_matches_without_me_waits_until_the_app_knows_me() {
    let skips = ImportSkips {
        only_mine: true,
        ..ImportSkips::default()
    };
    assert_eq!(skips.filter(None).only, None, "no one is known yet");
    assert_eq!(
        skips.filter(Some(SteamId(7))).only,
        Some(SteamId(7)),
        "once known, only their matches"
    );
}

#[test]
fn a_demo_on_a_map_settings_skips_is_not_kept_and_the_file_names_the_map() {
    let map = facts_of(eventful_demo()).expect("sound").header.map;
    assert_eq!(map, "de_mirage", "the demo the test skips");
    let mut skips = ImportSkips::default();
    skips.change(ImportChange::SkipMap("de_mirage", true));
    skips.change(ImportChange::SkipMap("de_nuke", true));
    skips.change(ImportChange::SkipMap("de_nuke", false));
    let store = MemoryStore::default();
    assert_eq!(
        import_filtered(&store, skips.filter(None)),
        Err(Problem::DemoOnSkippedMap {
            map: "Mirage".to_owned()
        }),
        "a Mirage demo is skipped while Mirage is, and the sentence names it"
    );
    assert!(store.demos.borrow().is_empty(), "and its copy is not kept");
    let kept = serde_json::to_string(&skips).expect("writes");
    assert!(
        kept.contains(r#""skip_maps":["de_mirage"]"#),
        "the file names the map, not a number: {kept}"
    );
    let typed: ImportSkips =
        serde_json::from_str(r#"{"skip_maps":["de_mirage","de_cbble"]}"#).expect("reads");
    assert_eq!(
        typed.skip_maps.count(),
        1,
        "a map this build doesn't list is dropped"
    );
}
