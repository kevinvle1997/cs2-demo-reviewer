use std::path::{Path, PathBuf};

use csmango_engine::{WatchChange, WatchSettings};
use gpui_kit::{
    Context, Div, IntoElement, ParentElement as _, PathPromptOptions, Render, Styled as _, Window,
};

use crate::store_thread::{Ask, StoreHandle};
use crate::style::{self, Ic};

/// The Library card of Settings: which folders are watched for new demos.
pub(crate) struct FoldersPanel {
    store: StoreHandle,
    watch: WatchSettings,
    /// CS2's replays folder, once the app has looked for CS2.
    game_replays: Option<PathBuf>,
}

impl FoldersPanel {
    pub(crate) fn new(store: StoreHandle) -> Self {
        Self {
            store,
            watch: WatchSettings::default(),
            game_replays: None,
        }
    }

    pub(crate) fn show_settings(&mut self, watch: WatchSettings, cx: &mut Context<Self>) {
        self.watch = watch;
        cx.notify();
    }

    pub(crate) fn show_game_replays(&mut self, found: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.game_replays != found {
            self.game_replays = found;
            cx.notify();
        }
    }

    /// Shown at once, kept by the store thread.
    fn change(&mut self, change: WatchChange, cx: &mut Context<Self>) {
        self.watch = csmango_engine::watch_changed(self.watch.clone(), change.clone());
        self.store.ask(Ask::Watch(change));
        cx.notify();
    }

    /// Asks the system for a folder and watches the one picked.
    fn add_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Watch".into()),
        });
        cx.spawn(async move |panel, cx| {
            // Nothing picked, or no dialog on this system, leaves the list as it was.
            let Ok(Ok(Some(folders))) = picked.await else {
                return;
            };
            let _gone = panel.update(cx, |panel, cx| {
                for folder in folders {
                    panel.change(WatchChange::Add(folder), cx);
                }
            });
        })
        .detach();
    }

    fn game_row(&self, cx: &Context<Self>) -> Div {
        let on = self.watch.game_replays;
        let does = match &self.game_replays {
            Some(folder) => format!(
                "Matches CS2 downloads, from Your Matches in the game, are imported by themselves. {}",
                folder.display()
            ),
            None => "Matches CS2 downloads are imported by themselves. CS2 is not found on this PC yet, so nothing is watched for it.".to_owned(),
        };
        let choice = |id: &'static str, label: &'static str, chosen: bool| {
            if chosen {
                style::small(style::quiet_button(id, label))
            } else {
                style::small(style::ghost_button(id, label))
            }
        };
        let switch = style::row()
            .gap_1()
            .child(choice("game-replays-on", "On", on).on_click(
                cx.listener(|panel, _, _, cx| panel.change(WatchChange::GameReplays(true), cx)),
            ))
            .child(choice("game-replays-off", "Off", !on).on_click(
                cx.listener(|panel, _, _, cx| panel.change(WatchChange::GameReplays(false), cx)),
            ));
        setting("CS2's replays folder", does, switch, cx)
    }

    fn folder_row(&self, place: usize, folder: &Path, cx: &Context<Self>) -> Div {
        let removed = folder.to_path_buf();
        let remove = style::small(style::ghost_button(("remove-folder", place), "Remove"))
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.change(WatchChange::Remove(removed.clone()), cx);
            }));
        style::row()
            .w_full()
            .gap_2()
            .items_center()
            .child(style::icon(Ic::Folder, style::quiet_color(cx)))
            .child(
                style::mono(folder.display().to_string(), cx)
                    .flex_1()
                    .min_w_0()
                    .text_xs(),
            )
            .child(remove)
    }
}

impl Render for FoldersPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let folders = self
            .watch
            .folders
            .iter()
            .enumerate()
            .map(|(place, folder)| self.folder_row(place, folder, cx));
        let add = style::small(style::quiet_button("add-watched-folder", "Add a folder"))
            .icon(Ic::FolderPlus)
            .on_click(cx.listener(|panel, _, _, cx| panel.add_folder(cx)));
        style::plain_body(cx)
            .gap_4()
            .child(self.game_row(cx))
            .child(setting(
                "Your own folders",
                "A demo that lands in one, as .dem or packed as .dem.zst, .dem.gz or .dem.bz2, is imported once it has finished copying. A file is taken once, even after its match is removed.".to_owned(),
                add,
                cx,
            ))
            .children(folders)
    }
}

/// A setting's name and what it does on the left, its control on the right.
fn setting(name: &'static str, does: String, control: impl IntoElement, cx: &gpui_kit::App) -> Div {
    style::row()
        .w_full()
        .gap_4()
        .items_center()
        .justify_between()
        .child(
            style::column()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(style::fact_name(name, cx))
                .child(style::note(does, cx)),
        )
        .child(control)
}
