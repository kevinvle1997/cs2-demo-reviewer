mod common;

use common::store::{
    MemoryIndex, MemoryStore, change_manifest, drivers_of, import, match_id, open_imported,
};
use csmango_engine::{
    DemoRecord, Flag, FlagMark, ImportOutcome, IndexDriver, IndexDrivers, IndexPlan, IndexRequest,
    JudgedCounts, Judgment, Judgments, MatchEnd, MatchId, MatchRow, MeasuredOver, Metric,
    MetricKind, OpenMatch, PlayerLine, RULES, RuleMade, Score, ScoreFacts, ScoreLine, Side,
    StatTotal, SteamId, Team, ThresholdOf, Tick, Tuning, UNTUNED, UnixMillis, Verdict, demo_record,
    demo_record_json, demos_without_a_match, flag_rates, give_up_on_demo, index_match,
    keep_missing_demo_records, measured_today, mistakes_by_kind, my_record, plan_index,
    refresh_index, rules_made_today, scoreboard, stale_in_index, threshold_rows, todays_analysis,
    up_next, usual_rate,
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
        played: None,
        file_name: None,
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
    let listed = index_match(request, drivers(&store, &index)).expect("the match is stored");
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
    let row = index_match(request, drivers(&store, &index)).expect("the match is listed");
    let today = todays_analysis(&UNTUNED, &store);
    assert!(
        stale_in_index(std::slice::from_ref(&row), &today).is_empty(),
        "made with today's rules and thresholds"
    );
    let tuning = csmango_engine::settings_from_json(
        r#"{"thresholds": {"untraded_death.trade_window": 2.0}}"#,
    )
    .expect("the settings read")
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
    let refresh =
        refresh_index(UnixMillis(7), drivers(&store, &index)).expect("the library can be read");
    let listed: Vec<MatchId> = refresh.rows.iter().map(|row| row.match_id).collect();
    assert_eq!(
        listed,
        [match_id(&store)],
        "the stored match is listed and the row without a match is gone"
    );
    assert_eq!(refresh.left_out, [], "every stored match could be read");
}

fn arrived(at: u64) -> DemoRecord {
    DemoRecord {
        arrived: UnixMillis(at),
        file_name: Some("match730_003.dem".to_owned()),
        file_changed: Some(UnixMillis(at - 100)),
    }
}

fn store_told(record: DemoRecord) -> MemoryStore {
    let store = MemoryStore::default();
    store.arriving.replace(Some(record));
    store
}

#[test]
fn an_import_keeps_a_record_of_its_demo_and_a_later_import_leaves_it() {
    let store = store_told(arrived(700));
    import(&store, "1").expect("the demo is sound");
    let id = match_id(&store);
    assert_eq!(
        demo_record(id, &store),
        Ok(Some(arrived(700))),
        "when the demo arrived and the file it was read from"
    );
    store.arriving.replace(Some(arrived(900)));
    change_manifest(&store, |manifest| manifest.decode.version = 0);
    let again = import(&store, "1").expect("the demo is sound");
    assert_ne!(
        again,
        ImportOutcome::AlreadyCurrent,
        "the demo is decoded again"
    );
    assert_eq!(
        demo_record(id, &store),
        Ok(Some(arrived(700))),
        "and still says when it first arrived"
    );
}

#[test]
fn a_match_listed_again_in_an_emptied_index_keeps_the_day_it_arrived() {
    let store = store_told(arrived(700));
    import(&store, "1").expect("the demo is sound");
    let added_in = |index: &MemoryIndex, now: u64| {
        let refresh = refresh_index(UnixMillis(now), drivers(&store, index));
        let rows = refresh.expect("the library can be read").rows;
        rows.first().map(|row| row.added)
    };
    assert_eq!(
        added_in(&MemoryIndex::default(), 5_000),
        Some(UnixMillis(700)),
        "the day in the record, not the day the match was listed"
    );
    assert_eq!(
        added_in(&MemoryIndex::default(), 9_000),
        Some(UnixMillis(700)),
        "an index that was thrown away loses no day"
    );
}

#[test]
fn a_listed_match_says_when_its_demo_was_played_and_the_file_it_came_from() {
    let store = store_told(arrived(700));
    import(&store, "1").expect("the demo is sound");
    let refresh = refresh_index(UnixMillis(5_000), drivers(&store, &MemoryIndex::default()));
    let rows = refresh.expect("the library can be read").rows;
    let row = rows.first().expect("the match is listed");
    assert_eq!(
        (row.played, row.file_name.as_deref()),
        (Some(UnixMillis(600)), Some("match730_003.dem")),
        "the file's own time and name, from the demo's record"
    );
    assert_eq!(
        row.listed_at(),
        UnixMillis(600),
        "listed under the day it was played"
    );
}

#[test]
fn a_demo_stored_before_records_were_kept_gets_one_from_the_day_the_index_holds() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let id = match_id(&store);
    assert_eq!(demo_record(id, &store), Ok(None), "nothing told it to");
    let listed = refresh_index(UnixMillis(5_000), drivers(&store, &index));
    let rows = listed.expect("the library can be read").rows;
    let today = UnixMillis(9_000);
    assert_eq!(keep_missing_demo_records(&rows, today, &store), Ok(1));
    let from_the_index = DemoRecord {
        arrived: UnixMillis(5_000),
        file_name: None,
        file_changed: None,
    };
    assert_eq!(
        demo_record(id, &store),
        Ok(Some(from_the_index)),
        "the day the index holds, and no file: that was not kept"
    );
    assert_eq!(
        keep_missing_demo_records(&rows, today, &store),
        Ok(0),
        "a demo with a record is left alone"
    );
    let unlisted = MemoryStore::default();
    import(&unlisted, "1").expect("the demo is sound");
    keep_missing_demo_records(&[], today, &unlisted).expect("the record is kept");
    let arrived = demo_record(id, &unlisted).map(|record| record.map(|record| record.arrived));
    assert_eq!(
        arrived,
        Ok(Some(today)),
        "a demo no row lists arrives today"
    );
}

#[test]
fn a_demo_record_is_kept_as_three_fields_and_reads_with_only_the_first() {
    assert_eq!(
        demo_record_json(&arrived(700)),
        r#"{"arrived":700,"file_name":"match730_003.dem","file_changed":600}"#,
        "a record is never made again, so its shape is never changed, only added to"
    );
    let store = MemoryStore::default();
    let id = MatchId([7; 32]);
    let kept_as = |text: &str| {
        store.records.borrow_mut().insert(id, text.to_owned());
        demo_record(id, &store).expect("the memory store reads")
    };
    let from_the_index = DemoRecord {
        arrived: UnixMillis(5),
        file_name: None,
        file_changed: None,
    };
    assert_eq!(kept_as(r#"{"arrived":5}"#), Some(from_the_index));
    assert_eq!(
        kept_as("not a record"),
        None,
        "a record that does not read is as good as none: the match is listed as new"
    );
}

#[test]
fn a_stored_demo_whose_bundle_is_gone_waits_to_be_decoded_until_a_build_gives_up_on_it() {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let id = match_id(&store);
    let waiting = |version: &str| demos_without_a_match(version, drivers(&store, &index));
    assert_eq!(waiting("build 1"), Ok(Vec::new()), "the demo has its match");
    store.manifests.borrow_mut().clear();
    assert_eq!(
        waiting("build 1"),
        Ok(vec![id]),
        "the demo is left without one"
    );
    give_up_on_demo(id, "build 1", &index).expect("the index takes the note");
    assert_eq!(
        waiting("build 1"),
        Ok(Vec::new()),
        "the build that could not decode it does not try at every start"
    );
    assert_eq!(waiting("build 2"), Ok(vec![id]), "a newer build tries once");
}

fn opened_with_board(store: &MemoryStore) -> (OpenMatch, Vec<ScoreLine>) {
    let open = open_imported(store, &UNTUNED);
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
    let listed = index_match(request, drivers(&store, &index)).expect("the match is stored");
    let (open, board) = opened_with_board(&store);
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

#[test]
fn a_score_is_shown_from_the_users_side_and_otherwise_winner_first() {
    let [on_a, on_b, ..] = my_matches();
    let me = Some(SteamId(7));
    assert_eq!(on_a.score_shown(me), (13, 9), "my team A won 13 to 9");
    assert_eq!(on_b.score_shown(me), (9, 13), "my team B lost 9 to 13");
    let lost_by_a = played(5, (14, 16), my_line(Team::A, 0));
    assert_eq!(
        lost_by_a.score_shown(None),
        (16, 14),
        "with no one known as me, the winner comes first"
    );
    assert_eq!(
        lost_by_a.score_shown(Some(SteamId(8))),
        (16, 14),
        "and so in a match I am not in"
    );
}

fn my_mark(round: u16, tick: i32) -> FlagMark {
    FlagMark {
        match_id: MatchId([1; 32]),
        steam_id: SteamId(7),
        flag: Flag::TeamFlash,
        round,
        event: 0,
        tick: Tick(tick),
        side: Side::T,
        place: String::new(),
    }
}

fn my_judgment(round: u16, tick: i32) -> Judgment {
    Judgment {
        match_id: MatchId([1; 32]),
        flag: Flag::TeamFlash,
        player: SteamId(7),
        round,
        event: 0,
        tick: Some(Tick(tick)),
        verdict: Verdict::Right,
        evidence: Vec::new(),
        reason: None,
    }
}

/// The first match's four flags, two of them judged, and a third verdict
/// on a flag of round 9 that is no longer raised.
fn two_judged() -> JudgedCounts {
    let marks = [
        my_mark(3, 300),
        my_mark(5, 500),
        my_mark(5, 590),
        my_mark(8, 800),
    ];
    let judgments = Judgments::from(vec![
        my_judgment(3, 300),
        my_judgment(5, 502),
        my_judgment(9, 900),
    ]);
    JudgedCounts::of(&marks, &judgments)
}

#[test]
fn the_users_record_counts_only_the_matches_they_played_in() {
    let (rows, judged) = (my_matches(), two_judged());
    let record = my_record(&rows, Some(SteamId(7)), &judged).expect("the user played");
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
        my_record(&rows, None, &judged),
        None,
        "no record without the user"
    );
    assert_eq!(
        my_record(&rows, Some(SteamId(8)), &judged),
        None,
        "nor for someone in none of the matches"
    );
}

#[test]
fn a_verdict_counts_where_it_names_a_flag_the_index_lists_and_nowhere_else() {
    let judged = two_judged();
    assert_eq!(
        judged.in_match(MatchId([1; 32]), SteamId(7)),
        2,
        "the verdict two ticks off its flag counts, the one on a flag no longer raised does not, \
         and the second flag of round 5 is not judged by its neighbour's verdict"
    );
    assert_eq!(
        judged.in_match(MatchId([2; 32]), SteamId(7)),
        0,
        "nothing is judged in another match"
    );
    let rows = my_matches();
    let next = up_next(&rows, Some(SteamId(7)), &judged).expect("flags are left");
    assert_eq!(
        (next.row, next.flags_left),
        (0, Some(2)),
        "the first match is up next with the two flags its verdicts do not name"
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
        tick: None,
        verdict,
        evidence: Vec::new(),
        reason: None,
    };
    let judgments = Judgments::from(vec![
        judged(1, Flag::TeamFlash, Verdict::Right, 7),
        judged(1, Flag::ShotWhileMoving, Verdict::Right, 7),
        judged(2, Flag::ShotWhileMoving, Verdict::Right, 7),
        judged(2, Flag::DiedFlashed, Verdict::Wrong, 7),
        judged(2, Flag::DiedFlashed, Verdict::Right, 8),
        judged(3, Flag::DiedFlashed, Verdict::Right, 7),
    ]);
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
    index_match(request, drivers(&store, &index)).expect("the match is stored");
    let open = open_imported(&store, &UNTUNED);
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
}

/// The first threshold of a rule moved to an end of its range.
fn tuned(rule: &str) -> Tuning {
    let rows = threshold_rows(RULES, &UNTUNED);
    let row = rows.iter().find(|row| row.rule == rule);
    let row = row.expect("the rule has a threshold to move");
    let ends = [row.spec.min, row.spec.max];
    let moved = ends.into_iter().find(|end| *end != row.spec.default);
    let mut tuning = Tuning::default();
    let threshold = ThresholdOf {
        rule: row.rule,
        spec: row.spec,
    };
    tuning.set(threshold, moved.expect("a range has two ends"));
    tuning
}

fn rule_measuring(kind: MetricKind) -> &'static str {
    let rule = RULES
        .iter()
        .find(|rule| rule.spec().metrics.contains(&kind));
    rule.expect("a rule declares each kind it measures")
        .spec()
        .key
}

/// One listed match, and each measure of it as the index gives it back
/// under the rules of a tuning: the measure counted from its one match,
/// and what the index says of it.
fn measured_under(tuning: &Tuning) -> Vec<(MeasuredOver, MeasuredOver)> {
    let (store, index) = (MemoryStore::default(), MemoryIndex::default());
    import(&store, "1").expect("the demo is sound");
    let request = IndexRequest {
        match_id: match_id(&store),
        now: UnixMillis(1000),
    };
    index_match(request, drivers(&store, &index)).expect("the match is stored");
    let open = open_imported(&store, &UNTUNED);
    assert!(!open.metrics.is_empty(), "the rules measure the demo");
    let today = rules_made_today(tuning, &store);
    let both = |metric: &Metric| {
        let player = &open.players[usize::from(metric.player.0)];
        let totals = index.stat_totals(player.steam_id).expect("read");
        let measured = measured_today(&totals, &today);
        let said = measured.into_iter().find(|over| over.kind == metric.kind);
        let counted = MeasuredOver {
            kind: metric.kind,
            part: u64::from(metric.part),
            whole: u64::from(metric.whole),
            matches: 1,
            of_matches: 1,
        };
        (counted, said.expect("the measure is kept for its player"))
    };
    open.metrics.iter().map(both).collect()
}

fn waiting(counted: MeasuredOver) -> MeasuredOver {
    MeasuredOver {
        part: 0,
        whole: 0,
        matches: 0,
        ..counted
    }
}

#[test]
fn a_listed_match_keeps_each_players_measures_under_the_stamp_of_the_rule_that_took_them() {
    for (counted, said) in measured_under(&UNTUNED) {
        assert_eq!(said, counted, "made by today's rule");
    }
    let moved_rule = rule_measuring(measured_under(&UNTUNED)[0].0.kind);
    for (counted, said) in measured_under(&tuned(moved_rule)) {
        let is_of_the_moved_rule = rule_measuring(counted.kind) == moved_rule;
        assert_eq!(
            said,
            if is_of_the_moved_rule {
                waiting(counted)
            } else {
                counted
            },
            "a moved limit of {moved_rule} leaves out what that rule measured and nothing else"
        );
    }
    for (counted, said) in measured_under(&tuned("peeks")) {
        assert_eq!(
            said,
            waiting(counted),
            "a moved peek limit is another model, which every rule reads"
        );
    }
}

#[test]
fn a_measure_is_summed_over_the_matches_todays_rule_made_and_says_of_how_many() {
    let total = |stamp: &str, (part, whole, matches)| StatTotal {
        kind: MetricKind::FirstBulletHits,
        stamp: stamp.to_owned(),
        part,
        whole,
        matches,
    };
    let totals = [total("older", (1, 5, 1)), total("today", (3, 10, 2))];
    let today = [RuleMade {
        rule: rule_measuring(MetricKind::FirstBulletHits).to_owned(),
        stamp: "today".to_owned(),
    }];
    assert_eq!(
        measured_today(&totals, &today),
        [MeasuredOver {
            kind: MetricKind::FirstBulletHits,
            part: 3,
            whole: 10,
            matches: 2,
            of_matches: 3,
        }],
        "the match of the older stamp is counted as waiting, and adds nothing"
    );
    assert_eq!(
        measured_today(&totals, &[])
            .first()
            .map(|over| over.matches),
        Some(0),
        "with no stamp of today's for the rule, no match is today's"
    );
}
