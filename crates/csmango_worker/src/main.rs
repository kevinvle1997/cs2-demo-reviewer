use std::io;
use std::process::ExitCode;

use csmango_driver_demoparser::open_demo_driver;
use csmango_worker::{Console, run};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut out = io::stdout().lock();
    let mut err = io::stderr().lock();
    let mut console = Console {
        out: &mut out,
        err: &mut err,
    };
    run(&arguments, open_demo_driver, &mut console)
}
