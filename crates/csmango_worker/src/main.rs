use std::io;
use std::process::ExitCode;

use csmango_driver_demoparser::open_demo_driver;
use csmango_driver_library::open_library;
use csmango_driver_os::open_machine_driver;
use csmango_driver_parquet::open_table_driver;
use csmango_worker::{Console, Openers, run};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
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
