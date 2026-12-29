use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use csmango_engine::{
    ArchiveFile, ClipAnchor, ClipChange, ClipInput, ClipLength, ClipOutcome, ClipRequest,
    ClipSettings, ClipView, Death, DriverError, Engagement, Evidence, EvidenceKind, FightEnd,
    Fighter, Finding, Flag, Language, MatchId, MatchModel, Measure, Peek, PeekFight, PeekKind,
    PeekOutcome, PlayerSlot, Problem, RULES, RecorderDriver, RecorderFacts, RecorderStep,
    RecordingJob, RecordingPlan, RoundFact, Settings, SettingsChange, Side, Spot, TRIGGERS, Team,
    Tick, TriggerSource, WatchRequest, clip_file, clip_stem, plan_clips, record_clips,
    recording_passes, recording_time_limit, rule_of, words_in,
};

const ME: PlayerSlot = PlayerSlot(0);
const KILLER: PlayerSlot = PlayerSlot(7);
const DEATH: i32 = 5_000;

fn round() -> RoundFact {
    RoundFact {
        number: 3,
        start: Tick(1_000),
        freeze_end: Tick(2_000),
        end: Tick(8_000),
        last: Tick(8_400),
        winner: Side::Ct,
        t_team: Team::A,
        lineup: 0x3ff,
        reason: "t_killed".to_owned(),
    }
}

fn death() -> Death {
    Death {
        round: 3,
        order: 4,
        tick: Tick(DEATH),
        victim: ME,
        side: Side::T,
        killer: Some(KILLER),
        spot: Spot::default(),
        killer_spot: Some(Spot::default()),
        place: 0,
        traded_after: None,
        teammates_alive: 2,
        nearest_teammate: None,
        after_the_end: false,
    }
}

fn fighter(player: PlayerSlot) -> Fighter {
    Fighter {
        player,
        seen: None,
        crosshair_off: None,
        first_shot: None,
        shots: 0,
        hits: 0,
        damage: 0,
    }
}

fn lost_fight(first: i32) -> Engagement {
    Engagement {
        round: 3,
        order: 0,
        first: Tick(first),
        last: Tick(DEATH),
        fighters: [fighter(ME), fighter(KILLER)],
        died: Some(0),
    }
}

fn model(deaths: Vec<Death>, engagements: Vec<Engagement>) -> MatchModel {
    MatchModel {
        deaths,
        engagements,
        ..MatchModel::default()
    }
}

fn planned(model: &MatchModel, findings: &[Finding], settings: &ClipSettings) -> Vec<ClipRequest> {
    let input = ClipInput {
        model,
        rounds: &[round()],
        findings,
        peeks: &[],
        subject: ME,
        settings,
    };
    plan_clips(&input).clips
}

fn default_plan(model: &MatchModel) -> Vec<ClipRequest> {
    planned(model, &[], &ClipSettings::default())
}

#[test]
fn a_death_gets_a_clip_from_my_eyes_and_one_from_the_killers_over_the_same_ticks() {
    let clips = default_plan(&model(vec![death()], vec![lost_fight(4_800)]));
    let views: Vec<(ClipView, PlayerSlot)> =
        clips.iter().map(|clip| (clip.view, clip.viewer)).collect();
    assert_eq!(
        views,
        [(ClipView::Own, ME), (ClipView::Killer, KILLER)],
        "my own view first, then the killer's"
    );
    for clip in &clips {
        assert_eq!(
            (clip.first, clip.last),
            (Tick(4_800 - 192), Tick(DEATH + 128)),
            "three seconds before the first bullet to two seconds after the death"
        );
        assert_eq!(clip.moment, Tick(DEATH), "the clip is about the death");
        assert_eq!(clip.anchor, ClipAnchor::Kill(4), "it hangs on the kill");
    }
}

#[test]
fn a_death_with_no_fight_before_it_still_shows_four_seconds_of_run_up() {
    let clips = default_plan(&model(vec![death()], Vec::new()));
    assert_eq!(
        clips.first().map(|clip| clip.first),
        Some(Tick(DEATH - 256)),
        "four seconds before the death when no duel is known"
    );
}

#[test]
fn a_fight_that_dragged_on_is_cut_to_twelve_seconds_before_the_death() {
    let clips = default_plan(&model(vec![death()], vec![lost_fight(3_000)]));
    assert_eq!(
        clips.first().map(|clip| clip.first),
        Some(Tick(DEATH - 768)),
        "never more than twelve seconds before the death"
    );
}

#[test]
fn a_clip_never_leaves_its_round() {
    let early = Death {
        tick: Tick(1_100),
        ..death()
    };
    let late = Death {
        tick: Tick(8_350),
        ..death()
    };
    let first = default_plan(&model(vec![early], Vec::new()));
    let last = default_plan(&model(vec![late], Vec::new()));
    assert_eq!(
        first.first().map(|clip| clip.first),
        Some(Tick(1_000)),
        "a death right after the round began starts at the round's first tick"
    );
    assert_eq!(
        last.first().map(|clip| clip.last),
        Some(Tick(8_400)),
        "a death at the round's end stops at the round's last tick"
    );
}

#[test]
fn a_death_nobody_dealt_and_a_setting_switched_off_leave_only_my_own_view() {
    let fell = Death {
        killer: None,
        ..death()
    };
    let own_only = ClipSettings {
        killer_view: false,
        ..ClipSettings::default()
    };
    let by_the_world = default_plan(&model(vec![fell], Vec::new()));
    let switched_off = planned(&model(vec![death()], Vec::new()), &[], &own_only);
    for clips in [by_the_world, switched_off] {
        let views: Vec<ClipView> = clips.iter().map(|clip| clip.view).collect();
        assert_eq!(views, [ClipView::Own], "one clip, from my own eyes");
    }
}

fn whiffed_duel() -> Finding {
    Finding {
        flag: Flag::WhiffedDuel,
        player: ME,
        round: 3,
        event: 9,
        tick: Tick(4_900),
        severity: 0.0,
        evidence: vec![Evidence {
            what: EvidenceKind::Killer,
            value: Measure::Player(KILLER),
            limit: None,
        }],
    }
}

#[test]
fn a_flag_on_my_death_shares_the_deaths_two_clips() {
    let model = model(vec![death()], vec![lost_fight(4_800)]);
    let clips = planned(&model, &[whiffed_duel()], &ClipSettings::default());
    assert_eq!(clips.len(), 2, "two flags on one death are one moment");
    for clip in &clips {
        assert_eq!(
            clip.triggers,
            ["death", "whiffed_duel"],
            "the clip names both triggers that asked for it"
        );
    }
}

#[test]
fn a_trigger_switched_off_plans_nothing_of_its_own() {
    let model = model(vec![death()], vec![lost_fight(4_800)]);
    let no_deaths = ClipSettings {
        triggers_off: vec!["death".to_owned()],
        ..ClipSettings::default()
    };
    assert_eq!(
        planned(&model, &[], &no_deaths),
        Vec::new(),
        "with deaths off and no flag, nothing is recorded"
    );
    let flagged = planned(&model, &[whiffed_duel()], &no_deaths);
    let triggers: Vec<_> = flagged.iter().map(|clip| clip.triggers.clone()).collect();
    assert_eq!(
        triggers,
        [["whiffed_duel"], ["whiffed_duel"]],
        "the flag's trigger still records the death, in both views"
    );
}

const PEEK_START: i32 = 3_900;
const FIGHT_LAST: i32 = 4_400;

fn peek(start: i32) -> Peek {
    Peek {
        round: 3,
        player: ME,
        kind: PeekKind::WideSwing,
        start: Tick(start),
        out: Tick(start + 20),
        end: Tick(start + 20),
        units: 120.0,
        shakes: 0,
        order: 2,
    }
}

fn fought(start: i32, fight: PeekFight) -> PeekOutcome {
    PeekOutcome {
        peek: peek(start),
        shot_at: true,
        fight: Some(fight),
        stopped: Some(true),
    }
}

fn won_peek() -> PeekOutcome {
    let fight = PeekFight {
        end: FightEnd::Won,
        opponent: KILLER,
        last: Tick(FIGHT_LAST),
    };
    fought(PEEK_START, fight)
}

fn planned_peeks(
    model: &MatchModel,
    peeks: &[PeekOutcome],
    settings: &ClipSettings,
) -> Vec<ClipRequest> {
    let input = ClipInput {
        model,
        rounds: &[round()],
        findings: &[],
        peeks,
        subject: ME,
        settings,
    };
    plan_clips(&input).clips
}

#[test]
fn a_peek_that_began_a_fight_gets_a_clip_from_my_eyes_and_one_from_my_opponents() {
    let clips = planned_peeks(
        &model(Vec::new(), Vec::new()),
        &[won_peek()],
        &ClipSettings::default(),
    );
    let views: Vec<(ClipView, PlayerSlot)> =
        clips.iter().map(|clip| (clip.view, clip.viewer)).collect();
    assert_eq!(
        views,
        [(ClipView::Own, ME), (ClipView::Killer, KILLER)],
        "my own view first, then the opponent's"
    );
    for clip in &clips {
        assert_eq!(
            (clip.first, clip.last),
            (Tick(PEEK_START - 192), Tick(FIGHT_LAST + 128)),
            "three seconds before the peek to two seconds after the fight's last tick"
        );
        assert_eq!(clip.moment, Tick(FIGHT_LAST), "the clip is about the fight");
        assert_eq!(clip.anchor, ClipAnchor::Peek(2), "it hangs on the peek");
        assert_eq!(clip.triggers, ["peek"], "only the peek asked for it");
    }
}

#[test]
fn a_peek_that_began_no_fight_gets_no_clip() {
    let quiet = PeekOutcome {
        fight: None,
        ..won_peek()
    };
    let clips = planned_peeks(
        &model(Vec::new(), Vec::new()),
        &[quiet],
        &ClipSettings::default(),
    );
    assert_eq!(clips, Vec::new(), "a peek nobody answered records nothing");
}

#[test]
fn a_peek_i_died_in_shares_the_deaths_clips() {
    let died = PeekFight {
        end: FightEnd::Lost,
        opponent: KILLER,
        last: Tick(DEATH),
    };
    let clips = planned_peeks(
        &model(vec![death()], vec![lost_fight(4_800)]),
        &[fought(4_700, died)],
        &ClipSettings::default(),
    );
    let own: Vec<&ClipRequest> = clips
        .iter()
        .filter(|clip| clip.view == ClipView::Own)
        .collect();
    assert_eq!(own.len(), 1, "the peek and the death are one moment");
    let clip = own[0];
    assert_eq!(clip.anchor, ClipAnchor::Kill(4), "it hangs on the kill");
    assert_eq!(
        clip.triggers,
        ["death", "peek"],
        "both triggers asked for it"
    );
    assert_eq!(
        clip.first,
        Tick(4_700 - 192),
        "it starts three seconds before the peek, which came before the first bullet"
    );
}

#[test]
fn peeks_switched_off_plan_no_peek_clip() {
    let no_peeks = ClipSettings {
        triggers_off: vec!["peek".to_owned()],
        ..ClipSettings::default()
    };
    let clips = planned_peeks(&model(Vec::new(), Vec::new()), &[won_peek()], &no_peeks);
    assert_eq!(
        clips,
        Vec::new(),
        "with peeks off, a fought peek records nothing"
    );
}

#[test]
fn every_trigger_has_its_own_key_its_words_and_a_rule_behind_its_flag() {
    let words = words_in(Language::English);
    let keys: BTreeSet<&str> = TRIGGERS.iter().map(|trigger| trigger.key).collect();
    assert_eq!(keys.len(), TRIGGERS.len(), "no two triggers share a key");
    for trigger in TRIGGERS {
        let name = format!("clip_trigger_{}", trigger.key);
        assert!(words.placeholders(&name).is_some(), "{name} has its words");
        if let TriggerSource::Flag(flag) = trigger.follows {
            assert!(
                rule_of(flag, RULES).is_some(),
                "a rule in the list raises the flag {} follows",
                trigger.key
            );
        }
    }
}

#[test]
fn a_clips_file_is_named_by_match_player_round_kill_and_view() {
    let clips = default_plan(&model(vec![death()], Vec::new()));
    let names: Vec<String> = clips
        .iter()
        .map(|clip| clip_stem(MatchId([0xab; 32]), clip))
        .collect();
    assert_eq!(
        names,
        [
            "abababababababab_p0_r03_k4_own",
            "abababababababab_p0_r03_k4_killer"
        ],
        "a name that a re-decode does not change"
    );
    let file = clip_file(Path::new("clips"), MatchId([0xab; 32]), &clips[0]);
    assert_eq!(
        file,
        Path::new("clips").join("abababababababab_p0_r03_k4_own.mp4"),
        "the file sits in the clips folder as an MP4"
    );
}

fn two_deaths(gap: i32) -> RecordingPlan {
    let second = Death {
        order: 6,
        tick: Tick(DEATH + 128 + gap + 256),
        ..death()
    };
    let clips = default_plan(&model(vec![death(), second], Vec::new()));
    RecordingPlan { clips }
}

#[test]
fn the_two_views_of_a_death_are_recorded_in_two_passes_through_the_demo() {
    let passes = recording_passes(&two_deaths(2_000));
    let clips: Vec<Vec<usize>> = passes
        .iter()
        .map(|pass| pass.takes.iter().map(|take| take.clip).collect())
        .collect();
    assert_eq!(
        clips,
        [[0, 2], [1, 3]],
        "my views in the first pass, the killers' in the second"
    );
    let first = &passes[0];
    assert_eq!(
        first.enter,
        Tick(DEATH - 256 - 64 - 16),
        "the pass enters a second and a bit before its first clip"
    );
    assert_eq!(
        first.takes[0].look,
        Tick(DEATH - 256 - 64),
        "the view is set a second before the first frame kept"
    );
    assert_eq!(
        first.takes[1].then,
        RecorderStep::NextPass,
        "then the demo is gone through again"
    );
    assert_eq!(
        passes[1].takes[1].then,
        RecorderStep::Quit,
        "the last take closes the game"
    );
}

#[test]
fn the_recorder_skips_ahead_to_a_far_clip_and_plays_on_to_a_near_one() {
    let far = recording_passes(&two_deaths(2_000));
    let near = recording_passes(&two_deaths(150));
    let next_look = DEATH + 128 + 2_000 - 64;
    assert_eq!(
        far[0].takes[0].then,
        RecorderStep::JumpTo(Tick(next_look - 16)),
        "more than three seconds to the next clip is worth a jump"
    );
    assert_eq!(
        near[0].takes[0].then,
        RecorderStep::PlayOn,
        "a clip that starts within three seconds is reached by playing on"
    );
}

#[test]
fn a_run_may_take_the_launch_and_twenty_times_its_clips() {
    let plan = RecordingPlan {
        clips: default_plan(&model(vec![death()], Vec::new())),
    };
    assert_eq!(
        recording_time_limit(&plan),
        Duration::from_secs(180 + 2 * 7 * 20),
        "two clips of six seconds, each with its second of lead, twenty times over, and the launch"
    );
}

struct Recorder(RecorderFacts);

impl RecorderDriver for Recorder {
    fn facts(&self) -> Result<RecorderFacts, DriverError> {
        Ok(self.0)
    }

    fn record(&self, job: &RecordingJob<'_>, _: Duration) -> Result<Vec<ClipOutcome>, DriverError> {
        Ok(vec![
            ClipOutcome::Recorded { bytes: 1 };
            job.plan.clips.len()
        ])
    }

    fn watch(&self, _: &WatchRequest<'_>) -> Result<(), DriverError> {
        Ok(())
    }

    fn install(&self, _: &[ArchiveFile]) -> Result<(), DriverError> {
        Ok(())
    }
}

fn recorded_with(facts: RecorderFacts) -> Result<Vec<ClipOutcome>, Problem> {
    let plan = RecordingPlan {
        clips: default_plan(&model(vec![death()], Vec::new())),
    };
    let job = RecordingJob {
        match_id: MatchId([1; 32]),
        demo: Path::new("match.dem"),
        clips: Path::new("clips"),
        players: &[],
        plan: &plan,
        settings: &ClipSettings::default(),
    };
    record_clips(&job, &Recorder(facts)).map_err(Problem::from)
}

#[test]
fn the_recorder_starts_only_with_the_game_found_its_program_there_and_steam_open() {
    let ready = RecorderFacts {
        game_found: true,
        recorder_found: true,
        game_running: false,
        steam_running: true,
    };
    let cases = [
        (ready, Ok(vec![ClipOutcome::Recorded { bytes: 1 }; 2])),
        (
            RecorderFacts {
                game_found: false,
                ..ready
            },
            Err(Problem::GameNotFound),
        ),
        (
            RecorderFacts {
                recorder_found: false,
                ..ready
            },
            Err(Problem::RecorderNotFound),
        ),
        // Said before the game is started, where it used to be found out
        // by a run that then made nothing.
        (
            RecorderFacts {
                steam_running: false,
                ..ready
            },
            Err(Problem::SteamNotRunning),
        ),
    ];
    for (facts, expected) in cases {
        assert_eq!(recorded_with(facts), expected, "with {facts:?}");
    }
}

#[test]
fn settings_kept_before_clips_existed_load_with_the_clip_defaults() {
    let kept: Settings = serde_json::from_str(r#"{"my_steam_id":null}"#)
        .expect("settings from an earlier version load");
    assert_eq!(
        kept.clips,
        ClipSettings::default(),
        "three seconds before, two after, 120 frames a second, both views"
    );
}

fn lengths(before: u32, after: u32) -> ClipSettings {
    let mut settings = Settings::default();
    settings.change(SettingsChange::Clips(ClipChange::Length(
        ClipLength::BeforeFight,
        before,
    )));
    settings.change(SettingsChange::Clips(ClipChange::Length(
        ClipLength::AfterDeath,
        after,
    )));
    settings.clips
}

#[test]
fn the_seconds_set_before_the_fight_and_after_the_death_cut_the_clip() {
    let model = model(vec![death()], vec![lost_fight(4_800)]);
    let longer = planned(&model, &[], &lengths(5_000, 4_000));
    assert_eq!(
        (longer[0].first, longer[0].last),
        (Tick(4_800 - 320), Tick(DEATH + 256)),
        "five seconds before the fight began, four past the death"
    );
    let most = planned(&model, &[], &lengths(60_000, 0));
    assert_eq!(
        (most[0].first, most[0].last),
        (Tick(DEATH - 768), Tick(DEATH)),
        "a clip still starts at most 12 seconds before the death, and can end on it"
    );
}

#[test]
fn a_limit_on_moments_keeps_the_ones_more_triggers_asked_for() {
    let at = |tick: i32| Death {
        tick: Tick(tick),
        ..death()
    };
    let model = model(vec![at(2_400), at(DEATH), at(7_600)], Vec::new());
    let one = ClipSettings {
        most_moments: 1,
        killer_view: false,
        ..ClipSettings::default()
    };
    let clips = planned(&model, &[whiffed_duel()], &one);
    let triggers: Vec<_> = clips.iter().map(|clip| clip.triggers.clone()).collect();
    assert_eq!(
        triggers,
        [["death", "whiffed_duel"]],
        "the death that was also a whiffed duel is the one kept"
    );
    let all = ClipSettings {
        killer_view: false,
        ..ClipSettings::default()
    };
    assert_eq!(
        planned(&model, &[whiffed_duel()], &all).len(),
        3,
        "with no limit every death is recorded"
    );
}
