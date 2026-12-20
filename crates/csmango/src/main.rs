//! The app shell: the window, and the one crate that knows GPUI. It reads the
//! clock and the PC, asks the engine what to do, and draws the answer.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod frame_loop;
mod key_sheet;
mod keys;
mod log_file;
mod machine_reading;
mod palette;
mod panels;
mod radar_image;
mod store_thread;
mod style;
mod thin_icons;
mod workspace;

use std::ffi::OsString;
use std::path::PathBuf;

use csmango_driver_os::{PixelMode, draw_at_screen_pixels};
use gpui_kit::{
    App, AppContext as _, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use crate::workspace::Workspace;

/// Runs the frame-time check as soon as the window opens, saves the report
/// and quits.
const SPIKE_A_FLAG: &str = "--spike-a";

/// What the command line asks of the window.
#[derive(Clone)]
pub(crate) struct Launch {
    pub(crate) check_and_quit: bool,
    /// Demo files named on the command line, as when demos are dropped on
    /// the program's icon. They are imported as the window opens.
    pub(crate) demos: Vec<PathBuf>,
    /// Whether the window is drawn at the screen's own pixels, which is what
    /// keeps lines and letters sharp on a display set above 100%.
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
    // Before anything opens a window: Windows decides here whether it draws
    // the window itself at full sharpness or stretches a 100% drawing.
    let pixels = draw_at_screen_pixels();
    let launch = launch(pixels);
    gpui_kit::application()
        .with_assets(thin_icons::ThinIcons)
        .run(move |cx| {
            gpui_kit::init(cx);
            style::install_fonts(cx);
            style::install_themes(cx);
            keys::bind_keys(cx);
            gpui_kit::set_trace_enabled(true);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            open_main_window(launch, cx);
        });
}

fn open_main_window(launch: Launch, cx: &mut App) {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("CsMango".into()),
            ..TitlebarOptions::default()
        }),
        window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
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
