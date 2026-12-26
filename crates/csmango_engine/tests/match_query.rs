use csmango_engine::{
    GameBuild, MatchColumn, MatchEnd, MatchId, MatchQuery, MatchRow, PlayerLine, Score, SortOrder,
    SteamId, Team, UnixMillis, maps_in, matches_shown,
};

const ME: SteamId = SteamId(7);

struct Game(&'static str, (u16, u16), (u16, u16));

fn played(id: u8, game: Game) -> MatchRow {
    let Game(map, score, (kills, flags)) = game;
    MatchRow {
        match_id: MatchId([id; 32]),
        map: map.to_owned(),
        game_build: GameBuild(1),
        rounds: score.0 + score.1,
        score: Score {
            team_a: score.0,
            team_b: score.1,
        },
        players: 10,
        kills: 100,
        lines: vec![PlayerLine {
            steam_id: ME,
            team: Team::A,
            kills,
            deaths: 15,
            damage: 2_000,
            rounds: score.0 + score.1,
            flags,
        }],
        manifest_digest: String::new(),
        analysis: String::new(),
        added: UnixMillis(u64::from(id)),
        played: None,
        file_name: None,
    }
}

fn library() -> Vec<MatchRow> {
    let watched = MatchRow {
        lines: Vec::new(),
        ..played(4, Game("de_nuke", (13, 2), (0, 0)))
    };
    vec![
        played(1, Game("de_mirage", (13, 5), (20, 3))),
        played(2, Game("de_inferno", (10, 13), (25, 1))),
        played(3, Game("de_mirage", (12, 13), (10, 0))),
        watched,
    ]
}

fn ids(shown: &[usize], rows: &[MatchRow]) -> Vec<u8> {
    shown
        .iter()
        .map(|place| rows[*place].match_id.0[0])
        .collect()
}

#[test]
fn with_nothing_asked_every_match_shows_newest_first() {
    let rows = library();
    let shown = matches_shown(&rows, &MatchQuery::default(), Some(ME));
    assert_eq!(ids(&shown, &rows), [4, 3, 2, 1], "all four, newest first");
}

#[test]
fn typed_words_find_a_map_by_either_name_in_any_case() {
    let rows = library();
    for text in ["MIRA", "de_mir", "  mirage "] {
        let query = MatchQuery {
            text: text.to_owned(),
            ..MatchQuery::default()
        };
        let shown = matches_shown(&rows, &query, Some(ME));
        assert_eq!(ids(&shown, &rows), [3, 1], "{text:?} finds the two Mirages");
    }
}

#[test]
fn a_map_a_result_and_flags_narrow_the_list_together() {
    let rows = library();
    let losses = MatchQuery {
        end: Some(MatchEnd::Lost),
        ..MatchQuery::default()
    };
    let shown = matches_shown(&rows, &losses, Some(ME));
    assert_eq!(
        ids(&shown, &rows),
        [3, 2],
        "the two losses, not the match not played"
    );
    let flagged_mirage_losses = MatchQuery {
        map: Some("de_mirage".to_owned()),
        flagged_only: true,
        ..losses
    };
    let shown = matches_shown(&rows, &flagged_mirage_losses, Some(ME));
    assert!(shown.is_empty(), "the Mirage loss has no flags");
    assert!(flagged_mirage_losses.narrows(), "this query narrows");
    assert!(!MatchQuery::default().narrows(), "the default does not");
}

#[test]
fn a_column_sorts_biggest_first_then_turns_and_a_match_not_played_stays_last() {
    let rows = library();
    let by_kills = MatchQuery::default().sorted_by(MatchColumn::KillsDeaths);
    assert_eq!(by_kills.order, SortOrder::Descending, "most kills first");
    let shown = matches_shown(&rows, &by_kills, Some(ME));
    assert_eq!(
        ids(&shown, &rows),
        [2, 1, 3, 4],
        "25, 20, 10 kills, then the one not played"
    );
    let turned = by_kills.sorted_by(MatchColumn::KillsDeaths);
    let shown = matches_shown(&rows, &turned, Some(ME));
    assert_eq!(
        ids(&shown, &rows),
        [3, 1, 2, 4],
        "fewest first, and still last"
    );
    let by_result = turned.sorted_by(MatchColumn::Result);
    let shown = matches_shown(&rows, &by_result, Some(ME));
    assert_eq!(ids(&shown, &rows), [1, 3, 2, 4], "+8, -1, -3");
    let back = by_result
        .sorted_by(MatchColumn::Added)
        .sorted_by(MatchColumn::Added);
    let shown = matches_shown(&rows, &back, Some(ME));
    assert_eq!(
        ids(&shown, &rows),
        [4, 3, 2, 1],
        "newest first, however often asked"
    );
}

#[test]
fn the_map_column_asked_again_sorts_z_to_a() {
    let rows = library();
    let by_map = MatchQuery::default().sorted_by(MatchColumn::Map);
    let turned = by_map.sorted_by(MatchColumn::Map);
    assert_eq!(turned.order, SortOrder::Descending, "the arrow turns");
    let shown = ids(&matches_shown(&rows, &turned, Some(ME)), &rows);
    assert_eq!(
        (shown.first(), shown.last()),
        (Some(&4), Some(&2)),
        "Nuke first and Inferno last"
    );
}

#[test]
fn maps_sort_a_to_z_and_each_map_is_offered_once() {
    let rows = library();
    let by_map = MatchQuery::default().sorted_by(MatchColumn::Map);
    let shown = matches_shown(&rows, &by_map, Some(ME));
    assert_eq!(
        ids(&shown, &rows),
        [2, 3, 1, 4],
        "Inferno, Mirage newest first, Nuke"
    );
    assert_eq!(
        maps_in(&rows),
        ["de_inferno", "de_mirage", "de_nuke"],
        "three maps"
    );
}

#[test]
fn before_the_user_is_known_filters_and_sorts_by_their_line_are_let_go() {
    let rows = library();
    let mine = MatchQuery {
        end: Some(MatchEnd::Won),
        flagged_only: true,
        column: MatchColumn::Flags,
        order: SortOrder::Ascending,
        ..MatchQuery::default()
    };
    assert_eq!(
        ids(&matches_shown(&rows, &mine, None), &rows),
        [4, 3, 2, 1],
        "with no one known as me, every match shows, newest first"
    );
    let on_mirage = MatchQuery {
        map: Some("de_mirage".to_owned()),
        ..mine.clone()
    };
    assert_eq!(
        on_mirage.for_me(None).map.as_deref(),
        Some("de_mirage"),
        "the map is still asked"
    );
    assert_eq!(
        mine.for_me(Some(ME)),
        mine,
        "once the user is known, the query is asked whole"
    );
}
