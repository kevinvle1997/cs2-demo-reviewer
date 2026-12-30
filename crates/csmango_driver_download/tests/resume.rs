//! Downloads through a line that breaks, from a server on this PC that
//! answers each request as a test scripts it.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use csmango_driver_download::open_download_driver;
use csmango_engine::{ArchiveRequest, Bytes, DriverError, Reason};

const LENGTH: usize = 3_000_000;
const CUT: usize = 1_000_000;

fn file() -> Vec<u8> {
    (0..LENGTH).map(|at| (at % 251) as u8).collect()
}

/// How the server answers one request, given the first byte it asked for.
type Answer = Box<dyn FnOnce(&mut TcpStream, usize) + Send>;

/// The first byte a request asks for, from its `Range`, or none.
fn asked_range(stream: &TcpStream) -> Option<usize> {
    let mut lines = BufReader::new(stream.try_clone().expect("cloned"));
    let mut range = None;
    loop {
        let mut line = String::new();
        lines.read_line(&mut line).expect("a header line");
        if line == "\r\n" || line.is_empty() {
            return range;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            range = value.trim().trim_end_matches('-').parse().ok();
        }
    }
}

/// Serves `answers` in turn, one connection each, and says which range
/// each request asked for.
fn server(answers: Vec<Answer>) -> (String, mpsc::Receiver<Option<usize>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let address = format!(
        "http://{}/demo.dem.bz2",
        listener.local_addr().expect("bound")
    );
    let (asked, ranges) = mpsc::channel();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().expect("a connection");
            let range = asked_range(&stream);
            let _ = asked.send(range);
            answer(&mut stream, range.unwrap_or(0));
            let _ = stream.flush();
            let _ = stream.shutdown(Shutdown::Both);
        }
    });
    (address, ranges)
}

fn whole(cut: usize) -> Answer {
    Box::new(move |stream, _| {
        let file = file();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {LENGTH}\r\nETag: \"one\"\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&file[..cut.min(LENGTH)]);
    })
}

/// A 206 from `start`, as far as `cut` bytes of it, with or without a
/// `Content-Length`.
fn rest(start: Option<usize>, cut: usize, with_length: bool) -> Answer {
    Box::new(move |stream, asked| {
        let file = file();
        let start = start.unwrap_or(asked);
        let last = LENGTH - 1;
        let length = if with_length {
            format!("Content-Length: {}\r\n", LENGTH - start)
        } else {
            String::new()
        };
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\n{length}Content-Range: bytes {start}-{last}/{LENGTH}\r\nETag: \"one\"\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&file[start..(start + cut).min(LENGTH)]);
    })
}

fn status(line: &'static str) -> Answer {
    Box::new(move |stream, _| {
        let head = format!("HTTP/1.1 {line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = stream.write_all(head.as_bytes());
    })
}

fn fetched(address: &str, time_limit: Duration) -> Result<Vec<u8>, DriverError> {
    open_download_driver().plain_http_file(ArchiveRequest {
        url: address,
        limit: Bytes(10 * Bytes::MEGABYTE),
        time_limit,
    })
}

fn ranges_of(ranges: &mpsc::Receiver<Option<usize>>) -> Vec<Option<usize>> {
    ranges.try_iter().collect()
}

#[test]
fn a_download_whose_line_drops_asks_only_for_the_rest() {
    let (address, ranges) = server(vec![
        whole(CUT),
        rest(None, CUT, true),
        rest(None, CUT, true),
    ]);
    let got = fetched(&address, Duration::from_secs(20)).expect("three pieces make the file");
    assert!(got == file(), "the pieces make the file");
    assert_eq!(
        ranges_of(&ranges),
        [None, Some(1_000_000), Some(2_000_000)],
        "each try asks for the rest"
    );
}

#[test]
fn a_server_that_ignores_the_range_sends_the_whole_file_and_it_is_taken_from_the_start() {
    let (address, ranges) = server(vec![whole(CUT), whole(LENGTH)]);
    let got = fetched(&address, Duration::from_secs(20)).expect("the second try is whole");
    assert!(got == file(), "the first piece is not glued to the second");
    assert_eq!(ranges_of(&ranges), [None, Some(1_000_000)]);
}

#[test]
fn a_piece_that_starts_elsewhere_is_thrown_away_and_the_file_asked_for_again() {
    let (address, ranges) = server(vec![
        whole(CUT),
        rest(Some(500_000), LENGTH, true),
        whole(LENGTH),
    ]);
    let got = fetched(&address, Duration::from_secs(20)).expect("the third try is whole");
    assert!(got == file(), "a piece from elsewhere is not glued on");
    assert_eq!(ranges_of(&ranges), [None, Some(1_000_000), None]);
}

#[test]
fn a_piece_with_no_length_that_ends_early_is_not_taken_as_the_end_of_the_file() {
    let (address, ranges) = server(vec![
        whole(CUT),
        rest(None, CUT, false),
        rest(None, LENGTH, false),
    ]);
    let got = fetched(&address, Duration::from_secs(20)).expect("the file comes in whole");
    assert!(
        got.len() == LENGTH && got == file(),
        "the length the server gave the file is what ends it, not the line closing: {} bytes",
        got.len()
    );
    assert_eq!(ranges_of(&ranges), [None, Some(1_000_000), Some(2_000_000)]);
}

#[test]
fn a_redirected_download_still_asks_only_for_the_rest() {
    let redirect = || -> Answer {
        Box::new(|stream, _| {
            let head = "HTTP/1.1 302 Found\r\nLocation: /real.dem.bz2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(head.as_bytes());
        })
    };
    let (address, ranges) = server(vec![
        redirect(),
        whole(CUT),
        redirect(),
        rest(None, LENGTH, true),
    ]);
    let got = fetched(&address, Duration::from_secs(20)).expect("the file comes in whole");
    assert!(got == file(), "the pieces make the file");
    assert_eq!(
        ranges_of(&ranges),
        [None, None, Some(1_000_000), Some(1_000_000)],
        "the range goes on with the redirect"
    );
}

#[test]
fn a_server_that_is_busy_for_a_moment_is_asked_again() {
    let (address, ranges) = server(vec![status("503 Service Unavailable"), whole(LENGTH)]);
    let got = fetched(&address, Duration::from_secs(20)).expect("the second try answers");
    assert!(got == file());
    assert_eq!(ranges_of(&ranges), [None, None]);
}

#[test]
fn a_file_that_is_gone_is_said_at_once_and_not_asked_for_again() {
    let (address, ranges) = server(vec![status("404 Not Found"), whole(LENGTH)]);
    let failure = fetched(&address, Duration::from_secs(20)).expect_err("there is no file");
    assert_eq!(failure.reason, Reason::DownloadGone);
    assert_eq!(ranges_of(&ranges), [None], "one request");
}

#[test]
fn a_server_that_trickles_bytes_forever_is_let_go_at_the_time_limit() {
    let trickle: Answer = Box::new(|stream, _| {
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {LENGTH}\r\n\r\n");
        let _ = stream.write_all(head.as_bytes());
        while stream.write_all(b"x").is_ok() {
            sleep(Duration::from_millis(50));
        }
    });
    let (address, _ranges) = server(vec![trickle]);
    let started = Instant::now();
    let failure = fetched(&address, Duration::from_secs(2)).expect_err("it never finishes");
    let took = started.elapsed();
    assert!(
        matches!(failure.reason, Reason::DownloadFailed(_)),
        "a download failure: {failure:?}"
    );
    assert!(
        took < Duration::from_secs(10),
        "the time limit holds every try together: {took:?}"
    );
}
