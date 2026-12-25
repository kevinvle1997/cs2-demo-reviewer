//! One Windows job for the helper programs that must not outlive the app:
//! the worker and every FFmpeg the app runs itself. Windows ends what is
//! in a job when the last handle to the job closes, and the app's handle
//! closes when the app ends, however it ends.
//!
//! Never in it: HLAE and the game it starts, the updater (it closes the
//! app and opens it again) and the file browser. The app does not join
//! the job itself, or every program it starts would be in it.

use std::process::Child;

/// Puts a helper the app started into the job. One that cannot be put
/// there runs on as it did before there was a job.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "job objects are plain Win32 calls with no safe wrapper in std"
)]
pub(crate) fn ends_with_the_app(helper: &Child) {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

    let Some(job) = job() else {
        return;
    };
    // SAFETY: both handles are open. The job's is never closed while the
    // app runs, and `helper` owns its process handle for as long as this
    // call borrows it.
    unsafe {
        AssignProcessToJobObject(job, helper.as_raw_handle().cast());
    }
}

#[cfg(not(windows))]
pub(crate) fn ends_with_the_app(_helper: &Child) {}

/// The app's job, made when the first helper starts. `None` when Windows
/// would not make one.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "job objects are plain Win32 calls with no safe wrapper in std"
)]
fn job() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use std::sync::OnceLock;

    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    // A handle is a number Windows gave out, kept as one so that every
    // thread may read it.
    static JOB: OnceLock<Option<usize>> = OnceLock::new();
    let made = JOB.get_or_init(|| {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).ok()?;
        // SAFETY: a job needs no name and no security attributes, so both
        // may be null. `limits` is a whole struct of the kind and the size
        // the call is told, and lives until the call returns. The handle
        // is not inheritable, so no helper holds the job open.
        let job = unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let kind = JobObjectExtendedLimitInformation;
            let set = !job.is_null()
                && SetInformationJobObject(job, kind, (&raw const limits).cast(), size) != 0;
            set.then_some(job)?
        };
        Some(job.addr())
    });
    made.map(std::ptr::without_provenance_mut)
}
