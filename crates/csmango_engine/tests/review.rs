mod common;

use common::store::{MemoryStore, change_manifest, import, match_id, open_imported};
use common::{eventful_demo, facts_of, kill, round, samples, two_round_demo};
use csmango_engine::{
    Column, Death, DecodedDemo, DecodedKill, Finding, FindingFilter, Flag, FlagSpec, FlagTopic,
    ImportOutcome, LibraryDriver, MarkerKind, MatchFacts, Metric, MetricKind, PlayerSlot, RULES,
    ReviewSettings, Rule, RuleInput, RuleSpec, Side, SteamId, Tick, UNTUNED, finding_key,
    finding_place, flag_markers, flag_spec, flag_start, flag_topic, manifest_from_json,
    manifest_json, match_joins, mistake_flags, queue_order, run_rules, shows,
};

fn facts(demo: DecodedDemo) -> MatchFacts {
    facts_of(demo).expect("the demo passes the gate")
}

fn killed_by(tick: i32, victim: u64, attacker: u64) -> DecodedKill {
    DecodedKill {
        attacker: Some(SteamId(attacker)),
        ..kill(tick, victim)
    }
}

fn two_deaths() -> MatchFacts {
    let mut demo = eventful_demo();
    demo.kills.insert(2, killed_by(125, 1, 4));
    facts(demo)
}

#[test]
fn an_import_stores_what_the_rules_found_and_measured_and_opening_the_match_reads_it_back() {
    let store = MemoryStore::default();
    let outcome = import(&store, "1").expect("the demo is sound");
    let ImportOutcome::Stored(report) = outcome else {
        panic!("a new demo is stored, got {outcome:?}");
    };
    let found = run_rules(RULES, &facts(eventful_demo()), &UNTUNED);
    assert_eq!(found.failed, Vec::<&str>::new(), "no rule breaks");
    let flagged: Vec<_> = found
        .findings
        .iter()
        .map(|finding| (finding.flag, finding.player, finding.round, finding.event))
        .collect();
    assert_eq!(
        flagged,
        [(Flag::UntradedDeathTeammateClose, PlayerSlot(2), 1, 0)],
        "the CT who dies beside a teammate while the killer lives is the one finding"
    );
    assert_eq!(report.findings, 1, "the report counts the findings");
    assert!(
        !found.metrics.is_empty(),
        "the demo's one AK bullet is something to measure"
    );
    let open = open_imported(&store, &UNTUNED);
    assert_eq!(
        (open.findings, open.metrics),
        (found.findings, found.metrics),
        "the findings and metrics read back as they were found, evidence and all"
    );
}

#[test]
fn a_match_stored_by_other_rules_gets_todays_findings_when_it_is_opened() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let id = match_id(&store);
    let json = store.manifests.borrow().get(&id).cloned();
    let mut manifest = json
        .and_then(|json| manifest_from_json(&json).ok())
        .expect("the import wrote a manifest");
    manifest.rules.pop();
    store
        .manifests
        .borrow_mut()
        .insert(id, manifest_json(&manifest));
    let findings = store.bundle_folder(id).join("findings.parquet");
    assert!(
        store.files.borrow_mut().remove(&findings).is_some(),
        "the stored findings are gone, so nothing can be read from them"
    );
    let found = run_rules(RULES, &facts(eventful_demo()), &UNTUNED);
    let open = open_imported(&store, &UNTUNED);
    assert_eq!(
        (open.findings, open.metrics),
        (found.findings, found.metrics),
        "the rules ran again on the stored facts"
    );
}

#[test]
fn the_model_places_each_death_among_its_teammates_and_its_trade() {
    let mut demo = eventful_demo();
    demo.kills.insert(2, killed_by(125, 2, 4));
    let model = match_joins(&facts(demo));
    let death = model.deaths.first().expect("round 1 has a kill");
    assert_eq!(
        (death.victim, death.killer, death.side, death.order),
        (PlayerSlot(2), Some(PlayerSlot(1)), Side::Ct, 0),
        "who died, to whom, on which side, as which of the round's kills"
    );
    assert_eq!(
        (
            death.spot.x,
            death.spot.y,
            death.killer_spot.map(|spot| spot.x)
        ),
        (3.0, 120.0, Some(2.0)),
        "the victim and the killer are where their samples say at that tick"
    );
    assert_eq!(
        (
            death.teammates_alive,
            death.nearest_teammate,
            death.traded_after
        ),
        (1, Some(1.0), Some(5)),
        "one teammate lives a unit away, and the killer dies five ticks later"
    );
    let team_kill = model.deaths.last().expect("round 2 has a kill");
    assert_eq!(
        (team_kill.victim, team_kill.killer),
        (PlayerSlot(0), None),
        "a teammate's kill has no enemy killer"
    );
}

#[test]
fn the_model_joins_a_flash_to_the_blinds_it_caused() {
    let model = match_joins(&facts(eventful_demo()));
    let flash = model.grenades.first().expect("the demo has a flash");
    let blinded: Vec<_> = flash
        .blinded
        .iter()
        .map(|blinded| (blinded.player, blinded.seconds, blinded.teammate))
        .collect();
    assert_eq!(
        (flash.thrower, flash.tick, blinded),
        (PlayerSlot(0), Tick(115), vec![(PlayerSlot(3), 2.5, false)]),
        "the blind a tick after the flash went off is that flash's"
    );
}

#[test]
fn a_measure_another_build_kept_is_left_out_and_the_match_opens_as_before() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let before = open_imported(&store, &UNTUNED);
    {
        let mut files = store.files.borrow_mut();
        let kept = files
            .iter_mut()
            .find(|(file, _)| file.ends_with("metrics.parquet"));
        let (_, groups) = kept.expect("the match keeps what its rules measured");
        for column in groups.first_mut().expect("in one group") {
            match column {
                Column::Texts(kinds) => kinds.push("a_measure_of_another_build".to_owned()),
                Column::Ints(numbers) => numbers.push(1),
                Column::Floats(_) | Column::Longs(_) | Column::Flags(_) => {}
            }
        }
    }
    // The build that wrote it put its digest in the manifest too.
    let folder = store.bundle_folder(match_id(&store));
    change_manifest(&store, |manifest| {
        for table in &mut manifest.tables {
            let facts = store.file_facts(&folder.join(&table.file));
            let facts = facts.expect("each table is there");
            table.bytes = facts.bytes;
            table.digest = facts.digest;
        }
    });
    assert_eq!(
        open_imported(&store, &UNTUNED),
        before,
        "a kind this build has no name for is not damage"
    );
}

struct Broken;

static BROKEN: RuleSpec = RuleSpec {
    key: "broken",
    version: 1,
    reads: &[],
    flags: &[],
    thresholds: &[],
    metrics: &[],
};

impl Rule for Broken {
    fn spec(&self) -> &'static RuleSpec {
        &BROKEN
    }

    fn run(&self, _input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Finding> {
        panic!("this rule breaks on purpose")
    }
}

#[test]
fn a_death_spot_the_game_left_unnamed_gives_a_repeated_death_no_blank_place() {
    let mut demo = two_round_demo();
    demo.round_events.extend(round(200, 3));
    demo.samples = samples(1..=260);
    demo.samples.names = vec![String::new()];
    demo.kills = vec![kill(120, 3), kill(170, 3), kill(220, 3)];
    let run = run_rules(RULES, &facts(demo), &UNTUNED);
    let repeated = run
        .findings
        .iter()
        .find(|finding| finding.flag == Flag::RepeatedDeathSpot)
        .expect("three deaths in one spot to one angle are a habit");
    assert_eq!(
        finding_place(repeated),
        None,
        "a place the game left blank is left out, not shown as an empty name"
    );
}

#[test]
fn a_rule_that_breaks_costs_its_own_findings_and_nobody_elses() {
    let facts = two_deaths();
    let sound = run_rules(RULES, &facts, &UNTUNED);
    let mut rules: Vec<&dyn Rule> = vec![&Broken];
    rules.extend(RULES);
    let with_broken = run_rules(&rules, &facts, &UNTUNED);
    assert_eq!(with_broken.failed, ["broken"], "the broken rule is named");
    assert_eq!(
        with_broken.findings, sound.findings,
        "every other rule's findings are there"
    );
}

static HALVES: RuleSpec = RuleSpec {
    key: "halves",
    version: 1,
    reads: &[],
    flags: &[FlagSpec::mistake(
        Flag::DiedFlashed,
        FlagTopic::Utility,
        1.0,
    )],
    thresholds: &[],
    metrics: &[MetricKind::AccurateSpeedShots],
};

/// A rule that flags every death and measures one thing, with one of the
/// two halves broken.
struct OneHalfBreaks {
    measuring: bool,
}

impl Rule for OneHalfBreaks {
    fn spec(&self) -> &'static RuleSpec {
        &HALVES
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        assert!(self.measuring, "this rule breaks while it flags");
        EveryDeath(Flag::DiedFlashed, &HALVES).run(input, limits)
    }

    fn measure(&self, _input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Metric> {
        assert!(!self.measuring, "this rule breaks while it measures");
        vec![Metric {
            player: PlayerSlot(0),
            kind: MetricKind::AccurateSpeedShots,
            part: 1,
            whole: 2,
        }]
    }
}

#[test]
fn a_rule_that_breaks_in_one_half_keeps_what_the_other_half_found() {
    let facts = two_deaths();
    let deaths = match_joins(&facts).deaths.len();
    let run = run_rules(&[&OneHalfBreaks { measuring: true }], &facts, &UNTUNED);
    assert_eq!(run.failed, ["halves"], "a rule broken while it measures");
    assert_eq!(run.findings.len(), deaths, "keeps the flags it found");
    assert_eq!(run.metrics, [], "and has measured nothing");
    let run = run_rules(&[&OneHalfBreaks { measuring: false }], &facts, &UNTUNED);
    assert_eq!(run.failed, ["halves"], "a rule broken while it flags");
    assert_eq!(run.findings, [], "has flagged nothing");
    assert_eq!(run.metrics.len(), 1, "and keeps what it measured");
}

#[test]
fn facts_the_joins_cannot_read_fail_every_rule_and_the_run_still_returns() {
    let mut facts = two_deaths();
    for round in &mut facts.ticks {
        round.x.clear();
    }
    let run = run_rules(RULES, &facts, &UNTUNED);
    let every_rule: Vec<&str> = RULES.iter().map(|rule| rule.spec().key).collect();
    assert_eq!(run.failed, every_rule, "no rule ran, and each is named");
    assert_eq!(
        (run.findings.len(), run.metrics.len()),
        (0, 0),
        "and nothing is found in a match nothing could read"
    );
}

/// Flags every death, with the flag and under the spec it is given.
struct EveryDeath(Flag, &'static RuleSpec);

impl Rule for EveryDeath {
    fn spec(&self) -> &'static RuleSpec {
        self.1
    }

    fn run(&self, input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Finding> {
        let flagged = |death: &Death| Finding {
            flag: self.0,
            player: death.victim,
            round: death.round,
            event: death.order,
            tick: death.tick,
            severity: 0.0,
            evidence: Vec::new(),
        };
        input.model.deaths.iter().map(flagged).collect()
    }
}

static GOOD_PLAYS: RuleSpec = RuleSpec {
    key: "good_plays",
    version: 1,
    reads: &[],
    flags: &[FlagSpec::highlight(Flag::DiedFlashed, 2.0)],
    thresholds: &[],
    metrics: &[],
};

#[test]
fn a_good_play_is_kept_apart_from_the_mistakes_and_a_lost_round_adds_nothing_to_it() {
    let facts = two_deaths();
    let mistakes = run_rules(RULES, &facts, &UNTUNED).findings;
    let good_plays = EveryDeath(Flag::DiedFlashed, &GOOD_PLAYS);
    let mut rules: Vec<&dyn Rule> = vec![&good_plays];
    rules.extend(RULES);
    let run = run_rules(&rules, &facts, &UNTUNED);
    assert_eq!(
        run.findings, mistakes,
        "the list that is queued, judged and counted holds the mistakes alone"
    );
    let deaths = match_joins(&facts).deaths.len();
    let weights: Vec<f32> = run.highlights.iter().map(|play| play.severity).collect();
    assert_eq!(
        weights,
        vec![2.0; deaths],
        "every good play is in its own list at its plain weight, the lost round's too"
    );
}

static DECLARES_ANOTHER: RuleSpec = RuleSpec {
    key: "declares_another",
    version: 1,
    reads: &[],
    flags: &[FlagSpec::mistake(Flag::TeamFlash, FlagTopic::Utility, 1.0)],
    thresholds: &[],
    metrics: &[],
};

#[test]
fn a_rule_that_raises_a_flag_it_does_not_declare_has_failed() {
    let facts = two_deaths();
    let run = run_rules(
        &[&EveryDeath(Flag::DiedFlashed, &DECLARES_ANOTHER)],
        &facts,
        &UNTUNED,
    );
    assert_eq!(run.failed, ["declares_another"], "the rule is named");
    assert_eq!(
        (run.findings, run.highlights),
        (Vec::new(), Vec::new()),
        "and nothing it raised is kept, since nothing says what kind of flag it is"
    );
}

#[test]
fn every_flag_there_is_today_is_a_mistake_to_review() {
    let mistakes: Vec<Flag> = mistake_flags().collect();
    let declared: Vec<Flag> = RULES
        .iter()
        .flat_map(|rule| rule.spec().flags)
        .map(|declared| declared.flag)
        .collect();
    assert_eq!(
        mistakes, declared,
        "the flag menus offer every flag, in the order of the rules"
    );
    assert_eq!(
        (
            flag_spec(Flag::TeamFlashDeath).weight,
            flag_spec(Flag::FlashNoEffect).weight
        ),
        (5.0, 1.0),
        "a flash that got a teammate killed weighs most, one that did nothing least"
    );
}

#[test]
fn the_same_match_gives_the_same_findings_sorted_by_their_keys() {
    let facts = two_deaths();
    let found = run_rules(RULES, &facts, &UNTUNED);
    assert_eq!(
        found,
        run_rules(RULES, &facts, &UNTUNED),
        "a second run finds the same"
    );
    let keys: Vec<_> = found
        .findings
        .iter()
        .map(|finding| finding_key(finding, RULES))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "the findings come in the order of their keys");
    assert_eq!(keys.len(), 2, "both untraded deaths are found");
    assert!(
        keys.iter()
            .all(|key| key.is_some_and(|key| key.rule == "untraded_death")),
        "a finding's key names its rule"
    );
}

#[test]
fn the_queue_puts_a_flag_from_a_lost_round_above_the_same_flag_from_a_won_one() {
    let facts = two_deaths();
    let found = run_rules(RULES, &facts, &UNTUNED).findings;
    let everything = FindingFilter::default();
    let queue: Vec<_> = queue_order(&found, &everything, &ReviewSettings::default())
        .into_iter()
        .filter_map(|at| found.get(at))
        .map(|finding| (finding.player, finding.severity))
        .collect();
    assert_eq!(
        queue,
        [(PlayerSlot(0), 4.5), (PlayerSlot(2), 3.0)],
        "the T's death in the round the Ts lost comes first"
    );
}

#[test]
fn a_player_or_flag_filter_shows_those_flags_alone() {
    let found = run_rules(RULES, &two_deaths(), &UNTUNED).findings;
    let only_the_ct = FindingFilter {
        player: Some(PlayerSlot(2)),
        ..FindingFilter::default()
    };
    assert_eq!(
        queue_order(&found, &only_the_ct, &ReviewSettings::default()).len(),
        1,
        "a player filter shows that player's flags alone"
    );
    let only_untraded = FindingFilter {
        flag: Some(Flag::UntradedDeathTeammateClose),
        ..FindingFilter::default()
    };
    assert_eq!(
        queue_order(&found, &only_untraded, &ReviewSettings::default()).len(),
        2,
        "a flag filter shows both deaths with that flag"
    );
    let only_team_flashes = FindingFilter {
        flag: Some(Flag::TeamFlash),
        ..FindingFilter::default()
    };
    assert!(
        !found
            .iter()
            .any(|finding| shows(&only_team_flashes, finding)),
        "a flag filter hides every other flag"
    );
}

#[test]
fn a_topic_filter_shows_the_flags_on_that_topic_alone() {
    let facts = two_deaths();
    let found = run_rules(RULES, &facts, &UNTUNED).findings;
    let on = |topic| FindingFilter {
        topic: Some(topic),
        ..FindingFilter::default()
    };
    assert_eq!(
        queue_order(
            &found,
            &on(FlagTopic::Positioning),
            &ReviewSettings::default()
        )
        .len(),
        2,
        "both untraded deaths are about positioning"
    );
    assert!(
        queue_order(&found, &on(FlagTopic::Aim), &ReviewSettings::default()).is_empty(),
        "and neither is about aim"
    );
    assert_eq!(
        (
            flag_topic(Flag::RepeatedDeathSpot),
            flag_topic(Flag::HeNoEffect),
            flag_topic(Flag::WhiffedDuel)
        ),
        (
            Some(FlagTopic::Positioning),
            Some(FlagTopic::Utility),
            Some(FlagTopic::Aim)
        ),
        "a death spot is positioning, a grenade is utility, a duel is aim"
    );
}

#[test]
fn a_flag_starts_the_replay_five_seconds_before_it_and_marks_its_round() {
    let facts = two_deaths();
    let found = run_rules(RULES, &facts, &UNTUNED).findings;
    let late = Finding {
        tick: Tick(1000),
        ..found.first().expect("there is a finding").clone()
    };
    assert_eq!(
        flag_start(&late, &facts.rounds),
        Tick(680),
        "five seconds are 320 ticks"
    );
    let early = found.first().expect("there is a finding");
    assert_eq!(
        flag_start(early, &facts.rounds),
        Tick(100),
        "never before the round starts"
    );
    let round = facts.rounds.first().expect("the demo has a round");
    let marks = flag_markers(round, &found, &FindingFilter::default());
    let kinds: Vec<MarkerKind> = marks.iter().map(|mark| mark.kind).collect();
    assert_eq!(
        kinds,
        [MarkerKind::Flag(Flag::UntradedDeathTeammateClose); 2],
        "each of the round's flags is a mark on its timeline"
    );
    let second_round = facts.rounds.last().expect("the demo has two rounds");
    assert!(
        flag_markers(second_round, &found, &FindingFilter::default()).is_empty(),
        "a round without flags has no flag marks"
    );
}
