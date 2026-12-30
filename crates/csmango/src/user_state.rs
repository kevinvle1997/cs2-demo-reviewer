use csmango_engine::{Habits, Judgments, Notes, Settings, SettingsChange};
use csmango_feature_review::{JudgeRequest, judge};
use gpui_kit::{Context, EventEmitter};

use crate::store_thread::{StoreHandle, StoreRequest};

#[derive(Default, PartialEq)]
pub(crate) struct UserState {
    settings: Settings,
    judgments: Judgments,
    notes: Notes,
    habits: Habits,
    /// The settings file does not read: the defaults are shown, and a
    /// change is not shown before the store keeps it, since it won't.
    settings_not_read: bool,
}

pub(crate) struct SettingsChanged {
    pub(crate) before: Box<Settings>,
}

/// A change made in the app that can be taken back: what it was, and the
/// change that puts back what it touched.
pub(crate) struct SettingsUndoable {
    pub(crate) change: SettingsChange,
    pub(crate) undo: SettingsChange,
}

pub(crate) struct JudgmentsChanged;

pub(crate) struct NotesChanged;

impl EventEmitter<SettingsChanged> for UserState {}
impl EventEmitter<SettingsUndoable> for UserState {}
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

    pub(crate) fn settings_not_read(&self) -> bool {
        self.settings_not_read
    }

    pub(crate) fn show_settings_not_read(&mut self, cx: &mut Context<Self>) {
        self.show_settings(Settings::default(), cx);
        self.settings_not_read = true;
    }

    pub(crate) fn show_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.settings_not_read = false;
        cx.notify();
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
        if !self.settings_not_read {
            let undo = self
                .settings
                .group_touched_by(&change)
                .map(|group| SettingsChange::Restore(Box::new(group)));
            let mut changed = self.settings.clone();
            changed.change(change.clone());
            self.show_settings(changed, cx);
            if let Some(undo) = undo {
                cx.emit(SettingsUndoable {
                    change: change.clone(),
                    undo,
                });
            }
        }
        store.ask(StoreRequest::ChangeSettings(change));
    }

    pub(crate) fn show_judgments(&mut self, judgments: Judgments, cx: &mut Context<Self>) {
        self.judgments = judgments;
        cx.emit(JudgmentsChanged);
        cx.notify();
    }

    /// The verdict the store kept, given here as the store gave it.
    pub(crate) fn show_judged(&mut self, request: &JudgeRequest, cx: &mut Context<Self>) {
        judge(&mut self.judgments, request);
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
