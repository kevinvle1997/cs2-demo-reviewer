use csmango_engine::{Bytes, Language, Machine, Problem, WorkerPlan, problem_message, words_in};
use gpui_kit::{
    Context, Div, Entity, FocusHandle, IntoElement, ParentElement as _, Render, Window,
};

use crate::machine_reading::MachineReading;
use crate::panels::dock_panel;
use crate::style;

/// The PC as the app found it, and the limits the engine worked out from it.
pub(crate) struct MachinePanel {
    focus_handle: FocusHandle,
    machine: Entity<MachineReading>,
}

dock_panel!(MachinePanel, name: "MachinePanel", title: "This PC");

impl MachinePanel {
    pub(crate) fn new(machine: Entity<MachineReading>, cx: &mut Context<Self>) -> Self {
        cx.observe(&machine, |_, _, cx| cx.notify()).detach();
        Self {
            focus_handle: cx.focus_handle(),
            machine,
        }
    }
}

impl Render for MachinePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = style::panel_body(cx);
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
    .child(style::heading("What CsMango will use", cx))
    .child(style::fact(
        "While you use it",
        workers(&machine.plan.in_use),
        cx,
    ))
    .child(style::fact(
        "While the PC is idle",
        workers(&machine.plan.idle),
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

fn gigabytes(bytes: Bytes) -> String {
    format!("{:.1} GB", bytes.gigabytes())
}

fn sentence(problem: &Problem) -> String {
    words_in(Language::English).sentence(&problem_message(problem))
}
