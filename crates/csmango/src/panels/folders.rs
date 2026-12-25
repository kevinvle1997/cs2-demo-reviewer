use std::path::{Path, PathBuf};

use csmango_engine::{SettingsChange, WatchChange};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, Context, Div, Entity, IntoElement, ParentElement as _, PathPromptOptions, Render,
    Styled as _, Window, px,
};

use crate::store_thread::StoreHandle;
use crate::style::{self, Ic};
use crate::user_state::UserState;

pub(crate) struct FoldersPanel {
    store: StoreHandle,
    user: Entity<UserState>,
    game_replays: Option<PathBuf>,
}

impl FoldersPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            user,
            game_replays: None,
        }
    }

    pub(crate) fn show_game_replays(&mut self, found: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.game_replays != found {
            self.game_replays = found;
            cx.notify();
        }
    }

    pub(crate) fn watched_count(&self, cx: &App) -> usize {
        let watch = &self.user.read(cx).settings().watch;
        watch.folders.len() + usize::from(watch.game_replays)
    }

    fn change(&mut self, change: WatchChange, cx: &mut Context<Self>) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Watch(change), store, cx);
        });
    }

    fn add_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Watch".into()),
        });
        cx.spawn(async move |panel, cx| {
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
        let on = self.user.read(cx).settings().watch.game_replays;
        let does = match &self.game_replays {
            Some(folder) => format!("Imports matches you download in CS2. {}", folder.display()),
            None => "Imports matches you download in CS2. CS2 not found.".to_owned(),
        };
        let state = (on && self.game_replays.is_some())
            .then(|| style::pill("Watching", style::good_color(cx)));
        let panel = cx.entity();
        let switch = Switch::new("game-replays")
            .checked(on)
            .on_click(move |on, _, cx| {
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
                    .text_size(style::CAPTION),
            )
            .child(remove)
    }
}

impl Render for FoldersPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let watched = self.user.read(cx).settings().watch.folders.clone();
        let folders = watched
            .iter()
            .enumerate()
            .map(|(place, folder)| self.folder_row(place, folder, cx));
        let add = style::small_button_with_icon(
            style::ButtonKind::Quiet,
            "add-watched-folder",
            Ic::FolderPlus,
            "Add folder",
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.add_folder(cx)));
        style::settings_group(cx)
            .child(self.game_row(cx))
            .child(style::setting_row(
                "Your own folders",
                "Imports new demos (.dem, .zst, .gz, .bz2).".to_owned(),
                add,
                cx,
            ))
            .children(folders)
    }
}
