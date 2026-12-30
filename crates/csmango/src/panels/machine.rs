use csmango_engine::{Bytes, Machine, WorkerPlan};
use gpui_kit::{Context, Div, Entity, IntoElement, ParentElement as _, Render, Window};

use crate::machine_reading::MachineReading;
use crate::store_thread::sentence;
use crate::style;

pub(crate) struct MachinePanel {
    machine: Entity<MachineReading>,
}

impl MachinePanel {
    pub(crate) fn new(machine: Entity<MachineReading>, cx: &mut Context<Self>) -> Self {
        cx.observe(&machine, |_, _, cx| cx.notify()).detach();
        Self { machine }
    }
}

impl Render for MachinePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = style::plain_body(cx);
        match self.machine.read(cx) {
            MachineReading::Reading => body.child(style::note("Reading this PC", cx)),
            MachineReading::Failed(problem) => body.child(style::note(sentence(problem), cx)),
            MachineReading::Read(machine) => machine_facts(body, machine, cx),
        }
    }
}

fn machine_facts(body: Div, machine: &Machine, cx: &Context<MachinePanel>) -> Div {
    let facts = &machine.facts;
    let memory = format!(
        "{} ({} free)",
        gigabytes(facts.memory_total),
        gigabytes(facts.memory_free)
    );
    body.child(style::fact(
        "Processor threads",
        facts.threads.to_string(),
        cx,
    ))
    .child(style::fact("Memory", memory, cx))
    .child(style::fact("Free disk", gigabytes(facts.disk_free), cx))
    .child(style::heading("CsMango uses", cx))
    .child(style::fact(
        "While you use it",
        workers(&machine.plan.in_use),
        cx,
    ))
    .child(style::fact("When idle", workers(&machine.plan.idle), cx))
    .child(style::fact(
        "Catching up matches",
        catch_ups(machine.plan.catch_up_workers),
        cx,
    ))
    .child(style::fact(
        "Open-match cache",
        gigabytes(machine.plan.cache),
        cx,
    ))
}

fn workers(plan: &WorkerPlan) -> String {
    let workers = if plan.workers == 1 {
        "1 parse worker".to_owned()
    } else {
        format!("{} parse workers", plan.workers)
    };
    let threads = if plan.threads_per_worker == 1 {
        "1 thread each".to_owned()
    } else {
        format!("{} threads each", plan.threads_per_worker)
    };
    format!("{workers}, {threads}")
}

fn catch_ups(workers: u16) -> String {
    if workers == 1 {
        return "1 at a time".to_owned();
    }
    format!("{workers} at a time")
}

fn gigabytes(bytes: Bytes) -> String {
    format!("{:.1} GB", bytes.gigabytes())
}
