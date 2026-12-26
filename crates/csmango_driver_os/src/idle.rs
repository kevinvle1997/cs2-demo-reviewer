use std::time::Duration;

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

/// Whether a program fills the screen: a game, a film or a presentation.
/// Someone watching one has no hand on the keyboard or the mouse, which
/// `idle_time` alone reads as nobody being there. A locked PC or a screen
/// saver does not count: nobody is watching those.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "SHQueryUserNotificationState is a plain Win32 call with no safe wrapper"
)]
pub fn full_screen() -> bool {
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };

    let mut state = 0;
    // SAFETY: `state` is the one number the call writes to, and lives until
    // the call returns.
    let answered = unsafe { SHQueryUserNotificationState(&raw mut state) };
    // A system that does not say is taken as nothing in the way, as before
    // this was asked.
    answered == 0
        && [
            QUNS_BUSY,
            QUNS_RUNNING_D3D_FULL_SCREEN,
            QUNS_PRESENTATION_MODE,
        ]
        .contains(&state)
}

#[cfg(not(windows))]
pub fn full_screen() -> bool {
    false
}
