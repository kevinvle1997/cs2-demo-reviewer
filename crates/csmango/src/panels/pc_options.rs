//! How much of the PC CsMango takes, under the facts in Settings > This PC.

use csmango_engine::{BehindTheGame, PcChange, PcSettings, SettingsChange};
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::{App, Div, Entity, ParentElement as _, Styled as _};

use crate::setting_inputs::{self, Setting, choice, reset_button, segmented, setting};
use crate::space;
use crate::store_thread::StoreHandle;
use crate::style;
use crate::user_state::UserState;

/// What changes a This PC setting, from any row's control.
#[derive(Clone)]
struct Changer {
    user: Entity<UserState>,
    store: StoreHandle,
}

impl Changer {
    fn change(&self, change: PcChange, cx: &mut App) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Pc(change), store, cx);
        });
    }

    fn reset_to(&self, id: &'static str, change: PcChange) -> Button {
        let changer = self.clone();
        reset_button(id).on_click(move |_, _, cx| changer.change(change, cx))
    }

    fn switch(&self, id: &'static str, on: bool, change: fn(bool) -> PcChange) -> Switch {
        let changer = self.clone();
        Switch::new(id)
            .checked(on)
            .on_click(move |on, _, cx| changer.change(change(*on), cx))
    }
}

pub(crate) fn pc_options(user: &Entity<UserState>, store: &StoreHandle, cx: &App) -> Div {
    let pc = user.read(cx).settings().pc;
    let changer = Changer {
        user: user.clone(),
        store: store.clone(),
    };
    style::column()
        .w_full()
        .gap(space::LABEL_GAP)
        .child(setting_inputs::group_head("While you play", cx))
        .child(
            style::settings_group(cx)
                .child(import_row(pc, &changer, cx))
                .child(behind_row(pc, &changer, cx))
                .child(reports_row(pc, &changer, cx)),
        )
}

fn import_row(pc: PcSettings, changer: &Changer, cx: &App) -> Div {
    let at_first = PcSettings::default().import_while_playing;
    let does = if pc.import_while_playing {
        "New demos import at once."
    } else {
        "New demos wait until CS2 closes."
    };
    let row = Setting::new("Import while CS2 runs", does)
        .tip("Demos you drop or open import at once either way.")
        .reset_when(pc.import_while_playing != at_first, || {
            changer.reset_to(
                "reset-import-playing",
                PcChange::ImportWhilePlaying(at_first),
            )
        });
    let switch = changer.switch(
        "import-while-playing",
        pc.import_while_playing,
        PcChange::ImportWhilePlaying,
    );
    setting(row, switch, cx)
}

fn behind_row(pc: PcSettings, changer: &Changer, cx: &App) -> Div {
    let choices = vec![
        choice(BehindTheGame::Thirty, "30 fps"),
        choice(BehindTheGame::Ten, "10 fps"),
    ];
    let pick = {
        let changer = changer.clone();
        move |pace, cx: &mut App| changer.change(PcChange::BehindTheGame(pace), cx)
    };
    let at_first = BehindTheGame::default();
    let row = Setting::new("Replays behind CS2", "How often they draw.")
        .tip("A replay or clip left playing on another screen takes less from the game.")
        .reset_when(pc.behind_the_game != at_first, || {
            changer.reset_to("reset-behind-game", PcChange::BehindTheGame(at_first))
        });
    setting(
        row,
        segmented("behind-game", choices, pc.behind_the_game, pick, cx),
        cx,
    )
}

fn reports_row(pc: PcSettings, changer: &Changer, cx: &App) -> Div {
    let at_first = PcSettings::default().write_reports;
    let row = Setting::new("Write performance reports", "At start and through the day.")
        .tip("Kept in the reports folder. The timing log goes on either way.")
        .reset_when(pc.write_reports != at_first, || {
            changer.reset_to("reset-write-reports", PcChange::WriteReports(at_first))
        });
    setting(
        row,
        changer.switch("write-reports", pc.write_reports, PcChange::WriteReports),
        cx,
    )
}
