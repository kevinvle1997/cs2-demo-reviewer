//! The engine: pure logic with no window, no file and no clock.
//! Modules depend in one order, lowest first, as listed here.

mod types;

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

mod bundle;
mod gate;
mod match_events;
mod match_facts;

mod resources;

mod frames;
mod maps;
mod playback;
mod scene;

mod round_view;
mod scoreboard;

mod check;

mod engine;
mod import;
mod index;

pub use bundle::{
    DecodeStamp, ImportPlan, Manifest, TableEntry, decode_stamp, is_current, manifest_from_json,
    manifest_json, new_manifest, plan_import,
};
pub use check::{
    CheckFrame, CheckReport, CheckResult, CheckStep, FrameCheck, PhaseResult, RefreshSource,
    check_step, write_check_report,
};
pub use decoded::{
    BombMoment, DecodedBlind, DecodedBombEvent, DecodedDamage, DecodedDemo, DecodedEvents,
    DecodedGrenadeEvent, DecodedKill, DecodedPlayer, DecodedPurchase, DecodedShot, GrenadeKind,
    GrenadeMoment, Presence, ProjectileSamples, RoundEvent, RoundEventKind, SampleAt, TickSample,
    TickSamples,
};
pub use demo::{DemoHeader, DemoOutline, DemoPlayer};
pub use driver::{
    ArchiveFile, ArchiveRequest, DemoDriver, DownloadDriver, DriverBuild, DriverError, FileFacts,
    Groups, IndexDriver, LibraryDriver, MachineDriver, Reason, RunningWorker, StoredDemo,
    TableDriver, TableRead, TableWrite, WorkerDriver, WorkerEvent, problem_from,
};
pub use engine::{Machine, check_demo_size, demo_facts, demo_header, demo_outline, read_machine};
pub use event_facts::{
    BlindFact, BombFact, DamageFact, EventFacts, GrenadeFact, GrenadePaths, PurchaseFact, ShotFact,
    Site,
};
pub use facts::{KillFact, MatchFacts, PlayerFact, RoundFact, RoundTicks, Score, score};
pub use frames::{
    Frame, FramePlan, FrameReading, FrameTimes, Redraw, plan_frames, refresh_interval,
};
pub use gate::{GateCheck, check_facts};
pub use import::{
    ImportDrivers, ImportOutcome, ImportReport, Imported, OpenMatch, RoundRequest, StageTimes,
    StoreDrivers, import_demo, open_match, stored_match, stored_round,
};
pub use index::{
    IndexDrivers, IndexPlan, IndexRefresh, IndexRequest, MatchRow, StoredStamp, index_match,
    plan_index, refresh_index,
};
pub use jobs::{
    ImportStage, JobId, JobRow, JobState, Supervised, Supervision, WorkerLine, import_arguments,
    job_state_from_json, job_state_json, new_jobs, next_job, resumed_jobs, supervise, supervised,
    worker_line_from, worker_line_text,
};
pub use log::{Level, LogEvent, Outcome, UnixMillis, level, outcome, write_log_line};
pub use machine::MachineFacts;
pub use maps::{
    MapProjection, RadarImage, fetch_radar_images, map_projection, projection_fitting,
    radar_file_name, radar_pos,
};
pub use playback::{
    Playback, PlaybackCommand, Speed, advance, apply, playback_at_round, round_share, round_time,
    speed_factor,
};
pub use problem::{FailureClass, Problem, failure_class};
pub use resources::{ResourcePlan, WorkerPlan, plan_resources};
pub use round_view::{
    EventScene, MarkerKind, RosterAt, RosterLine, RoundEvents, RoundMarker, bomb_carrier,
    fill_event_marks, fill_roster, kill_feed, round_events, round_markers,
};
pub use scene::{
    BombMark, BombShown, DotMark, DrawList, GrenadeMark, PanelSize, RadarPos, ReplayScene,
    ScreenPos, ScreenRect, TestScene, ViewTransform, fill_draw_list, fill_replay_draw_list,
    screen_pos, view_fitting,
};
pub use scoreboard::{ScoreFacts, ScoreLine, scoreboard};
pub use table::{
    Column, ColumnKind, ColumnSpec, Damage, Packing, RowGroup, StoredTable, TableSpec,
};
pub use types::{Bytes, GameBuild, MatchId, PlayerSlot, Side, SteamId, Team, Tick};
pub use words::{Language, Message, Reply, Words, problem_message, words_in};
