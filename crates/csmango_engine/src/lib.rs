//! The engine: pure logic with no window, no file and no clock.
//! Modules depend in one order, lowest first, as listed here.

mod types;
mod video;

mod constants;

mod demo;
mod machine;
mod table;

mod decoded;
mod event_facts;
mod facts;

mod problem;
mod words;

mod log;

mod jobs;

mod driver;
mod packed;
mod watch;

mod bundle;
mod gate;
mod match_events;
mod match_facts;

mod resources;

mod frames;
mod list_place;
mod maps;
mod playback;
mod scene;

mod aim;
mod gear;
mod weapons;

mod auto_record;
mod backup;
mod finding;
mod habits;
mod judgment;
mod kept;
mod notes;
mod round_story;
mod round_view;
mod scoreboard;

mod shots;

mod engagements;

mod aim_view;

mod metric;
mod model;
mod rule;

mod rule_bad_buy;
mod rule_bomb_clock;
mod rule_counter_strafe;
mod rule_crosshair_far;
mod rule_died_flashed;
mod rule_no_effect_utility;
mod rule_off_guard;
mod rule_repeated_death_spot;
mod rule_spray_control;
mod rule_team_flash;
mod rule_untraded_death;
mod rule_unused_utility;
mod rule_whiffed_duel;

mod review;
mod spotlight;
mod tuning;

mod clips;
mod settings;

mod recorder_setup;
mod recording;

mod check;

mod engine;
mod import;
mod index;
mod match_line;
mod match_query;
mod my_record;
mod steam_account;

pub use aim::{Aim, Body, Spot, angle_off, angle_off_body, eye};
pub use aim_view::{AimAnswer, AimAsk, AimMoment, AimShot, AimView, FightEnd, aim_ask, aim_view};
pub use auto_record::{
    AutoRecord, AutoRecordFacts, ClipQueue, auto_record, auto_record_line, read_clip_queue,
    save_clip_queue,
};
pub use backup::{BackupPlan, KEPT_BACKUPS, backup_plan, day_name, short_day};
pub use bundle::{
    CatchUpPlan, DecodeStamp, ImportPlan, Manifest, RuleStamp, TableEntry, Today, decode_stamp,
    is_current, manifest_from_json, manifest_json, new_manifest, plan_catch_up, plan_import,
};
pub use check::{
    CheckFrame, CheckReport, CheckResult, CheckStep, CheckVerdict, FrameCheck, PhaseResult,
    PowerUse, RefreshSource, WindowPixels, WindowPlace, check_step, write_check_report,
};
pub use clips::{
    ClipAnchor, ClipInput, ClipRequest, ClipSettings, ClipTrigger, ClipView, Follows,
    RecordingPlan, TRIGGERS, clip_stem, plan_clips,
};
pub use decoded::{
    BombMoment, Bullet, DecodedBlind, DecodedBombEvent, DecodedDamage, DecodedDemo, DecodedEvents,
    DecodedGrenadeEvent, DecodedKill, DecodedPlayer, DecodedPurchase, DecodedShot, GrenadeKind,
    GrenadeMoment, Keys, Presence, ProjectileSamples, RoundEvent, RoundEventKind, SampleAt,
    TickSample, TickSamples,
};
pub use demo::{DemoHeader, DemoOutline, DemoPlayer};
pub use driver::{
    ArchiveFile, ArchiveRequest, DemoDriver, DownloadDriver, DriverBuild, DriverError, FileFacts,
    FolderDriver, Groups, IndexDriver, LibraryDriver, MachineDriver, Reason, RunningWorker,
    SettingsDriver, StoredDemo, TableDriver, TableRead, TableWrite, WorkerDriver, WorkerEvent,
    problem_from,
};
pub use engagements::{Engagement, Fighter, round_engagements};
pub use engine::{
    Machine, check_demo_size, demo_facts, demo_header, demo_outline, read_machine, unpacked_demo,
};
pub use event_facts::{
    BlindFact, BombFact, DamageFact, EventFacts, GrenadeFact, GrenadePaths, PurchaseFact, ShotFact,
    Site,
};
pub use facts::{KillFact, MatchFacts, PlayerFact, RoundFact, RoundTicks, Score, score};
pub use finding::{
    Evidence, EvidenceKind, Finding, Flag, FlagTopic, Measure, degrees_measure, evidence_key,
    evidence_message, flag_key, flag_topic, seconds_measure, units_measure,
};
pub use frames::{
    Frame, FramePlan, FrameReading, FrameTimes, Redraw, plan_frames, refresh_interval,
};
pub use gate::{GateCheck, check_facts};
pub use gear::{Buy, Gear, is_pistol_round, team_buy};
pub use habits::{Focus, FocusPlan, HabitChange, HabitChangeAt, Habits, read_habits, save_habits};
pub use import::{
    Analysis, CatchUpOutcome, ImportDrivers, ImportOutcome, ImportReport, Imported, MatchAsk,
    OpenMatch, RoundRequest, StageTimes, StoreDrivers, catch_up_match, import_demo, open_match,
    stale_matches, stored_match, stored_round,
};
pub use index::{
    IndexDrivers, IndexPlan, IndexRefresh, IndexRequest, MatchRow, analysis_stamp, index_match,
    plan_index, refresh_index, stale_in_index, todays_analysis,
};
pub use jobs::{
    Failure, ImportStage, JobId, JobOrigin, JobRow, JobState, JobWait, RunConditions, Supervised,
    Supervision, Until, WorkerLine, WorkerPlaces, after_failure, catch_up_arguments, catch_up_job,
    found_jobs, import_arguments, job_state_from_json, job_state_json, job_wait, may_run, new_jobs,
    next_job, resumed_jobs, supervise, supervised, tried_again, tries_of, worker_line_from,
    worker_line_text,
};
pub use judgment::{
    Judged, Judgment, Judgments, NOT_ON_ME, NotOnMe, Verdict, read_judgments, save_judgments,
};
pub use list_place::{ListStep, place_after};
pub use log::{Level, LogEvent, Outcome, UnixMillis, level, outcome, write_log_line};
pub use machine::MachineFacts;
pub use maps::{
    MapProjection, RadarImage, fetch_radar_images, map_projection, map_title, place_title,
    projection_fitting, radar_file_name, radar_pos,
};
pub use match_line::PlayerLine;
pub use match_query::{MatchColumn, MatchQuery, SortOrder, maps_in, matches_shown};
pub use metric::{Metric, MetricKind, metric_key};
pub use model::{Blinded, Death, GrenadeEffect, LostDuel, MatchModel, match_model};
pub use my_record::{MatchEnd, MyRecord, UpNext, judged_in, my_record, up_next};
pub use notes::{Moment, NoteChange, Notes, read_notes, save_notes};
pub use packed::{DemoPacking, packing_of};
pub use playback::{
    Playback, PlaybackCommand, Speed, advance, apply, playback_at_round, round_share, round_time,
    speed_factor,
};
pub use problem::{FailureClass, Problem, failure_class};
pub use recorder_setup::{
    FFMPEG_ARCHIVE_URL, FFMPEG_IN_HLAE, HLAE_PROGRAM, HLAE_RELEASE_URL, SetupDrivers, ffmpeg_file,
    hlae_archive_url, hlae_files, set_up_recorder,
};
pub use recording::{
    Pass, RecorderDriver, RecorderFacts, RecordingJob, Take, TakeSteps, Then, WatchRequest,
    clip_file, record_clips, recorder_ready, recording_passes, recording_time_limit,
};
pub use resources::{ResourcePlan, WorkerPlan, plan_resources};
pub use review::{
    FindingFilter, FindingKey, RULES, RuleRun, finding_key, finding_place, flag_markers,
    flag_start, flag_weight, queue_order, rule_of, rule_stamps, run_rules, shows,
};
pub use round_story::{Clutch, Opening, Plant, RoundStory, StoryLines, round_story, story_lines};
pub use round_view::{
    EventScene, MarkerKind, RosterAt, RosterLine, RoundEvents, RoundMarker, bomb_carrier,
    bookmark_markers, fill_event_marks, fill_roster, kill_feed, round_events, round_markers,
};
pub use rule::{Rule, RuleInput, RuleSpec, ThresholdSpec, Unit};
pub use scene::{
    BombMark, BombShown, DotMark, DrawList, GrenadeMark, LabelBox, PanelSize, RadarBox, RadarPos,
    ReplayScene, ScreenPos, ScreenRect, SpotMarks, TestScene, ViewTransform, fill_draw_list,
    fill_replay_draw_list, screen_pos, stack_labels, view_fitting, view_focusing,
};
pub use scoreboard::{PlayerRound, ScoreFacts, ScoreLine, player_rounds, scoreboard};
pub use settings::{MeFound, Settings, read_settings, save_settings, settings_from_json};
pub use shots::{AimRound, Hit, Shot, round_shots};
pub use spotlight::{SpotView, Spotlight, spot_box, spot_marks, spotlight};
pub use steam_account::{
    MeGuess, SteamAccount, guess_me, player_in_every_match, signed_in_account,
};
pub use table::{
    Column, ColumnKind, ColumnSpec, Damage, Packing, RowGroup, StoredTable, TableSpec,
};
pub use tuning::{ThresholdOf, ThresholdRow, Tuning, UNTUNED, rule_limits, threshold_rows};
pub use types::{Bytes, GameBuild, MatchId, PlayerSlot, Side, SteamId, Team, Tick};
pub use video::{
    ClipClock, FULL_PLAYER_HEIGHT, FULL_PLAYER_WIDTH, FrameFormat, FramePixels, FrameStream,
    FramesHeld, PLAYER_FRAMES_PER_SECOND, PLAYER_HEIGHT, PLAYER_JPEG_QUALITY, PLAYER_WIDTH,
    PlayerSpeed, VideoAsk, VideoDriver, VideoFrame,
};
pub use watch::{
    FileSeen, WatchChange, WatchSettings, files_to_take, is_demo_name, watch_changed,
    watched_folders,
};
pub use weapons::{Gun, WeaponClass, WeaponTable, weapon_table};
pub use words::{Language, Message, Reply, Words, problem_message, words_in};
