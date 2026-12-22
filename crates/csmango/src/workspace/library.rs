use csmango_engine::{JobRow, Judgments, MatchId, MatchRow, Settings, map_title, score};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::{Screen, SettingsPart, Workspace, listen_to_the_store};
use crate::Launch;
use crate::frame_loop::FrameLoop;
use crate::panels::library::ShowActivity;
use crate::panels::review::OpenThresholds;
use crate::panels::{
    ActivityPanel, AimPanel, ClipsPanel, FocusPanel, FoldersPanel, LibraryPanel, NotesPanel,
    RecordingPanel, ReplayPanel, ReviewPanel, ThresholdsPanel,
};
use crate::store_thread::{
    ActivityShown, CatchUpShown, OpenedMatch, RecorderShown, RetunedFindings, StoreHandle,
    StoreRequest, UserData, start_store_thread,
};

pub(super) struct Library {
    pub(super) store: StoreHandle,
    pub(super) list: Entity<LibraryPanel>,
    pub(super) replay: Entity<ReplayPanel>,
    pub(super) review: Entity<ReviewPanel>,
    pub(super) clips: Entity<ClipsPanel>,
    pub(super) recording: Entity<RecordingPanel>,
    pub(super) aim: Entity<AimPanel>,
    pub(super) thresholds: Entity<ThresholdsPanel>,
    pub(super) notes: Entity<NotesPanel>,
    pub(super) focus: Entity<FocusPanel>,
    pub(super) activity: Entity<ActivityPanel>,
    pub(super) folders: Entity<FoldersPanel>,
}

impl Library {
    pub(super) fn show_matches(
        &self,
        matches: Vec<MatchRow>,
        art: Vec<(String, Vec<u8>)>,
        cx: &mut Context<Workspace>,
    ) {
        self.list.update(cx, |list, cx| {
            list.show_map_art(art, cx);
            list.show_matches(matches, cx);
        });
    }

    pub(super) fn show_match(&self, opened: OpenedMatch, cx: &mut Context<Workspace>) {
        self.replay
            .update(cx, |replay, cx| replay.show_match(opened, cx));
        self.review.update(cx, ReviewPanel::show_match);
        self.clips.update(cx, ClipsPanel::show_match);
        self.notes.update(cx, NotesPanel::show_match);
    }

    pub(super) fn show_clips_said(&self, said: String, cx: &mut Context<Workspace>) {
        let kept = said.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_said(kept, cx));
        self.clips.update(cx, |clips, cx| clips.show_said(said, cx));
    }

    pub(super) fn show_recorder(&self, shown: RecorderShown, cx: &mut Context<Workspace>) {
        let kept = shown.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_recorder(kept, cx));
        self.clips
            .update(cx, |clips, cx| clips.show_recorder(shown, cx));
    }

    pub(super) fn show_user_data(&self, data: UserData, cx: &mut Context<Workspace>) {
        match data {
            UserData::Notes(notes) => self
                .notes
                .update(cx, |panel, cx| panel.show_notes(notes, cx)),
            UserData::Habits(habits) => {
                let current = habits.current().cloned();
                self.review
                    .update(cx, |review, cx| review.show_focus(current, cx));
                self.focus
                    .update(cx, |focus, cx| focus.show_habits(habits, cx));
            }
        }
    }

    pub(super) fn is_typing(&self, window: &Window, cx: &App) -> bool {
        self.notes.read(cx).is_typing(window, cx)
            || self.focus.read(cx).is_typing(window, cx)
            || self.list.read(cx).is_typing(window, cx)
    }

    pub(super) fn show_settings(&self, settings: &Settings, cx: &mut Context<Workspace>) {
        self.folders.update(cx, |folders, cx| {
            folders.show_settings(settings.watch.clone(), cx);
        });
        self.recording.update(cx, |recording, cx| {
            recording.show_settings(settings.clips.clone(), cx);
        });
        self.clips
            .update(cx, |clips, cx| clips.show_settings(settings.clone(), cx));
        self.review
            .update(cx, |review, cx| review.show_settings(settings.clone(), cx));
        self.replay
            .update(cx, |replay, cx| replay.show_me(settings.my_steam_id, cx));
        self.list.update(cx, |list, cx| list.show_me(settings, cx));
        self.thresholds
            .update(cx, |thresholds, cx| thresholds.show_settings(settings, cx));
    }

    pub(super) fn show_imports(&self, imports: Vec<JobRow>, cx: &mut Context<Workspace>) {
        let kept = imports.clone();
        self.list.update(cx, |list, cx| list.show_imports(kept, cx));
        self.activity
            .update(cx, |activity, cx| activity.show_imports(imports, cx));
    }

    pub(super) fn show_activity(&self, shown: ActivityShown, cx: &mut Context<Workspace>) {
        let game_replays = shown.game_replays.clone();
        self.folders.update(cx, |folders, cx| {
            folders.show_game_replays(game_replays, cx)
        });
        self.activity
            .update(cx, |activity, cx| activity.show_activity(shown, cx));
    }

    pub(super) fn show_judgments(&self, judgments: Judgments, cx: &mut Context<Workspace>) {
        let kept = judgments.clone();
        self.list
            .update(cx, |list, cx| list.show_judgments(kept, cx));
        self.review
            .update(cx, |review, cx| review.show_judgments(judgments, cx));
    }

    pub(super) fn show_catch_up(&self, shown: CatchUpShown, cx: &mut Context<Workspace>) {
        self.list
            .update(cx, |list, cx| list.show_catch_up(shown, cx));
    }

    pub(super) fn show_retuned(&self, retuned: RetunedFindings, cx: &mut Context<Workspace>) {
        self.replay
            .update(cx, |replay, cx| replay.show_retuned(retuned, cx));
        self.review.update(cx, ReviewPanel::findings_changed);
        self.clips.update(cx, ClipsPanel::findings_changed);
        self.thresholds.update(cx, |_, cx| cx.notify());
    }

    pub(super) fn match_name(&self, cx: &App) -> Option<MatchName> {
        let shared = self.replay.read(cx).shared_replay();
        let shared = shared.borrow();
        let open = shared.as_ref()?.open();
        let total = score(&open.rounds);
        Some(MatchName {
            map: map_title(&open.header.map),
            won: total.team_a,
            lost: total.team_b,
            rounds: open.rounds.len(),
        })
    }

    pub(super) fn open_match_id(&self, cx: &App) -> Option<MatchId> {
        let shared = self.replay.read(cx).shared_replay();
        let shared = shared.borrow();
        Some(shared.as_ref()?.open().match_id)
    }

    pub(super) fn shows_a_fight(&self, cx: &App) -> bool {
        let shared = self.replay.read(cx).shared_replay();
        let shared = shared.borrow();
        shared
            .as_ref()
            .is_some_and(|replay| replay.aim_view().is_some())
    }
}

pub(super) struct MatchName {
    pub(super) map: String,
    pub(super) won: u16,
    pub(super) lost: u16,
    pub(super) rounds: usize,
}

pub(super) fn open_library(
    launch: &Launch,
    frame_loop: &Entity<FrameLoop>,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> Box<Library> {
    let library = open_library_panels(frame_loop, window, cx);
    if !launch.demos.is_empty() {
        library
            .store
            .ask(StoreRequest::ImportDemos(launch.demos.clone()));
    }
    cx.observe(&library.replay, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.review, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.clips, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.activity, |_, _, cx| cx.notify())
        .detach();
    cx.observe(&library.list, |_, _, cx| cx.notify()).detach();
    let to_activity = cx.subscribe(&library.list, |workspace, _, _: &ShowActivity, cx| {
        workspace.show_screen(Screen::Activity, cx);
    });
    to_activity.detach();
    let to_thresholds = cx.subscribe(&library.review, |workspace, _, _: &OpenThresholds, cx| {
        workspace.show_settings(Some(SettingsPart::Thresholds), cx);
    });
    to_thresholds.detach();
    Box::new(library)
}

fn open_library_panels(
    frame_loop: &Entity<FrameLoop>,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> Library {
    let (store, told) = start_store_thread();
    listen_to_the_store(told, window, cx);
    let replay = cx.new(|cx| ReplayPanel::new(frame_loop.clone(), store.clone(), cx));
    let list = cx.new(|_| LibraryPanel::new(store.clone()));
    Library {
        focus: cx.new(|cx| FocusPanel::new(list.clone(), store.clone(), cx)),
        list,
        review: cx.new(|cx| ReviewPanel::new(replay.clone(), store.clone(), cx)),
        clips: cx.new(|cx| ClipsPanel::new(replay.clone(), store.clone(), cx)),
        recording: cx.new(|_| RecordingPanel::new(store.clone())),
        aim: cx.new(|cx| AimPanel::new(replay.clone(), cx)),
        thresholds: cx
            .new(|cx| ThresholdsPanel::new(replay.read(cx).shared_replay(), store.clone(), cx)),
        notes: cx.new(|cx| NotesPanel::new(replay.clone(), store.clone(), cx)),
        activity: cx.new(|_| ActivityPanel::new(store.clone())),
        folders: cx.new(|_| FoldersPanel::new(store.clone())),
        replay,
        store,
    }
}
