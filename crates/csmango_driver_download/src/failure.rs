use std::fmt::Display;

use csmango_engine::{DriverError, Reason};

use crate::resume::Broken;

/// An archive that would not unpack, with the archive library's words:
/// they are about the bytes it was handed and hold no address.
pub(crate) fn failed(doing: &str, error: &dyn Display) -> DriverError {
    DriverError {
        reason: Reason::DownloadFailed(format!("{doing}: {error}")),
    }
}

/// Why a download failed, in this driver's own words. The HTTP library's
/// text is never passed on: it can hold the address, what a failure said
/// is written down beside the log, and for a signed link the address is
/// the key.
pub(crate) fn not_downloaded(error: &ureq::Error) -> DriverError {
    DriverError {
        reason: reason_of(error),
    }
}

/// Why a download that may have taken several tries did not finish.
pub(crate) fn not_finished(broken: &Broken) -> DriverError {
    let reason = match broken {
        Broken::Http(error) => reason_of(error),
        Broken::PieceDoesNotFit => said("the server sent a piece that does not fit the file"),
        Broken::CutShort => said("the file came cut short"),
        Broken::TooSlow => said("the line was too slow to bring the file"),
    };
    DriverError { reason }
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "ureq's error is non_exhaustive: a kind it gains later is said as one with no word here"
)]
fn reason_of(error: &ureq::Error) -> Reason {
    match error {
        ureq::Error::StatusCode(status) => status_reason(*status),
        ureq::Error::Timeout(_) => said("no answer in time"),
        ureq::Error::HostNotFound => said("the server's name was not found"),
        ureq::Error::ConnectionFailed => said("the connection failed"),
        ureq::Error::Io(error) => said(&format!("the connection broke ({:?})", error.kind())),
        ureq::Error::BodyExceedsLimit(limit) => said(&format!(
            "the file is larger than the {limit} bytes allowed"
        )),
        ureq::Error::Tls(_) | ureq::Error::NativeTls(_) => said("the secure connection failed"),
        ureq::Error::RequireHttpsOnly(_) => said("the address is not an https one"),
        ureq::Error::TooManyRedirects | ureq::Error::RedirectFailed => {
            said("the server sent the download on and on")
        }
        _ => said("failed in a way this build has no word for"),
    }
}

fn said(words: &str) -> Reason {
    Reason::DownloadFailed(words.to_owned())
}

/// What a server's answer other than the file says. A refusal and a file
/// that is gone are told apart from the rest, which a later try may mend:
/// they need the user, or nothing mends them.
pub fn status_reason(status: u16) -> Reason {
    match status {
        401 | 403 => Reason::DownloadNotAllowed,
        404 | 410 => Reason::DownloadGone,
        412 => Reason::DownloadAskRefused,
        _ => said(&format!("the server answered {status}")),
    }
}
