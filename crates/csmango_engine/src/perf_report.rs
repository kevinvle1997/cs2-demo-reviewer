use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::time::Duration;

use serde_json::Value;

use crate::constants::{
    CLIP_DECODE_SLOW, CLIP_FIRST_FRAME_SLOW, FIRST_FRAME_SLOW, FRAME_BUDGET_SHARE_OF_REFRESH,
    FRAME_WAIT_SLOW, FRAMES_FOR_A_VERDICT, HANG_WORTH_A_LOOK, HANGS_LISTED, IDLE_CPU_PERCENT_HIGH,
    IMPORT_SLOW_PER_100_MB, MEMORY_HIGH_MB, STORE_REQUEST_SLOW, STORE_WAIT_SLOW,
};
use crate::log::UnixMillis;

/// How the log line that closes a report reads: the next report reads
/// only what was logged after it.
const REPORT_WRITTEN_FIELD: &str = r#""event":"report_written""#;

const MICROS_PER_MILLI: f64 = 1000.0;
const MILLIS_PER_SECOND: f64 = 1000.0;
const PERCENT: f64 = 100.0;
const HUNDRED_MB: f64 = 100.0;

/// What the log says since the last report, read into tallies the report is
/// written from. Built once by `perf_report`.
#[derive(Debug, Default)]
pub struct PerfReport {
    from: Option<UnixMillis>,
    until: Option<UnixMillis>,
    lines_read: u32,
    lines_unread: u32,
    sessions: u32,
    app: Option<AppLine>,
    machine: Option<MachineLine>,
    display: Option<DisplayLine>,
    first_frames_ms: Vec<f64>,
    times: BTreeMap<(String, String), TimesTally>,
    hangs: Vec<HangLine>,
    program: ProgramTally,
    imports: ImportTally,
    opens_ms: Vec<f64>,
    replay_frames: Vec<ReplayFrames>,
    other_events: BTreeMap<String, u32>,
}

#[derive(Debug)]
struct AppLine {
    version: String,
    build: String,
    system: String,
}

#[derive(Debug)]
struct MachineLine {
    threads: f64,
    memory_total_mb: f64,
    workers_in_use: f64,
}

#[derive(Debug)]
struct DisplayLine {
    refresh_ms: f64,
    scale_percent: f64,
    width_px: f64,
    height_px: f64,
}

#[derive(Debug, Default)]
struct TimesTally {
    count: f64,
    total_ms: f64,
    /// Each period's percentile with that period's count, for a weighted
    /// middle across periods.
    p50s: Vec<(f64, f64)>,
    p90s: Vec<(f64, f64)>,
    worst_p99_ms: f64,
    max_ms: f64,
}

#[derive(Debug)]
struct HangLine {
    at: Option<UnixMillis>,
    trigger: String,
    during_use: bool,
    at_startup: bool,
    stall_ms: f64,
    waited_ms: f64,
    cause: String,
}

#[derive(Debug, Default)]
struct ProgramTally {
    period_s: f64,
    active_s: f64,
    cpu_ms: f64,
    idle_period_s: f64,
    idle_cpu_ms: f64,
    memory_mb: Vec<f64>,
    late_frames: f64,
}

#[derive(Debug, Default)]
struct ImportTally {
    imported: u32,
    demo_mb: f64,
    read_ms: f64,
    store_ms: f64,
    decode_ms: f64,
    analyze_ms: f64,
    write_ms: f64,
    check_ms: f64,
    slowest_per_100_mb_s: f64,
    analyzed_again: u32,
    analyze_again_ms: f64,
    already_imported: u32,
    rejected: BTreeMap<String, u32>,
    jobs_failed: u32,
}

#[derive(Debug)]
struct ReplayFrames {
    p50_ms: f64,
    p99_ms: f64,
    refresh_ms: f64,
}

/// One finding of the report's first section, worst first.
struct WorthALook {
    weight: f64,
    said: String,
}

impl PerfReport {
    pub fn lines_read(&self) -> u32 {
        self.lines_read
    }

    pub fn lines_unread(&self) -> u32 {
        self.lines_unread
    }

    /// Nothing was logged since the last report.
    pub fn is_empty(&self) -> bool {
        self.lines_read == 0 && self.lines_unread == 0
    }
}

/// Reads the log lines after the last report's closing line.
pub fn perf_report(log: &str) -> PerfReport {
    let lines: Vec<&str> = log.lines().filter(|line| !line.trim().is_empty()).collect();
    let since_last_report = lines
        .iter()
        .rposition(|line| line.contains(REPORT_WRITTEN_FIELD))
        .map_or(0, |closing| closing + 1);
    let mut report = PerfReport::default();
    for line in &lines[since_last_report..] {
        match serde_json::from_str::<Value>(line) {
            Ok(value) => note_line(&mut report, &value),
            Err(_) => report.lines_unread += 1,
        }
    }
    report
}

fn note_line(report: &mut PerfReport, line: &Value) {
    report.lines_read += 1;
    let at = line.get("at_ms").and_then(Value::as_u64).map(UnixMillis);
    report.from = report.from.or(at);
    report.until = at.or(report.until);
    let event = text(line, "event");
    if note_import_line(&mut report.imports, &event, line) {
        return;
    }
    match event.as_str() {
        "app_started" => note_app(report, line),
        "machine_read" => note_machine(report, line),
        "window_shown" => note_display(report, line),
        "times_measured" => note_times(report, line),
        "window_hung" => report.hangs.push(hang_line(at, line)),
        "program_measured" => note_program(&mut report.program, line),
        "match_opened" => report
            .opens_ms
            .push(number(line, "read_micros") / MICROS_PER_MILLI),
        "frames_measured" => report.replay_frames.push(ReplayFrames {
            p50_ms: number(line, "cost_p50_micros") / MICROS_PER_MILLI,
            p99_ms: number(line, "cost_p99_micros") / MICROS_PER_MILLI,
            refresh_ms: number(line, "refresh_micros") / MICROS_PER_MILLI,
        }),
        _ => *report.other_events.entry(event).or_default() += 1,
    }
}

/// Whether the line was one of the worker's, about a demo.
fn note_import_line(imports: &mut ImportTally, event: &str, line: &Value) -> bool {
    match event {
        "demo_imported" => note_import(imports, line),
        "match_analyzed_again" => {
            imports.analyzed_again += 1;
            imports.analyze_again_ms += number(line, "analyze_ms");
        }
        "demo_already_imported" => imports.already_imported += 1,
        "demo_rejected" => {
            let problem = line
                .get("problem")
                .map_or_else(String::new, |problem| text(problem, "key"));
            *imports.rejected.entry(problem).or_default() += 1;
        }
        "import_job_ended" => {
            if line
                .get("problem")
                .is_some_and(|problem| !problem.is_null())
            {
                imports.jobs_failed += 1;
            }
        }
        _ => return false,
    }
    true
}

fn note_app(report: &mut PerfReport, line: &Value) {
    report.sessions += 1;
    report.app = Some(AppLine {
        version: text(line, "version"),
        build: text(line, "build"),
        system: text(line, "system"),
    });
}

fn note_machine(report: &mut PerfReport, line: &Value) {
    report.machine = Some(MachineLine {
        threads: number(line, "threads"),
        memory_total_mb: number(line, "memory_total_mb"),
        workers_in_use: number(line, "workers_in_use"),
    });
}

fn note_display(report: &mut PerfReport, line: &Value) {
    report.first_frames_ms.push(number(line, "first_frame_ms"));
    report.display = Some(DisplayLine {
        refresh_ms: number(line, "refresh_micros") / MICROS_PER_MILLI,
        scale_percent: number(line, "scale_percent"),
        width_px: number(line, "width_px"),
        height_px: number(line, "height_px"),
    });
}

fn note_times(report: &mut PerfReport, line: &Value) {
    let key = (text(line, "what"), text(line, "of"));
    let tally = report.times.entry(key).or_default();
    let count = number(line, "count");
    tally.count += count;
    tally.total_ms += number(line, "total_ms");
    tally
        .p50s
        .push((number(line, "p50_micros") / MICROS_PER_MILLI, count));
    tally
        .p90s
        .push((number(line, "p90_micros") / MICROS_PER_MILLI, count));
    tally.worst_p99_ms = tally
        .worst_p99_ms
        .max(number(line, "p99_micros") / MICROS_PER_MILLI);
    tally.max_ms = tally
        .max_ms
        .max(number(line, "max_micros") / MICROS_PER_MILLI);
}

fn hang_line(at: Option<UnixMillis>, line: &Value) -> HangLine {
    let cause = line
        .get("causes")
        .and_then(Value::as_array)
        .and_then(|causes| causes.first())
        .map_or_else(|| "unknown".to_owned(), cause_name);
    HangLine {
        at,
        trigger: text(line, "trigger"),
        during_use: flag(line, "during_use"),
        at_startup: flag(line, "at_startup"),
        stall_ms: number(line, "stall_micros") / MICROS_PER_MILLI,
        waited_ms: number(line, "waited_micros") / MICROS_PER_MILLI,
        cause,
    }
}

fn cause_name(cause: &Value) -> String {
    let kind = text(cause, "kind");
    let name = text(cause, "name");
    let line = number(cause, "line");
    match (name.is_empty(), line > 0.0) {
        (true, _) => kind,
        (false, true) => format!("{kind} {name}:{line}"),
        (false, false) => format!("{kind} {name}"),
    }
}

fn note_program(program: &mut ProgramTally, line: &Value) {
    let period_s = number(line, "period_s");
    let active_s = number(line, "active_s");
    let cpu_ms = number(line, "cpu_ms");
    program.period_s += period_s;
    program.active_s += active_s;
    program.cpu_ms += cpu_ms;
    program.late_frames += number(line, "late_frames");
    program.memory_mb.push(number(line, "memory_mb"));
    let idle_period = active_s == 0.0;
    if idle_period {
        program.idle_period_s += period_s;
        program.idle_cpu_ms += cpu_ms;
    }
}

fn note_import(imports: &mut ImportTally, line: &Value) {
    let demo_mb = number(line, "demo_bytes") / (1024.0 * 1024.0);
    let took_ms: f64 = [
        "read_ms",
        "store_ms",
        "decode_ms",
        "analyze_ms",
        "write_ms",
        "check_ms",
    ]
    .iter()
    .map(|field| number(line, field))
    .sum();
    imports.imported += 1;
    imports.demo_mb += demo_mb;
    imports.read_ms += number(line, "read_ms");
    imports.store_ms += number(line, "store_ms");
    imports.decode_ms += number(line, "decode_ms");
    imports.analyze_ms += number(line, "analyze_ms");
    imports.write_ms += number(line, "write_ms");
    imports.check_ms += number(line, "check_ms");
    if demo_mb > 0.0 {
        let per_100_mb_s = took_ms / MILLIS_PER_SECOND / demo_mb * HUNDRED_MB;
        imports.slowest_per_100_mb_s = imports.slowest_per_100_mb_s.max(per_100_mb_s);
    }
}

fn number(line: &Value, field: &str) -> f64 {
    line.get(field).and_then(Value::as_f64).unwrap_or(0.0)
}

fn text(line: &Value, field: &str) -> String {
    line.get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn flag(line: &Value, field: &str) -> bool {
    line.get(field).and_then(Value::as_bool).unwrap_or(false)
}

impl TimesTally {
    fn typical_p50_ms(&self) -> f64 {
        weighted_middle(&self.p50s)
    }

    fn typical_p90_ms(&self) -> f64 {
        weighted_middle(&self.p90s)
    }

    fn worst_p99_ms(&self) -> f64 {
        self.worst_p99_ms
    }
}

/// The value half of all counted items sit at or under, where each period
/// stands for as many items as it counted.
fn weighted_middle(values: &[(f64, f64)]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = sorted.iter().map(|(_, count)| count).sum::<f64>() / 2.0;
    let mut seen = 0.0;
    for (value, count) in &sorted {
        seen += count;
        if seen >= half {
            return *value;
        }
    }
    0.0
}

/// The report as Markdown: what is worth a look first, then each area's
/// numbers. Times are in milliseconds.
pub fn write_perf_report(out: &mut String, report: &PerfReport) -> fmt::Result {
    write_header(out, report)?;
    write_worth_a_look(out, report)?;
    write_hangs(out, report)?;
    for table in &TIMES_TABLES {
        write_times(out, report, table)?;
    }
    write_imports(out, report)?;
    write_program(out, report)?;
    write_other(out, report)
}

fn write_header(out: &mut String, report: &PerfReport) -> fmt::Result {
    writeln!(out, "# CsMango performance report")?;
    writeln!(out)?;
    let from = report.from.map_or_else(|| "?".to_owned(), utc_minute);
    let until = report.until.map_or_else(|| "?".to_owned(), utc_minute);
    writeln!(out, "- Period: {from} to {until}")?;
    writeln!(out, "- App starts: {}", report.sessions)?;
    write_build_and_pc(out, report)?;
    write_display(out, report)?;
    writeln!(
        out,
        "- Log lines read: {} ({} unreadable)",
        report.lines_read, report.lines_unread
    )?;
    writeln!(out)
}

fn write_build_and_pc(out: &mut String, report: &PerfReport) -> fmt::Result {
    if let Some(app) = &report.app {
        writeln!(
            out,
            "- Build: {} {} on {}",
            app.version, app.build, app.system
        )?;
    }
    if let Some(machine) = &report.machine {
        writeln!(
            out,
            "- PC: {:.0} threads, {:.1} GB memory, {:.0} import workers",
            machine.threads,
            machine.memory_total_mb / 1024.0,
            machine.workers_in_use
        )?;
    }
    Ok(())
}

fn write_display(out: &mut String, report: &PerfReport) -> fmt::Result {
    if let Some(display) = &report.display {
        let refresh = if display.refresh_ms > 0.0 {
            format!(
                "{:.0} Hz ({:.2} ms a refresh)",
                MILLIS_PER_SECOND / display.refresh_ms,
                display.refresh_ms
            )
        } else {
            "refresh rate not reported".to_owned()
        };
        writeln!(
            out,
            "- Display: {refresh}, scale {:.0}%, window {:.0}x{:.0} px",
            display.scale_percent, display.width_px, display.height_px
        )?;
    }
    if !report.first_frames_ms.is_empty() {
        writeln!(
            out,
            "- Window up after: usual {:.0} ms, slowest {:.0} ms",
            middle(&report.first_frames_ms),
            worst(&report.first_frames_ms)
        )?;
    }
    Ok(())
}

/// `None` when the system did not report its refresh rate.
fn frame_budget_ms(report: &PerfReport) -> Option<f64> {
    report
        .display
        .as_ref()
        .filter(|display| display.refresh_ms > 0.0)
        .map(|display| display.refresh_ms / f64::from(FRAME_BUDGET_SHARE_OF_REFRESH))
}

fn write_worth_a_look(out: &mut String, report: &PerfReport) -> fmt::Result {
    writeln!(out, "## Worth a look")?;
    writeln!(out)?;
    let mut found = worth_a_look(report);
    found.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    if found.is_empty() {
        writeln!(out, "Nothing over the limits this period.")?;
    }
    for (rank, finding) in found.iter().enumerate() {
        writeln!(out, "{}. {}", rank + 1, finding.said)?;
    }
    writeln!(out)
}

fn worth_a_look(report: &PerfReport) -> Vec<WorthALook> {
    let mut found = Vec::new();
    found.extend(hangs_worth_a_look(report));
    found.extend(frames_worth_a_look(report));
    for limit in &TIMES_LIMITS {
        found.extend(times_over(report, limit));
    }
    found.extend(program_worth_a_look(report));
    found.extend(start_worth_a_look(report));
    found.extend(imports_worth_a_look(report));
    found
}

/// A limit on one kind of measured time, and which of its numbers is held
/// to it: the slow end for work that should never be slow, one in ten for
/// waits where a rare slow one is expected.
struct TimesLimit {
    kind: &'static str,
    limit: Duration,
    took: &'static str,
    measured: fn(&TimesTally) -> f64,
}

const TIMES_LIMITS: [TimesLimit; 5] = [
    TimesLimit {
        kind: "frame_wait",
        limit: FRAME_WAIT_SLOW,
        took: "one change in ten took",
        measured: TimesTally::typical_p90_ms,
    },
    TimesLimit {
        kind: "store_request",
        limit: STORE_REQUEST_SLOW,
        took: "the store took (1 in 100)",
        measured: TimesTally::worst_p99_ms,
    },
    TimesLimit {
        kind: "store_wait",
        limit: STORE_WAIT_SLOW,
        took: "a request waited (1 in 100)",
        measured: TimesTally::worst_p99_ms,
    },
    TimesLimit {
        kind: "clip_decode",
        limit: CLIP_DECODE_SLOW,
        took: "a clip frame took (1 in 100)",
        measured: TimesTally::worst_p99_ms,
    },
    TimesLimit {
        kind: "clip_first_frame",
        limit: CLIP_FIRST_FRAME_SLOW,
        took: "one clip start in ten took",
        measured: TimesTally::typical_p90_ms,
    },
];

fn hangs_worth_a_look(report: &PerfReport) -> Option<WorthALook> {
    let limit_ms = millis_of(HANG_WORTH_A_LOOK);
    let felt: Vec<&HangLine> = report
        .hangs
        .iter()
        .filter(|hang| hang.during_use && hang.stall_ms >= limit_ms)
        .collect();
    let worst = felt
        .iter()
        .max_by(|a, b| a.stall_ms.total_cmp(&b.stall_ms))?;
    let total_ms: f64 = felt.iter().map(|hang| hang.stall_ms).sum();
    Some(WorthALook {
        weight: total_ms,
        said: format!(
            "{} window freezes of {limit_ms:.0} ms or more while in use, {total_ms:.0} ms in all. Worst {:.0} ms, from {}.",
            felt.len(),
            worst.stall_ms,
            worst.cause
        ),
    })
}

fn frames_worth_a_look(report: &PerfReport) -> Vec<WorthALook> {
    let Some(budget_ms) = frame_budget_ms(report) else {
        return Vec::new();
    };
    report
        .times
        .iter()
        .filter(|((what, _), tally)| {
            let enough_frames = tally.count >= FRAMES_FOR_A_VERDICT;
            what == "frame" && enough_frames && tally.worst_p99_ms > budget_ms
        })
        .map(|((_, screen), tally)| WorthALook {
            weight: (tally.worst_p99_ms - budget_ms) * tally.count.sqrt(),
            said: format!(
                "Frames on {screen} take {:.2} ms at the slow end (1 in 100), over the {budget_ms:.2} ms budget; usual {:.2} ms over {:.0} frames.",
                tally.worst_p99_ms,
                tally.typical_p50_ms(),
                tally.count
            ),
        })
        .collect()
}

fn times_over(report: &PerfReport, limit: &TimesLimit) -> Vec<WorthALook> {
    let limit_ms = millis_of(limit.limit);
    report
        .times
        .iter()
        .filter(|((what, _), _)| what == limit.kind)
        .filter_map(|((_, of), tally)| {
            let value = (limit.measured)(tally);
            (value > limit_ms).then(|| WorthALook {
                weight: (value - limit_ms) * tally.count.sqrt(),
                said: format!(
                    "{} {} {value:.0} ms (limit {limit_ms:.0} ms), {:.0} times.",
                    named(of),
                    limit.took,
                    tally.count
                ),
            })
        })
        .collect()
}

fn named(of: &str) -> String {
    if of.is_empty() {
        return "Overall,".to_owned();
    }
    format!("On {of},")
}

fn program_worth_a_look(report: &PerfReport) -> Vec<WorthALook> {
    let program = &report.program;
    let mut found = Vec::new();
    let memory_max = worst(&program.memory_mb);
    if memory_max > MEMORY_HIGH_MB {
        found.push(WorthALook {
            weight: memory_max - MEMORY_HIGH_MB,
            said: format!(
                "The app held up to {memory_max:.0} MB of memory (limit {MEMORY_HIGH_MB:.0} MB)."
            ),
        });
    }
    let idle_cpu = cpu_percent(program.idle_cpu_ms, program.idle_period_s);
    if idle_cpu > IDLE_CPU_PERCENT_HIGH {
        found.push(WorthALook {
            weight: idle_cpu * PERCENT,
            said: format!(
                "While nobody used it, the app used {idle_cpu:.1}% of a core over {:.0} min (limit {IDLE_CPU_PERCENT_HIGH:.1}%).",
                program.idle_period_s / 60.0
            ),
        });
    }
    found
}

fn start_worth_a_look(report: &PerfReport) -> Option<WorthALook> {
    let slowest = worst(&report.first_frames_ms);
    let limit_ms = millis_of(FIRST_FRAME_SLOW);
    (slowest > limit_ms).then(|| WorthALook {
        weight: slowest - limit_ms,
        said: format!("The window took up to {slowest:.0} ms to show (limit {limit_ms:.0} ms)."),
    })
}

fn imports_worth_a_look(report: &PerfReport) -> Option<WorthALook> {
    let imports = &report.imports;
    let limit_s = IMPORT_SLOW_PER_100_MB.as_secs_f64();
    (imports.slowest_per_100_mb_s > limit_s).then(|| WorthALook {
        weight: (imports.slowest_per_100_mb_s - limit_s) * MILLIS_PER_SECOND,
        said: format!(
            "The slowest import took {:.1} s per 100 MB of demo (limit {limit_s:.0} s); decoding was {:.0}% of import time.",
            imports.slowest_per_100_mb_s,
            share(imports.decode_ms, import_total_ms(imports))
        ),
    })
}

fn write_hangs(out: &mut String, report: &PerfReport) -> fmt::Result {
    writeln!(out, "## Window freezes")?;
    writeln!(out)?;
    if report.hangs.is_empty() {
        return writeln!(out, "None.\n");
    }
    write_hang_causes(out, &report.hangs)?;
    write_longest_hangs(out, &report.hangs)
}

fn write_hang_causes(out: &mut String, hangs: &[HangLine]) -> fmt::Result {
    let mut by_cause: BTreeMap<&str, (u32, f64)> = BTreeMap::new();
    for hang in hangs {
        let entry = by_cause.entry(hang.cause.as_str()).or_default();
        entry.0 += 1;
        entry.1 += hang.stall_ms;
    }
    let mut causes: Vec<(&str, (u32, f64))> = by_cause.into_iter().collect();
    causes.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    writeln!(out, "| First cause | Freezes | Total ms |")?;
    writeln!(out, "| --- | ---: | ---: |")?;
    for (cause, (count, total_ms)) in causes.iter().take(HANGS_LISTED) {
        writeln!(out, "| `{cause}` | {count} | {total_ms:.0} |")?;
    }
    writeln!(out)
}

fn write_longest_hangs(out: &mut String, hangs: &[HangLine]) -> fmt::Result {
    let mut longest: Vec<&HangLine> = hangs.iter().collect();
    longest.sort_by(|a, b| b.stall_ms.total_cmp(&a.stall_ms));
    writeln!(
        out,
        "| When (UTC) | Stall ms | Waited ms | Kind | In use | First cause |"
    )?;
    writeln!(out, "| --- | ---: | ---: | --- | --- | --- |")?;
    for hang in longest.iter().take(HANGS_LISTED) {
        let when = hang.at.map_or_else(|| "?".to_owned(), utc_minute);
        let kind = if hang.at_startup {
            format!("{} (start)", hang.trigger)
        } else {
            hang.trigger.clone()
        };
        writeln!(
            out,
            "| {when} | {:.0} | {:.0} | {kind} | {} | `{}` |",
            hang.stall_ms,
            hang.waited_ms,
            yes_no(hang.during_use),
            hang.cause
        )?;
    }
    writeln!(out)
}

/// One section of measured times: the `what` of its log lines, and its
/// heading.
struct TimesTable {
    kind: &'static str,
    heading: &'static str,
}

const TIMES_TABLES: [TimesTable; 6] = [
    TimesTable {
        kind: "frame",
        heading: "Frames by screen",
    },
    TimesTable {
        kind: "frame_wait",
        heading: "From a change to its frame, by screen",
    },
    TimesTable {
        kind: "store_request",
        heading: "Store thread: time to answer",
    },
    TimesTable {
        kind: "store_wait",
        heading: "Store thread: time waiting in line",
    },
    TimesTable {
        kind: "clip_decode",
        heading: "Clip frames decoded",
    },
    TimesTable {
        kind: "clip_first_frame",
        heading: "From a clip asked for to its first frame",
    },
];

fn write_times(out: &mut String, report: &PerfReport, table: &TimesTable) -> fmt::Result {
    let TimesTable { kind, heading } = table;
    let rows: Vec<(&String, &TimesTally)> = report
        .times
        .iter()
        .filter(|((what, _), _)| what == kind)
        .map(|((_, of), tally)| (of, tally))
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    writeln!(out, "## {heading}")?;
    writeln!(out)?;
    if *kind == "frame"
        && let Some(budget_ms) = frame_budget_ms(report)
    {
        writeln!(out, "Frame budget: {budget_ms:.2} ms (half a refresh).")?;
        writeln!(out)?;
    }
    writeln!(
        out,
        "| Of | Count | Usual | 1 in 10 | Worst 1 in 100 | Slowest | Total s |"
    )?;
    writeln!(out, "| --- | ---: | ---: | ---: | ---: | ---: | ---: |")?;
    let mut rows = rows;
    rows.sort_by(|a, b| b.1.total_ms.total_cmp(&a.1.total_ms));
    for (of, tally) in rows {
        let of = if of.is_empty() { "all" } else { of.as_str() };
        writeln!(
            out,
            "| {of} | {:.0} | {:.2} | {:.2} | {:.2} | {:.1} | {:.1} |",
            tally.count,
            tally.typical_p50_ms(),
            tally.typical_p90_ms(),
            tally.worst_p99_ms,
            tally.max_ms,
            tally.total_ms / MILLIS_PER_SECOND
        )?;
    }
    writeln!(out)
}

fn import_total_ms(imports: &ImportTally) -> f64 {
    imports.read_ms
        + imports.store_ms
        + imports.decode_ms
        + imports.analyze_ms
        + imports.write_ms
        + imports.check_ms
}

fn write_imports(out: &mut String, report: &PerfReport) -> fmt::Result {
    let imports = &report.imports;
    let anything = imports.imported
        + imports.analyzed_again
        + imports.already_imported
        + imports.jobs_failed
        + imports.rejected.values().sum::<u32>();
    if anything == 0 {
        return Ok(());
    }
    writeln!(out, "## Imports")?;
    writeln!(out)?;
    write_import_times(out, imports)?;
    writeln!(
        out,
        "- Analyzed again: {} ({:.1} s), already in the library: {}, failed jobs: {}",
        imports.analyzed_again,
        imports.analyze_again_ms / MILLIS_PER_SECOND,
        imports.already_imported,
        imports.jobs_failed
    )?;
    for (problem, count) in &imports.rejected {
        writeln!(out, "- Refused, {problem}: {count}")?;
    }
    if !report.opens_ms.is_empty() {
        writeln!(
            out,
            "- Matches opened: {}, usual {:.0} ms, slowest {:.0} ms",
            report.opens_ms.len(),
            middle(&report.opens_ms),
            worst(&report.opens_ms)
        )?;
    }
    writeln!(out)
}

fn write_import_times(out: &mut String, imports: &ImportTally) -> fmt::Result {
    let total_ms = import_total_ms(imports);
    writeln!(
        out,
        "- Demos imported: {}, {:.0} MB, {:.1} s in all, {:.1} s per 100 MB (slowest {:.1})",
        imports.imported,
        imports.demo_mb,
        total_ms / MILLIS_PER_SECOND,
        total_ms / MILLIS_PER_SECOND / imports.demo_mb.max(f64::EPSILON) * HUNDRED_MB,
        imports.slowest_per_100_mb_s
    )?;
    if imports.imported == 0 {
        return Ok(());
    }
    let stages = [
        ("read", imports.read_ms),
        ("pack", imports.store_ms),
        ("decode", imports.decode_ms),
        ("analyze", imports.analyze_ms),
        ("write", imports.write_ms),
        ("check", imports.check_ms),
    ];
    let shares: Vec<String> = stages
        .iter()
        .map(|(stage, ms)| format!("{stage} {:.0}%", share(*ms, total_ms)))
        .collect();
    writeln!(out, "- Where the time went: {}", shares.join(", "))
}

fn write_program(out: &mut String, report: &PerfReport) -> fmt::Result {
    let program = &report.program;
    if program.memory_mb.is_empty() && report.replay_frames.is_empty() {
        return Ok(());
    }
    writeln!(out, "## Memory and processor")?;
    writeln!(out)?;
    write_program_use(out, program)?;
    write_replay_frames(out, &report.replay_frames)?;
    writeln!(out)
}

fn write_program_use(out: &mut String, program: &ProgramTally) -> fmt::Result {
    if program.memory_mb.is_empty() {
        return Ok(());
    }
    writeln!(
        out,
        "- Memory: usual {:.0} MB, most {:.0} MB",
        middle(&program.memory_mb),
        worst(&program.memory_mb)
    )?;
    writeln!(
        out,
        "- Processor: {:.1}% of a core over {:.0} min, {:.1}% while not in use ({:.0} min)",
        cpu_percent(program.cpu_ms, program.period_s),
        program.period_s / 60.0,
        cpu_percent(program.idle_cpu_ms, program.idle_period_s),
        program.idle_period_s / 60.0
    )?;
    writeln!(
        out,
        "- In use: {:.0} min. Frames GPUI counted late: {:.0}",
        program.active_s / 60.0,
        program.late_frames
    )
}

fn write_replay_frames(out: &mut String, readings: &[ReplayFrames]) -> fmt::Result {
    if readings.is_empty() {
        return Ok(());
    }
    let p50: Vec<f64> = readings.iter().map(|frames| frames.p50_ms).collect();
    let p99: Vec<f64> = readings.iter().map(|frames| frames.p99_ms).collect();
    let refresh: Vec<f64> = readings.iter().map(|frames| frames.refresh_ms).collect();
    writeln!(
        out,
        "- Replay readings: {}, usual frame {:.2} ms, worst 1 in 100 {:.2} ms, refresh {:.2} ms",
        readings.len(),
        middle(&p50),
        worst(&p99),
        middle(&refresh)
    )
}

fn write_other(out: &mut String, report: &PerfReport) -> fmt::Result {
    if report.other_events.is_empty() {
        return Ok(());
    }
    writeln!(out, "## Other lines")?;
    writeln!(out)?;
    for (event, count) in &report.other_events {
        writeln!(out, "- {event}: {count}")?;
    }
    writeln!(out)
}

fn millis_of(duration: Duration) -> f64 {
    duration.as_secs_f64() * MILLIS_PER_SECOND
}

fn cpu_percent(cpu_ms: f64, period_s: f64) -> f64 {
    if period_s <= 0.0 {
        return 0.0;
    }
    cpu_ms / (period_s * MILLIS_PER_SECOND) * PERCENT
}

fn share(part: f64, whole: f64) -> f64 {
    if whole <= 0.0 {
        return 0.0;
    }
    part / whole * PERCENT
}

fn middle(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

fn worst(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0, f64::max)
}

fn yes_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

const MILLIS_PER_MINUTE: u64 = 60_000;
const MINUTES_PER_DAY: u64 = 24 * 60;

/// `2026-12-25 06:28 UTC`. The engine has no clock or time zone; the date is
/// worked out from the days since 1970.
pub fn utc_minute(at: UnixMillis) -> String {
    let (year, month, day, hour, minute) = utc_parts(at);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// The report's file name, which sorts by when it was written.
pub fn perf_report_file_name(at: UnixMillis) -> String {
    let (year, month, day, hour, minute) = utc_parts(at);
    format!("perf-{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}.md")
}

fn utc_parts(at: UnixMillis) -> (i64, u64, u64, u64, u64) {
    let minutes = at.0 / MILLIS_PER_MINUTE;
    let days = minutes / MINUTES_PER_DAY;
    let of_day = minutes % MINUTES_PER_DAY;
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX));
    (year, month, day, of_day / 60, of_day % 60)
}

/// Howard Hinnant's days-to-civil-date algorithm, for the proleptic
/// Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        year,
        u64::try_from(month).unwrap_or(1),
        u64::try_from(day).unwrap_or(1),
    )
}
