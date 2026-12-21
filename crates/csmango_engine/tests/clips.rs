//! The clip planner against matches written out by hand, the trigger
//! list against its promises, and the recorder's passes and checks.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use csmango_engine::{
    ArchiveFile, ClipAnchor, ClipInput, ClipOutcome, ClipRequest, ClipSettings, ClipView, Death,
    DriverError, Engagement, Evidence, EvidenceKind, Fighter, Finding, Flag, Language, MatchId,
    MatchModel, Measure, PlayerSlot, Problem, RULES, RecorderDriver, RecorderFacts, RecorderStep,
    RecordingJob, RecordingPlan, RoundFact, Settings, Side, Spot, TRIGGERS, Team, Tick,
    TriggerSource, WatchRequest, clip_file, clip_stem, plan_clips, record_clips, recording_passes,
    recording_time_limit, rule_of, words_in,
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

/// My death in round 3, to the killer, at the death tick.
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

/// The fight I lost, whose first bullet came at `first`.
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
        teams: Vec::new(),
        player_rounds: Vec::new(),
        deaths,
        grenades: Vec::new(),
        shots: Vec::new(),
        engagements,
        gear: Vec::new(),
    }
}

fn planned(model: &MatchModel, findings: &[Finding], settings: &ClipSettings) -> Vec<ClipRequest> {
    let input = ClipInput {
        model,
        rounds: &[round()],
        findings,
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

/// Two deaths of mine: one in round 3, and one `gap` ticks after its
/// clip ends.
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
    record_clips(&job, &Recorder(facts), &mut Vec::new())
}

#[test]
fn the_recorder_starts_only_with_the_game_found_closed_and_its_program_there() {
    let ready = RecorderFacts {
        game_found: true,
        recorder_found: true,
        game_running: false,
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
        (
            RecorderFacts {
                game_running: true,
                ..ready
            },
            Err(Problem::GameIsOpen),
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
