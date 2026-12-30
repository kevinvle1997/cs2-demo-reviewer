//! A file fetched whole through a line that may drop or stall. Each byte
//! that arrived is kept, and the try after a break asks only for the rest
//! (`Range`). A try ends when the line goes quiet, not at a clock on the
//! whole file, so a large file on a slow line finishes; the request's time
//! limit still bounds every try together.

use std::io::{self, Read};
use std::thread::sleep;
use std::time::{Duration, Instant};

use csmango_engine::{ArchiveRequest, DriverError};
use ureq::http::{HeaderMap, Response, StatusCode, header};
use ureq::{Agent, Body};

use crate::failure::not_finished;

/// A server that sends no byte for this long has stalled: the try ends and
/// the next asks for the rest.
const STALL: Duration = Duration::from_secs(60);
const CONNECT: Duration = Duration::from_secs(30);
/// Fewer bytes than this in one stall's span is a line too slow to bring a
/// demo in before its time limit (about 1 KB/s), and ends the try as a
/// stall does. A try that brought fewer is one that did not move on.
const SLOWEST: u64 = 64 * 1024;
/// Waits between tries that did not move on. A try that did resets them.
const BACK_OFF: [Duration; 6] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
    Duration::from_secs(32),
];

/// Why one try ended before the whole file was in.
pub(crate) enum Broken {
    /// The HTTP library's error: the line, the server's answer, a limit.
    Http(ureq::Error),
    /// A piece that does not continue what arrived: the next try asks for
    /// the whole file.
    PieceDoesNotFit,
    /// The body ended short of the length the server gave for the file.
    CutShort,
    TooSlow,
}

pub(crate) fn downloaded(
    agent: &Agent,
    request: ArchiveRequest<'_>,
) -> Result<Vec<u8>, DriverError> {
    let deadline = Instant::now() + request.time_limit;
    let download = Download {
        agent,
        request,
        deadline,
    };
    let mut got = Got::default();
    let mut fruitless_tries = 0;
    loop {
        let arrived_before = got.arrived;
        let broken = match download.one_try(&mut got) {
            Ok(()) => return Ok(got.into_bytes()),
            Err(broken) => broken,
        };
        let gives_up = !is_worth_another_try(&broken) || Instant::now() >= deadline;
        if gives_up {
            return Err(not_finished(&broken));
        }
        let moved_on = got.arrived - arrived_before >= SLOWEST;
        if moved_on {
            fruitless_tries = 0;
            continue;
        }
        let Some(wait) = BACK_OFF.get(fruitless_tries) else {
            return Err(not_finished(&broken));
        };
        fruitless_tries += 1;
        sleep((*wait).min(deadline.saturating_duration_since(Instant::now())));
        if Instant::now() >= deadline {
            return Err(not_finished(&broken));
        }
    }
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "ureq's error is non_exhaustive: a kind it gains later is not tried again"
)]
fn is_worth_another_try(broken: &Broken) -> bool {
    let error = match broken {
        Broken::Http(error) => error,
        Broken::PieceDoesNotFit | Broken::CutShort | Broken::TooSlow => return true,
    };
    match error {
        ureq::Error::StatusCode(status) => matches!(status, 408 | 429 | 500..=599),
        ureq::Error::Timeout(_)
        | ureq::Error::Io(_)
        | ureq::Error::ConnectionFailed
        | ureq::Error::HostNotFound => true,
        _ => false,
    }
}

struct Download<'a> {
    agent: &'a Agent,
    request: ArchiveRequest<'a>,
    deadline: Instant,
}

impl Download<'_> {
    /// One request: the whole file, or the rest of it after what arrived.
    /// What arrives is kept even when the line breaks midway.
    fn one_try(&self, got: &mut Got) -> Result<(), Broken> {
        let mut response = self.asked(got).call().map_err(Broken::Http)?;
        match piece_in(&response, got) {
            Piece::Whole { total } => got.start_over(validator_of(response.headers()), total),
            Piece::Rest { total } => got.rest_is(total),
            Piece::DoesNotFit => {
                got.forget();
                return Err(Broken::PieceDoesNotFit);
            }
        }
        got.read_from(&mut response, self.request.limit.0)?;
        got.whole_or_why_not()
    }

    fn asked(&self, got: &Got) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        let mut asked = self
            .agent
            .get(self.request.url)
            .config()
            .timeout_global(Some(left))
            .timeout_connect(Some(CONNECT))
            .timeout_recv_response(Some(STALL))
            .timeout_per_read(Some(STALL))
            .build();
        if got.bytes.is_empty() {
            return asked;
        }
        asked = asked.header(header::RANGE, &format!("bytes={}-", got.bytes.len()));
        if let Some(validator) = got.validator.as_deref() {
            asked = asked.header(header::IF_RANGE, validator);
        }
        asked
    }
}

enum Piece {
    Whole { total: Option<u64> },
    Rest { total: Option<u64> },
    DoesNotFit,
}

/// What an answer holds. Only a 206 that starts where the bytes so far end,
/// of a file as long as before, continues them; any other success is the
/// whole file from its first byte.
fn piece_in(response: &Response<Body>, got: &Got) -> Piece {
    if response.status() != StatusCode::PARTIAL_CONTENT {
        return Piece::Whole {
            total: response.body().content_length(),
        };
    }
    let Some(range) = content_range(response.headers()) else {
        return Piece::DoesNotFit;
    };
    let starts_where_we_are = range.start == got.bytes.len() as u64;
    let same_length = match (range.total, got.total) {
        (Some(total), Some(known)) => total == known,
        (None, _) | (_, None) => true,
    };
    if starts_where_we_are && same_length {
        return Piece::Rest { total: range.total };
    }
    Piece::DoesNotFit
}

struct ContentRange {
    start: u64,
    /// `None` where the server wrote `*`: it does not know.
    total: Option<u64>,
}

/// `Content-Range: bytes N-M/T`.
fn content_range(headers: &HeaderMap) -> Option<ContentRange> {
    let value = headers.get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let start = span.split_once('-')?.0.trim().parse().ok()?;
    Some(ContentRange {
        start,
        total: total.trim().parse().ok(),
    })
}

/// What tells one copy of the file from another, so that the rest is
/// asked of the same copy: a strong ETag, or else when it last changed. A
/// weak ETag cannot go in `If-Range`.
fn validator_of(headers: &HeaderMap) -> Option<String> {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let strong_tag = text(header::ETAG).filter(|tag| !tag.starts_with("W/"));
    strong_tag
        .or_else(|| text(header::LAST_MODIFIED))
        .map(str::to_owned)
}

/// The file so far, and which copy of it the bytes are from.
#[derive(Default, PartialEq)]
struct Got {
    bytes: Vec<u8>,
    validator: Option<String>,
    /// The file's whole length, where a server said it.
    total: Option<u64>,
    /// Every byte that arrived, also those thrown away on starting over.
    arrived: u64,
}

impl Got {
    fn start_over(&mut self, validator: Option<String>, total: Option<u64>) {
        self.bytes.clear();
        self.validator = validator;
        self.total = total;
    }

    fn rest_is(&mut self, total: Option<u64>) {
        self.total = total.or(self.total);
    }

    fn forget(&mut self) {
        let Self {
            bytes,
            validator,
            total,
            arrived: _,
        } = self;
        bytes.clear();
        *validator = None;
        *total = None;
    }

    /// Reads the answer's body onto the end of what arrived. What came
    /// before a break stays.
    fn read_from(&mut self, response: &mut Response<Body>, limit: u64) -> Result<(), Broken> {
        let had = self.bytes.len();
        let room = limit.saturating_sub(had as u64);
        if let Some(total) = self.total {
            let rest = total.saturating_sub(had as u64).min(room);
            self.bytes.reserve(usize::try_from(rest).unwrap_or(0));
        }
        let mut body = Paced::new(response.body_mut().with_config().limit(room).reader());
        let read = body.read_to_end(&mut self.bytes);
        self.arrived += (self.bytes.len() - had) as u64;
        let Err(error) = read else {
            return Ok(());
        };
        if body.is_too_slow {
            return Err(Broken::TooSlow);
        }
        Err(Broken::Http(ureq::Error::from(error)))
    }

    fn whole_or_why_not(&mut self) -> Result<(), Broken> {
        let Some(total) = self.total else {
            // A body with no length that ends is taken as whole: nothing
            // tells a cut from the end.
            return Ok(());
        };
        let have = self.bytes.len() as u64;
        if have < total {
            return Err(Broken::CutShort);
        }
        if have > total {
            self.forget();
            return Err(Broken::PieceDoesNotFit);
        }
        Ok(())
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// A body that ends as a stall does when, over a stall's span, fewer than
/// `SLOWEST` bytes come: a server that sends a byte now and then never
/// waits a whole stall on one read.
struct Paced<R> {
    body: R,
    span_started: Instant,
    span_bytes: u64,
    is_too_slow: bool,
}

impl<R: Read> Paced<R> {
    fn new(body: R) -> Self {
        Self {
            body,
            span_started: Instant::now(),
            span_bytes: 0,
            is_too_slow: false,
        }
    }
}

impl<R: Read> Read for Paced<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.body.read(buffer)?;
        self.span_bytes += read as u64;
        if self.span_started.elapsed() < STALL {
            return Ok(read);
        }
        if self.span_bytes < SLOWEST {
            self.is_too_slow = true;
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        self.span_started = Instant::now();
        self.span_bytes = 0;
        Ok(read)
    }
}
