//! The user's FACEIT matches that are not in the library yet, on Matches,
//! and the API key they are found with, in Settings.

use std::collections::HashSet;
use std::path::PathBuf;

use csmango_driver_os::utc_offset_at;
use csmango_engine::{
    FaceitChange, FaceitLookEvery, FaceitMatch, FaceitMatchId, FaceitResult, ListDays, MatchEnd,
    SettingsChange, UnixMillis, WatchChange, short_day,
};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};

use super::library::end_chip;
use crate::log_file::now;
use crate::setting_inputs::{Setting, choice, paste_button, pick_menu, segmented, setting};
use crate::space;
use crate::store_thread::{FaceitShown, StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::UserState;

/// Enough to see what is new at a glance; the rest are listed as a count.
const MATCHES_SHOWN: usize = 5;
const MILLIS_A_MINUTE: u64 = 60_000;
const MINUTES_AN_HOUR: u64 = 60;
const KEY_PAGE: &str = "https://developers.faceit.com";

pub(crate) struct FaceitPanel {
    store: StoreHandle,
    user: Entity<UserState>,
    shown: FaceitShown,
    /// Matches whose room was opened from here this run.
    opened: HashSet<FaceitMatchId>,
}

impl FaceitPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            user,
            shown: FaceitShown::default(),
            opened: HashSet::new(),
        }
    }

    pub(crate) fn show(&mut self, shown: FaceitShown, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            cx.notify();
        }
    }

    /// Opens the match room, where Watch Demo saves the file, and watches
    /// the folder it is saved in.
    fn get_demo(&mut self, faceit: &FaceitMatch, cx: &mut Context<Self>) {
        cx.open_url(&faceit.room_url());
        self.opened.insert(faceit.match_id.clone());
        if let Some(downloads) = self.unwatched_downloads(cx) {
            let store = &self.store;
            self.user.update(cx, |user, cx| {
                let watch = SettingsChange::Watch(WatchChange::Add(downloads));
                user.change_settings(watch, store, cx);
            });
        }
        cx.notify();
    }

    fn unwatched_downloads(&self, cx: &App) -> Option<PathBuf> {
        let downloads = self.shown.downloads.clone()?;
        let watched = &self.user.read(cx).settings().watch.folders;
        (!watched.contains(&downloads)).then_some(downloads)
    }

    fn head(&self, cx: &Context<Self>) -> Div {
        let new = self.shown.new.len();
        let check = if self.shown.looking {
            style::row()
                .gap(space::S8)
                .items_center()
                .child(style::spinner())
                .child(style::note("Checking…", cx))
                .into_any_element()
        } else {
            style::small_button_with_icon(
                style::ButtonKind::Ghost,
                "faceit-check-now",
                Ic::RotateCw,
                "Check now",
            )
            .on_click(cx.listener(|panel, _, _, _| panel.store.ask(StoreRequest::CheckFaceit)))
            .into_any_element()
        };
        let checked = self
            .shown
            .looked_at
            .filter(|_| !self.shown.looking)
            .map(|at| style::note(checked_words(at), cx).text_size(style::CAPTION));
        style::row()
            .w_full()
            .gap(space::S12)
            .items_center()
            .child(style::subtitle("New on FACEIT", cx))
            .children((new > 0).then(|| style::count(new, cx)))
            .child(div().flex_1())
            .children(checked)
            .child(check)
    }

    fn match_line(&self, place: usize, faceit: &FaceitMatch, cx: &Context<Self>) -> Div {
        let chip = match faceit.result {
            FaceitResult::Won => Some(end_chip(MatchEnd::Won, cx)),
            FaceitResult::Lost => Some(end_chip(MatchEnd::Lost, cx)),
            FaceitResult::NotKnown => None,
        };
        let opponents = match faceit.opponents.as_str() {
            "" => "FACEIT match".to_owned(),
            name => format!("vs {name}"),
        };
        let when = short_day(faceit.finished, utc_offset_at(faceit.finished));
        let about = [faceit.competition.as_str(), when.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let opened = self.opened.contains(&faceit.match_id);
        let (kind, label) = if opened {
            (style::ButtonKind::Ghost, "Open again")
        } else {
            (style::ButtonKind::Quiet, "Get demo")
        };
        let to_open = faceit.clone();
        let get =
            style::small_button_with_icon(kind, ("faceit-get", place), Ic::ExternalLink, label)
                .on_click(cx.listener(move |panel, _, _, cx| panel.get_demo(&to_open, cx)));
        let waiting = opened.then(|| style::pill("Waiting for the file", style::this_color(cx)));
        style::group_row(cx)
            .min_h(gpui_kit::px(48.))
            .gap(space::S12)
            .children(chip)
            .child(
                style::column()
                    .flex_1()
                    .min_w_0()
                    .gap(space::S2)
                    .child(style::fact_name(opponents, cx).truncate())
                    .child(style::note(about, cx).text_size(style::CAPTION)),
            )
            .children(waiting)
            .child(get)
    }

    /// Says how many more matches there are than the list shows.
    fn more(&self, cx: &Context<Self>) -> Option<Div> {
        let left = self.shown.new.len().checked_sub(MATCHES_SHOWN + 1)? + 1;
        let words = format!(
            "{} more.",
            style::plural(left, "older match", "older matches")
        );
        Some(style::group_row(cx).child(style::note(words, cx).text_size(style::CAPTION)))
    }

    fn all_imported(&self, cx: &Context<Self>) -> Div {
        let words = match self.shown.found {
            0 => "No FACEIT matches in the last month.".to_owned(),
            found => format!(
                "All {} from the last month are imported.",
                style::plural(found, "FACEIT match", "FACEIT matches")
            ),
        };
        style::group_row(cx)
            .gap(space::S8)
            .child(style::small_icon(Ic::Check, style::good_color(cx)))
            .child(style::note(words, cx))
    }

    fn body(&self, cx: &Context<Self>) -> Vec<Div> {
        let mut lines = Vec::new();
        if let Some(said) = &self.shown.said {
            lines.push(
                style::group_row(cx)
                    .gap(space::S8)
                    .child(style::small_icon(Ic::TriangleAlert, style::warn_color(cx)))
                    .child(style::note(said.clone(), cx)),
            );
        }
        if self.shown.looked_at.is_none() {
            return lines;
        }
        if self.shown.new.is_empty() {
            lines.push(self.all_imported(cx));
            return lines;
        }
        let shown = self.shown.new.iter().take(MATCHES_SHOWN).enumerate();
        lines.extend(shown.map(|(place, faceit)| self.match_line(place, faceit, cx)));
        lines.extend(self.more(cx));
        lines
    }
}

impl Render for FaceitPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.user.read(cx).settings();
        if settings.faceit.api_key.is_none() {
            return div();
        }
        if settings.my_steam_id.is_none() {
            return style::settings_group(cx).child(style::group_row(cx).child(style::note(
                "Press This is me in Review to find your FACEIT matches.",
                cx,
            )));
        }
        let head = style::group_row(cx).border_t_0().child(self.head(cx));
        style::settings_group(cx)
            .child(head)
            .children(self.body(cx))
    }
}

fn checked_words(at: UnixMillis) -> String {
    let minutes = now().0.saturating_sub(at.0) / MILLIS_A_MINUTE;
    match minutes {
        0 => "Checked just now".to_owned(),
        1..MINUTES_AN_HOUR => format!("Checked {minutes} min ago"),
        _ => format!(
            "Checked {} ago",
            style::plural(
                usize::try_from(minutes / MINUTES_AN_HOUR).unwrap_or(usize::MAX),
                "hour",
                "hours"
            )
        ),
    }
}

/// The API key box in Settings. What is typed is kept when the box is left
/// or Enter is pressed, so FACEIT is not asked with every half-typed key.
pub(crate) struct FaceitKeyPanel {
    store: StoreHandle,
    user: Entity<UserState>,
    key_box: Option<(Entity<InputState>, Subscription)>,
}

impl FaceitKeyPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            user,
            key_box: None,
        }
    }

    fn key_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some((state, _)) = &self.key_box {
            return state.clone();
        }
        let kept = self.kept_key(cx);
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx)
                .placeholder("Paste your FACEIT API key")
                .masked(true);
            state.set_value(kept, window, cx);
            state
        });
        let typed = cx.subscribe_in(&state, window, |panel, state, event: &InputEvent, _, cx| {
            let is_done = matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur);
            if is_done {
                let typed = state.read(cx).value().to_string();
                panel.keep_key(&typed, cx);
            }
        });
        self.key_box = Some((state.clone(), typed));
        state
    }

    fn kept_key(&self, cx: &App) -> SharedString {
        let kept = self.user.read(cx).settings().faceit.api_key.clone();
        kept.unwrap_or_default().into()
    }

    fn keep_key(&mut self, typed: &str, cx: &mut Context<Self>) {
        if typed.trim() == self.kept_key(cx).as_ref() {
            return;
        }
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::FaceitKey(typed.to_owned()), store, cx);
        });
    }
}

impl FaceitKeyPanel {
    /// A key pasted with the button is kept at once; the box shows it
    /// unless it is being typed into.
    fn show_kept_key(
        &self,
        state: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = self.kept_key(cx);
        if !state.focus_handle(cx).is_focused(window) && state.read(cx).value() != kept {
            state.update(cx, |state, cx| state.set_value(kept, window, cx));
        }
    }

    fn key_row(&self, state: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let faceit = &self.user.read(cx).settings().faceit;
        let (has_key, key_unreadable) = (faceit.api_key.is_some(), faceit.key_unreadable());
        let does = if key_unreadable {
            "That isn't a key. It looks like 8-4-4-4-12 letters and digits."
        } else {
            "Shows new FACEIT matches on Matches."
        };
        let panel = cx.entity();
        let paste = paste_button("faceit-paste", move |pasted, cx| {
            panel.update(cx, |panel, cx| panel.keep_key(&pasted, cx));
        });
        let key = Input::new(state)
            .small()
            .mask_toggle()
            .w(gpui_kit::px(340.))
            .flex_none();
        let state_pill = (has_key && !key_unreadable)
            .then(|| style::pill("Listing on Matches", style::good_color(cx)));
        style::setting_row_tip(
            "API key",
            does,
            "Use the client-side key of an app you make on FACEIT's developer site.",
            style::row()
                .gap(space::S12)
                .items_center()
                .children(state_pill)
                .child(key)
                .child(paste),
            cx,
        )
    }
}

impl FaceitKeyPanel {
    fn change(&self, change: FaceitChange, cx: &mut Context<Self>) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Faceit(change), store, cx);
        });
    }

    fn look_every_row(&self, cx: &Context<Self>) -> Div {
        let every = self.user.read(cx).settings().faceit.look_every;
        let choices = [
            FaceitLookEvery::TenMinutes,
            FaceitLookEvery::Hour,
            FaceitLookEvery::WhenAsked,
        ]
        .map(|every| choice(every, faceit_look_name(every)))
        .into();
        let panel = cx.entity();
        let pick = move |every, cx: &mut App| {
            panel.update(cx, |panel, cx| {
                panel.change(FaceitChange::LookEvery(every), cx)
            });
        };
        let row = Setting::new("Check for new matches", "And whenever the key changes.");
        setting(row, pick_menu("faceit-every", choices, every, pick), cx)
    }

    fn list_days_row(&self, cx: &Context<Self>) -> Div {
        let days = self.user.read(cx).settings().faceit.list_days;
        let choices = [ListDays::Week, ListDays::TwoWeeks, ListDays::Month]
            .map(|days| choice(days, format!("{} days", days.days())))
            .into();
        let panel = cx.entity();
        let pick = move |days, cx: &mut App| {
            panel.update(cx, |panel, cx| {
                panel.change(FaceitChange::ListDays(days), cx)
            });
        };
        let row = Setting::new(
            "List matches from the last",
            "Older ones leave New on FACEIT.",
        );
        setting(row, segmented("faceit-days", choices, days, pick, cx), cx)
    }
}

pub(crate) fn faceit_look_name(every: FaceitLookEvery) -> &'static str {
    match every {
        FaceitLookEvery::TenMinutes => "Every 10 minutes",
        FaceitLookEvery::Hour => "Every hour",
        FaceitLookEvery::WhenAsked => "Only when I ask",
    }
}

impl Render for FaceitKeyPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.key_box(window, cx);
        self.show_kept_key(&state, window, cx);
        let get_key = style::small_button_with_icon(
            style::ButtonKind::Ghost,
            "faceit-get-key",
            Ic::ExternalLink,
            "Get a free key",
        )
        .on_click(|_, _, cx| cx.open_url(KEY_PAGE));
        style::settings_group(cx)
            .child(self.key_row(&state, cx))
            .child(style::setting_row_tip(
                "No key yet?",
                "It's free.",
                "Sign in with your FACEIT account, make an app, then open API keys.",
                get_key,
                cx,
            ))
            .child(self.look_every_row(cx))
            .child(self.list_days_row(cx))
    }
}
