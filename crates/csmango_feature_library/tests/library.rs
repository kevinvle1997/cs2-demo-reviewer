// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use common::store::{MemoryIndex, MemoryStore, drivers_of, import, match_id};
use csmango_engine::{IndexDrivers, IndexRequest, MatchId, UnixMillis};
use csmango_feature_library::{ListMatchesController, list_match};

#[test]
fn listing_names_every_stored_match_and_says_which_could_not_be_read() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    store
        .manifests
        .borrow_mut()
        .insert(MatchId([7; 32]), "not a manifest".to_owned());
    let controller = ListMatchesController {
        drivers: IndexDrivers {
            store: drivers_of(&store),
            index: &index,
        },
    };
    let reply = controller.list(UnixMillis(10)).expect("the library reads");
    let listed: Vec<MatchId> = reply.value.iter().map(|row| row.match_id).collect();
    assert_eq!(listed, [match_id(&store)], "the sound match is listed");
    assert_eq!(
        reply.sentences,
        ["The stored copy of this match is damaged. Importing the demo again rebuilds it."],
        "the broken one is explained in a sentence"
    );
}

#[test]
fn a_match_just_imported_joins_the_list() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let drivers = IndexDrivers {
        store: drivers_of(&store),
        index: &index,
    };
    let request = IndexRequest {
        match_id: match_id(&store),
        now: UnixMillis(10),
    };
    let rows = list_match(request, drivers).expect("the match is stored");
    assert_eq!(rows.len(), 1, "the list holds the match");
    assert_eq!(rows[0].added, UnixMillis(10), "added when it was listed");
}
