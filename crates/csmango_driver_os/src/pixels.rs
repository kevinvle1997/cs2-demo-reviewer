#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelMode {
    ScreenPixels,
    AlreadySet,
    Unchanged,
}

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

#[cfg(not(windows))]
pub fn draw_at_screen_pixels() -> PixelMode {
    PixelMode::ScreenPixels
}
