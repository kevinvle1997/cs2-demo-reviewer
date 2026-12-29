#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accents;
mod build_identity;
mod draw_pace;
mod frame_loop;
mod icons;
mod key_sheet;
mod keys;
mod log_file;
mod machine_reading;
mod palette;
mod panels;
mod panics;
mod perf_reports;
mod perf_watch;
mod radar_image;
mod setting_inputs;
mod space;
mod store_thread;
mod style;
mod user_state;
mod workspace;

// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[cfg(test)]
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod engine_doubles;

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use csmango_driver_os::{PixelMode, draw_at_screen_pixels};
use gpui_kit::{
    App, AppContext as _, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use crate::workspace::Workspace;

const SPIKE_A_FLAG: &str = "--spike-a";

#[derive(Clone)]
pub(crate) struct Launch {
    pub(crate) check_and_quit: bool,
    pub(crate) demos: Vec<PathBuf>,
    pub(crate) screen_pixels: bool,
}

fn launch(pixels: PixelMode) -> Launch {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let is_flag = |argument: &&OsString| argument.to_string_lossy().starts_with("--");
    Launch {
        check_and_quit: arguments.iter().any(|flag| flag == SPIKE_A_FLAG),
        demos: arguments
            .iter()
            .filter(|argument| !is_flag(argument))
            .map(PathBuf::from)
            .collect(),
        screen_pixels: pixels != PixelMode::Unchanged,
    }
}

fn main() {
    panics::write_panics_down();
    let launched = Instant::now();
    // Before anything opens a window: Windows decides here whether it draws
    // the window itself at full sharpness or stretches a 100% drawing.
    let pixels = draw_at_screen_pixels();
    let launch = launch(pixels);
    gpui_kit::application()
        .with_assets(icons::Icons)
        .run(move |cx| {
            gpui_kit::init(cx);
            style::install_fonts(cx);
            style::install_themes(cx);
            keys::bind_keys(cx);
            gpui_kit::set_trace_enabled(true);
            perf_watch::start_perf_watch(launched, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            open_main_window(launch, cx);
        });
}

/// The smallest window every screen is laid out for: a 1366 by 768 laptop
/// fits it with room to spare, and the Matches table and the replay beside
/// its list still fit in it.
const MIN_WINDOW_WIDTH: f32 = 1024.;
const MIN_WINDOW_HEIGHT: f32 = 640.;

fn open_main_window(launch: Launch, cx: &mut App) {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("CsMango".into()),
            ..TitlebarOptions::default()
        }),
        window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        // GPUI holds a window that is not in front to 30 fps by default. A
        // replay watched on a second monitor must stay smooth, and an idle
        // window asks for no frames anyway, so the limit saves nothing here.
        inactive_frame_interval: None,
        ..WindowOptions::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Workspace::new(&launch, window, cx))
    })
    .detach_and_log_err(cx);
}
