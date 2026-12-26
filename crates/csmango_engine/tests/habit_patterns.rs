use csmango_engine::{
    Flag, FlagMark, Focus, FocusPlan, FocusSpot, GameBuild, Habit, Judgment, Judgments, Language,
    MatchId, MatchRow, MyFlags, PlayerLine, Score, Side, SteamId, Team, Tick, UnixMillis, Verdict,
    flag_key, focus_progress, mistake_flags, recurring_habits, suggest_focus, words_in,
};

const ME: SteamId = SteamId(7);

fn played(id: u8, map: &str, rounds: u16) -> MatchRow {
    MatchRow {
        match_id: MatchId([id; 32]),
        map: map.to_owned(),
        game_build: GameBuild(1),
        rounds,
        score: Score::default(),
        players: 10,
        kills: 0,
        lines: vec![PlayerLine {
            steam_id: ME,
            team: Team::A,
            kills: 0,
            deaths: 0,
            damage: 0,
            rounds,
            flags: 0,
        }],
        manifest_digest: String::new(),
        analysis: String::new(),
        added: UnixMillis(u64::from(id) * 100),
        played: None,
        file_name: None,
    }
}

fn mark(id: u8, flag: Flag, (place, round): (&str, u16)) -> FlagMark {
    FlagMark {
        match_id: MatchId([id; 32]),
        steam_id: ME,
        flag,
        round,
        event: 0,
        tick: Tick(i32::from(round) * 100),
        side: Side::T,
        place: place.to_owned(),
    }
}

fn mine<'a>(rows: &'a [MatchRow], marks: &'a [FlagMark], judgments: &'a Judgments) -> MyFlags<'a> {
    MyFlags {
        rows,
        marks,
        judgments,
        me: ME,
    }
}

fn judged(flag: Flag, round: u16, verdict: Verdict) -> Judgment {
    Judgment {
        match_id: MatchId([1; 32]),
        flag,
        player: ME,
        round,
        event: 0,
        tick: Some(Tick(i32::from(round) * 100)),
        verdict,
        evidence: Vec::new(),
        reason: None,
    }
}

fn apartments(map: &str) -> FocusSpot {
    FocusSpot {
        map: map.to_owned(),
        side: Side::T,
        place: "Apartments".to_owned(),
    }
}

#[test]
fn a_habit_is_one_kind_at_one_spot_in_more_than_one_match() {
    let rows = [
        played(1, "de_mirage", 20),
        played(2, "de_mirage", 20),
        played(3, "de_inferno", 20),
    ];
    let untraded = Flag::UntradedDeathIsolated;
    let marks = [
        mark(1, untraded, ("Apartments", 3)),
        mark(1, untraded, ("Apartments", 7)),
        mark(2, untraded, ("Apartments", 4)),
        // Three at one spot, all in one match: one bad match, not a habit.
        mark(1, Flag::WhiffedDuel, ("Connector", 2)),
        mark(1, Flag::WhiffedDuel, ("Connector", 5)),
        mark(1, Flag::WhiffedDuel, ("Connector", 9)),
        // The same callout on another map is another spot.
        mark(3, untraded, ("Apartments", 2)),
        // No callout, no spot.
        mark(2, untraded, ("", 8)),
    ];
    let judgments = Judgments::default();
    let flags = mine(&rows, &marks, &judgments);
    assert_eq!(
        recurring_habits(&flags),
        [Habit {
            flag: untraded,
            spot: apartments("de_mirage"),
            times: 3,
            matches: 2,
        }],
        "only the untraded deaths at Apartments on Mirage, in two matches, are a habit"
    );
    let set_aside = Judgments::from(vec![judged(untraded, 7, Verdict::Wrong)]);
    assert!(
        recurring_habits(&mine(&rows, &marks, &set_aside)).is_empty(),
        "a flag set aside is not counted"
    );
}

#[test]
fn the_suggested_focus_is_the_top_habit_with_its_goal_and_cue() {
    let rows = [played(1, "de_mirage", 20), played(2, "de_mirage", 20)];
    let untraded = Flag::UntradedDeathIsolated;
    let marks = [
        mark(1, untraded, ("Apartments", 3)),
        mark(1, untraded, ("Apartments", 7)),
        mark(2, untraded, ("Apartments", 4)),
    ];
    let judgments = Judgments::default();
    let flags = mine(&rows, &marks, &judgments);
    let words = words_in(Language::English);
    let suggested = suggest_focus(&flags, &words).expect("a habit to work on");
    assert_eq!(
        suggested.plan.flag,
        Some(untraded),
        "the habit's kind of flag"
    );
    assert_eq!(
        suggested.plan.spot,
        Some(apartments("de_mirage")),
        "the habit's spot"
    );
    assert_eq!(
        suggested.plan.habit, "Stay in trade range",
        "the kind's goal from the words"
    );
    assert_eq!(
        suggested.why, "Died alone, untraded at Apartments on Mirage T side: 3 times in 2 matches.",
        "why: the kind, the spot and how often"
    );
}

#[test]
fn with_no_habit_the_most_frequent_kind_is_suggested_unless_mostly_rejected() {
    let rows = [played(1, "de_mirage", 20), played(2, "de_nuke", 20)];
    let marks = [
        mark(1, Flag::WhiffedDuel, ("", 1)),
        mark(1, Flag::WhiffedDuel, ("", 2)),
        mark(2, Flag::WhiffedDuel, ("", 3)),
        mark(2, Flag::WhiffedDuel, ("", 4)),
        mark(1, Flag::SprayDrift, ("", 5)),
        mark(1, Flag::SprayDrift, ("", 6)),
        mark(2, Flag::SprayDrift, ("", 7)),
    ];
    let judgments = Judgments::default();
    let words = words_in(Language::English);
    let flags = mine(&rows, &marks, &judgments);
    let suggested = suggest_focus(&flags, &words).expect("a kind to work on");
    assert_eq!(
        suggested.plan.flag,
        Some(Flag::WhiffedDuel),
        "the kind flagged most often"
    );
    assert_eq!(suggested.plan.spot, None, "no habit, so no spot");
    assert_eq!(
        suggested.why, "Whiffed the duel: 4 times in your last 2 matches.",
        "why: the kind and how often"
    );
    // Judged in a match that is not in the library: still the user's word
    // on the kind.
    let rejected = |round| Judgment {
        match_id: MatchId([9; 32]),
        ..judged(Flag::WhiffedDuel, round, Verdict::Wrong)
    };
    let mostly_wrong = Judgments::from(vec![rejected(1), rejected(2), rejected(3)]);
    let suggested =
        suggest_focus(&mine(&rows, &marks, &mostly_wrong), &words).expect("the next kind");
    assert_eq!(
        suggested.plan.flag,
        Some(Flag::SprayDrift),
        "a kind called Not on me three times in three is passed over"
    );
}

fn focus_on(flag: Flag, spot: Option<FocusSpot>, started: u64) -> Focus {
    Focus {
        plan: FocusPlan {
            habit: "goal".to_owned(),
            cue: String::new(),
            flag: Some(flag),
            spot,
            flag_of_another_build: None,
        },
        started: UnixMillis(started),
        ended: None,
    }
}

#[test]
fn a_focus_shows_its_rate_before_and_since_and_looks_done_when_well_under() {
    // Matches 1 to 10 come before the focus, 11 to 15 after it.
    let rows: Vec<MatchRow> = (1..=15).map(|id| played(id, "de_mirage", 20)).collect();
    let whiff = Flag::WhiffedDuel;
    let mut marks: Vec<FlagMark> = (1..=10)
        .flat_map(|id| [mark(id, whiff, ("", 1)), mark(id, whiff, ("", 2))])
        .collect();
    marks.push(mark(12, whiff, ("", 3)));
    marks.push(mark(14, whiff, ("", 3)));
    let judgments = Judgments::default();
    let flags = mine(&rows, &marks, &judgments);
    let progress = focus_progress(&flags, &focus_on(whiff, None, 1050)).expect("it watches one");
    let before = progress.before.expect("matches before");
    assert_eq!(
        (before.per_ten_rounds, before.matches),
        (1.0, 10),
        "two flags in each of 10 matches of 20 rounds before"
    );
    let since = progress.since.expect("matches since");
    assert_eq!(
        (since.per_ten_rounds, since.matches),
        (0.2, 5),
        "two flags in 5 matches of 20 rounds since"
    );
    assert_eq!(
        progress.each_since,
        [0.0, 0.5, 0.0, 0.5, 0.0],
        "each match since, per ten rounds"
    );
    assert!(
        progress.looks_done,
        "0.2 is under half of 1.0 over 5 matches"
    );

    let three_since = &rows[..13];
    let progress = focus_progress(
        &mine(three_since, &marks, &judgments),
        &focus_on(whiff, None, 1050),
    )
    .expect("it watches one");
    assert!(!progress.looks_done, "too soon to tell after 3 matches");
}

#[test]
fn a_focus_splits_matches_by_when_they_were_played_not_imported() {
    // Both matches are imported after the focus started; only the second
    // was played after it.
    let mut rows: Vec<MatchRow> = (1..=2).map(|id| played(id, "de_mirage", 20)).collect();
    for row in &mut rows {
        row.added = UnixMillis(5000);
    }
    rows[0].played = Some(UnixMillis(500));
    rows[1].played = Some(UnixMillis(2000));
    let whiff = Flag::WhiffedDuel;
    let marks = [mark(1, whiff, ("", 1)), mark(1, whiff, ("", 2))];
    let judgments = Judgments::default();
    let progress = focus_progress(
        &mine(&rows, &marks, &judgments),
        &focus_on(whiff, None, 1000),
    )
    .expect("it watches one");
    assert_eq!(
        progress.before.map(|rate| rate.matches),
        Some(1),
        "the match played before the focus counts before it, though imported after"
    );
    assert_eq!(
        progress.since.map(|rate| rate.matches),
        Some(1),
        "the match played after the focus counts since"
    );
}

#[test]
fn a_focus_on_a_spot_counts_only_its_map_side_and_place() {
    let rows = [
        played(1, "de_mirage", 20),
        played(2, "de_nuke", 20),
        played(3, "de_mirage", 20),
    ];
    let untraded = Flag::UntradedDeathIsolated;
    let marks = [
        mark(1, untraded, ("Apartments", 1)),
        mark(1, untraded, ("Connector", 2)),
        mark(2, untraded, ("Apartments", 3)),
        mark(3, untraded, ("Apartments", 4)),
    ];
    let judgments = Judgments::default();
    let flags = mine(&rows, &marks, &judgments);
    let focus = focus_on(untraded, Some(apartments("de_mirage")), 250);
    let progress = focus_progress(&flags, &focus).expect("it watches one");
    let before = progress.before.expect("match 1");
    assert_eq!(
        (before.per_ten_rounds, before.matches),
        (0.5, 1),
        "match 1's one flag at Apartments, not the one at Connector"
    );
    let since = progress.since.expect("match 3; match 2 is on another map");
    assert_eq!(
        (since.per_ten_rounds, since.matches),
        (0.5, 1),
        "match 3 alone, since match 2 is on Nuke"
    );
}

#[test]
fn every_kind_of_mistake_has_a_focus_goal_and_cue() {
    let words = words_in(Language::English);
    let keys: Vec<&str> = words.keys().collect();
    for flag in mistake_flags() {
        for part in ["goal", "cue"] {
            let key = format!("focus_{part}_{}", flag_key(flag));
            assert!(keys.contains(&key.as_str()), "words/en.toml has {key}");
        }
    }
}
