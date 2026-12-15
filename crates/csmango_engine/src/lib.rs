//! The engine: pure logic with no window, no file and no clock.
//! Modules depend in one order, lowest first, as listed here.

mod types;

mod constants;

mod demo;
mod facts;
mod machine;

mod problem;
mod words;

mod log;

mod driver;

mod bundle;
mod gate;
mod match_facts;

mod resources;

mod frames;
mod scene;

mod check;

mod engine;

pub use bundle::{
    DecodeStamp, Manifest, TableEntry, decode_stamp, is_current, manifest_from_json, manifest_json,
    new_manifest,
};
pub use check::{
    CheckFrame, CheckReport, CheckResult, CheckStep, FrameCheck, PhaseResult, RefreshSource,
    check_step, write_check_report,
};
pub use demo::{DemoHeader, DemoOutline, DemoPlayer};
pub use driver::{
    BundleWrite, DemoDriver, DriverBuild, DriverError, FileFacts, LibraryDriver, MachineDriver,
    Reason, StoredDemo, TableDriver, TableRows, problem_from,
};
pub use engine::{Machine, check_demo_size, demo_facts, demo_header, demo_outline, read_machine};
pub use facts::{
    DecodedDemo, DecodedKill, DecodedPlayer, KillFact, MatchFacts, PlayerFact, Presence,
    RoundEvent, RoundEventKind, RoundFact, RoundTicks, SampleAt, TickSamples,
};
pub use frames::{
    Frame, FramePlan, FrameReading, FrameTimes, Redraw, plan_frames, refresh_interval,
};
pub use gate::{GateCheck, check_facts};
pub use log::{Level, LogEvent, Outcome, UnixMillis, level, outcome, write_log_line};
pub use machine::MachineFacts;
pub use problem::{FailureClass, Problem, failure_class};
pub use resources::{ResourcePlan, WorkerPlan, plan_resources};
pub use scene::{
    DotMark, DrawList, PanelSize, RadarPos, ScreenPos, ScreenRect, TestScene, ViewTransform,
    fill_draw_list, screen_pos, view_fitting,
};
pub use types::{Bytes, GameBuild, MatchId, PlayerSlot, Side, SteamId, Team, Tick};
pub use words::{Language, Message, Words, problem_message, words_in};
