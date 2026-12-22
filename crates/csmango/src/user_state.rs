use csmango_engine::{Habits, Judgments, Notes, Settings, SettingsChange};
use gpui_kit::{Context, EventEmitter};

use crate::store_thread::{StoreHandle, StoreRequest};

#[derive(Default, PartialEq)]
pub(crate) struct UserState {
    settings: Settings,
    judgments: Judgments,
    notes: Notes,
    habits: Habits,
}

pub(crate) struct SettingsChanged {
    pub(crate) before: Box<Settings>,
}

pub(crate) struct JudgmentsChanged;

pub(crate) struct NotesChanged;

impl EventEmitter<SettingsChanged> for UserState {}
impl EventEmitter<JudgmentsChanged> for UserState {}
impl EventEmitter<NotesChanged> for UserState {}

impl UserState {
    pub(crate) fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(crate) fn judgments(&self) -> &Judgments {
        &self.judgments
    }

    pub(crate) fn notes(&self) -> &Notes {
        &self.notes
    }

    pub(crate) fn habits(&self) -> &Habits {
        &self.habits
    }

    pub(crate) fn show_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        if settings == self.settings {
            return;
        }
        let before = Box::new(std::mem::replace(&mut self.settings, settings));
        cx.emit(SettingsChanged { before });
        cx.notify();
    }

    // Shown at once so a switch or slider answers the click; the store's
    // answer replaces it.
    pub(crate) fn change_settings(
        &mut self,
        change: SettingsChange,
        store: &StoreHandle,
        cx: &mut Context<Self>,
    ) {
        let mut changed = self.settings.clone();
        changed.change(change.clone());
        self.show_settings(changed, cx);
        store.ask(StoreRequest::ChangeSettings(change));
    }

    pub(crate) fn show_judgments(&mut self, judgments: Judgments, cx: &mut Context<Self>) {
        self.judgments = judgments;
        cx.emit(JudgmentsChanged);
        cx.notify();
    }

    pub(crate) fn show_notes(&mut self, notes: Notes, cx: &mut Context<Self>) {
        self.notes = notes;
        cx.emit(NotesChanged);
        cx.notify();
    }

    pub(crate) fn show_habits(&mut self, habits: Habits, cx: &mut Context<Self>) {
        self.habits = habits;
        cx.notify();
    }
}
