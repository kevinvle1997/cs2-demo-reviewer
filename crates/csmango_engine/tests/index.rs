mod common;

use common::store::{MemoryIndex, MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    IndexDriver, IndexDrivers, IndexPlan, IndexRequest, MatchId, MatchRow, Problem, Score,
    StoredStamp, UnixMillis, index_match, plan_index, refresh_index,
};

fn drivers<'a>(store: &'a MemoryStore, index: &'a MemoryIndex) -> IndexDrivers<'a> {
    IndexDrivers {
        store: drivers_of(store),
        index,
    }
}

fn stamp(id: u8, digest: &str) -> StoredStamp {
    StoredStamp {
        match_id: MatchId([id; 32]),
        manifest_digest: digest.to_owned(),
    }
}

fn row(id: u8, digest: &str) -> MatchRow {
    MatchRow {
        match_id: MatchId([id; 32]),
        map: "de_mirage".to_owned(),
        game_build: csmango_engine::GameBuild(1),
        rounds: 2,
        score: Score::default(),
        players: 4,
        kills: 2,
        manifest_digest: digest.to_owned(),
        added: UnixMillis(5),
    }
}

#[test]
fn a_match_is_listed_with_what_its_bundle_says() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let request = IndexRequest {
        match_id: match_id(&store),
        now: UnixMillis(1000),
    };
    let listed = index_match(request, drivers(&store, &index), &mut Vec::new())
        .expect("the match is stored");
    assert_eq!(
        (listed.map.as_str(), listed.rounds, listed.players),
        ("de_mirage", 2, 4),
        "the row copies the map, the rounds and the players"
    );
    let expected = Score {
        team_a: 0,
        team_b: 2,
    };
    assert_eq!(
        listed.score, expected,
        "CT wins both rounds and team B is on CT in both"
    );
    assert_eq!(listed.kills, 2, "the warm-up kill is not counted");
    assert_eq!(index.matches(), Ok(vec![listed]), "the row is in the index");
}

#[test]
fn the_plan_adds_what_is_new_or_stale_and_removes_what_is_gone() {
    let stored = [stamp(1, "same"), stamp(2, "new digest"), stamp(3, "x")];
    let indexed = [row(1, "same"), row(2, "old digest"), row(4, "y")];
    let expected = IndexPlan {
        add: vec![MatchId([2; 32]), MatchId([3; 32])],
        remove: vec![MatchId([4; 32])],
    };
    assert_eq!(
        plan_index(&stored, &indexed),
        expected,
        "match 1 is current, 2 is stale, 3 is new and 4 is no longer stored"
    );
}

#[test]
fn an_index_that_was_thrown_away_is_built_again_from_the_library() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    index
        .put_match(&row(9, "of a match that is gone"))
        .expect("the memory index takes any row");
    let refresh = refresh_index(UnixMillis(7), drivers(&store, &index), &mut Vec::new())
        .expect("the library can be read");
    let listed: Vec<MatchId> = refresh.rows.iter().map(|row| row.match_id).collect();
    assert_eq!(
        listed,
        [match_id(&store)],
        "the stored match is listed and the row without a match is gone"
    );
    assert_eq!(refresh.left_out, [], "every stored match could be read");
}

#[test]
fn a_match_that_cannot_be_read_is_left_out_with_a_reason_and_the_rest_are_listed() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let broken = MatchId([7; 32]);
    store
        .manifests
        .borrow_mut()
        .insert(broken, "not a manifest".to_owned());
    let refresh = refresh_index(UnixMillis(7), drivers(&store, &index), &mut Vec::new())
        .expect("the library can be read");
    assert_eq!(
        refresh.left_out,
        [(broken, Problem::StoredMatchDamaged)],
        "the match with a broken manifest is named"
    );
    assert_eq!(refresh.rows.len(), 1, "the sound match is still listed");
}
