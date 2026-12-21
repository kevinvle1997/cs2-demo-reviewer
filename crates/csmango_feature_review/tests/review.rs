// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    DriverError, FindingFilter, Flag, FlagTopic, Judgments, Language, MatchAsk, OpenMatch,
    PlayerSlot, Problem, RULES, Reason, Settings, SettingsDriver, SteamId, UNTUNED, Verdict,
    open_match, words_in,
};
use csmango_feature_review::{
    EvidenceTile, JudgeController, MetricLine, ReviewQueue, SetMeController, Step,
    evidence_sentences, flag_after, flag_detail, flagged_rounds, judge_request, judged_line,
    kept_judgments, kept_settings, metric_lines, player_after, queue_line, set_aside_findings,
    verdict_of,
};

/// The hand-written demo, stored and opened: its one finding is the CT in
/// slot 2 dying untraded beside a teammate in round 1.
fn opened() -> OpenMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    open_match(
        MatchAsk {
            match_id: match_id(&store),
            tuning: &UNTUNED,
        },
        drivers_of(&store),
        &mut Vec::new(),
    )
    .expect("the match is stored")
}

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
        queue.step(Step::Next),
        Some(0),
        "the first step selects the top"
    );
    assert_eq!(
        queue.step(Step::Next),
        Some(0),
        "the last flag stays selected"
    );
    assert_eq!(queue.step(Step::Previous), Some(0), "and so does the first");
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
    assert_eq!(queue.step(Step::Next), None, "an empty queue has no step");
    queue.select(0);
    assert_eq!(queue.selected(), None, "a hidden flag cannot be selected");
}

#[test]
fn a_queue_line_and_its_evidence_are_sentences_with_nothing_left_to_fill() {
    let open = opened();
    let words = words_in(Language::English);
    let finding = open.findings.first().expect("the demo has a finding");
    let line = queue_line(finding, &open, &words);
    assert_eq!(
        (line.title.as_str(), line.who.as_str(), line.when.as_str()),
        ("Died untraded, teammate close", "player 3", "Round 1, 0:00"),
        "what, who and when"
    );
    let sentences = evidence_sentences(finding, &open, &words);
    assert_eq!(
        sentences.len(),
        5,
        "why it matters, then four pieces of evidence"
    );
    assert!(
        sentences.contains(&"Killed by player 2.".to_owned())
            && sentences.contains(
                &"The nearest teammate was 1 units away. Past 750 units counts as isolated."
                    .to_owned()
            ),
        "names and numbers are filled in: {sentences:?}"
    );
    assert!(
        sentences.iter().all(|sentence| !sentence.contains('{')),
        "no placeholder is left: {sentences:?}"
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
        detail.why.starts_with("A teammate was near enough"),
        "why it matters: {}",
        detail.why
    );
    assert!(
        detail.tiles.contains(&EvidenceTile {
            value: "1 u".to_owned(),
            label: "to the nearest teammate".to_owned(),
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

/// A settings file kept in memory, or one that cannot be written.
#[derive(Default)]
struct KeptSettings {
    text: RefCell<Option<String>>,
    read_only: bool,
}

impl SettingsDriver for KeptSettings {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.text.borrow().clone())
    }

    fn write(&self, settings: &str) -> Result<(), DriverError> {
        if self.read_only {
            return Err(DriverError {
                reason: Reason::SettingsFailed("the disk is read-only".to_owned()),
            });
        }
        *self.text.borrow_mut() = Some(settings.to_owned());
        Ok(())
    }
}

#[test]
fn saying_who_i_am_is_kept_for_the_next_run_and_can_be_taken_back() {
    let kept = KeptSettings::default();
    let controller = SetMeController { settings: &kept };
    let reply = controller
        .set(Some(SteamId(3)))
        .expect("the settings are kept");
    assert_eq!(reply.value, i_am(3), "the reply holds the new settings");
    assert_eq!(kept_settings(&kept), Ok(i_am(3)), "the next run reads them");
    controller.set(None).expect("the settings are kept");
    assert_eq!(
        kept_settings(&kept),
        Ok(Settings::default()),
        "being nobody is kept too"
    );
}

#[test]
fn settings_that_cannot_be_written_are_a_problem_the_user_is_told() {
    let kept = KeptSettings {
        read_only: true,
        ..KeptSettings::default()
    };
    let controller = SetMeController { settings: &kept };
    assert_eq!(
        controller.set(Some(SteamId(3))).map(|reply| reply.value),
        Err(Problem::SettingsNotKept),
        "the write failed"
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
    let kept = KeptSettings::default();
    let controller = JudgeController { judgments: &kept };
    let right = judge_request(&open, 0, Some(Verdict::Right)).expect("the demo has a finding");
    let reply = controller.judge(&right).expect("the judgment is kept");
    assert_eq!(
        verdict_of(&reply.value, &open, 0),
        Some(Verdict::Right),
        "the reply holds the new word"
    );
    let next_run = kept_judgments(&kept).expect("the judgments read");
    assert_eq!(next_run, reply.value, "the next run reads the same");
    assert_eq!(
        judged_line(&next_run),
        "Judged so far: 1 right, 0 not a mistake",
        "the count for under the queue"
    );
    let taken_back = judge_request(&open, 0, None).expect("the demo has a finding");
    let reply = controller.judge(&taken_back).expect("the judgment is kept");
    assert_eq!(reply.value, Judgments::default(), "nothing is judged again");
    assert_eq!(
        judge_request(&open, 7, Some(Verdict::Wrong)),
        None,
        "a finding the match does not have cannot be judged"
    );
}

#[test]
fn a_verdict_that_cannot_be_written_is_a_problem_the_user_is_told() {
    let open = opened();
    let kept = KeptSettings {
        read_only: true,
        ..KeptSettings::default()
    };
    let controller = JudgeController { judgments: &kept };
    let wrong = judge_request(&open, 0, Some(Verdict::Wrong)).expect("the demo has a finding");
    assert_eq!(
        controller.judge(&wrong).map(|reply| reply.value),
        Err(Problem::SettingsNotKept),
        "the write failed"
    );
}

#[test]
fn what_the_rules_measured_for_a_player_reads_as_a_share_of_a_count() {
    let open = opened();
    let words = words_in(Language::English);
    let shooter = metric_lines(&open, PlayerSlot(1), &words);
    let standing_still = MetricLine {
        name: "Bullets fired standing still".to_owned(),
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
        queue.step(Step::Next);
    }
    assert_eq!(queue.place(), Some(4), "five steps reach the fifth flag");
    assert_eq!(
        queue.listed(false).len(),
        5,
        "which the short list still holds"
    );
    queue.step(Step::Next);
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

#[test]
fn a_flag_set_aside_as_not_a_mistake_leaves_the_queue_until_asked_for() {
    let open = opened();
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    queue.step(Step::Next);
    assert_eq!(queue.selected(), Some(0));
    let mut judgments = Judgments::default();
    let wrong = judge_request(&open, 0, Some(Verdict::Wrong)).expect("the demo has a finding");
    judgments.judge(
        &csmango_engine::Judged {
            match_id: wrong.match_id,
            player: wrong.player,
            finding: &wrong.finding,
        },
        wrong.verdict,
    );
    let set_aside = set_aside_findings(&judgments, &open);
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
