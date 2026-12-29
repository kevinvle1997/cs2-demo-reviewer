//! How the review queue is laid out, under the flag rules in Settings.

use csmango_engine::{
    Distances, ReviewChange, ReviewOrder, ReviewSettings, SessionSize, SettingsChange,
    WEEKLY_GOALS, WeeklyGoal,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::{App, Div, Entity, ParentElement as _, Styled as _};

use crate::setting_inputs::{self, Setting, choice, pick_menu, reset_button, segmented, setting};
use crate::space;
use crate::store_thread::StoreHandle;
use crate::style;
use crate::user_state::UserState;

/// What changes a review setting, from any row's control.
#[derive(Clone)]
struct Changer {
    user: Entity<UserState>,
    store: StoreHandle,
}

impl Changer {
    fn change(&self, change: ReviewChange, cx: &mut App) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Review(change), store, cx);
        });
    }

    /// A reset that puts one review setting back to its default.
    fn reset_to(&self, id: &'static str, change: ReviewChange) -> Button {
        let changer = self.clone();
        reset_button(id).on_click(move |_, _, cx| changer.change(change.clone(), cx))
    }
}

pub(crate) fn review_options(user: &Entity<UserState>, store: &StoreHandle, cx: &App) -> Div {
    let review = user.read(cx).settings().review.clone();
    let changer = Changer {
        user: user.clone(),
        store: store.clone(),
    };
    style::column()
        .w_full()
        .gap(space::LABEL_GAP)
        .child(setting_inputs::group_head("Review", cx))
        .child(
            style::settings_group(cx)
                .child(order_row(&review, &changer, cx))
                .child(session_row(&review, &changer, cx))
                .child(set_aside_row(&review, &changer, cx))
                .child(distances_row(&review, &changer, cx))
                .child(goal_row(&review, &changer, cx)),
        )
}

fn goal_row(review: &ReviewSettings, changer: &Changer, cx: &App) -> Div {
    let choices = WEEKLY_GOALS
        .map(|goal| match goal.matches() {
            Some(matches) => choice(goal, matches.to_string()),
            None => choice(goal, "Off"),
        })
        .into();
    let pick = {
        let changer = changer.clone();
        move |goal, cx: &mut App| changer.change(ReviewChange::WeeklyGoal(goal), cx)
    };
    let at_first = WeeklyGoal::default();
    let row = Setting::new("Weekly goal", "Matches to review each week.")
        .tip("Home counts the matches played since Monday whose flags you've all looked at.")
        .reset_when(review.weekly_goal != at_first, || {
            changer.reset_to("reset-weekly-goal", ReviewChange::WeeklyGoal(at_first))
        });
    setting(
        row,
        segmented("weekly-goal", choices, review.weekly_goal, pick, cx),
        cx,
    )
}

fn order_row(review: &ReviewSettings, changer: &Changer, cx: &App) -> Div {
    let choices = vec![
        choice(ReviewOrder::CostliestFirst, "Costliest first"),
        choice(ReviewOrder::MatchOrder, "Match order"),
        choice(ReviewOrder::ByRule, "By rule"),
    ];
    let pick = {
        let changer = changer.clone();
        move |order, cx: &mut App| changer.change(ReviewChange::Order(order), cx)
    };
    let at_first = ReviewOrder::default();
    let row = Setting::new("Review order", "Which flags come first.")
        .tip("Costliest first puts lost rounds and the rules you count for more on top.")
        .reset_when(review.order != at_first, || {
            changer.reset_to("reset-review-order", ReviewChange::Order(at_first))
        });
    setting(
        row,
        pick_menu("review-order", choices, review.order, pick),
        cx,
    )
}

fn session_row(review: &ReviewSettings, changer: &Changer, cx: &App) -> Div {
    let choices = vec![
        choice(SessionSize::Five, "5"),
        choice(SessionSize::Ten, "10"),
        choice(SessionSize::All, "All"),
    ];
    let pick = {
        let changer = changer.clone();
        move |session, cx: &mut App| changer.change(ReviewChange::Session(session), cx)
    };
    let at_first = SessionSize::default();
    let row = Setting::new(
        "Flags per session",
        "How many a review list shows at first.",
    )
    .reset_when(review.session != at_first, || {
        changer.reset_to("reset-review-session", ReviewChange::Session(at_first))
    });
    setting(
        row,
        segmented("review-session", choices, review.session, pick, cx),
        cx,
    )
}

fn set_aside_row(review: &ReviewSettings, changer: &Changer, cx: &App) -> Div {
    let hidden = !review.show_set_aside;
    let switch = {
        let changer = changer.clone();
        Switch::new("hide-set-aside")
            .checked(hidden)
            .on_click(move |hide, _, cx| changer.change(ReviewChange::ShowSetAside(!*hide), cx))
    };
    let at_first = ReviewSettings::default().show_set_aside;
    let row = Setting::new(
        "Hide flags marked Not on me",
        "They leave the list once marked.",
    )
    .reset_when(review.show_set_aside != at_first, || {
        changer.reset_to("reset-set-aside", ReviewChange::ShowSetAside(at_first))
    });
    setting(row, switch, cx)
}

fn distances_row(review: &ReviewSettings, changer: &Changer, cx: &App) -> Div {
    let choices = vec![
        choice(Distances::GameUnits, "Game units"),
        choice(Distances::Metres, "Metres"),
    ];
    let pick = {
        let changer = changer.clone();
        move |distances, cx: &mut App| changer.change(ReviewChange::Distances(distances), cx)
    };
    let row = Setting::new("Distances in", "For the flag rule limits.")
        .tip("A game unit is an inch: a player standing is 72 units, about 1.8 m.");
    setting(
        row,
        segmented("review-distances", choices, review.distances, pick, cx),
        cx,
    )
}
