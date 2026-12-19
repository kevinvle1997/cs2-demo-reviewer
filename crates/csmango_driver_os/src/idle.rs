//! How long the PC has gone without a key press or a mouse move, which is
//! when recording may take the screen.

use std::time::Duration;

/// `None` where the system does not say.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "GetLastInputInfo and GetTickCount are plain Win32 calls with no safe wrapper"
)]
pub fn idle_time() -> Option<Duration> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let size = u32::try_from(size_of::<LASTINPUTINFO>()).ok()?;
    let mut info = LASTINPUTINFO {
        cbSize: size,
        dwTime: 0,
    };
    // SAFETY: `info` is a whole LASTINPUTINFO with its size set, as the call
    // requires, and lives until the call returns.
    let answered = unsafe { GetLastInputInfo(&raw mut info) };
    if answered == 0 {
        return None;
    }
    // SAFETY: GetTickCount takes nothing and cannot fail.
    let now = unsafe { GetTickCount() };
    // Both counts wrap after 49 days, so the difference is taken the same way.
    Some(Duration::from_millis(u64::from(
        now.wrapping_sub(info.dwTime),
    )))
}

#[cfg(not(windows))]
pub fn idle_time() -> Option<Duration> {
    None
}
