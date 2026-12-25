use std::io;
use std::process::ExitCode;
use std::thread;

use csmango_worker::{Console, run};

const APP_IS_GONE: i32 = 3;

fn stop_when_the_app_is_gone() {
    thread::spawn(|| {
        // An input that cannot be read is treated as one that has closed.
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        std::process::exit(APP_IS_GONE);
    });
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let run_by_the_app = arguments.iter().any(|argument| argument == "--lines");
    if run_by_the_app {
        stop_when_the_app_is_gone();
    }
    let mut out = io::stdout().lock();
    let mut err = io::stderr().lock();
    let mut console = Console {
        out: &mut out,
        err: &mut err,
    };
    run(&arguments, &mut console)
}
