use csmango_engine::{DrawPace, WindowPlace, draw_pace};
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

/// Keeps what the store just said of the game, if it said anything.
pub(crate) fn note_the_game(told: &StoreEvent, cx: &mut App) {
    if let StoreEvent::Activity(shown) = told {
        cx.default_global::<GameSeen>().running = shown.game_running;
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

/// How often a playing replay or clip draws in this window now.
pub(crate) fn pace_now(window: &Window, cx: &App) -> DrawPace {
    let game_running = cx
        .try_global::<GameSeen>()
        .is_some_and(|seen| seen.running || seen.recording);
    draw_pace(window_place(window), game_running)
}
