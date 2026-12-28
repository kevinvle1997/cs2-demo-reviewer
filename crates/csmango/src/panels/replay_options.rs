//! How the replay starts and what it draws, in Settings > Replay.

use csmango_engine::{NamesShown, ReplayChange, ReplaySettings, SettingsChange};
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::{App, Div, Entity, ParentElement as _};

use super::replay::{SPEEDS, speed_label};
use crate::setting_inputs::{Setting, choice, reset_button, segmented, setting};
use crate::store_thread::StoreHandle;
use crate::style;
use crate::user_state::UserState;

/// What changes a replay setting, from any row's control.
#[derive(Clone)]
struct Changer {
    user: Entity<UserState>,
    store: StoreHandle,
}

impl Changer {
    fn change(&self, change: ReplayChange, cx: &mut App) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Replay(change), store, cx);
        });
    }

    fn reset_to(&self, id: &'static str, change: ReplayChange) -> Button {
        let changer = self.clone();
        reset_button(id).on_click(move |_, _, cx| changer.change(change, cx))
    }

    fn switch(&self, id: &'static str, on: bool, change: fn(bool) -> ReplayChange) -> Switch {
        let changer = self.clone();
        Switch::new(id)
            .checked(on)
            .on_click(move |on, _, cx| changer.change(change(*on), cx))
    }
}

pub(crate) fn replay_options(user: &Entity<UserState>, store: &StoreHandle, cx: &App) -> Div {
    let replay = user.read(cx).settings().replay;
    let changer = Changer {
        user: user.clone(),
        store: store.clone(),
    };
    style::settings_group(cx)
        .child(speed_row(replay, &changer, cx))
        .child(names_row(replay, &changer, cx))
        .child(grenades_row(replay, &changer, cx))
        .child(bomb_row(replay, &changer, cx))
}

fn speed_row(replay: ReplaySettings, changer: &Changer, cx: &App) -> Div {
    let choices = SPEEDS.map(|speed| choice(speed, speed_label(speed))).into();
    let pick = {
        let changer = changer.clone();
        move |speed, cx: &mut App| changer.change(ReplayChange::StartSpeed(speed), cx)
    };
    let at_first = ReplaySettings::default().start_speed;
    let row = Setting::new("Start speed", "The speed a match opens at.")
        .tip("Change it while you watch with the speed menu, or with - and =.")
        .reset_when(replay.start_speed != at_first, || {
            changer.reset_to("reset-start-speed", ReplayChange::StartSpeed(at_first))
        });
    setting(
        row,
        segmented("start-speed", choices, replay.start_speed, pick, cx),
        cx,
    )
}

pub(crate) fn names_shown_name(names: NamesShown) -> &'static str {
    match names {
        NamesShown::Everyone => "Everyone",
        NamesShown::MeAndTheFight => "Me and the fight",
        NamesShown::Nobody => "Nobody",
    }
}

fn names_row(replay: ReplaySettings, changer: &Changer, cx: &App) -> Div {
    let choices = [
        NamesShown::Everyone,
        NamesShown::MeAndTheFight,
        NamesShown::Nobody,
    ]
    .map(|names| choice(names, names_shown_name(names)))
    .into();
    let pick = {
        let changer = changer.clone();
        move |names, cx: &mut App| changer.change(ReplayChange::Names(names), cx)
    };
    let at_first = NamesShown::default();
    let row = Setting::new("Names on the map", "Beside the players' dots.")
        .tip("Me and the fight names you and the players a flag is about.")
        .reset_when(replay.names != at_first, || {
            changer.reset_to("reset-replay-names", ReplayChange::Names(at_first))
        });
    setting(
        row,
        segmented("replay-names", choices, replay.names, pick, cx),
        cx,
    )
}

fn grenades_row(replay: ReplaySettings, changer: &Changer, cx: &App) -> Div {
    let row = Setting::new(
        "Grenades",
        "Smokes, flashes, HEs and fire, thrown and landed.",
    )
    .reset_when(!replay.grenades, || {
        changer.reset_to("reset-replay-grenades", ReplayChange::Grenades(true))
    });
    let switch = changer.switch("replay-grenades", replay.grenades, ReplayChange::Grenades);
    setting(row, switch, cx)
}

fn bomb_row(replay: ReplaySettings, changer: &Changer, cx: &App) -> Div {
    let row = Setting::new("Bomb", "Where it is, carried, dropped or planted.")
        .reset_when(!replay.bomb, || {
            changer.reset_to("reset-replay-bomb", ReplayChange::Bomb(true))
        });
    setting(
        row,
        changer.switch("replay-bomb", replay.bomb, ReplayChange::Bomb),
        cx,
    )
}
