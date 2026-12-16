use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{AimMoment, AimView, FightEnd, Keys, PlayerSlot, Side, Tick};
use csmango_feature_replay::Replay;
use gpui_kit::{
    Context, Div, Entity, FocusHandle, IntoElement, ParentElement as _, Render, Styled as _,
    Window, canvas, div, px, relative,
};

use crate::panels::aim_canvas::{
    AimPaintJob, ERROR_SHARE, KEYS_SHARE, SPEED_SHARE, error_top, paint_aim_charts, paint_spray,
    speed_top,
};
use crate::panels::{ReplayPanel, dock_panel};
use crate::style;

/// Wide enough for the longest strip label.
const LABEL_WIDTH: f32 = 150.0;
/// The spray is drawn in a square of this side.
const SPRAY_SIDE: f32 = 190.0;

/// One fight of the open match, tick by tick: the fight the flag picked
/// in the review queue is about.
pub(crate) struct AimPanel {
    focus_handle: FocusHandle,
    replay_panel: Entity<ReplayPanel>,
    /// The match on show, shared with the replay panel.
    replay: Rc<RefCell<Option<Replay>>>,
}

dock_panel!(AimPanel, name: "AimPanel", title: "Aim view");

impl AimPanel {
    pub(crate) fn new(replay_panel: Entity<ReplayPanel>, cx: &mut Context<Self>) -> Self {
        // The replay panel moves the replay; this one draws where it is.
        cx.observe(&replay_panel, |_, _, cx| cx.notify()).detach();
        let replay = replay_panel.read(cx).shared_replay();
        Self {
            focus_handle: cx.focus_handle(),
            replay_panel,
            replay,
        }
    }

    fn paint_job(&self, replay: &Replay, view: &AimView, cx: &Context<Self>) -> AimPaintJob {
        let side = |slot: PlayerSlot| replay.side_of(slot).unwrap_or(Side::T);
        AimPaintJob {
            replay: self.replay.clone(),
            own: style::side_color(side(view.player), cx),
            other: style::side_color(side(view.opponent), cx),
            good: style::good_color(cx),
            warn: style::warn_color(cx),
            quiet: style::quiet_color(cx),
            line: style::line_color(cx),
            cursor: style::dot_outline_color(cx),
        }
    }

    fn step_button(&self, id: &'static str, label: &'static str, ticks: i32) -> impl IntoElement {
        let replay_panel = self.replay_panel.clone();
        style::quiet_button(id, label).on_click(move |_, _, cx| {
            replay_panel.update(cx, |panel, cx| panel.step_ticks(ticks, cx));
        })
    }

    fn header(&self, replay: &Replay, view: &AimView, cx: &Context<Self>) -> Div {
        let name = |slot: PlayerSlot| {
            let player = replay.open().players.get(usize::from(slot.0));
            player.map(|player| player.name.clone()).unwrap_or_default()
        };
        let title = format!("{} against {}", name(view.player), name(view.opponent));
        let end = match view.end {
            FightEnd::Lost => style::status("Lost the fight", style::warn_color(cx)),
            FightEnd::Won => style::status("Won the fight", style::good_color(cx)),
            FightEnd::Open => style::status("Nobody died", style::quiet_color(cx)),
        };
        style::row()
            .w_full()
            .flex_none()
            .flex_wrap()
            .gap_2()
            .child(style::fact_name(title, cx))
            .child(end)
            .child(div().flex_1())
            .child(self.step_button("tick-back", "Tick back (,)", -1))
            .child(self.step_button("tick-on", "Tick on (.)", 1))
            .child(self.slow_button())
    }

    fn slow_button(&self) -> impl IntoElement {
        let replay_panel = self.replay_panel.clone();
        style::quiet_button("replay-fight", "Replay at 0.25x")
            .on_click(move |_, _, cx| replay_panel.update(cx, ReplayPanel::replay_fight_slowly))
    }

    fn charts(&self, job: &AimPaintJob, view: &AimView, cx: &Context<Self>) -> Div {
        let label =
            |text: String, share: f32| div().h(relative(share)).child(style::note(text, cx));
        let error = format!("Off the head, 0 to {:.0}\u{b0}", error_top(view));
        let speed = format!("Speed, 0 to {:.0}", speed_top(view));
        let labels = style::column()
            .w(px(LABEL_WIDTH))
            .h_full()
            .flex_none()
            .child(label(error, ERROR_SHARE))
            .child(label(speed, SPEED_SHARE))
            .child(label("W A S D, fire".to_owned(), KEYS_SHARE));
        let (chart_job, spray_job) = (job.clone(), job.clone());
        let chart = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| paint_aim_charts(&chart_job, bounds, window),
        )
        .size_full();
        let spray = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| paint_spray(&spray_job, bounds, window),
        )
        .size_full();
        style::row()
            .w_full()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(labels)
            .child(div().flex_1().h_full().min_w_0().child(chart))
            .child(
                style::column()
                    .w(px(SPRAY_SIDE))
                    .h_full()
                    .flex_none()
                    .child(style::note("Spray, against its first bullet", cx))
                    .child(div().flex_1().min_h_0().child(spray)),
            )
    }
}

/// How long the first bullet took, as far as the radar tells.
fn reaction_text(view: &AimView) -> String {
    match view.reaction_ticks() {
        // The game runs 64 ticks a second, on every server.
        Some(ticks) => format!(
            "The first bullet came {:.2} s after the radar showed them, as an estimate.",
            f64::from(ticks) / 64.0
        ),
        None => "When they first saw them is not known.".to_owned(),
    }
}

/// What the three strips say at the tick the replay is on.
fn readout(view: &AimView, tick: Tick) -> String {
    let moment = view.moments.iter().find(|moment| moment.tick == tick);
    let Some(moment) = moment else {
        return "The replay is outside this fight.".to_owned();
    };
    let error = moment.error.map_or_else(
        || "crosshair not measured".to_owned(),
        |error| format!("crosshair {error:.1} degrees off"),
    );
    let accurate = view.shots.first().map(|shot| shot.accurate_speed);
    let speed = match accurate {
        Some(accurate) => format!("speed {:.0} (accurate under {accurate:.0})", moment.speed),
        None => format!("speed {:.0}", moment.speed),
    };
    let since_start = tick.0 - view.fight.0.0;
    format!(
        "Tick {since_start:+} from the first bullet: {error}, {speed}, keys {}.",
        keys_text(moment)
    )
}

fn keys_text(moment: &AimMoment) -> String {
    let names = [
        (Keys::FORWARD, "W"),
        (Keys::LEFT, "A"),
        (Keys::BACK, "S"),
        (Keys::RIGHT, "D"),
        (Keys::DUCK, "crouch"),
        (Keys::JUMP, "jump"),
        (Keys::WALK, "walk"),
        (Keys::FIRE, "fire"),
    ];
    let held: Vec<&str> = names
        .iter()
        .filter(|(key, _)| moment.keys & key != 0)
        .map(|(_, name)| *name)
        .collect();
    if held.is_empty() {
        "none".to_owned()
    } else {
        held.join(" ")
    }
}

impl Render for AimPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let replay = self.replay.clone();
        let replay = replay.borrow();
        let body = style::panel_body(cx);
        let Some((replay, view)) = replay
            .as_ref()
            .and_then(|replay| Some((replay, replay.aim_view()?)))
        else {
            return body.child(style::note(
                "Pick a flag about a fight in the review queue, such as a whiffed duel or a \
                 death nobody traded, to see that fight tick by tick.",
                cx,
            ));
        };
        let job = self.paint_job(replay, view, cx);
        let shown = Tick(replay.playback().tick.floor() as i32);
        let says = format!("{} {}", readout(view, shown), reaction_text(view));
        body.child(self.header(replay, view, cx))
            .child(style::note(says, cx))
            .child(self.charts(&job, view, cx))
    }
}
