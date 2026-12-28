//! How much of the PC CsMango takes, set in Settings > This PC.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How often a replay or a clip draws while its window is behind CS2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehindTheGame {
    /// About 30 a second: still smooth to watch on a second monitor, and
    /// an eighth of what a 240 Hz display asks for. It is the rate GPUI
    /// itself holds a window to that is not in front, which the app turns
    /// off for when no game runs.
    #[default]
    Thirty,
    /// 10 a second: a third of the work taken from the game, and still
    /// enough to see where a replay is.
    Ten,
}

impl BehindTheGame {
    pub fn every(self) -> Duration {
        match self {
            BehindTheGame::Thirty => Duration::from_millis(33),
            BehindTheGame::Ten => Duration::from_millis(100),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcSettings {
    /// Demos found in a watched folder or downloaded by themselves are
    /// imported while CS2 runs too. Off, they wait for it to close.
    #[serde(default)]
    pub import_while_playing: bool,
    #[serde(default)]
    pub behind_the_game: BehindTheGame,
    /// A performance report is written at start and through the day.
    #[serde(default = "reports_on")]
    pub write_reports: bool,
}

fn reports_on() -> bool {
    true
}

impl Default for PcSettings {
    fn default() -> Self {
        Self {
            import_while_playing: false,
            behind_the_game: BehindTheGame::default(),
            write_reports: reports_on(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcChange {
    ImportWhilePlaying(bool),
    BehindTheGame(BehindTheGame),
    WriteReports(bool),
}

impl PcSettings {
    pub fn change(&mut self, change: PcChange) {
        match change {
            PcChange::ImportWhilePlaying(on) => self.import_while_playing = on,
            PcChange::BehindTheGame(pace) => self.behind_the_game = pace,
            PcChange::WriteReports(on) => self.write_reports = on,
        }
    }
}
