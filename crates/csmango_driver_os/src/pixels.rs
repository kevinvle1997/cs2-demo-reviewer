//! Whether the window is drawn at the screen's own pixels.
//!
//! A Windows program that never says it handles display scaling is drawn at
//! 100% and then stretched by Windows to the scale the display is set to
//! (125%, 150%, ...). Every line and letter comes out a pixel and a half wide
//! and soft at the edges. Saying so once, before the first window opens, lets
//! GPUI draw at the real scale, where it puts every line on whole pixels.

/// What came of asking to be drawn at the screen's own pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelMode {
    /// The window is drawn at the screen's pixels, on each monitor at its own
    /// scale.
    ScreenPixels,
    /// The process had already been set up some other way, for example by a
    /// manifest or a launcher; it keeps that.
    AlreadySet,
    /// The system has no such setting, or turned the ask down.
    Unchanged,
}

/// Call first thing in `main`, before any window opens: Windows only lets a
/// process choose this before it has one.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "SetProcessDpiAwarenessContext is a plain Win32 call with no safe wrapper"
)]
pub fn draw_at_screen_pixels() -> PixelMode {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError};
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };

    // SAFETY: the argument is one of the constants the call documents, and
    // the call reads nothing else.
    let answered =
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if answered != 0 {
        return PixelMode::ScreenPixels;
    }
    // SAFETY: GetLastError takes nothing and cannot fail.
    if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
        PixelMode::AlreadySet
    } else {
        PixelMode::Unchanged
    }
}

/// macOS and Linux draw at the screen's pixels without being asked.
#[cfg(not(windows))]
pub fn draw_at_screen_pixels() -> PixelMode {
    PixelMode::ScreenPixels
}
