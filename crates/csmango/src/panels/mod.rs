//! The panels a screen is made of: each draws one thing and owns its state.

mod activity;
mod aim;
mod aim_canvas;
mod clip_player;
mod clips;
mod focus;
mod folders;
mod frames;
pub(crate) mod library;
mod machine;
mod notes;
mod recording;
mod replay;
mod replay_canvas;
mod replay_side;
pub(crate) mod review;
mod scene;
mod scoreboard;
mod thresholds;
mod updates;

pub(crate) use activity::ActivityPanel;
pub(crate) use aim::AimPanel;
pub(crate) use clip_player::{ClipToPlay, ClipsToPlay};
pub(crate) use clips::ClipsPanel;
pub(crate) use focus::FocusPanel;
pub(crate) use folders::FoldersPanel;
pub(crate) use frames::FramesPanel;
pub(crate) use library::LibraryPanel;
pub(crate) use machine::MachinePanel;
pub(crate) use notes::NotesPanel;
pub(crate) use recording::RecordingPanel;
pub(crate) use replay::ReplayPanel;
pub(crate) use review::ReviewPanel;
pub(crate) use scene::ScenePanel;
pub(crate) use thresholds::ThresholdsPanel;
pub(crate) use updates::{UpdatesPanel, this_build};
