use std::time::Duration;

use csmango_engine::{
    Hang, HangCause, HangCauseKind, LogEvent, TimeTaken, TimeTally, Timed, UnixMillis, perf_report,
    perf_report_file_name, times_measured, utc_minute, write_log_line, write_perf_report,
};

const AT: UnixMillis = UnixMillis(1_797_310_000_000);

fn log_of(events: &[LogEvent]) -> String {
    let mut written = Vec::new();
    for event in events {
        write_log_line(&mut written, AT, event).expect("writing to memory cannot fail");
    }
    String::from_utf8(written).expect("a log line is UTF-8")
}

fn report_text(log: &str) -> String {
    let mut text = String::new();
    write_perf_report(&mut text, &perf_report(log)).expect("writing to a String cannot fail");
    text
}

fn frames_on(screen: &'static str, millis: u64, count: u32) -> LogEvent {
    let mut tally = TimeTally::default();
    for _ in 0..count {
        tally.note(TimeTaken {
            what: Timed::Frame,
            of: screen,
            took: Duration::from_millis(millis),
        });
    }
    let summaries = tally.take_summaries();
    times_measured(&summaries[0], Duration::from_secs(300))
}

fn display_at_240_hz() -> LogEvent {
    LogEvent::WindowShown {
        first_frame_ms: 480,
        refresh_micros: 4_167,
        scale_percent: 150,
        width_px: 2160,
        height_px: 1350,
    }
}

fn freeze_of(millis: u32) -> LogEvent {
    LogEvent::WindowHung {
        trigger: Hang::Blocked,
        at_startup: false,
        during_use: true,
        stall_micros: millis * 1000,
        active_micros: millis * 1000,
        waited_micros: millis * 1000,
        busy_percent: 100,
        causes: vec![HangCause {
            kind: HangCauseKind::Task,
            name: "csmango/src/store_thread.rs",
            line: 42,
            micros: millis * 1000,
        }],
    }
}

#[test]
fn a_tally_sums_each_kind_and_forgets_it_once_summed() {
    let mut tally = TimeTally::default();
    for millis in 1..=100 {
        tally.note(TimeTaken {
            what: Timed::StoreRequest,
            of: "open_match",
            took: Duration::from_millis(millis),
        });
    }
    let summaries = tally.take_summaries();
    assert_eq!(summaries.len(), 1, "one kind was noted");
    let summary = &summaries[0];
    assert_eq!(summary.count, 100, "every time is counted");
    assert_eq!(summary.p50, Duration::from_millis(50), "the middle time");
    assert_eq!(summary.p99, Duration::from_millis(99), "the slow end");
    assert_eq!(summary.max, Duration::from_millis(100), "the slowest");
    assert!(tally.is_empty(), "a summed tally starts over");
    assert_eq!(tally, TimeTally::default(), "and equals a fresh one");
}

#[test]
fn frames_over_half_a_refresh_are_worth_a_look() {
    let log = log_of(&[
        display_at_240_hz(),
        frames_on("review", 6, 500),
        frames_on("home", 1, 500),
    ]);
    let text = report_text(&log);
    let worth = text
        .split("## Worth a look")
        .nth(1)
        .and_then(|rest| rest.split("## ").next())
        .expect("the report has a worth-a-look section");
    assert!(
        worth.contains("Frames on review"),
        "review's 6 ms frames are over 2.08 ms, got: {worth}"
    );
    assert!(
        !worth.contains("Frames on home"),
        "home's 1 ms frames fit the budget, got: {worth}"
    );
    assert!(
        text.contains("| review | 500 |"),
        "the frames table lists review, got: {text}"
    );
}

#[test]
fn freezes_felt_while_in_use_lead_the_report_with_their_cause() {
    let log = log_of(&[freeze_of(400), freeze_of(120)]);
    let text = report_text(&log);
    assert!(
        text.contains("2 window freezes"),
        "both freezes are counted, got: {text}"
    );
    assert!(
        text.contains("task csmango/src/store_thread.rs:42"),
        "the freeze names where its task was spawned, got: {text}"
    );
}

#[test]
fn a_report_reads_only_what_was_logged_after_the_last_one() {
    let before = log_of(&[freeze_of(900)]);
    let closing = log_of(&[LogEvent::ReportWritten {
        lines_read: 1,
        lines_unread: 0,
    }]);
    let after = log_of(&[frames_on("matches", 1, 10)]);
    let report = perf_report(&format!("{before}{closing}{after}"));
    assert_eq!(report.lines_read(), 1, "only the line after the report");
    let text = report_text(&format!("{before}{closing}{after}"));
    assert!(
        text.contains("## Window freezes\n\nNone."),
        "the freeze before the last report is not counted again, got: {text}"
    );
    assert!(
        perf_report(&format!("{before}{closing}")).is_empty(),
        "nothing after the last report is an empty report"
    );
}

#[test]
fn lines_that_are_not_json_are_counted_not_dropped() {
    let log = format!("not json\n{}", log_of(&[frames_on("home", 1, 1)]));
    let report = perf_report(&log);
    assert_eq!(report.lines_unread(), 1, "the broken line is counted");
    assert_eq!(report.lines_read(), 1, "the good line is read");
}

#[test]
fn report_times_are_in_utc_and_file_names_sort_by_them() {
    assert_eq!(
        utc_minute(UnixMillis(1_798_180_080_000)),
        "2026-12-25 06:28 UTC",
        "Christmas morning 2026"
    );
    assert_eq!(
        perf_report_file_name(UnixMillis(1_798_180_080_000)),
        "perf-2026-12-25-0628.md",
        "the name sorts by date"
    );
    assert_eq!(
        utc_minute(UnixMillis(951_782_400_000)),
        "2000-02-29 00:00 UTC",
        "a leap day"
    );
}
