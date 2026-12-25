use csmango_engine::{
    DECODE_VERSION, DriverBuild, GameBuild, MatchId, Problem, RuleStamp, Standing, TableEntry,
    decode_stamp, manifest_from_json, manifest_json, new_manifest, standing,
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
    assert_eq!(read, Ok(manifest), "nothing is lost in the file");
    let broken = manifest_from_json("{ not json").map_err(|failure| failure.problem);
    assert_eq!(
        broken,
        Err(Problem::StoredMatchDamaged),
        "a broken file is a damaged stored match"
    );
}

fn stamp_of(key: &str, version: u32) -> RuleStamp {
    RuleStamp {
        key: key.to_owned(),
        version,
        limits: Vec::new(),
    }
}

#[test]
fn a_stored_match_stands_by_its_schema_then_its_decode_then_its_rules() {
    let stamp = decode_stamp(&BUILD, GameBuild(14169));
    let rules = [stamp_of("untraded_death", 1)];
    let mut manifest = new_manifest(MatchId([7; 32]), "de_mirage", stamp);
    manifest.rules = rules.to_vec();
    assert_eq!(standing(&manifest, &rules), Standing::Current);
    let newer_rule = [stamp_of("untraded_death", 2)];
    assert_eq!(
        standing(&manifest, &newer_rule),
        Standing::Reanalyze,
        "a rule the stored flags were not made by is run again, over the facts as they are"
    );
    let mut decoded_otherwise = manifest.clone();
    decoded_otherwise.decode.version = DECODE_VERSION + 1;
    assert_eq!(
        standing(&decoded_otherwise, &newer_rule),
        Standing::Redecode,
        "facts another decode version made are decoded again, whatever the rules"
    );
    let mut older_schema = decoded_otherwise;
    older_schema.schema_version = 0;
    assert_eq!(
        standing(&older_schema, &rules),
        Standing::Unreadable,
        "tables of another shape are not read at all"
    );
}

#[test]
fn another_parser_commit_or_driver_version_alone_leaves_a_match_current() {
    let stamp = decode_stamp(&BUILD, GameBuild(14169));
    let mut manifest = new_manifest(MatchId([7; 32]), "de_mirage", stamp);
    manifest.decode.parser_commit = "ffffff0".to_owned();
    manifest.decode.driver_version = "0.0.9".to_owned();
    assert_eq!(
        standing(&manifest, &[]),
        Standing::Current,
        "a parser that only learned a newer game decodes this demo as before"
    );
}

#[test]
fn a_manifest_from_before_the_decode_version_was_decoded_by_the_first() {
    let stamp = decode_stamp(&BUILD, GameBuild(14169));
    let manifest = new_manifest(MatchId([7; 32]), "de_mirage", stamp);
    let json = manifest_json(&manifest);
    let mut kept: serde_json::Value = serde_json::from_str(&json).expect("a manifest is JSON");
    let decode = kept["decode"].as_object_mut().expect("the decode stamp");
    assert!(decode.remove("version").is_some(), "the version is kept");
    let whole = kept.as_object_mut().expect("the manifest");
    assert!(whole.remove("flag_pass").is_some(), "the pass is kept");
    let read = manifest_from_json(&kept.to_string()).expect("an older manifest still reads");
    assert_eq!(read.decode.version, 1);
    assert_eq!(
        read.flag_pass, 0,
        "its flag tables are the pair the decode wrote"
    );
}
