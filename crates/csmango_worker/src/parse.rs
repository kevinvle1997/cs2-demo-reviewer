use std::fs;
use std::io;
use std::path::Path;
use std::time::Instant;

use csmango_engine::{
    Bytes, DemoDriver, DemoHeader, DemoOutline, Problem, check_demo_size, demo_header, demo_outline,
};

use crate::Console;
use crate::report;

pub(crate) struct Summary {
    pub(crate) header: DemoHeader,
    pub(crate) outline: DemoOutline,
    pub(crate) demo_bytes: u64,
    pub(crate) timings: Timings,
}

#[derive(Clone, Copy)]
pub(crate) struct Timings {
    pub(crate) read_ms: u32,
    pub(crate) header_ms: u32,
    pub(crate) outline_ms: u32,
}

pub(crate) struct Rejection {
    pub(crate) problem: Problem,
    pub(crate) demo_bytes: u64,
    /// A library's own words for a failure nothing claimed. Never logged.
    pub(crate) diagnostics: Vec<String>,
}

/// Whether the demo parsed. The summary or the failure is already written.
pub(crate) fn parse_one(
    path: &Path,
    driver: &dyn DemoDriver,
    console: &mut Console<'_>,
) -> io::Result<bool> {
    match summarize(path, driver) {
        Ok(summary) => {
            report::write_summary(console, path, &summary)?;
            Ok(true)
        }
        Err(rejection) => {
            report::write_rejection(console, path, &rejection)?;
            Ok(false)
        }
    }
}

fn summarize(path: &Path, driver: &dyn DemoDriver) -> Result<Summary, Rejection> {
    let (demo, read_ms) = read_demo(path)?;
    let (header, header_ms) = timed_pass(&demo, driver, demo_header)?;
    let (outline, outline_ms) = timed_pass(&demo, driver, demo_outline)?;
    Ok(Summary {
        header,
        outline,
        demo_bytes: demo.len() as u64,
        timings: Timings {
            read_ms,
            header_ms,
            outline_ms,
        },
    })
}

/// The size is checked from the file's metadata, before a byte is read.
pub(crate) fn read_demo(path: &Path) -> Result<(Vec<u8>, u32), Rejection> {
    let started = Instant::now();
    let rejected = |problem, demo_bytes| Rejection {
        problem,
        demo_bytes,
        diagnostics: Vec::new(),
    };
    let size = fs::metadata(path)
        .map_err(|_| rejected(Problem::DemoUnreadable, 0))?
        .len();
    check_demo_size(Bytes(size)).map_err(|problem| rejected(problem, size))?;
    let demo = fs::read(path).map_err(|_| rejected(Problem::DemoUnreadable, size))?;
    Ok((demo, millis_since(started)))
}

type EnginePass<T> = fn(&[u8], &dyn DemoDriver, &mut Vec<String>) -> Result<T, Problem>;

fn timed_pass<T>(
    demo: &[u8],
    driver: &dyn DemoDriver,
    pass: EnginePass<T>,
) -> Result<(T, u32), Rejection> {
    let started = Instant::now();
    let mut diagnostics = Vec::new();
    match pass(demo, driver, &mut diagnostics) {
        Ok(read) => Ok((read, millis_since(started))),
        Err(problem) => Err(Rejection {
            problem,
            demo_bytes: demo.len() as u64,
            diagnostics,
        }),
    }
}

fn millis_since(started: Instant) -> u32 {
    u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX)
}
