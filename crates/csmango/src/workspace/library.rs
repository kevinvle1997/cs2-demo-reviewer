use std::time::Duration;

use csmango_engine::{
    JobRow, Judgments, ListStep, MatchId, MatchRow, Settings, SteamId, Team, map_title, score,
};
use csmango_feature_clips::ClipSpace;
use csmango_feature_review::JudgeRequest;
use futures_channel::mpsc::UnboundedReceiver;
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::{Screen, SettingsPart, Workspace, listen_to_the_store};
use crate::Launch;
use crate::draw_pace;
use crate::frame_loop::FrameLoop;
use crate::panels::library::{AddDemosAsked, ShowActivity};
use crate::panels::review::OpenThresholds;
use crate::panels::{
    ActivityPanel, AimPanel, ClipsEnded, ClipsPanel, FaceitKeyPanel, FocusPanel, FoldersPanel,
    KeyOptions, LibraryPanel, NotesPanel, PeeksPanel, PremierPanel, RecordingPanel, ReplayPanel,
    ReviewPanel, ThresholdsPanel,
};
use crate::store_thread::{
    ActivityShown, CatchUpShown, ClipsShown, FaceitShown, OpenedMatch, PremierShown, RecorderShown,
    RetunedFindings, StoreEvent, StoreHandle, StoreRequest, UserData,
};
use crate::style;
use crate::user_state::{SettingsChanged, SettingsUndoable, UserState};

pub(super) struct Library {
    pub(super) store: StoreHandle,
    pub(super) user: Entity<UserState>,
    pub(super) list: Entity<LibraryPanel>,
    pub(super) replay: Entity<ReplayPanel>,
    pub(super) review: Entity<ReviewPanel>,
    pub(super) clips: Entity<ClipsPanel>,
    pub(super) peeks: Entity<PeeksPanel>,
    pub(super) recording: Entity<RecordingPanel>,
    pub(super) aim: Entity<AimPanel>,
    pub(super) thresholds: Entity<ThresholdsPanel>,
    pub(super) notes: Entity<NotesPanel>,
    pub(super) focus: Entity<FocusPanel>,
    pub(super) activity: Entity<ActivityPanel>,
    pub(super) folders: Entity<FoldersPanel>,
    pub(super) premier: Entity<PremierPanel>,
    pub(super) faceit_key: Entity<FaceitKeyPanel>,
    pub(super) keys: Entity<KeyOptions>,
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
        // Matches holds a small copy of every map's radar for its tiles.
        let small = self.list.read(cx).map_art(&opened.opened.open.header.map);
        self.replay
            .update(cx, |replay, cx| replay.show_match(opened, small, cx));
    }

    pub(super) fn show_clips(&self, shown: ClipsShown, cx: &mut Context<Workspace>) {
        self.clips
            .update(cx, |clips, cx| clips.show_clips(shown, cx));
    }

    pub(super) fn show_clips_said(&self, said: String, cx: &mut Context<Workspace>) {
        let kept = said.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_said(kept, cx));
        self.clips.update(cx, |clips, cx| clips.show_said(said, cx));
    }

    pub(super) fn show_clip_space(&self, space: ClipSpace, cx: &mut Context<Workspace>) {
        self.recording
            .update(cx, |recording, cx| recording.show_space(space, cx));
    }

    pub(super) fn clips_deleted(&self, said: String, cx: &mut Context<Workspace>) {
        let kept = said.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_deleted(kept, cx));
        self.clips
            .update(cx, |clips, cx| clips.clips_deleted(said, cx));
    }

    pub(super) fn show_recorder(&self, shown: RecorderShown, cx: &mut Context<Workspace>) {
        let kept = shown.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_recorder(kept, cx));
        self.clips
            .update(cx, |clips, cx| clips.show_recorder(shown, cx));
    }

    pub(super) fn show_user_data(&self, data: UserData, cx: &mut Context<Workspace>) {
        self.user.update(cx, |user, cx| match data {
            UserData::Notes(notes) => user.show_notes(notes, cx),
            UserData::Habits(habits) => user.show_habits(habits, cx),
            UserData::SettingsNotRead => user.show_settings_not_read(cx),
        });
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

    pub(super) fn show_faceit(&self, shown: FaceitShown, cx: &mut Context<Workspace>) {
        self.list.update(cx, |list, cx| list.show_faceit(shown, cx));
    }

    pub(super) fn show_catch_up(&self, shown: CatchUpShown, cx: &mut Context<Workspace>) {
        self.list
            .update(cx, |list, cx| list.show_catch_up(shown, cx));
    }

    pub(super) fn show_retuned(&self, retuned: RetunedFindings, cx: &mut Context<Workspace>) {
        self.replay
            .update(cx, |replay, cx| replay.show_retuned(retuned, cx));
    }

    pub(super) fn show_settings(&self, settings: Settings, cx: &mut Context<Workspace>) {
        self.user
            .update(cx, |user, cx| user.show_settings(settings, cx));
    }

    pub(super) fn show_premier(&self, shown: PremierShown, cx: &mut Context<Workspace>) {
        self.premier
            .update(cx, |premier, cx| premier.show_premier(shown, cx));
    }

    pub(super) fn show_judgments(&self, judgments: Judgments, cx: &mut Context<Workspace>) {
        self.user
            .update(cx, |user, cx| user.show_judgments(judgments, cx));
    }

    pub(super) fn show_judged(&self, request: &JudgeRequest, cx: &mut Context<Workspace>) {
        self.user
            .update(cx, |user, cx| user.show_judged(request, cx));
    }

    pub(super) fn me(&self, cx: &App) -> Option<SteamId> {
        self.user.read(cx).settings().my_steam_id
    }

    pub(super) fn match_name(&self, cx: &App) -> Option<MatchName> {
        let shared = self.replay.read(cx).shared_replay();
        let shared = shared.borrow();
        let open = shared.as_ref()?.open();
        let total = score(&open.rounds);
        // Your side first, as every list says it; the winner's when you did
        // not play.
        let me = self.me(cx);
        let mine = open
            .players
            .iter()
            .find(|player| Some(player.steam_id) == me);
        let (won, lost) = match mine.map(|player| player.team) {
            Some(Team::A) => (total.team_a, total.team_b),
            Some(Team::B) => (total.team_b, total.team_a),
            None => (
                total.team_a.max(total.team_b),
                total.team_a.min(total.team_b),
            ),
        };
        Some(MatchName {
            map: map_title(&open.header.map),
            won,
            lost,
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
    store: (StoreHandle, UnboundedReceiver<StoreEvent>),
    window: &Window,
    cx: &mut Context<Workspace>,
) -> Box<Library> {
    let library = open_library_panels(frame_loop, store, window, cx);
    if !launch.demos.is_empty() {
        library
            .store
            .ask(StoreRequest::ImportDemos(launch.demos.clone()));
    }
    cx.observe(&library.review, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.clips, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.peeks, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.activity, |_, _, cx| cx.notify())
        .detach();
    cx.observe(&library.list, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.user, |_, _, cx| cx.notify()).detach();
    follow_matches_page(&library, window, cx);
    let to_thresholds = cx.subscribe(&library.review, |workspace, _, _: &OpenThresholds, cx| {
        workspace.show_settings(Some(SettingsPart::Thresholds), cx);
    });
    to_thresholds.detach();
    follow_settings(&library.user, window, cx);
    play_on(&library, window, cx);
    Box::new(library)
}

/// The next death's clips, once a death's have played to their end on
/// Deaths: the same step N takes.
fn play_on(library: &Library, window: &Window, cx: &mut Context<Workspace>) {
    let clips = library.clips.clone();
    let next = cx.subscribe_in(
        &library.replay,
        window,
        move |workspace, _, _: &ClipsEnded, window, cx| {
            if workspace.screen == Screen::Deaths {
                clips.update(cx, |clips, cx| {
                    clips.step_and_play(ListStep::Next, window, cx)
                });
            }
        },
    );
    next.detach();
}

/// What the window does when a setting changes: shows a new look, and
/// offers to undo the change.
fn follow_settings(user: &Entity<UserState>, window: &Window, cx: &mut Context<Workspace>) {
    let look_kept = cx.subscribe_in(
        user,
        window,
        |workspace, user, changed: &SettingsChanged, window, cx| {
            let (look, pc) = (user.read(cx).settings().look, user.read(cx).settings().pc);
            crate::keys::follow_moved_keys(&user.read(cx).settings().keys.clone(), cx);
            draw_pace::set_behind_the_game(pc.behind_the_game, cx);
            let before = changed.before.look;
            workspace.open_on(look.open_on, cx);
            if look.theme != before.theme {
                style::show_theme(look.theme, window, cx);
            }
            let (fonts, size, accent) = (look.fonts, look.text_size, look.accent);
            if (fonts, size, accent) != (before.fonts, before.text_size, before.accent) {
                style::show_look(look, cx);
            }
        },
    );
    look_kept.detach();
    let undoable = cx.subscribe(user, |workspace, _, changed: &SettingsUndoable, cx| {
        let said = super::settings::change_said(&changed.change);
        workspace.offer_undo(said, changed.undo.clone(), cx);
    });
    undoable.detach();
}

/// The Matches page asks for Activity and for the add-demos picker.
fn follow_matches_page(library: &Library, window: &Window, cx: &mut Context<Workspace>) {
    let to_activity = cx.subscribe(&library.list, |workspace, _, _: &ShowActivity, cx| {
        workspace.show_screen(Screen::Activity, cx);
    });
    to_activity.detach();
    let add_demos = cx.subscribe_in(
        &library.list,
        window,
        |workspace, _, _: &AddDemosAsked, window, cx| workspace.add_demos(window, cx),
    );
    add_demos.detach();
}

/// Well inside the 200 ms GPUI waits for quit handlers, and far longer
/// than logging a few lines takes.
const STORE_SUMS_WITHIN: Duration = Duration::from_millis(50);

/// The store's last minutes of timings would go with the app. It is asked
/// to log them, and given a moment to.
fn sum_store_times_on_quit(store: StoreHandle, cx: &Context<Workspace>) {
    // The app's own hook, not the workspace's: the window and its
    // workspace are gone by the time the app quits.
    App::on_app_quit(cx, move |cx| {
        store.ask(StoreRequest::SumTimes);
        let waited = cx.background_executor().timer(STORE_SUMS_WITHIN);
        async move {
            waited.await;
        }
    })
    .detach();
}

fn open_library_panels(
    frame_loop: &Entity<FrameLoop>,
    (store, told): (StoreHandle, UnboundedReceiver<StoreEvent>),
    window: &Window,
    cx: &mut Context<Workspace>,
) -> Library {
    listen_to_the_store(told, window, cx);
    sum_store_times_on_quit(store.clone(), cx);
    let user = cx.new(|_| UserState::default());
    let replay = cx.new(|cx| ReplayPanel::new(frame_loop.clone(), user.clone(), store.clone(), cx));
    let list = cx.new(|cx| LibraryPanel::new(user.clone(), store.clone(), cx));
    let clips = cx.new(|cx| ClipsPanel::new(replay.clone(), user.clone(), store.clone(), cx));
    Library {
        peeks: cx.new(|cx| PeeksPanel::new(clips.clone(), cx)),
        clips,
        focus: cx.new(|cx| FocusPanel::new(list.clone(), user.clone(), store.clone(), cx)),
        list,
        review: cx.new(|cx| ReviewPanel::new(replay.clone(), user.clone(), store.clone(), cx)),
        recording: cx
            .new(|cx| RecordingPanel::new(replay.clone(), user.clone(), store.clone(), cx)),
        aim: cx.new(|cx| AimPanel::new(replay.clone(), cx)),
        thresholds: cx.new(|cx| ThresholdsPanel::new(&replay, user.clone(), store.clone(), cx)),
        notes: cx.new(|cx| NotesPanel::new(replay.clone(), user.clone(), store.clone(), cx)),
        activity: cx.new(|_| ActivityPanel::new(store.clone())),
        folders: cx.new(|cx| FoldersPanel::new(user.clone(), store.clone(), cx)),
        premier: cx.new(|cx| PremierPanel::new(user.clone(), store.clone(), cx)),
        faceit_key: cx.new(|cx| FaceitKeyPanel::new(user.clone(), store.clone(), cx)),
        keys: cx.new(|_| KeyOptions::new(user.clone(), store.clone())),
        replay,
        user,
        store,
    }
}
