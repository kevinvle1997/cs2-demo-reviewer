use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{AimMoment, AimView, FightEnd, Keys, PlayerSlot, Side, Tick};
use csmango_feature_replay::Replay;
use gpui_kit::{
    App, Context, Div, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
    canvas, div, px, relative,
};

use crate::panels::ReplayPanel;
use crate::panels::aim_canvas::{
    AimPaintJob, ERROR_SHARE, KEYS_SHARE, SPEED_SHARE, error_top, paint_aim_charts, paint_spray,
    speed_top,
};
use crate::style::{self, Ic};

/// Wide enough for the longest strip label.
const LABEL_WIDTH: f32 = 120.0;
/// The spray is drawn in a square of this side.
const SPRAY_SIDE: f32 = 190.0;

/// The game runs this many ticks a second, on every server.
const TICKS_A_SECOND: f64 = 64.0;

/// One fight of the open match, tick by tick: the fight the flag picked
/// in the review queue is about. It draws nothing while the moment on
/// show is not a fight, and the window gives its room to the map.
pub(crate) struct AimPanel {
    replay_panel: Entity<ReplayPanel>,
    /// The match on show, shared with the replay panel.
    replay: Rc<RefCell<Option<Replay>>>,
}

impl AimPanel {
    pub(crate) fn new(replay_panel: Entity<ReplayPanel>, cx: &mut Context<Self>) -> Self {
        // The replay panel moves the replay; this one draws where it is.
        cx.observe(&replay_panel, |_, _, cx| cx.notify()).detach();
        let replay = replay_panel.read(cx).shared_replay();
        Self {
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
            cursor: style::text_color(cx),
            panel: style::background_color(cx),
        }
    }

    fn header(&self, replay: &Replay, view: &AimView, cx: &Context<Self>) -> Div {
        let name = |slot: PlayerSlot| {
            let player = replay.open().players.get(usize::from(slot.0));
            player.map(|player| player.name.clone()).unwrap_or_default()
        };
        let title = format!("{} vs {}", name(view.player), name(view.opponent));
        let end = match view.end {
            FightEnd::Lost => style::status("Lost", style::warn_color(cx)),
            FightEnd::Won => style::status("Won", style::good_color(cx)),
            FightEnd::Open => style::status("Nobody died", style::quiet_color(cx)),
        };
        let shown = Tick(replay.playback().tick.floor() as i32);
        // Inside the fight the line reads the tick on show; outside it, how
        // long the first bullet took, when the demo knows.
        let says = readout(view, shown)
            .or_else(|| reaction_text(view))
            .unwrap_or_default();
        let replay_panel = self.replay_panel.clone();
        let slow = style::small(style::ghost_button("replay-fight", "Replay slowly"))
            .icon(Ic::Rewind)
            .on_click(move |_, _, cx| replay_panel.update(cx, ReplayPanel::replay_fight_slowly));
        style::row()
            .w_full()
            .flex_none()
            .gap_3()
            .items_center()
            .child(style::fact_name(title, cx))
            .child(end.text_sm())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .child(style::note(says, cx)),
            )
            .child(slow)
    }

    fn charts(&self, job: &AimPaintJob, view: &AimView, cx: &Context<Self>) -> Div {
        let labels = strip_labels(view, cx);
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
                    .gap_1()
                    .child(style::group_label("Spray", cx))
                    .child(div().flex_1().min_h_0().child(spray)),
            )
    }
}

/// Each strip's name and the range it shows, beside the strip, laid out by
/// the same shares as the strips.
fn strip_labels(view: &AimView, cx: &App) -> Div {
    let label = |name: &'static str, scale: String, share: f32| {
        style::column()
            .h(relative(share))
            .gap_0p5()
            .child(style::group_label(name, cx))
            .child(style::mono(scale, cx).text_xs())
    };
    let error = format!("0 to {:.0}\u{b0}", error_top(view));
    let speed = format!("0 to {:.0} u/s", speed_top(view));
    style::column()
        .w(px(LABEL_WIDTH))
        .h_full()
        .flex_none()
        .child(label("Off the head", error, ERROR_SHARE))
        .child(label("Speed", speed, SPEED_SHARE))
        .child(label("Keys", "W A S D, fire".to_owned(), KEYS_SHARE))
}

/// How long the first bullet took, as far as the radar tells. Most
/// fights have no first sight in the demo, and then nothing is said.
fn reaction_text(view: &AimView) -> Option<String> {
    let seconds = f64::from(view.reaction_ticks()?) / TICKS_A_SECOND;
    Some(format!(
        "The first bullet came {seconds:.2} s after the radar showed them, as an estimate."
    ))
}

/// What the three strips say at the tick the replay is on, while it is
/// inside the fight.
fn readout(view: &AimView, tick: Tick) -> Option<String> {
    let moment = view.moments.iter().find(|moment| moment.tick == tick)?;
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
    Some(format!(
        "Tick {since_start:+} from the first bullet: {error}, {speed}, keys {}.",
        keys_text(moment)
    ))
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
        let body = style::column().size_full().px_5().py_3().gap_2();
        let Some((replay, view)) = replay
            .as_ref()
            .and_then(|replay| Some((replay, replay.aim_view()?)))
        else {
            return body;
        };
        let job = self.paint_job(replay, view, cx);
        body.child(self.header(replay, view, cx))
            .child(self.charts(&job, view, cx))
    }
}
