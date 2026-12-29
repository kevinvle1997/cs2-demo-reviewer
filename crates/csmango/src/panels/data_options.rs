//! The user's own files: how many daily backups are kept, and where.

use csmango_driver_os::{backups_folder, open_machine_driver, show_file};
use csmango_engine::{BACKUP_DAYS, BackupDays, SettingsChange};
use gpui_kit::{App, Div, Entity, ParentElement as _};

use crate::setting_inputs::{Setting, choice, reset_button, segmented, setting};
use crate::store_thread::StoreHandle;
use crate::style;
use crate::user_state::UserState;

pub(crate) fn data_options(user: &Entity<UserState>, store: &StoreHandle, cx: &App) -> Div {
    style::settings_group(cx)
        .child(backup_days_row(user, store, cx))
        .child(backups_row(cx))
}

fn backup_days_row(user: &Entity<UserState>, store: &StoreHandle, cx: &App) -> Div {
    let days = user.read(cx).settings().backup_days;
    let keep = {
        let (user, store) = (user.clone(), store.clone());
        move |days: BackupDays, cx: &mut App| {
            user.update(cx, |user, cx| {
                user.change_settings(SettingsChange::BackupDays(days), &store, cx);
            });
        }
    };
    let choices = BACKUP_DAYS
        .map(|days| choice(days, format!("{} days", days.days())))
        .into();
    let at_first = BackupDays::default();
    let row = Setting::new(
        "Keep daily backups for",
        "Verdicts, notes, Focus and settings.",
    )
    .tip("One copy a day, made as CsMango starts. The oldest goes once there are more.")
    .reset_when(days != at_first, || {
        let keep = keep.clone();
        reset_button("reset-backup-days").on_click(move |_, _, cx| keep(at_first, cx))
    });
    setting(row, segmented("backup-days", choices, days, keep, cx), cx)
}

fn backups_row(cx: &App) -> Div {
    let open = style::quiet_button("open-backups", "Open folder").on_click(|_, _, _| {
        // With no data folder there are no backups to show.
        let Ok(folder) = open_machine_driver().and_then(|driver| driver.data_folder()) else {
            return;
        };
        let backups = backups_folder(&folder);
        // Opening a folder that is not there yet would show an error.
        let _made = std::fs::create_dir_all(&backups);
        let _shown = show_file(&backups);
    });
    setting(
        Setting::new("Backups", "A folder a day, named by its date."),
        open,
        cx,
    )
}
