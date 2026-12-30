mod commands;
mod home;
mod library;
mod screen_table;
mod screens;
mod settings;
mod sidebar;
#[cfg(test)]
mod window_tests;

use std::time::Duration;

use csmango_engine::{FlagTopic, Look, OpenOn, SettingsChange};
use futures_channel::mpsc::UnboundedReceiver;
use gpui_kit::{
    App, AppContext as _, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Window,
};

use crate::Launch;
use crate::draw_pace;
use crate::frame_loop::FrameLoop;
use crate::machine_reading::{MachineReading, start_machine_reading};
use crate::palette::Palette;
use crate::panels::{FramesPanel, MachinePanel, ReportsPanel, ScenePanel, UpdatesPanel};
use crate::perf_watch;
use crate::store_thread::{Stopped, StoreEvent, StoreHandle, StoreRequest, start_store_thread};
use crate::style::{self, FontChoice, Ic, ThemeChoice};
use library::{Library, open_library};
pub(crate) use screen_table::{PanelLine, Rail, SCREENS, Screen};
use sidebar::{SidebarView, TOPICS};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsPart {
    Account,
    Library,
    Premier,
    Faceit,
    Clips,
    Thresholds,
    Replay,
    Appearance,
    ThisPc,
    Performance,
    Data,
    Keys,
    Updates,
}

struct PartName {
    part: SettingsPart,
    id: &'static str,
    icon: Ic,
    label: &'static str,
    words: &'static str,
}

const SETTINGS_PARTS: [PartName; 13] = [
    PartName {
        part: SettingsPart::Account,
        id: "part-account",
        icon: Ic::CircleUser,
        label: "Steam account",
        words: "me player who this is me not you steam id find me by itself sign in",
    },
    PartName {
        part: SettingsPart::Library,
        id: "part-library",
        icon: Ic::Library,
        label: "Library",
        words: "folders watch demos replays import add folder skip short rounds not in mine pro pack fast balanced smallest compress maps ancient anubis dust2 inferno mirage nuke overpass train vertigo",
    },
    PartName {
        part: SettingsPart::Premier,
        id: "part-premier",
        icon: Ic::Gamepad2,
        label: "Premier",
        words: "premier competitive matchmaking valve steam download share code authentication api key boiler paste helper look now every hours how far back last 8 everything opens start",
    },
    PartName {
        part: SettingsPart::Faceit,
        id: "part-faceit",
        icon: Ic::Gamepad2,
        label: "FACEIT",
        words: "faceit api key matches demos downloads get demo paste check every minutes hour days list",
    },
    PartName {
        part: SettingsPart::Clips,
        id: "part-clips",
        icon: Ic::Video,
        label: "Clips",
        words: "recording record hlae ffmpeg video fill 16:9 4:3 stretch idle minutes most moments limit per match length seconds before after fight death window frame rate fps killer view moments whiffed duel peek folder game cs2 delete old keep at most gb disk space limit player speed slow next death full screen",
    },
    PartName {
        part: SettingsPart::Thresholds,
        id: "part-rules",
        icon: Ic::Inbox,
        label: "Flag rules",
        words: "thresholds rules sliders limits trade crosshair moving flags reset default preset relaxed standard strict custom on off low normal high weight review order session costliest not on me metres meters distance units weekly goal week matches reviewed",
    },
    PartName {
        part: SettingsPart::Replay,
        id: "part-replay",
        icon: Ic::Play,
        label: "Replay",
        words: "replay speed start names map grenades nades bomb draw",
    },
    PartName {
        part: SettingsPart::Appearance,
        id: "part-appearance",
        icon: Ic::Palette,
        label: "Appearance",
        words: "theme font look cream night dark light colours colors accent teal berry graphite text size bigger smaller open on start screen",
    },
    PartName {
        part: SettingsPart::ThisPc,
        id: "part-this-pc",
        icon: Ic::Cpu,
        label: "This PC",
        words: "memory threads disk workers cache machine import while playing cs2 runs fps behind game performance reports",
    },
    PartName {
        part: SettingsPart::Performance,
        id: "part-performance",
        icon: Ic::ChartPie,
        label: "Performance",
        words: "frames fps refresh frame time check budget report log speed",
    },
    PartName {
        part: SettingsPart::Data,
        id: "part-data",
        icon: Ic::Folder,
        label: "Data",
        words: "data backups backup daily days verdicts notes keep folder",
    },
    PartName {
        part: SettingsPart::Keys,
        id: "part-keys",
        icon: Ic::Keyboard,
        label: "Keys",
        words: "keys shortcuts keyboard hotkeys bind rebind move press key",
    },
    PartName {
        part: SettingsPart::Updates,
        id: "part-updates",
        icon: Ic::RotateCw,
        label: "Updates",
        words: "update build version newest github",
    },
];

/// Long enough to read a sentence about something that just failed, on
/// whichever screen it failed.
const SAID_SHOWN_FOR: Duration = Duration::from_secs(12);
/// Long enough to see what a click changed and take it back.
const UNDO_SHOWN_FOR: Duration = Duration::from_secs(6);

enum Overlay {
    Palette(Palette),
    Sheet,
}

pub(crate) struct Workspace {
    frame_loop: Entity<FrameLoop>,
    machine: Entity<MachinePanel>,
    frames: Entity<FramesPanel>,
    updates: Entity<UpdatesPanel>,
    reports: Entity<ReportsPanel>,
    shows: WindowContent,
    screen: Screen,
    /// Whether the screen Settings asks to open on has been shown.
    opened_on: bool,
    settings: settings::SettingsPage,
    sidebar_collapsed: bool,
    /// The row of Home's newest matches that J and K have reached.
    home_row: Option<usize>,
    focus: FocusHandle,
    overlay: Option<Overlay>,
    /// Made at the first draw, when the workspace can hand out itself.
    sidebar_view: Option<Entity<SidebarView>>,
    /// The store's newest sentence, and which one it is of those shown.
    said: Option<(String, u32)>,
    sentences_said: u32,
    /// The newest change to the settings that can be taken back.
    undo: Option<UndoOffer>,
    undos_offered: u32,
    stopped: Option<Stopped>,
}

struct UndoOffer {
    said: String,
    undo: SettingsChange,
    which: u32,
}

enum WindowContent {
    Check(Entity<ScenePanel>),
    Library(Box<Library>),
}

impl Workspace {
    pub(crate) fn new(launch: &Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let machine = start_machine_reading(cx);
        Self::with(launch, machine, start_store_thread, window, cx)
    }

    /// The window on a machine reading and a store handed to it. The app
    /// hands it this PC's; a test hands it doubles.
    pub(crate) fn with(
        launch: &Launch,
        machine: Entity<MachineReading>,
        start_store: impl FnOnce() -> (StoreHandle, UnboundedReceiver<StoreEvent>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_appearance(window, |workspace, window, cx| {
            style::show_theme(workspace.look(cx).theme, window, cx);
        })
        .detach();
        let window_id = window.window_handle().window_id();
        let frame_loop =
            cx.new(|_| FrameLoop::new(window_id, machine.clone(), launch.screen_pixels));
        let shows = if launch.check_and_quit {
            // Only the check screen draws from the frame loop itself; the
            // library's replay hears it on its own.
            cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();
            window.activate_window();
            frame_loop.update(cx, |frame_loop, cx| frame_loop.start_check(true, cx));
            WindowContent::Check(cx.new(|cx| ScenePanel::new(frame_loop.clone(), cx)))
        } else {
            WindowContent::Library(open_library(launch, &frame_loop, start_store(), window, cx))
        };
        Self {
            machine: cx.new(|cx| MachinePanel::new(machine, cx)),
            frames: cx.new(|cx| FramesPanel::new(frame_loop.clone(), cx)),
            updates: cx.new(|_| UpdatesPanel::new()),
            reports: cx.new(|_| ReportsPanel::new()),
            frame_loop,
            shows,
            screen: Screen::Home,
            opened_on: false,
            settings: settings::SettingsPage::new(),
            sidebar_collapsed: false,
            home_row: None,
            focus: keep_the_focus(window, cx),
            overlay: None,
            sidebar_view: None,
            said: None,
            sentences_said: 0,
            undo: None,
            undos_offered: 0,
            stopped: None,
        }
    }

    fn told(&mut self, told: StoreEvent, cx: &mut Context<Self>) {
        let WindowContent::Library(library) = &self.shows else {
            return;
        };
        match told {
            StoreEvent::Matches { matches, art } => library.show_matches(matches, art, cx),
            StoreEvent::Imports(imports) => library.show_imports(imports, cx),
            StoreEvent::Activity(shown) => library.show_activity(*shown, cx),
            StoreEvent::Faceit(shown) => library.show_faceit(*shown, cx),
            StoreEvent::Said(said) => self.show_said(said, cx),
            StoreEvent::Stopped(stopped) => self.show_stopped(stopped, cx),
            StoreEvent::Opened(opened) => {
                library.show_match(*opened, cx);
                self.show_screen(Screen::Review, cx);
            }
            StoreEvent::Settings(settings) => library.show_settings(*settings, cx),
            StoreEvent::RetunedFindings(retuned) => library.show_retuned(*retuned, cx),
            StoreEvent::CatchUp(shown) => library.show_catch_up(shown, cx),
            StoreEvent::UserData(data) => library.show_user_data(data, cx),
            StoreEvent::Clips(shown) => library.show_clips(*shown, cx),
            StoreEvent::ClipsSaid(said) => library.show_clips_said(said, cx),
            StoreEvent::ClipsDeleted(said) => library.clips_deleted(said, cx),
            StoreEvent::ClipSpace(space) => library.show_clip_space(*space, cx),
            StoreEvent::Recorder(shown) => library.show_recorder(shown, cx),
            StoreEvent::Premier(shown) => library.show_premier(shown, cx),
            StoreEvent::Judgments(judgments) => library.show_judgments(judgments, cx),
            StoreEvent::Judged(request) => library.show_judged(&request, cx),
            StoreEvent::Marks(marks) => library
                .list
                .update(cx, |list, cx| list.show_marks(marks, cx)),
            StoreEvent::Round { request, ticks } => library
                .replay
                .update(cx, |replay, cx| replay.show_round(request, *ticks, cx)),
            StoreEvent::RoundNotRead(request) => library
                .replay
                .update(cx, |replay, cx| replay.round_not_read(request, cx)),
            StoreEvent::Radar { map, png } => library
                .replay
                .update(cx, |replay, cx| replay.show_radar(&map, png, cx)),
        }
        // The workspace is drawn with every frame of the window, told or
        // not. Telling is for the sidebar, a cached view that hears the
        // workspace and counts from what the store just said.
        cx.notify();
    }

    /// The Matches page keeps the store's last sentences, and the user is
    /// seldom on it when something fails. The newest is also drawn over
    /// whichever screen is up, for a while. A sentence said again while it
    /// shows stays up longer and is not stacked.
    fn show_said(&mut self, said: String, cx: &mut Context<Self>) {
        if let WindowContent::Library(library) = &self.shows {
            let said = said.clone();
            library
                .list
                .update(cx, |list, cx| list.show_sentence(said, cx));
        }
        self.sentences_said += 1;
        let this_one = self.sentences_said;
        self.said = Some((said, this_one));
        cx.spawn(async move |workspace, cx| {
            cx.background_executor().timer(SAID_SHOWN_FOR).await;
            let _gone = workspace.update(cx, |workspace, cx| {
                let still_shown = workspace
                    .said
                    .as_ref()
                    .is_some_and(|(_, shown)| *shown == this_one);
                if still_shown {
                    workspace.dismiss_said(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn offer_undo(&mut self, said: String, undo: SettingsChange, cx: &mut Context<Self>) {
        self.undos_offered += 1;
        let which = self.undos_offered;
        self.undo = Some(UndoOffer { said, undo, which });
        cx.spawn(async move |workspace, cx| {
            cx.background_executor().timer(UNDO_SHOWN_FOR).await;
            let _gone = workspace.update(cx, |workspace, cx| {
                let still_offered = workspace
                    .undo
                    .as_ref()
                    .is_some_and(|offer| offer.which == which);
                if still_offered {
                    workspace.undo = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        let (Some(offer), Some(library)) = (self.undo.take(), self.library()) else {
            return;
        };
        let (user, store) = (library.user.clone(), library.store.clone());
        user.update(cx, |user, cx| user.change_settings(offer.undo, &store, cx));
        cx.notify();
    }

    fn dismiss_said(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        cx.notify();
    }

    fn show_stopped(&mut self, stopped: Stopped, cx: &mut Context<Self>) {
        self.stopped = Some(stopped);
        cx.notify();
    }

    /// The screen Settings asks to open on, once: the first time the
    /// user's settings arrive. A user who has already left Home stays put.
    fn open_on(&mut self, open_on: OpenOn, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.opened_on, true) || self.screen != Screen::Home {
            return;
        }
        let screen = match open_on {
            OpenOn::Home => Screen::Home,
            OpenOn::Matches => Screen::Matches,
            OpenOn::Focus => Screen::Focus,
        };
        self.show_screen(screen, cx);
    }

    fn show_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        let leaves_settings = self.screen == Screen::Settings && screen != Screen::Settings;
        if let (true, WindowContent::Library(library)) = (leaves_settings, &self.shows) {
            // Thresholds moved there are final now: stored matches catch up.
            library.store.ask(StoreRequest::CatchUpNow);
        }
        let enters_settings = self.screen != Screen::Settings && screen == Screen::Settings;
        if let (true, WindowContent::Library(library)) = (enters_settings, &self.shows) {
            // Clips age while the app stays open: which are old is read anew.
            library.store.ask(StoreRequest::MeasureClips);
        }
        self.screen = screen;
        self.home_row = None;
        perf_watch::note_screen(screen.row().log_name, cx);
        cx.notify();
    }

    fn show_topic(&mut self, topic: Option<FlagTopic>, cx: &mut Context<Self>) {
        if let WindowContent::Library(library) = &self.shows {
            library
                .review
                .update(cx, |review, cx| review.show_topic(topic, cx));
        }
        self.show_screen(Screen::Review, cx);
    }

    fn show_settings(&mut self, part: Option<SettingsPart>, cx: &mut Context<Self>) {
        if let Some(part) = part {
            self.settings.go_to(part);
        }
        self.show_screen(Screen::Settings, cx);
    }

    // The look is shown once the user's settings hold it: `look_kept` in
    // the library hears the change.
    fn choose_theme(&self, theme: ThemeChoice, cx: &mut Context<Self>) {
        self.keep(SettingsChange::Theme(theme), cx);
    }

    fn choose_fonts(&self, fonts: FontChoice, cx: &mut Context<Self>) {
        self.keep(SettingsChange::Fonts(fonts), cx);
    }

    /// The check window has no user settings, so it shows the default look.
    fn look(&self, cx: &App) -> Look {
        match &self.shows {
            WindowContent::Library(library) => library.user.read(cx).settings().look,
            WindowContent::Check(_) => Look::default(),
        }
    }

    fn keep(&self, change: SettingsChange, cx: &mut Context<Self>) {
        match &self.shows {
            WindowContent::Library(library) => {
                let store = &library.store;
                library
                    .user
                    .update(cx, |user, cx| user.change_settings(change, store, cx));
            }
            WindowContent::Check(_) => {}
        }
    }
}

fn keep_the_focus(window: &mut Window, cx: &mut Context<Workspace>) -> FocusHandle {
    let focus = cx.focus_handle();
    focus.focus(window, cx);
    cx.on_focus_lost(window, |workspace, window, cx| {
        workspace.focus.clone().focus(window, cx);
    })
    .detach();
    focus
}

fn listen_to_the_store(
    mut told: UnboundedReceiver<StoreEvent>,
    window: &Window,
    cx: &mut Context<Workspace>,
) {
    cx.spawn_in(window, async move |workspace, cx| {
        while let Ok(told) = told.recv().await {
            let shown = workspace.update(cx, |workspace, cx| {
                draw_pace::note_the_game(&told, cx);
                workspace.told(told, cx);
            });
            if shown.is_err() {
                return;
            }
        }
    })
    .detach();
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        perf_watch::note_window(window, cx);
        if self.screen == Screen::Settings {
            self.prepare_settings(window, cx);
        }
        if let (None, WindowContent::Library(library)) = (&self.sidebar_view, &self.shows) {
            let workspace = cx.entity();
            self.sidebar_view = Some(cx.new(|cx| SidebarView::new(&workspace, library, cx)));
        }
        let window = style::column()
            .id("workspace")
            .relative()
            .size_full()
            .bg(style::background_color(cx))
            .text_color(style::text_color(cx))
            .track_focus(&self.focus)
            .key_context(self.key_context())
            .on_action(cx.listener(Self::run_shortcut));
        let window = match &self.shows {
            WindowContent::Check(scene) => window.child(self.check_screen(scene, cx)),
            WindowContent::Library(library) => {
                let store = library.store.clone();
                window
                    .on_drop(move |dropped: &ExternalPaths, _, _| {
                        store.ask(StoreRequest::ImportDemos(dropped.paths().to_vec()));
                    })
                    .child(self.library_screens(library, cx))
            }
        };
        window
            .children(self.arrival_layer(cx))
            .children(self.full_clips_layer(cx))
            .children(self.said_layer(cx))
            .children(self.undo_layer(cx))
            .children(self.overlay_layer(cx))
            .children(self.stopped_layer(cx))
    }
}
