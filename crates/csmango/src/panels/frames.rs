use std::path::Path;
use std::time::{Duration, Instant};

use csmango_engine::{CheckResult, CheckStep, CheckVerdict, Redraw, check_step};
use gpui_kit::{
    ClipboardItem, Context, Div, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Window,
};

use crate::frame_loop::{Check, FrameLoop, Shown};
use crate::style;

/// What a frame costs on this PC, next to the budget it has to fit in.
pub(crate) struct FramesPanel {
    frame_loop: Entity<FrameLoop>,
}

impl FramesPanel {
    pub(crate) fn new(frame_loop: Entity<FrameLoop>, cx: &mut Context<Self>) -> Self {
        cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();
        Self { frame_loop }
    }

    fn check_section(&self, body: Div, cx: &Context<Self>) -> Div {
        let body = body.child(style::heading("Frame-time check", cx));
        match self.frame_loop.read(cx).check() {
            Check::NotRun => body
                .child(style::note(
                    "Measures about 30 seconds of what the window is drawing and writes a report to paste back.",
                    cx,
                ))
                .child(self.run_button(cx)),
            Check::Running { started, .. } => {
                body.child(style::note(progress(Instant::now() - *started), cx))
            }
            Check::Reported {
                report,
                result,
                saved_to,
            } => check_summary(body, result.as_deref(), cx)
                .child(style::note(saved_note(saved_to.as_deref()), cx))
                .child(
                    style::row()
                        .gap_2()
                        .child(copy_button(report.clone()))
                        .child(self.run_button(cx)),
                ),
        }
    }

    fn run_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let frame_loop = self.frame_loop.clone();
        let reported = matches!(frame_loop.read(cx).check(), Check::Reported { .. });
        let button = if reported {
            style::quiet_button("run-frame-check", "Run again")
        } else {
            style::quiet_button("run-frame-check", "Run frame-time check")
        };
        button.on_click(move |_, _, cx| {
            frame_loop.update(cx, |frame_loop, cx| frame_loop.start_check(false, cx));
        })
    }
}

impl Render for FramesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let readings = match self.frame_loop.read(cx).shown() {
            Some(shown) => reading_facts(style::column().gap_2(), shown, cx),
            None => style::column().child(style::note("Waiting for the first frames", cx)),
        };
        self.check_section(style::plain_body(cx).child(readings), cx)
    }
}

fn reading_facts(column: Div, shown: &Shown, cx: &Context<FramesPanel>) -> Div {
    let redraw = match shown.plan.redraw {
        Redraw::EveryRefresh => "Every refresh",
        Redraw::EverySecondRefresh => "Every second refresh",
    };
    let source = if shown.refresh_reported {
        ""
    } else {
        ", measured from frames"
    };
    let display = format!("{}{source}", hertz(shown.refresh));
    column
        .child(budget_status(shown.plan.redraw, cx))
        .child(style::fact("Display", display, cx))
        .child(style::fact("One refresh", millis(shown.refresh), cx))
        .child(style::fact("Frame budget", millis(shown.plan.budget), cx))
        .child(style::fact(
            "Usual frame",
            millis(shown.reading.cost_p50),
            cx,
        ))
        .child(style::fact(
            "Slow frame (1 in 100)",
            millis(shown.reading.cost_p99),
            cx,
        ))
        .child(style::fact("Scene redraws", redraw, cx))
}

/// The few numbers that answer the check's question. The full report is
/// what "Copy report" copies.
fn check_summary(body: Div, result: Option<&CheckResult>, cx: &Context<FramesPanel>) -> Div {
    let Some(result) = result else {
        return body.child(style::note(
            "No frames were measured. Keep the window visible while the check runs.",
            cx,
        ));
    };
    let every_refresh = &result.every_refresh;
    let frames = format!(
        "{} in {:.0} s",
        every_refresh.frames,
        every_refresh.measured.as_secs_f64()
    );
    body.child(verdict_status(result.verdict, cx))
        .child(style::fact("Frame budget", millis(result.plan.budget), cx))
        .child(style::fact(
            "Usual frame",
            millis(every_refresh.cost_p50),
            cx,
        ))
        .child(style::fact(
            "Slow frame (1 in 100)",
            millis(every_refresh.cost_p99),
            cx,
        ))
        .child(style::fact(
            "Slowest frame",
            millis(every_refresh.cost_worst),
            cx,
        ))
        .child(style::fact("Frames measured", frames, cx))
        .child(style::fact(
            "Frames expected",
            every_refresh.expected_frames.to_string(),
            cx,
        ))
        .child(style::fact(
            "Late frames",
            every_refresh.late_frames.to_string(),
            cx,
        ))
}

fn verdict_status(verdict: CheckVerdict, cx: &Context<FramesPanel>) -> Div {
    match verdict {
        CheckVerdict::WithinBudget => style::status("Within budget", style::good_color(cx)),
        CheckVerdict::OverBudget => style::status("Over budget", style::warn_color(cx)),
        CheckVerdict::FramesLate => style::status("Frames late", style::warn_color(cx)),
    }
}

fn budget_status(redraw: Redraw, cx: &Context<FramesPanel>) -> Div {
    match redraw {
        Redraw::EveryRefresh => style::status("Within budget", style::good_color(cx)),
        Redraw::EverySecondRefresh => style::status("Over budget", style::warn_color(cx)),
    }
}

fn progress(elapsed: Duration) -> &'static str {
    match check_step(elapsed) {
        CheckStep::Settle => "Settling before measuring",
        CheckStep::Measure(Redraw::EveryRefresh) => "Measuring a redraw on every refresh",
        CheckStep::Measure(Redraw::EverySecondRefresh) => {
            "Measuring a redraw on every second refresh"
        }
        CheckStep::Done => "Writing the report",
    }
}

fn saved_note(saved_to: Option<&Path>) -> String {
    match saved_to {
        Some(path) => format!("Saved to {}", path.display()),
        None => "The report could not be saved to a file. Copy it from here.".to_owned(),
    }
}

fn copy_button(report: String) -> impl IntoElement {
    style::main_button("copy-frame-report", "Copy report").on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(report.clone()));
    })
}

fn hertz(refresh: Duration) -> String {
    format!("{:.0} Hz", 1.0 / refresh.as_secs_f64())
}

fn millis(duration: Duration) -> String {
    format!("{:.2} ms", duration.as_secs_f64() * 1000.0)
}
