use csmango_engine::{History, LookEvery, PremierChange, PremierSettings, SettingsChange};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, Entity, Focusable as _, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, Subscription, Window, px,
};

use crate::log_file::now;
use crate::setting_inputs::{
    Setting, choice, paste_button, pick_menu, reset_button, segmented, setting,
};
use crate::space;
use crate::store_thread::{PremierShown, StoreHandle, StoreRequest};
use crate::style;
use crate::user_state::UserState;

const API_KEY_PAGE: &str = "https://steamcommunity.com/dev/apikey";
/// Steam's help page that shows the game authentication code and the
/// share code of the player's last match.
const AUTH_CODE_PAGE: &str =
    "https://help.steampowered.com/en/wizard/HelpWithGameIssue/?appid=730&issueid=128";
/// Wide enough for a share code, the longest of the three.
const KEY_BOX_WIDTH: Pixels = px(300.);
/// Wide enough for "Open page", the longer of the two page buttons.
const PAGE_BUTTON_WIDTH: Pixels = px(84.);
const MINUTE_MS: u64 = 60 * 1000;
const HOUR_MS: u64 = 60 * MINUTE_MS;

pub(crate) struct PremierPanel {
    store: StoreHandle,
    user: Entity<UserState>,
    shown: PremierShown,
    /// Made at the first draw, which has the window a text box needs.
    boxes: Option<KeyBoxes>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyBox {
    WebApiKey,
    AuthCode,
    FirstCode,
}

const KEY_BOXES: [KeyBox; 3] = [KeyBox::WebApiKey, KeyBox::AuthCode, KeyBox::FirstCode];

struct KeyBoxes {
    states: [Entity<InputState>; 3],
    _typed: Vec<Subscription>,
}

impl KeyBox {
    fn kept(self, settings: &PremierSettings) -> &str {
        match self {
            Self::WebApiKey => &settings.web_api_key,
            Self::AuthCode => &settings.auth_code,
            Self::FirstCode => &settings.first_code,
        }
    }

    fn change(self, typed: String) -> PremierChange {
        match self {
            Self::WebApiKey => PremierChange::WebApiKey(typed),
            Self::AuthCode => PremierChange::AuthCode(typed),
            Self::FirstCode => PremierChange::FirstCode(typed),
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::WebApiKey => "32 letters and digits",
            Self::AuthCode => "AAAA-AAAAA-AAAA",
            Self::FirstCode => "CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx",
        }
    }

    fn name_and_tip(self) -> (&'static str, &'static str) {
        match self {
            Self::WebApiKey => ("Steam Web API key", "Any domain name works."),
            Self::AuthCode => (
                "Game authentication code",
                "Lets CsMango read your match history.",
            ),
            Self::FirstCode => (
                "A share code",
                "Any match of yours from the last month. Steam's help page shows your last one.",
            ),
        }
    }

    /// The line under the name: what to paste, or what is wrong with what
    /// was pasted.
    fn says(self, settings: &PremierSettings) -> &'static str {
        let (unreadable, wrong, right) = match self {
            Self::WebApiKey => (
                settings.web_api_key_unreadable(),
                "That isn't a key. It's 32 letters and digits.",
                // The Get one button beside it says where it comes from.
                "",
            ),
            Self::AuthCode => (
                settings.auth_code_unreadable(),
                "That isn't a code. It looks like AAAA-AAAAA-AAAA.",
                "From Steam's help page.",
            ),
            Self::FirstCode => (
                settings.first_code_unreadable(),
                "That isn't a share code. It starts with CSGO-.",
                "Any recent match of yours.",
            ),
        };
        if unreadable { wrong } else { right }
    }

    /// The button beside the box that opens the page to get it.
    fn page(self) -> Option<(&'static str, &'static str, &'static str)> {
        match self {
            Self::WebApiKey => Some(("premier-key-page", "Get one", API_KEY_PAGE)),
            Self::AuthCode => Some(("premier-auth-page", "Open page", AUTH_CODE_PAGE)),
            Self::FirstCode => None,
        }
    }

    /// The key and the code are as good as a password to the match
    /// history: shown as dots.
    fn is_secret(self) -> bool {
        match self {
            Self::WebApiKey | Self::AuthCode => true,
            Self::FirstCode => false,
        }
    }
}

impl PremierPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            user,
            shown: PremierShown::default(),
            boxes: None,
        }
    }

    pub(crate) fn show_premier(&mut self, shown: PremierShown, cx: &mut Context<Self>) {
        self.shown = shown;
        cx.notify();
    }

    pub(crate) fn is_on(&self, cx: &gpui_kit::App) -> bool {
        self.user.read(cx).settings().premier.on
    }

    fn change(&mut self, change: PremierChange, cx: &mut Context<Self>) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Premier(change), store, cx);
        });
    }

    fn key_box(
        &self,
        which: KeyBox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let kept = which
            .kept(&self.user.read(cx).settings().premier)
            .to_owned();
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx)
                .placeholder(which.placeholder())
                .masked(which.is_secret());
            state.set_value(kept, window, cx);
            state
        });
        let typed = cx.subscribe_in(
            &state,
            window,
            move |panel, state, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    let typed = state.read(cx).value().to_string();
                    let kept = which.kept(&panel.user.read(cx).settings().premier);
                    if typed.trim() != kept {
                        panel.change(which.change(typed), cx);
                    }
                }
            },
        );
        (state, typed)
    }

    fn key_boxes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Entity<InputState>; 3] {
        if self.boxes.is_none() {
            let made = KEY_BOXES.map(|which| self.key_box(which, window, cx));
            let [(api, typed_api), (auth, typed_auth), (code, typed_code)] = made;
            self.boxes = Some(KeyBoxes {
                states: [api, auth, code],
                _typed: vec![typed_api, typed_auth, typed_code],
            });
        }
        let states = self.boxes.as_ref().expect("made just above").states.clone();
        for (state, which) in states.iter().zip(KEY_BOXES) {
            self.show_kept(state, which, window, cx);
        }
        states
    }

    /// A box nobody is typing into says what is kept, as the settings
    /// write it: a share code with its dashes put back.
    fn show_kept(
        &self,
        state: &Entity<InputState>,
        which: KeyBox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = which
            .kept(&self.user.read(cx).settings().premier)
            .to_owned();
        let typing = state.focus_handle(cx).is_focused(window);
        if !typing && state.read(cx).value() != kept.as_str() {
            state.update(cx, |state, cx| state.set_value(kept, window, cx));
        }
    }
}

impl PremierPanel {
    fn on_row(&self, cx: &Context<Self>) -> Div {
        let on = self.is_on(cx);
        let panel = cx.entity();
        let switch = Switch::new("premier-on")
            .checked(on)
            .on_click(move |on, _, cx| {
                let on = *on;
                panel.update(cx, |panel, cx| panel.change(PremierChange::On(on), cx));
            });
        let pill = self
            .shown
            .waiting
            .filter(|_| on && self.shown.set_up)
            .map(|waiting| style::pill(waiting, style::this_color(cx)));
        let control = style::row()
            .gap(space::S12)
            .items_center()
            .children(pill)
            .child(switch);
        style::setting_row_tip(
            "Download my matches",
            "Premier and Competitive demos, by themselves.",
            "Downloads your demos from Valve and imports them. While it checks, Steam friends \
             see you in CS2 for a few seconds.",
            control,
            cx,
        )
    }

    fn helper_row(&self, cx: &Context<Self>) -> Div {
        style::setting_row_tip(
            "Steam helper",
            "Gets your match list from Steam.",
            "Asks the Steam app on this PC, so CsMango never sees your password. It's \
             boiler-writter, the helper CS Demo Manager uses.",
            self.helper_control(cx),
            cx,
        )
    }

    fn helper_control(&self, cx: &Context<Self>) -> AnyElement {
        if self.shown.setting_up {
            return style::pill("Downloading", style::warn_color(cx)).into_any_element();
        }
        if self.shown.set_up {
            return style::pill("Ready", style::good_color(cx)).into_any_element();
        }
        style::small(style::main_button("premier-set-up", "Set up"))
            .on_click(cx.listener(|panel, _, _, _| panel.store.ask(StoreRequest::SetUpPremier)))
            .into_any_element()
    }

    fn look_every_row(&self, cx: &Context<Self>) -> Div {
        let every = self.user.read(cx).settings().premier.look_every;
        let choices = [
            LookEvery::Hour,
            LookEvery::ThreeHours,
            LookEvery::SixHours,
            LookEvery::WhenGameCloses,
        ]
        .map(|every| choice(every, look_every_name(every)))
        .into();
        let panel = cx.entity();
        let pick = move |every, cx: &mut gpui_kit::App| {
            panel.update(cx, |panel, cx| {
                panel.change(PremierChange::LookEvery(every), cx)
            });
        };
        let at_first = LookEvery::default();
        let panel = cx.entity();
        let row = Setting::new(
            "Look for new matches",
            "Also a few minutes after CS2 closes.",
        )
        .reset_when(every != at_first, || {
            reset_button("reset-premier-every").on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| {
                    panel.change(PremierChange::LookEvery(at_first), cx)
                });
            })
        });
        setting(row, pick_menu("premier-every", choices, every, pick), cx)
    }

    fn at_start_row(&self, cx: &Context<Self>) -> Div {
        let on = !self.user.read(cx).settings().premier.no_look_at_start;
        let panel = cx.entity();
        let switch = Switch::new("premier-at-start")
            .checked(on)
            .on_click(move |on, _, cx| {
                let on = *on;
                panel.update(cx, |panel, cx| {
                    panel.change(PremierChange::LookAtStart(on), cx)
                });
            });
        let row = Setting::new("Look when CsMango opens", "A minute after it starts.");
        setting(row, switch, cx)
    }

    fn history_row(&self, cx: &Context<Self>) -> Div {
        let history = self.user.read(cx).settings().premier.history;
        let choices = vec![
            choice(History::LastEight, "Last 8"),
            choice(History::Everything, "Everything"),
        ];
        let panel = cx.entity();
        let pick = move |history, cx: &mut gpui_kit::App| {
            panel.update(cx, |panel, cx| {
                panel.change(PremierChange::History(history), cx)
            });
        };
        let does = match history {
            History::LastEight => "Steam's own list. No keys needed.",
            History::Everything => "Needs the three keys below.",
        };
        let row = Setting::new("How far back", does).tip(
            "Steam lists only your last 8 matches. Past them, CsMango follows your share codes.",
        );
        setting(
            row,
            segmented("premier-history", choices, history, pick, cx),
            cx,
        )
    }

    fn last_look_row(&self, cx: &Context<Self>) -> Div {
        let said = match &self.shown.last {
            Some(last) => format!(
                "{} {}",
                looked_ago(now().0, last.at_ms),
                last.said.join(" ")
            ),
            None => "Not looked yet.".to_owned(),
        };
        let control: AnyElement = if self.shown.looking {
            style::row()
                .gap(space::ITEM_GAP)
                .items_center()
                .child(style::spinner())
                .child(style::note("Looking", cx))
                .into_any_element()
        } else {
            style::small(style::quiet_button("premier-look-now", "Look now"))
                .on_click(
                    cx.listener(|panel, _, _, _| panel.store.ask(StoreRequest::LookForPremierNow)),
                )
                .into_any_element()
        };
        style::setting_row("Last look", said, control, cx)
    }

    fn key_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let states = self.key_boxes(window, cx);
        let panel = cx.entity();
        let premier = self.user.read(cx).settings().premier.clone();
        let rows = states.into_iter().zip(KEY_BOXES).map(|(state, which)| {
            let control = KeyRow {
                state,
                which,
                panel: panel.clone(),
            }
            .control(which.page());
            let (name, tip) = which.name_and_tip();
            style::setting_row_tip(name, which.says(&premier), tip, control, cx)
        });
        rows.collect()
    }
}

/// A key's box, with Paste beside it.
struct KeyRow {
    state: Entity<InputState>,
    which: KeyBox,
    panel: Entity<PremierPanel>,
}

impl KeyRow {
    /// The box and Paste, then the button that opens the page to get the
    /// key, in a slot of its own width so the boxes line up.
    fn control(self, page: Option<(&'static str, &'static str, &'static str)>) -> Div {
        let input = Input::new(&self.state)
            .h(space::CONTROL)
            .w(KEY_BOX_WIDTH)
            .flex_none();
        let input = if self.which.is_secret() {
            input.mask_toggle()
        } else {
            input
        };
        let (panel, which) = (self.panel, self.which);
        let paste = paste_button(("premier-paste", which as usize), move |pasted, cx| {
            panel.update(cx, |panel, cx| panel.change(which.change(pasted), cx));
        });
        let open = page.map(|(id, label, url)| {
            style::small(style::ghost_button(id, label)).on_click(move |_, _, cx| cx.open_url(url))
        });
        let page_slot = style::row()
            .w(PAGE_BUTTON_WIDTH)
            .justify_end()
            .children(open);
        style::row()
            .gap(space::ITEM_GAP)
            .items_center()
            .child(input)
            .child(paste)
            .child(page_slot)
    }
}

impl Render for PremierPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_group = style::settings_group(cx).child(self.on_row(cx));
        // Everything under the main switch is about downloading, so it
        // folds away while downloading is off.
        if !self.is_on(cx) {
            return style::column().w_full().child(on_group);
        }
        let on_group = on_group
            .child(self.helper_row(cx))
            .child(self.last_look_row(cx))
            .child(self.look_every_row(cx))
            .child(self.at_start_row(cx))
            .child(self.history_row(cx));
        // Only the last 8 need no keys, so their boxes fold away.
        if self.user.read(cx).settings().premier.history == History::LastEight {
            return style::column().w_full().child(on_group);
        }
        let key_rows = self.key_rows(window, cx);
        let history = style::column()
            .gap(space::LINE_GAP)
            .pt(space::S16)
            .pb(space::S4)
            .child(style::group_label_tip(
                "Matches before your last 8",
                "Steam lists only your last 8 matches. With these three, CsMango follows your \
                 share codes back from the one you paste. They stay on this PC.",
                cx,
            ));
        style::column()
            .w_full()
            .child(on_group)
            .child(history)
            .child(style::settings_group(cx).children(key_rows))
    }
}

fn looked_ago(now_ms: u64, at_ms: u64) -> String {
    let since = now_ms.saturating_sub(at_ms);
    match (since / HOUR_MS, since / MINUTE_MS) {
        (0, 0) => "Just now.".to_owned(),
        (0, 1) => "A minute ago.".to_owned(),
        (0, minutes) => format!("{minutes} minutes ago."),
        (1, _) => "An hour ago.".to_owned(),
        (hours, _) => format!("{hours} hours ago."),
    }
}

pub(crate) fn look_every_name(every: LookEvery) -> &'static str {
    match every {
        LookEvery::Hour => "Every hour",
        LookEvery::ThreeHours => "Every 3 hours",
        LookEvery::SixHours => "Every 6 hours",
        LookEvery::WhenGameCloses => "Only after CS2 closes",
    }
}
