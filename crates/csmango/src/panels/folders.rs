use std::path::{Path, PathBuf};

use csmango_engine::{WatchChange, WatchSettings};
use gpui_kit::{
    Context, Div, IntoElement, ParentElement as _, PathPromptOptions, Render, Styled as _, Window,
    px,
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

    /// How many folders are watched for demos, CS2's own included.
    pub(crate) fn watched_count(&self) -> usize {
        self.watch.folders.len() + usize::from(self.watch.game_replays)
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
            Some(folder) => format!("Imports matches you download in CS2. {}", folder.display()),
            None => "Imports matches you download in CS2. CS2 not found yet.".to_owned(),
        };
        let state = (on && self.game_replays.is_some())
            .then(|| style::pill("Watching", style::good_color(cx)));
        let panel = cx.entity();
        let switch = style::switch("game-replays", on).on_click(move |on, _, cx| {
            let on = *on;
            panel.update(cx, |panel, cx| {
                panel.change(WatchChange::GameReplays(on), cx)
            });
        });
        let control = style::row()
            .gap_3()
            .items_center()
            .children(state)
            .child(switch);
        style::setting_row("CS2's replays folder", does, control, cx)
    }

    fn folder_row(&self, place: usize, folder: &Path, cx: &Context<Self>) -> Div {
        let removed = folder.to_path_buf();
        let remove = style::small(style::ghost_button(("remove-folder", place), "Remove"))
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.change(WatchChange::Remove(removed.clone()), cx);
            }));
        style::group_row(cx)
            .min_h(px(44.))
            .gap_2()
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
        let add = style::small(style::quiet_button("add-watched-folder", "Add folder"))
            .icon(Ic::FolderPlus)
            .on_click(cx.listener(|panel, _, _, cx| panel.add_folder(cx)));
        style::settings_group(cx)
            .child(self.game_row(cx))
            .child(style::setting_row(
                "Your own folders",
                "New .dem, .dem.zst, .dem.gz or .dem.bz2 files are imported once.".to_owned(),
                add,
                cx,
            ))
            .children(folders)
    }
}
