// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use common::store::{MemoryFile, opened};
use csmango_engine::{
    Distances, Finding, FindingFilter, Flag, FlagTopic, Judged, Judgment, Judgments, Language,
    ListStep, MatchId, Metric, MetricKind, NotOnMe, OpenMatch, PeekKind, PeekMeasure, PlayerSlot,
    RULES, ReviewOrder, ReviewSettings, SAME_MOMENT_TICKS, SessionSize, Settings, SteamId,
    TICKS_PER_SECOND, Tick, Unit, Verdict, change_kept, read_kept, words_in,
};
use csmango_feature_review::{
    EvidenceTile, MetricLine, ReviewQueue, box_text, flag_after, flag_detail, flagged_rounds,
    judge, judge_request, match_verdicts, metric_lines, peek_counts, peek_lines, player_after,
    queue_line, typed_limit, unit_word,
};

fn i_am(steam_id: u64) -> Settings {
    Settings {
        my_steam_id: Some(SteamId(steam_id)),
        ..Settings::default()
    }
}

#[test]
fn the_queue_opens_on_my_own_flags_when_i_played_and_on_everyones_when_i_did_not() {
    let open = opened();
    let mine = ReviewQueue::new(&open, &i_am(3));
    assert_eq!(
        (mine.filter().player, mine.order()),
        (Some(PlayerSlot(2)), &[0][..]),
        "Steam ID 3 is slot 2, whose flag is shown"
    );
    let someone_elses = ReviewQueue::new(&open, &i_am(1));
    assert!(
        someone_elses.order().is_empty(),
        "the player in slot 0 has no flag in this match"
    );
    let a_stranger = ReviewQueue::new(&open, &i_am(99));
    assert_eq!(
        (a_stranger.filter().player, a_stranger.order().len()),
        (None, 1),
        "someone who did not play sees every player's flags"
    );
    let first_run = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(
        first_run.filter(),
        FindingFilter::default(),
        "and so does a first run"
    );
}

#[test]
fn stepping_selects_the_first_flag_then_stops_at_the_ends_and_a_filter_keeps_what_it_shows() {
    let open = opened();
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(queue.selected(), None, "nothing is selected at first");
    assert_eq!(
        queue.step(ListStep::Next),
        Some(0),
        "the first step selects the top"
    );
    assert_eq!(
        queue.step(ListStep::Next),
        Some(0),
        "the last flag stays selected"
    );
    assert_eq!(
        queue.step(ListStep::Previous),
        Some(0),
        "and so does the first"
    );
    let team_flashes_only = FindingFilter {
        flag: Some(Flag::TeamFlash),
        ..FindingFilter::default()
    };
    queue.set_filter(team_flashes_only, &open);
    assert_eq!(
        (queue.order().len(), queue.selected()),
        (0, None),
        "a flag the filter hides is no longer selected"
    );
    assert_eq!(
        queue.step(ListStep::Next),
        None,
        "an empty queue has no step"
    );
    queue.select(0);
    assert_eq!(queue.selected(), None, "a hidden flag cannot be selected");
}

#[test]
fn a_queue_line_says_what_who_and_when_by_the_clock_that_starts_after_freeze_time() {
    let mut open = opened();
    let words = words_in(Language::English);
    let round = &mut open.rounds[0];
    round.freeze_end = Tick(round.start.0 + (15.0 * TICKS_PER_SECOND) as i32);
    let five_seconds_live = Tick(round.freeze_end.0 + (5.0 * TICKS_PER_SECOND) as i32);
    open.findings[0].tick = five_seconds_live;
    let line = queue_line(&open.findings[0], &open, &words);
    assert_eq!(
        (line.title.as_str(), line.who.as_str(), line.when.as_str()),
        ("Untraded, teammate close", "player 3", "Round 1, 0:05"),
        "what, who and when, as the game's own round timer shows it"
    );
}

#[test]
fn an_opened_flag_shows_its_numbers_as_tiles_and_its_names_as_lines() {
    let open = opened();
    let words = words_in(Language::English);
    let finding = open.findings.first().expect("the demo has a finding");
    let line = queue_line(finding, &open, &words);
    assert_eq!(
        (line.round, line.clock.as_str()),
        (1, "0:00"),
        "round and clock apart"
    );
    let detail = flag_detail(finding, &open, &words);
    assert!(
        detail.why.starts_with("A teammate was close"),
        "why it matters: {}",
        detail.why
    );
    assert!(
        detail.tiles.contains(&EvidenceTile {
            value: "1 u".to_owned(),
            label: "nearest teammate".to_owned(),
            limit: Some("limit 750 u".to_owned()),
        }),
        "a distance is a number with its unit and its limit: {:?}",
        detail.tiles
    );
    assert_eq!(
        detail.lines,
        vec!["Killed by player 2.".to_owned()],
        "a name is a line, not a tile"
    );
    assert_eq!(
        detail.tiles.len() + detail.lines.len(),
        finding.evidence.len(),
        "every piece of evidence is shown once"
    );
}

#[test]
fn the_filters_step_through_every_player_and_every_flag_and_back_to_all() {
    let open = opened();
    let mut player = None;
    let mut players_seen = Vec::new();
    loop {
        player = player_after(player, &open);
        match player {
            Some(slot) => players_seen.push(slot.0),
            None => break,
        }
    }
    assert_eq!(
        players_seen,
        [0, 1, 2, 3],
        "each player once, then everyone"
    );
    let mut flag = None;
    let mut flags_seen = 0;
    loop {
        flag = flag_after(flag);
        if flag.is_none() {
            break;
        }
        flags_seen += 1;
    }
    let flags: usize = RULES.iter().map(|rule| rule.spec().flags.len()).sum();
    assert_eq!(flags_seen, flags, "each flag once, then every flag");
}

#[test]
fn a_verdict_on_a_flag_is_kept_for_the_next_run_and_can_be_taken_back() {
    let open = opened();
    let kept = MemoryFile::default();
    let right = judge_request(&open, 0, Some(Verdict::Right)).expect("the demo has a finding");
    let judged = change_kept(&kept, |judgments| judge(judgments, &right))
        .expect("kept")
        .value;
    assert_eq!(
        match_verdicts(&judged, &open).verdict(0),
        Some(Verdict::Right),
        "the change holds the new word"
    );
    let next_run = read_kept::<Judgments>(&kept).expect("the judgments read");
    assert_eq!(next_run, judged, "the next run reads the same");
    assert_eq!(
        match_verdicts(&next_run, &open).judged_line(&[0]),
        "1 my mistake, 0 not on me",
        "the count for under the queue"
    );
    let mut another_match = open.clone();
    another_match.match_id = MatchId([9; 32]);
    assert_eq!(
        match_verdicts(&next_run, &another_match).judged_line(&[0]),
        "0 my mistake, 0 not on me",
        "a verdict given in another match is not counted in this one"
    );
    let taken_back = judge_request(&open, 0, None).expect("the demo has a finding");
    let judged = change_kept(&kept, |judgments| judge(judgments, &taken_back))
        .expect("kept")
        .value;
    assert_eq!(judged, Judgments::default(), "nothing is judged again");
    assert_eq!(
        judge_request(&open, 7, Some(Verdict::Wrong)),
        None,
        "a finding the match does not have cannot be judged"
    );
}

#[test]
fn what_the_rules_measured_for_a_player_reads_as_a_share_of_a_count() {
    let open = opened();
    let words = words_in(Language::English);
    let shooter = metric_lines(&open, PlayerSlot(1), &words);
    let standing_still = MetricLine {
        name: "Shots standing still".to_owned(),
        value: "100% of 1".to_owned(),
    };
    assert!(
        shooter.contains(&standing_still),
        "the one who fired the demo's one bullet: {shooter:?}"
    );
    assert_eq!(
        metric_lines(&open, PlayerSlot(3), &words),
        [],
        "someone who never fired has nothing measured"
    );
}

/// The hand-written match, with player 1 given four jiggle peeks and six
/// wide swings.
fn opened_with_peeks() -> OpenMatch {
    let mut open = opened();
    let peek = |kind, measure, part, whole| Metric {
        kind: MetricKind::Peek(kind, measure),
        player: PlayerSlot(1),
        part,
        whole,
    };
    open.metrics.extend([
        peek(PeekKind::Jiggle, PeekMeasure::ShotAt, 1, 4),
        peek(PeekKind::WideSwing, PeekMeasure::ShotAt, 3, 6),
        peek(PeekKind::WideSwing, PeekMeasure::FightsWon, 2, 3),
        peek(PeekKind::WideSwing, PeekMeasure::FightsLost, 1, 3),
        peek(PeekKind::WideSwing, PeekMeasure::Stopped, 2, 3),
    ]);
    open
}

#[test]
fn a_players_peeks_read_as_one_line_a_kind_and_stay_out_of_the_metric_lines() {
    let open = opened_with_peeks();
    let (player, words) = (PlayerSlot(1), words_in(Language::English));
    let lines = peek_lines(&open, player, &words);
    let cells: Vec<(&str, [&str; 5])> = lines
        .iter()
        .map(|line| {
            (
                line.name.as_str(),
                line.cells.each_ref().map(String::as_str),
            )
        })
        .collect();
    assert_eq!(
        cells,
        [
            ("Jiggle peeks", ["4", "1", "0", "0", "–"]),
            ("Tight swings", ["0", "0", "0", "0", "–"]),
            ("Wide swings", ["6", "3", "2", "1", "2/3"]),
        ]
    );
    assert_eq!(peek_counts(&open, player), [4, 0, 6]);
    assert!(
        metric_lines(&open, player, &words)
            .iter()
            .all(|line| !line.name.contains("wing") && !line.name.contains("iggle")),
        "the peeks are not repeated as lines"
    );
    assert_eq!(
        peek_lines(&open, PlayerSlot(3), &words),
        [],
        "no table for a player who made no peek"
    );
}

/// The hand-written match with its one finding seven times over, in rounds
/// 1 to 7, so that a queue is longer than its short list.
fn opened_with_seven_flags() -> OpenMatch {
    let mut open = opened();
    let finding = open.findings[0].clone();
    open.findings = (1..=7)
        .map(|round| {
            let mut finding = finding.clone();
            finding.round = round;
            finding
        })
        .collect();
    open
}

#[test]
fn a_list_opens_on_the_gravest_five_and_holds_the_whole_queue_when_asked_or_stepped_past_them() {
    let open = opened_with_seven_flags();
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(queue.order().len(), 7, "the queue has every flag");
    assert_eq!(
        queue.listed(false),
        &queue.order()[..5],
        "the list opens on five"
    );
    assert_eq!(
        queue.listed(true),
        queue.order(),
        "and holds all of them when asked"
    );
    assert_eq!(queue.place(), None, "nothing is selected at first");
    for _ in 0..5 {
        queue.step(ListStep::Next);
    }
    assert_eq!(queue.place(), Some(4), "five steps reach the fifth flag");
    assert_eq!(
        queue.listed(false).len(),
        5,
        "which the short list still holds"
    );
    queue.step(ListStep::Next);
    assert_eq!(
        (queue.place(), queue.listed(false).len()),
        (Some(5), 7),
        "a step past the short list shows the whole queue"
    );
    let one_flag = ReviewQueue::new(&opened(), &Settings::default());
    assert_eq!(
        one_flag.listed(false).len(),
        1,
        "a short queue is listed whole"
    );
}

#[test]
fn a_session_shows_as_many_flags_as_asked_in_the_order_asked() {
    let mut open = opened_with_seven_flags();
    for (at, finding) in open.findings.iter_mut().enumerate() {
        finding.severity = at as f32;
        finding.tick = Tick(1_000 * (7 - at as i32));
    }
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(
        queue.order()[0],
        6,
        "costliest first leads with the gravest"
    );
    let mut review = ReviewSettings {
        session: SessionSize::All,
        ..ReviewSettings::default()
    };
    queue.set_review(&review, &open);
    assert_eq!(
        queue.listed(false).len(),
        7,
        "a session of all lists every flag"
    );
    review.order = ReviewOrder::MatchOrder;
    queue.set_review(&review, &open);
    assert_eq!(
        queue.order(),
        &[6, 5, 4, 3, 2, 1, 0][..],
        "match order goes by when each happened"
    );
}

#[test]
fn the_strip_of_rounds_marks_the_rounds_of_the_flags_a_list_holds() {
    let open = opened_with_seven_flags();
    let queue = ReviewQueue::new(&open, &Settings::default());
    let mut rounds = flagged_rounds(queue.listed(false), &open);
    rounds.sort_unstable();
    assert_eq!(rounds.len(), 5, "one round a listed flag");
    let mut every_round = flagged_rounds(queue.order(), &open);
    every_round.sort_unstable();
    assert_eq!(
        every_round,
        [1, 2, 3, 4, 5, 6, 7],
        "and every round for the whole queue"
    );
    assert!(
        flagged_rounds(&[99], &open).is_empty(),
        "a finding the match does not have marks no round"
    );
}

#[test]
fn the_count_on_a_topic_follows_the_player_shown_and_not_the_kind_picked() {
    let open = opened_with_seven_flags();
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(
        (
            queue.count_on(None, &open),
            queue.count_on(Some(FlagTopic::Positioning), &open),
            queue.count_on(Some(FlagTopic::Aim), &open)
        ),
        (7, 7, 0),
        "seven untraded deaths are seven flags, all on positioning"
    );
    let team_flashes_only = FindingFilter {
        flag: Some(Flag::TeamFlash),
        ..FindingFilter::default()
    };
    queue.set_filter(team_flashes_only, &open);
    assert_eq!(
        (queue.order().len(), queue.count_on(None, &open)),
        (0, 7),
        "a kind that hides them all leaves the count as it was"
    );
    let nobody = FindingFilter {
        player: Some(PlayerSlot(9)),
        ..FindingFilter::default()
    };
    queue.set_filter(nobody, &open);
    assert_eq!(
        queue.count_on(None, &open),
        0,
        "a player with no flags counts none"
    );
}

/// The demo's one flag six times over, three in a round, 100 ticks apart.
fn six_flags() -> OpenMatch {
    let mut open = opened();
    let flag = open.findings[0].clone();
    open.findings = (0..6u16)
        .map(|at| Finding {
            round: flag.round + at / 3,
            event: at,
            tick: Tick(flag.tick.0 + i32::from(at) * 100),
            ..flag.clone()
        })
        .collect();
    open
}

fn flagged_player(open: &OpenMatch) -> SteamId {
    open.players[usize::from(open.findings[0].player.0)].steam_id
}

/// "My mistake" on flag `finding` of the match, given `off` ticks from it.
fn judgment_near(open: &OpenMatch, finding: usize, off: i32) -> Judgment {
    let finding = &open.findings[finding];
    Judgment {
        match_id: open.match_id,
        flag: finding.flag,
        player: flagged_player(open),
        round: finding.round,
        event: finding.event,
        tick: Some(Tick(finding.tick.0 + off)),
        verdict: Verdict::Right,
        evidence: Vec::new(),
        reason: None,
    }
}

/// On the six flags: one exact with a reason, one near enough, one too
/// far, two near one flag, one by its place in the list, one in another
/// match.
fn judgments_of_each_kind(open: &OpenMatch) -> Judgments {
    let same_moment = i32::try_from(SAME_MOMENT_TICKS).expect("a few ticks");
    let near = |finding, off| judgment_near(open, finding, off);
    Judgments::from(vec![
        Judgment {
            verdict: Verdict::Wrong,
            reason: Some(NotOnMe::InfoPlay),
            ..near(0, 0)
        },
        near(1, same_moment),
        near(2, same_moment + 1),
        near(3, 5),
        Judgment {
            verdict: Verdict::Wrong,
            ..near(3, 2)
        },
        Judgment {
            tick: None,
            ..near(4, 0)
        },
        Judgment {
            match_id: MatchId([9; 32]),
            ..near(5, 0)
        },
    ])
}

#[test]
fn the_verdicts_looked_up_for_a_match_are_those_each_flag_finds_alone() {
    let open = six_flags();
    let judgments = judgments_of_each_kind(&open);
    let verdicts = match_verdicts(&judgments, &open);
    let alone: Vec<_> = (0..open.findings.len())
        .map(|finding| {
            let judged = Judged {
                match_id: open.match_id,
                player: flagged_player(&open),
                finding: &open.findings[finding],
            };
            (judgments.verdict(&judged), judgments.reason(&judged))
        })
        .collect();
    let together: Vec<_> = (0..open.findings.len())
        .map(|finding| (verdicts.verdict(finding), verdicts.reason(finding)))
        .collect();
    assert_eq!(together, alone, "the same word on every flag either way");
    assert_eq!(
        together,
        [
            (Some(Verdict::Wrong), Some(NotOnMe::InfoPlay)),
            (Some(Verdict::Right), None),
            (None, None),
            (Some(Verdict::Wrong), None),
            (Some(Verdict::Right), None),
            (None, None),
        ],
        "exact, near enough, too far, the nearer of two, by place, another match's"
    );
    assert_eq!(
        verdicts.verdict(6),
        None,
        "no word on a flag the match lacks"
    );
}

#[test]
fn a_flag_set_aside_as_not_a_mistake_leaves_the_queue_until_asked_for() {
    let open = opened();
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    queue.step(ListStep::Next);
    assert_eq!(queue.selected(), Some(0));
    let mut judgments = Judgments::default();
    let wrong = judge_request(&open, 0, Some(Verdict::Wrong)).expect("the demo has a finding");
    judge(&mut judgments, &wrong);
    let set_aside = match_verdicts(&judgments, &open).set_aside();
    assert_eq!(set_aside, [0]);
    queue.set_aside(set_aside, &open);
    assert_eq!(
        (
            queue.order(),
            queue.selected(),
            queue.set_aside_count(&open)
        ),
        (&[][..], None, 1),
        "the only flag is set aside, so nothing is left to select"
    );
    assert_eq!(queue.count_on(None, &open), 0);
    queue.toggle_set_aside(&open);
    assert!(queue.shows_set_aside());
    assert_eq!(queue.order(), &[0][..], "shown again when asked for");
}

#[test]
fn a_limit_typed_in_its_box_reads_in_its_unit_and_stays_within_what_it_can_be_set_to() {
    let specs = RULES.iter().flat_map(|rule| rule.spec().thresholds.iter());
    for (spec, distances) in specs.flat_map(|spec| DISTANCES.map(|distances| (spec, distances))) {
        let shown = box_text(spec.default, spec.unit, distances);
        let read = typed_limit(&shown, spec, distances).expect("what a box shows reads back");
        assert!(
            (read - spec.default).abs() <= 0.05 * spec.default.abs().max(1.0),
            "{} reads back near its default in {distances:?}",
            spec.key
        );
        assert_eq!(
            typed_limit("100000", spec, distances),
            Some(spec.max),
            "{} is cut to its most",
            spec.key
        );
        assert_eq!(
            typed_limit("-5", spec, distances),
            Some(spec.min),
            "{} is raised to its least",
            spec.key
        );
        assert_eq!(
            typed_limit("fast", spec, distances),
            None,
            "{} takes only numbers",
            spec.key
        );
    }
}

const DISTANCES: [Distances; 2] = [Distances::GameUnits, Distances::Metres];

#[test]
fn a_distance_shown_in_metres_is_typed_back_in_metres() {
    let spec = RULES
        .iter()
        .flat_map(|rule| rule.spec().thresholds.iter())
        .find(|spec| spec.unit == Unit::Units)
        .expect("a rule has a distance");
    assert_eq!(
        unit_word(spec.unit, Distances::Metres),
        "m",
        "metres say so"
    );
    let read = typed_limit("10", spec, Distances::Metres).expect("ten metres read");
    assert!(
        (read - 10.0 / 0.0254).abs() < 1.0,
        "ten metres are about 394 units, read {read}"
    );
}
