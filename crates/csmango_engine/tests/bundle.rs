use csmango_engine::{
    DriverBuild, GameBuild, MatchId, TableEntry, decode_stamp, is_current, manifest_from_json,
    manifest_json, new_manifest,
};

const BUILD: DriverBuild = DriverBuild {
    driver_version: "0.1.0",
    parser_commit: "2e83bd2",
};

#[test]
fn a_match_id_reads_back_from_its_hex() {
    let id = MatchId([0xab; 32]);
    assert_eq!(id.hex().len(), 64, "32 bytes are 64 hex digits");
    assert_eq!(
        MatchId::from_hex(&id.hex()),
        Some(id),
        "the hex names the same match"
    );
    assert_eq!(
        MatchId::from_hex("not a match id"),
        None,
        "anything else is no match id"
    );
}

#[test]
fn a_manifest_reads_back_as_it_was_written() {
    let stamp = decode_stamp(&BUILD, GameBuild(14169));
    let mut manifest = new_manifest(MatchId([7; 32]), "de_mirage", stamp);
    manifest.tables.push(TableEntry {
        file: "ticks.parquet".to_owned(),
        columns: vec!["tick".to_owned(), "x".to_owned()],
        rows: 413_690,
        bytes: 2_700_000,
        digest: "00ff".to_owned(),
    });
    let read = manifest_from_json(&manifest_json(&manifest));
    assert_eq!(read, Some(manifest), "nothing is lost in the file");
    assert_eq!(
        manifest_from_json("{ not json"),
        None,
        "a broken file is no manifest"
    );
}

#[test]
fn a_stored_match_is_stale_once_the_parser_or_the_game_build_differs() {
    let stamp = decode_stamp(&BUILD, GameBuild(14169));
    let manifest = new_manifest(MatchId([7; 32]), "de_mirage", stamp.clone());
    assert!(
        is_current(&manifest, &stamp),
        "the same parser on the same build"
    );
    let newer_parser = DriverBuild {
        parser_commit: "ffffff0",
        ..BUILD
    };
    assert!(
        !is_current(&manifest, &decode_stamp(&newer_parser, GameBuild(14169))),
        "a new parser commit decodes again"
    );
    let mut older_schema = manifest.clone();
    older_schema.schema_version = 0;
    assert!(
        !is_current(&older_schema, &stamp),
        "an older schema is written again"
    );
}
