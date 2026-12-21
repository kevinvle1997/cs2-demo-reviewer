use std::io;
use std::process::ExitCode;
use std::thread;

use csmango_driver_demoparser::open_demo_driver;
use csmango_driver_library::open_library;
use csmango_driver_os::open_machine_driver;
use csmango_driver_parquet::open_table_driver;
use csmango_worker::{Console, Openers, run};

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
    let openers = Openers {
        demo: open_demo_driver,
        library: open_library,
        tables: open_table_driver,
        machine: open_machine_driver,
    };
    run(&arguments, &openers, &mut console)
}
