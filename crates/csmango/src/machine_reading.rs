use csmango_driver_os::open_machine_driver;
use csmango_engine::{LogEvent, Machine, Problem, read_machine};
use gpui_kit::{App, AppContext as _, Entity};

use crate::log_file::append_log;

/// What the app knows about this PC. It is read once, off the UI thread,
/// because asking the system for its disks can take a moment.
pub(crate) enum MachineReading {
    Reading,
    Read(Machine),
    Failed(Problem),
}

pub(crate) fn start_machine_reading(cx: &mut App) -> Entity<MachineReading> {
    let reading = cx.new(|_| MachineReading::Reading);
    let read = cx.background_spawn(async { read_this_machine() });
    let shown = reading.downgrade();
    cx.spawn(async move |cx| {
        let result = read.await;
        // The window can close before the read ends; then nobody is left to tell.
        shown
            .update(cx, |reading, cx| {
                *reading = result;
                cx.notify();
            })
            .ok();
    })
    .detach();
    reading
}

fn read_this_machine() -> MachineReading {
    // There is no job row to keep these diagnostics beside, so they stop here.
    let mut diagnostics = Vec::new();
    let read = open_machine_driver()
        .map_err(|_| Problem::Unexpected)
        .and_then(|driver| read_machine(driver.as_ref(), &mut diagnostics));
    match read {
        Ok(machine) => {
            append_log(&machine.data_folder, &machine_read_event(&machine));
            MachineReading::Read(machine)
        }
        Err(problem) => MachineReading::Failed(problem),
    }
}

fn machine_read_event(machine: &Machine) -> LogEvent {
    LogEvent::MachineRead {
        threads: machine.facts.threads,
        memory_total_mb: machine.facts.memory_total.megabytes(),
        memory_free_mb: machine.facts.memory_free.megabytes(),
        disk_free_mb: machine.facts.disk_free.megabytes(),
        workers_in_use: machine.plan.in_use.workers,
        workers_idle: machine.plan.idle.workers,
    }
}
