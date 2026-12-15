//! The app shell: the window, and the one crate that knows GPUI. It reads the
//! clock and the PC, asks the engine what to do, and draws the answer.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod frame_loop;
mod log_file;
mod machine_reading;
mod panels;
mod radar_image;
mod style;
mod workspace;

use gpui_kit::{
    App, AppContext as _, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use crate::workspace::Workspace;

/// Runs the frame-time check as soon as the window opens, saves the report
/// and quits.
const SPIKE_A_FLAG: &str = "--spike-a";

fn main() {
    let check_and_quit = std::env::args().skip(1).any(|flag| flag == SPIKE_A_FLAG);
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            style::install_themes(cx);
            gpui_kit::set_trace_enabled(true);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            open_main_window(check_and_quit, cx);
        });
}

fn open_main_window(check_and_quit: bool, cx: &mut App) {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("CsMango".into()),
            ..TitlebarOptions::default()
        }),
        window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
        ..WindowOptions::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Workspace::new(check_and_quit, window, cx))
    })
    .detach_and_log_err(cx);
}
