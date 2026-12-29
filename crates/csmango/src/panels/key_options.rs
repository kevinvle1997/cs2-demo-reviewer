//! Settings > Keys: every shortcut, moved to another key by pressing it.

use csmango_engine::SettingsChange;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    App, Context, Div, Entity, IntoElement, Keystroke, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
};

use crate::keys::{
    SHEET_SCOPES, SHORTCUTS, Shortcut, clash, key_label, keys_now, scope_name, shortcut_name,
    spelled,
};
use crate::setting_inputs::{self, Setting, reset_button, setting};
use crate::space;
use crate::store_thread::StoreHandle;
use crate::style;
use crate::user_state::UserState;

pub(crate) struct KeyOptions {
    user: Entity<UserState>,
    store: StoreHandle,
    /// The shortcut waiting for its new key, by its place in the table.
    waiting: Option<usize>,
    /// Why the last key pressed for a shortcut was not taken.
    refused: Option<(usize, SharedString)>,
    /// Kept from the first wait on: every key goes past it first, and it
    /// takes one only while a shortcut waits.
    listening: Option<Subscription>,
}

impl KeyOptions {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle) -> Self {
        Self {
            user,
            store,
            waiting: None,
            refused: None,
            listening: None,
        }
    }

    fn wait_for_key(&mut self, place: usize, cx: &mut Context<Self>) {
        self.waiting = Some(place);
        self.refused = None;
        if self.listening.is_none() {
            let options = cx.entity().downgrade();
            self.listening = Some(cx.intercept_keystrokes(move |event, _, cx| {
                let keystroke = event.keystroke.clone();
                let took = options
                    .update(cx, |options, cx| options.pressed(&keystroke, cx))
                    .unwrap_or(false);
                if took {
                    cx.stop_propagation();
                }
            }));
        }
        cx.notify();
    }

    /// Takes a key for the waiting shortcut. Esc stops waiting; a key
    /// another shortcut has where this one works is refused.
    fn pressed(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(place) = self.waiting else {
            return false;
        };
        // Shift held on its own is half a key, not one.
        if keystroke.is_modifier_key() {
            return true;
        }
        self.waiting = None;
        let shortcut = &SHORTCUTS[place];
        let keys = spelled(keystroke);
        if keys == "escape" {
            cx.notify();
            return true;
        }
        match clash(shortcut, &keys) {
            Some(other) => {
                let said = format!("{} is {} already.", key_label(&keys), other.does);
                self.refused = Some((place, said.into()));
            }
            None => {
                let own = shortcut.keys.first().is_some_and(|own| *own == keys);
                self.move_key(shortcut, (!own).then_some(keys), cx);
            }
        }
        cx.notify();
        true
    }

    fn move_key(&self, shortcut: &Shortcut, keys: Option<String>, cx: &mut App) {
        let change = SettingsChange::Key {
            shortcut: shortcut_name(shortcut),
            keys,
        };
        let store = &self.store;
        self.user
            .update(cx, |user, cx| user.change_settings(change, store, cx));
    }

    fn row(&self, place: usize, cx: &Context<Self>) -> Div {
        let shortcut = &SHORTCUTS[place];
        let waiting = self.waiting == Some(place);
        let label = if waiting {
            "Press a key".to_owned()
        } else {
            let keys: Vec<String> = keys_now(shortcut).iter().map(|k| key_label(k)).collect();
            keys.join(" or ")
        };
        let options = cx.entity();
        let key_box = style::quiet_button(("key", place), label);
        let key_box = if waiting { key_box.primary() } else { key_box };
        let key_box = key_box.on_click(move |_, _, cx| {
            options.update(cx, |options, cx| options.wait_for_key(place, cx));
        });
        let does = match &self.refused {
            Some((refused, said)) if *refused == place => said.clone(),
            Some(_) | None if waiting => "Esc keeps the key it has.".into(),
            Some(_) | None => SharedString::default(),
        };
        let moved = self
            .user
            .read(cx)
            .settings()
            .keys
            .contains_key(&shortcut_name(shortcut));
        let options = cx.entity();
        let row = Setting::new(shortcut.does, does).reset_when(moved, || {
            reset_button(("reset-key", place)).on_click(move |_, _, cx| {
                options.update(cx, |options, cx| {
                    options.move_key(&SHORTCUTS[place], None, cx);
                    cx.notify();
                });
            })
        });
        setting(row, key_box, cx)
    }
}

impl Render for KeyOptions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = SHEET_SCOPES.iter().map(|scope| {
            let rows = (0..SHORTCUTS.len())
                .filter(|place| SHORTCUTS[*place].scope == *scope)
                .map(|place| self.row(place, cx));
            style::column()
                .w_full()
                .gap(space::LABEL_GAP)
                .child(setting_inputs::group_head(scope_name(*scope), cx))
                .child(style::settings_group(cx).children(rows))
        });
        style::column()
            .w_full()
            .gap(space::SECTION_GAP)
            .children(groups)
    }
}
