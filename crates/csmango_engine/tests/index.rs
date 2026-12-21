mod common;

use common::store::{MemoryIndex, MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    Flag, IndexDriver, IndexDrivers, IndexPlan, IndexRequest, Judgment, Judgments, MatchAsk,
    MatchEnd, MatchId, MatchRow, OpenMatch, PlayerLine, Problem, Score, ScoreFacts, ScoreLine,
    SteamId, Team, UNTUNED, UnixMillis, Verdict, flag_rates, index_match, mistakes_by_kind,
    my_record, open_match, plan_index, refresh_index, scoreboard, stale_in_index, todays_analysis,
    usual_rate,
};

fn drivers<'a>(store: &'a MemoryStore, index: &'a MemoryIndex) -> IndexDrivers<'a> {
    IndexDrivers {
        store: drivers_of(store),
        index,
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
        lines: Vec::new(),
        manifest_digest: digest.to_owned(),
        analysis: digest.to_owned(),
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
fn the_plan_adds_what_is_new_or_kept_by_an_older_index_and_removes_what_is_gone() {
    let stored = [MatchId([1; 32]), MatchId([2; 32]), MatchId([3; 32])];
    let indexed = [row(1, "same"), row(2, ""), row(4, "y")];
    let expected = IndexPlan {
        add: vec![MatchId([2; 32]), MatchId([3; 32])],
        remove: vec![MatchId([4; 32])],
    };
    assert_eq!(
        plan_index(&stored, &indexed),
        expected,
        "match 1 is current, 2 was kept by an older index, 3 is new and 4 is no longer stored"
    );
}

#[test]
fn a_listed_match_carries_today_s_stamp_until_the_thresholds_move() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let request = IndexRequest {
        match_id: match_id(&store),
        now: UnixMillis(7),
    };
    let row = index_match(request, drivers(&store, &index), &mut Vec::new())
        .expect("the match is listed");
    let today = todays_analysis(&UNTUNED, &store);
    assert!(
        stale_in_index(std::slice::from_ref(&row), &today).is_empty(),
        "made with today's rules and thresholds"
    );
    let tuning = csmango_engine::settings_from_json(
        r#"{"thresholds": {"untraded_death.trade_window": 2.0}}"#,
    )
    .thresholds;
    let moved = todays_analysis(&tuning, &store);
    assert_eq!(
        stale_in_index(&[row], &moved),
        [match_id(&store)],
        "a moved threshold makes it stale"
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

fn opened_with_board(store: &MemoryStore, match_id: MatchId) -> (OpenMatch, Vec<ScoreLine>) {
    let ask = MatchAsk {
        match_id,
        tuning: &UNTUNED,
    };
    let open = open_match(ask, drivers_of(store), &mut Vec::new()).expect("the match opens");
    let board = scoreboard(ScoreFacts {
        players: &open.players,
        rounds: &open.rounds,
        kills: &open.kills,
        damages: &open.events.damages,
    });
    (open, board)
}

#[test]
fn a_listed_match_holds_each_players_scoreboard_line_and_flags() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let request = IndexRequest {
        match_id: match_id(&store),
        now: UnixMillis(1000),
    };
    let listed = index_match(request, drivers(&store, &index), &mut Vec::new())
        .expect("the match is stored");
    let (open, board) = opened_with_board(&store, request.match_id);
    assert_eq!(listed.lines.len(), open.players.len(), "a line per player");
    for ((line, player), score) in listed.lines.iter().zip(&open.players).zip(&board) {
        let flags = open
            .findings
            .iter()
            .filter(|found| found.player == player.slot);
        let expected = PlayerLine {
            steam_id: player.steam_id,
            team: player.team,
            kills: score.kills,
            deaths: score.deaths,
            damage: score.damage,
            rounds: score.rounds,
            flags: u16::try_from(flags.count()).expect("a few flags"),
        };
        assert_eq!(line, &expected, "the line of {}", player.name);
    }
}

fn my_line(team: Team, flags: u16) -> PlayerLine {
    PlayerLine {
        steam_id: SteamId(7),
        team,
        kills: 20,
        deaths: 10,
        damage: 1_500,
        rounds: 15,
        flags,
    }
}

fn played(id: u8, score: (u16, u16), line: PlayerLine) -> MatchRow {
    MatchRow {
        score: Score {
            team_a: score.0,
            team_b: score.1,
        },
        lines: vec![line],
        ..row(id, "digest")
    }
}

fn my_matches() -> [MatchRow; 4] {
    [
        played(1, (13, 9), my_line(Team::A, 4)),
        played(2, (13, 9), my_line(Team::B, 2)),
        played(3, (12, 12), my_line(Team::B, 0)),
        MatchRow {
            lines: Vec::new(),
            ..row(4, "someone else's demo")
        },
    ]
}

fn two_judged() -> Judgments {
    let judged = |round: u16| Judgment {
        match_id: MatchId([1; 32]),
        flag: Flag::TeamFlash,
        player: SteamId(7),
        round,
        event: 0,
        verdict: Verdict::Right,
        evidence: Vec::new(),
        reason: None,
    };
    Judgments {
        judged: vec![judged(3), judged(5)],
    }
}

#[test]
fn the_users_record_counts_only_the_matches_they_played_in() {
    let (rows, judgments) = (my_matches(), two_judged());
    let record = my_record(&rows, Some(SteamId(7)), &judgments).expect("the user played");
    assert_eq!(
        (record.won, record.lost, record.tied, record.ends.as_slice()),
        (
            1,
            1,
            1,
            [MatchEnd::Won, MatchEnd::Lost, MatchEnd::Tied].as_slice()
        ),
        "team A won 13 to 9, so the user on B lost the second"
    );
    assert_eq!(
        (record.kills, record.deaths, record.rounds),
        (60, 30, 45),
        "summed"
    );
    assert!(
        (record.adr() - 100.0).abs() < 0.01,
        "4500 damage over 45 rounds"
    );
    assert_eq!(
        record.to_review, 4,
        "two of the first match's four flags are judged"
    );
    assert_eq!(
        my_record(&rows, None, &judgments),
        None,
        "no record without the user"
    );
    assert_eq!(
        my_record(&rows, Some(SteamId(8)), &judgments),
        None,
        "nor for someone in none of the matches"
    );
}

fn a_trend() -> Vec<MatchRow> {
    let mut rows: Vec<MatchRow> = (0u8..4)
        .map(|step| MatchRow {
            added: UnixMillis(u64::from(step) * 10),
            ..played(step + 1, (13, 9), my_line(Team::A, u16::from(step) * 3))
        })
        .collect();
    rows.push(MatchRow {
        added: UnixMillis(15),
        ..row(9, "someone else's demo")
    });
    rows.reverse();
    rows
}

#[test]
fn the_trend_counts_the_users_flags_per_ten_rounds_oldest_first() {
    let rows = a_trend();
    let rates = flag_rates(&rows, Some(SteamId(7)), 20);
    let shown: Vec<f32> = rates.iter().map(|rate| rate.per_ten_rounds).collect();
    assert_eq!(
        shown,
        vec![0.0, 2.0, 4.0, 6.0],
        "3 flags in 15 rounds is 2 per 10"
    );
    let last_two = flag_rates(&rows, Some(SteamId(7)), 2);
    assert_eq!(
        last_two
            .iter()
            .map(|rate| rate.match_id)
            .collect::<Vec<_>>(),
        vec![MatchId([3; 32]), MatchId([4; 32])],
        "only the newest matches"
    );
    assert!(
        flag_rates(&rows, None, 20).is_empty(),
        "no trend without the user"
    );
}

#[test]
fn the_usual_rate_is_the_mean_of_the_matches_before_the_newest() {
    let rates = flag_rates(&a_trend(), Some(SteamId(7)), 20);
    let usual = usual_rate(&rates).expect("three matches before the newest");
    assert!((usual - 2.0).abs() < 0.001, "the mean of 0, 2 and 4, not 6");
    assert_eq!(
        usual_rate(&rates[..1]),
        None,
        "one match has nothing before it"
    );
}

#[test]
fn mistakes_count_only_the_users_my_mistake_verdicts_in_the_matches_asked() {
    let judged = |match_id: u8, flag: Flag, verdict: Verdict, player: u64| Judgment {
        match_id: MatchId([match_id; 32]),
        flag,
        player: SteamId(player),
        round: 1,
        event: u16::from(match_id),
        verdict,
        evidence: Vec::new(),
        reason: None,
    };
    let judgments = Judgments {
        judged: vec![
            judged(1, Flag::TeamFlash, Verdict::Right, 7),
            judged(1, Flag::ShotWhileMoving, Verdict::Right, 7),
            judged(2, Flag::ShotWhileMoving, Verdict::Right, 7),
            judged(2, Flag::DiedFlashed, Verdict::Wrong, 7),
            judged(2, Flag::DiedFlashed, Verdict::Right, 8),
            judged(3, Flag::DiedFlashed, Verdict::Right, 7),
        ],
    };
    let counts = mistakes_by_kind(
        &judgments,
        SteamId(7),
        &[MatchId([1; 32]), MatchId([2; 32])],
    );
    let shown: Vec<(Flag, u32)> = counts
        .iter()
        .map(|count| (count.flag, count.count))
        .collect();
    assert_eq!(
        shown,
        vec![(Flag::ShotWhileMoving, 2), (Flag::TeamFlash, 1)],
        "not on me, someone else's and match 3 are left out"
    );
}

#[test]
fn a_listed_match_keeps_where_each_flag_happened_for_each_player() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let request = IndexRequest {
        match_id: match_id(&store),
        now: UnixMillis(1000),
    };
    index_match(request, drivers(&store, &index), &mut Vec::new()).expect("the match is stored");
    let (open, _) = opened_with_board(&store, request.match_id);
    for player in &open.players {
        let marks = index.marks_of(player.steam_id).expect("read");
        let flags: Vec<(Flag, u16, u16)> = open
            .findings
            .iter()
            .filter(|found| found.player == player.slot)
            .map(|found| (found.flag, found.round, found.event))
            .collect();
        let marked: Vec<(Flag, u16, u16)> = marks
            .iter()
            .map(|mark| (mark.flag, mark.round, mark.event))
            .collect();
        assert_eq!(marked, flags, "a mark per flag of {}", player.name);
    }
    index.remove_match(request.match_id).expect("removed");
    let left: usize = open
        .players
        .iter()
        .map(|player| {
            index
                .marks_of(player.steam_id)
                .map_or(0, |marks| marks.len())
        })
        .sum();
    assert_eq!(left, 0, "removing the match removes its marks");
}
