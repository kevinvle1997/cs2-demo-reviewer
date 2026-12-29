use std::time::Duration;

use csmango_engine::{BehindTheGame, DrawPace, WindowPlace, draw_pace};
use gpui_kit::{App, Global, Window};

use crate::store_thread::StoreEvent;

/// Whether CS2 runs, as the store last said. The store looks every 30
/// seconds, and knows at once when it starts the game itself to record.
#[derive(Default)]
struct GameSeen {
    running: bool,
    recording: bool,
}

impl Global for GameSeen {}

pub(crate) fn note_the_game(told: &StoreEvent, cx: &mut App) {
    if let StoreEvent::Activity(shown) = told {
        cx.default_global::<GameSeen>().running = shown.pc.game_running;
    }
    if let StoreEvent::Clips(shown) = told {
        cx.default_global::<GameSeen>().recording = shown.recording;
    }
}

pub(crate) fn window_place(window: &Window) -> WindowPlace {
    if window.is_window_active() {
        WindowPlace::InFront
    } else {
        WindowPlace::Behind
    }
}

pub(crate) fn pace_now(window: &Window, cx: &App) -> DrawPace {
    let game_running = cx
        .try_global::<GameSeen>()
        .is_some_and(|seen| seen.running || seen.recording);
    draw_pace(window_place(window), game_running)
}

/// How often a replay or a clip draws behind the game, as Settings > This
/// PC asks.
#[derive(Default)]
struct BehindTheGameSet(BehindTheGame);

impl Global for BehindTheGameSet {}

pub(crate) fn set_behind_the_game(pace: BehindTheGame, cx: &mut App) {
    cx.set_global(BehindTheGameSet(pace));
}

pub(crate) fn behind_the_game_every(cx: &App) -> Duration {
    cx.try_global::<BehindTheGameSet>()
        .map_or(BehindTheGame::default(), |set| set.0)
        .every()
}
