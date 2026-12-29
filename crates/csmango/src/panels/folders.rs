use std::path::{Path, PathBuf};

use csmango_engine::{
    ImportChange, LEAST_ROUNDS_CHOICES, PACK_LEVELS, PackLevel, SKIPPABLE_MAPS, SettingsChange,
    WatchChange, map_title, watched_folders,
};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, Context, Div, Entity, ExternalPaths, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, Styled as _, Window, px,
};

use crate::setting_inputs::{Setting, choice, segmented, setting, setting_over};
use crate::space;
use crate::store_thread::{StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::UserState;

pub(crate) struct FoldersPanel {
    store: StoreHandle,
    user: Entity<UserState>,
    game_replays: Option<PathBuf>,
    picker_failed: bool,
}

impl FoldersPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            user,
            game_replays: None,
            picker_failed: false,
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
        watched_folders(watch, self.game_replays.clone()).len()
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
            let folders = match picked.await {
                Ok(Ok(None)) => return,
                Ok(Ok(Some(folders))) => Ok(folders),
                Ok(Err(_)) | Err(_) => Err(()),
            };
            let _gone = panel.update(cx, |panel, cx| match folders {
                Ok(folders) => panel.watch(folders, cx),
                Err(()) => {
                    panel.picker_failed = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A folder dropped on the list is watched, and a file is imported, as
    /// it is when dropped anywhere else.
    fn take_dropped(&mut self, dropped: &[PathBuf], cx: &mut Context<Self>) {
        let (folders, demos): (Vec<PathBuf>, Vec<PathBuf>) =
            dropped.iter().cloned().partition(|path| path.is_dir());
        if !demos.is_empty() {
            self.store.ask(StoreRequest::ImportDemos(demos));
        }
        self.watch(folders, cx);
    }

    fn watch(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        for folder in folders {
            self.change(WatchChange::Add(folder), cx);
        }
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
            .gap(space::S12)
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
            .gap(space::ITEM_GAP)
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

impl FoldersPanel {
    fn change_import(&self, change: ImportChange, cx: &mut Context<Self>) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Import(change), store, cx);
        });
    }

    fn least_rounds_row(&self, cx: &Context<Self>) -> Div {
        let least = self.user.read(cx).settings().import.least_rounds;
        let choices = LEAST_ROUNDS_CHOICES
            .map(|rounds| match rounds {
                0 => choice(rounds, "Import all"),
                rounds => choice(rounds, format!("{rounds}")),
            })
            .into();
        let panel = cx.entity();
        let pick = move |rounds, cx: &mut App| {
            panel.update(cx, |panel, cx| {
                panel.change_import(ImportChange::LeastRounds(rounds), cx)
            });
        };
        let row = Setting::new("Skip demos shorter than", "In rounds played.")
            .tip("A skipped demo is listed in Activity, and its file is left where it is.");
        setting(row, segmented("least-rounds", choices, least, pick, cx), cx)
    }

    fn only_mine_row(&self, cx: &Context<Self>) -> Div {
        let settings = self.user.read(cx).settings();
        let (on, knows_me) = (settings.import.only_mine, settings.my_steam_id.is_some());
        let panel = cx.entity();
        let switch = Switch::new("only-mine")
            .checked(on)
            .on_click(move |on, _, cx| {
                let on = *on;
                panel.update(cx, |panel, cx| {
                    panel.change_import(ImportChange::OnlyMine(on), cx)
                });
            });
        let does = if knows_me {
            "Pro and friends' demos are left out."
        } else {
            "Waits until CsMango knows your Steam account."
        };
        setting(Setting::new("Skip demos I'm not in", does), switch, cx)
    }

    fn pack_row(&self, cx: &Context<Self>) -> Div {
        let level = self.user.read(cx).settings().pack_level;
        let choices = PACK_LEVELS
            .map(|level| match level {
                PackLevel::Fast => choice(level, "Fast"),
                PackLevel::Balanced => choice(level, "Balanced"),
                PackLevel::Smallest => choice(level, "Smallest"),
            })
            .into();
        let (user, store) = (self.user.clone(), self.store.clone());
        let pick = move |level, cx: &mut App| {
            user.update(cx, |user, cx| {
                user.change_settings(SettingsChange::PackLevel(level), &store, cx);
            });
        };
        let row = Setting::new("Pack demos", "How the library keeps a copy of each demo.")
            .tip("Fast imports sooner, Smallest takes the least disk. Demos already kept stay as they are.");
        setting(row, segmented("pack-level", choices, level, pick, cx), cx)
    }

    /// A chip per map: a picked one is skipped.
    fn skip_maps_row(&self, cx: &Context<Self>) -> Div {
        let skipped = self.user.read(cx).settings().import.skip_maps;
        let chips = SKIPPABLE_MAPS.iter().enumerate().map(|(place, map)| {
            let (map, on) = (*map, skipped.skips(map));
            let panel = cx.entity();
            let chip = Button::new(place).small().label(map_title(map));
            // A skipped map is filled, so the picked few stand out of nine.
            let chip = if on { chip.primary() } else { chip.outline() };
            chip.on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| {
                    panel.change_import(ImportChange::SkipMap(map, !on), cx)
                });
            })
        });
        let does = match skipped.count() {
            0 => "Pick maps to leave out.".to_owned(),
            1 => "1 map is left out.".to_owned(),
            count => format!("{count} maps are left out."),
        };
        let row = Setting::new("Skip maps", does);
        let chips = style::row()
            .id("skip-maps")
            .flex_wrap()
            .gap(space::S6)
            .children(chips);
        setting_over(row, chips, cx)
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
        let does = if self.picker_failed {
            "Folder picker failed. Drop a folder here to watch it."
        } else {
            "Imports new demos. Or drop a folder here."
        };
        style::settings_group(cx)
            .on_drop(cx.listener(|panel, dropped: &ExternalPaths, _, cx| {
                panel.take_dropped(dropped.paths(), cx);
            }))
            .child(self.game_row(cx))
            .child(style::setting_row_tip(
                "Your own folders",
                does,
                "Reads .dem, .dem.zst, .dem.gz and .dem.bz2 files. Each file is taken once.",
                add,
                cx,
            ))
            .children(folders)
            .child(self.least_rounds_row(cx))
            .child(self.only_mine_row(cx))
            .child(self.skip_maps_row(cx))
            .child(self.pack_row(cx))
    }
}
