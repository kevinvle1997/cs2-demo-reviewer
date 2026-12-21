mod commands;

use csmango_engine::{
    FlagTopic, JobRow, Judgments, MatchId, MatchRow, Settings, map_title, score, short_day,
};
use futures_channel::mpsc::UnboundedReceiver;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem, SidebarToggleButton,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, ExternalPaths, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Render,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::Launch;
use crate::frame_loop::FrameLoop;
use crate::key_sheet::key_sheet;
use crate::keys::AppCommand;
use crate::machine_reading::start_machine_reading;
use crate::palette::Palette;
use crate::panels::library::{ShowActivity, map_thumb};
use crate::panels::review::OpenThresholds;
use crate::panels::{
    ActivityPanel, AimPanel, ClipsPanel, FocusPanel, FoldersPanel, FramesPanel, LibraryPanel,
    MachinePanel, NotesPanel, RecordingPanel, ReplayPanel, ReviewPanel, ScenePanel,
    ThresholdsPanel, UpdatesPanel,
};
use crate::store_thread::{
    ActivityShown, CatchUpShown, OpenedMatch, RecorderShown, RetunedFindings, StoreEvent,
    StoreHandle, StoreRequest, UserData, start_store_thread,
};
use crate::style::{self, FONT_CHOICES, FontChoice, Ic, ThemeChoice};

/// The rail of the app's places: wide enough for "Settings" under its icon.
const RAIL_WIDTH: Pixels = px(64.);
const RAIL_ITEM_WIDTH: Pixels = px(52.);
const RAIL_LABEL_SIZE: Pixels = px(11.);
/// The panel beside the rail: the open match and the newest matches.
const PANEL_WIDTH: Pixels = px(208.);
/// The map's tile on the open match's card.
const MATCH_CARD_THUMB: f32 = 34.;
/// The newest matches the panel lists under the open one.
const RECENT_MATCHES: usize = 5;
/// Wide enough for a flag's evidence to read as sentences, and no wider:
/// the rest of the window is the map's.
const SIDE_COLUMN_WIDTH: Pixels = px(372.);
/// The bar over every screen of an open match.
const TOP_BAR_HEIGHT: Pixels = px(52.);
/// Room for the aim view's three strips under the map.
const AIM_DRAWER_HEIGHT: Pixels = px(232.);
/// The frame-time check keeps the two panels that say how this PC does.
const CHECK_SIDE_WIDTH: Pixels = px(440.);
/// A table of ten players reads across up to here; wider, a name drifts
/// from its numbers.
const TABLE_WIDTH: Pixels = px(1040.);
/// A settings card reads as a form up to here; wider, a name drifts from its value.
const SETTINGS_WIDTH: Pixels = px(880.);
/// The palette reads as one list of short lines at this width.
const PALETTE_WIDTH: Pixels = px(560.);
/// What lies over the screen starts this far down, where the eye already is.
const OVERLAY_TOP: Pixels = px(96.);

/// The one thing the window shows beside its sidebar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Matches,
    /// What the app imports by itself, and what failed.
    Activity,
    Review,
    Deaths,
    Scoreboard,
    Notes,
    Focus,
    Settings,
}

impl Screen {
    /// The screens that play the open match on its map.
    fn plays_the_match(self) -> bool {
        match self {
            Self::Review | Self::Deaths | Self::Notes => true,
            Self::Matches | Self::Activity | Self::Scoreboard | Self::Focus | Self::Settings => {
                false
            }
        }
    }
}

/// The screens the rail's Matches stands for: the list, and the open
/// match's own screens.
const MATCH_SCREENS: [Screen; 5] = [
    Screen::Matches,
    Screen::Review,
    Screen::Deaths,
    Screen::Scoreboard,
    Screen::Notes,
];

/// A place on the rail: its icon, its name under it, and the screens it
/// stands for.
struct RailEntry {
    id: &'static str,
    icon: Ic,
    label: &'static str,
    screens: &'static [Screen],
}

const RAIL_TOP: [RailEntry; 3] = [
    RailEntry {
        id: "rail-matches",
        icon: Ic::Library,
        label: "Matches",
        screens: &MATCH_SCREENS,
    },
    RailEntry {
        id: "rail-focus",
        icon: Ic::Goal,
        label: "Focus",
        screens: &[Screen::Focus],
    },
    RailEntry {
        id: "rail-activity",
        icon: Ic::Activity,
        label: "Activity",
        screens: &[Screen::Activity],
    },
];

/// The palette: no screen of its own.
const RAIL_SEARCH: RailEntry = RailEntry {
    id: "rail-search",
    icon: Ic::Search,
    label: "Search",
    screens: &[],
};

const RAIL_SETTINGS: RailEntry = RailEntry {
    id: "rail-settings",
    icon: Ic::Settings,
    label: "Settings",
    screens: &[Screen::Settings],
};

/// One card of Settings, a tab of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsPart {
    Library,
    Clips,
    Thresholds,
    Appearance,
    ThisPc,
    Performance,
    Updates,
}

/// A part of Settings as the sidebar and its card name it.
struct PartName {
    part: SettingsPart,
    label: &'static str,
}

const SETTINGS_PARTS: [PartName; 7] = [
    PartName {
        part: SettingsPart::Library,
        label: "Library",
    },
    PartName {
        part: SettingsPart::Clips,
        label: "Clips",
    },
    PartName {
        part: SettingsPart::Thresholds,
        label: "Thresholds",
    },
    PartName {
        part: SettingsPart::Appearance,
        label: "Appearance",
    },
    PartName {
        part: SettingsPart::ThisPc,
        label: "This PC",
    },
    PartName {
        part: SettingsPart::Performance,
        label: "Performance",
    },
    PartName {
        part: SettingsPart::Updates,
        label: "Updates",
    },
];

/// A topic of flags as the sidebar names it under Review.
struct TopicName {
    topic: FlagTopic,
    label: &'static str,
}

const TOPICS: [TopicName; 4] = [
    TopicName {
        topic: FlagTopic::Positioning,
        label: "Positioning",
    },
    TopicName {
        topic: FlagTopic::Utility,
        label: "Utility",
    },
    TopicName {
        topic: FlagTopic::Aim,
        label: "Aim",
    },
    TopicName {
        topic: FlagTopic::Decisions,
        label: "Decisions",
    },
];

/// The list beside the map.
#[derive(Clone, Copy)]
enum SideList {
    Flags,
    Deaths,
    Notes,
}

/// A key and what it does, for the line of hints under a list.
struct KeyHint {
    key: &'static str,
    does: &'static str,
}

/// The few keys worth learning first. The sheet of keys has the rest.
const MATCH_HINTS: [KeyHint; 4] = [
    KeyHint {
        key: "N",
        does: "next",
    },
    KeyHint {
        key: "P",
        does: "back",
    },
    KeyHint {
        key: "Space",
        does: "play",
    },
    KeyHint {
        key: "?",
        does: "all keys",
    },
];

/// What lies over the screen and takes the keyboard while it does.
enum Overlay {
    Palette(Palette),
    Sheet,
}

/// The window's content: a sidebar, and beside it one screen at a time.
/// Matches is where a match is picked, the open match has a screen for each
/// way of looking at it, and Settings holds what is rarely needed.
pub(crate) struct Workspace {
    frame_loop: Entity<FrameLoop>,
    machine: Entity<MachinePanel>,
    frames: Entity<FramesPanel>,
    updates: Entity<UpdatesPanel>,
    shows: WindowContent,
    screen: Screen,
    /// The one card Settings shows.
    settings_part: SettingsPart,
    sidebar_collapsed: bool,
    theme: ThemeChoice,
    fonts: FontChoice,
    /// Where the keys go when no button or menu holds the focus.
    focus: FocusHandle,
    overlay: Option<Overlay>,
}

enum WindowContent {
    /// The window only runs the frame-time check, over the test scene.
    Check(Entity<ScenePanel>),
    Library(Box<Library>),
}

/// The panels that show the library, and the way to the thread behind them.
struct Library {
    store: StoreHandle,
    list: Entity<LibraryPanel>,
    replay: Entity<ReplayPanel>,
    review: Entity<ReviewPanel>,
    clips: Entity<ClipsPanel>,
    /// The Clips card of Settings.
    recording: Entity<RecordingPanel>,
    aim: Entity<AimPanel>,
    thresholds: Entity<ThresholdsPanel>,
    notes: Entity<NotesPanel>,
    focus: Entity<FocusPanel>,
    activity: Entity<ActivityPanel>,
    /// The Library card of Settings.
    folders: Entity<FoldersPanel>,
}

impl Library {
    /// The matches the list shows, and the radar images of their maps.
    fn show_matches(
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

    /// A match was opened: the replay takes it, and the panels that read
    /// the replay's match show their part of it.
    fn show_match(&self, opened: OpenedMatch, cx: &mut Context<Workspace>) {
        self.replay
            .update(cx, |replay, cx| replay.show_match(opened, cx));
        self.review.update(cx, ReviewPanel::show_match);
        self.clips.update(cx, ClipsPanel::show_match);
        self.notes.update(cx, NotesPanel::show_match);
    }

    /// Notes go beside the replay, the focus on its screen and over the
    /// review queue.
    fn show_clips_said(&self, said: String, cx: &mut Context<Workspace>) {
        let kept = said.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_said(kept, cx));
        self.clips.update(cx, |clips, cx| clips.show_said(said, cx));
    }

    fn show_recorder(&self, shown: RecorderShown, cx: &mut Context<Workspace>) {
        let kept = shown.clone();
        self.recording
            .update(cx, |recording, cx| recording.show_recorder(kept, cx));
        self.clips
            .update(cx, |clips, cx| clips.show_recorder(shown, cx));
    }

    fn show_user_data(&self, data: UserData, cx: &mut Context<Workspace>) {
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

    /// Whether a text box holds the keyboard, so single keys must rest.
    fn is_typing(&self, window: &Window, cx: &App) -> bool {
        self.notes.read(cx).is_typing(window, cx)
            || self.focus.read(cx).is_typing(window, cx)
            || self.list.read(cx).is_typing(window, cx)
    }

    fn show_settings(&self, settings: &Settings, cx: &mut Context<Workspace>) {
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

    fn show_imports(&self, imports: Vec<JobRow>, cx: &mut Context<Workspace>) {
        let kept = imports.clone();
        self.list.update(cx, |list, cx| list.show_imports(kept, cx));
        self.activity
            .update(cx, |activity, cx| activity.show_imports(imports, cx));
    }

    fn show_activity(&self, shown: ActivityShown, cx: &mut Context<Workspace>) {
        let game_replays = shown.game_replays.clone();
        self.folders.update(cx, |folders, cx| {
            folders.show_game_replays(game_replays, cx)
        });
        self.activity
            .update(cx, |activity, cx| activity.show_activity(shown, cx));
    }

    fn show_judgments(&self, judgments: Judgments, cx: &mut Context<Workspace>) {
        let kept = judgments.clone();
        self.list
            .update(cx, |list, cx| list.show_judgments(kept, cx));
        self.review
            .update(cx, |review, cx| review.show_judgments(judgments, cx));
    }

    fn show_catch_up(&self, shown: CatchUpShown, cx: &mut Context<Workspace>) {
        self.list
            .update(cx, |list, cx| list.show_catch_up(shown, cx));
    }

    /// The open match's flags were made again: every panel that shows
    /// them follows.
    fn show_retuned(&self, retuned: RetunedFindings, cx: &mut Context<Workspace>) {
        self.replay
            .update(cx, |replay, cx| replay.show_retuned(retuned, cx));
        self.review.update(cx, ReviewPanel::findings_changed);
        self.clips.update(cx, ClipsPanel::findings_changed);
        self.thresholds.update(cx, |_, cx| cx.notify());
    }

    /// The open match's map and score, as the sidebar and a screen title say them.
    fn match_name(&self, cx: &App) -> Option<MatchName> {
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

    /// The open match, for the panel to mark it among the newest.
    fn open_match_id(&self, cx: &App) -> Option<MatchId> {
        let shared = self.replay.read(cx).shared_replay();
        let shared = shared.borrow();
        Some(shared.as_ref()?.open().match_id)
    }

    fn shows_a_fight(&self, cx: &App) -> bool {
        let shared = self.replay.read(cx).shared_replay();
        let shared = shared.borrow();
        shared
            .as_ref()
            .is_some_and(|replay| replay.aim_view().is_some())
    }
}

struct MatchName {
    map: String,
    /// Rounds won by the team that started on one side, then the other.
    won: u16,
    lost: u16,
    rounds: usize,
}

impl Workspace {
    pub(crate) fn new(launch: &Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |workspace, window, cx| {
            style::show_theme(workspace.theme, window, cx);
        })
        .detach();
        let machine = start_machine_reading(cx);
        let window_id = window.window_handle().window_id();
        let frame_loop =
            cx.new(|_| FrameLoop::new(window_id, machine.clone(), launch.screen_pixels));
        cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();
        let shows = if launch.check_and_quit {
            // Started from a console, the window can open behind it.
            window.activate_window();
            frame_loop.update(cx, |frame_loop, cx| frame_loop.start_check(true, cx));
            WindowContent::Check(cx.new(|cx| ScenePanel::new(frame_loop.clone(), cx)))
        } else {
            WindowContent::Library(open_library(launch, &frame_loop, window, cx))
        };
        Self {
            machine: cx.new(|cx| MachinePanel::new(machine, cx)),
            frames: cx.new(|cx| FramesPanel::new(frame_loop.clone(), cx)),
            updates: cx.new(|_| UpdatesPanel::new()),
            frame_loop,
            shows,
            screen: Screen::Matches,
            settings_part: SettingsPart::Library,
            sidebar_collapsed: false,
            theme: ThemeChoice::System,
            fonts: FontChoice::default(),
            focus: keep_the_focus(window, cx),
            overlay: None,
        }
    }

    /// Passes on what the store thread said to the panel that shows it.
    fn told(&mut self, told: StoreEvent, cx: &mut Context<Self>) {
        let WindowContent::Library(library) = &self.shows else {
            return;
        };
        match told {
            StoreEvent::Matches { matches, art } => library.show_matches(matches, art, cx),
            StoreEvent::Imports(imports) => library.show_imports(imports, cx),
            StoreEvent::Activity(shown) => library.show_activity(*shown, cx),
            StoreEvent::Said(said) => library
                .list
                .update(cx, |list, cx| list.show_sentence(said, cx)),
            StoreEvent::Opened(opened) => {
                library.show_match(*opened, cx);
                self.show_screen(Screen::Review, cx);
            }
            StoreEvent::Settings(settings) => library.show_settings(&settings, cx),
            StoreEvent::RetunedFindings(retuned) => library.show_retuned(*retuned, cx),
            StoreEvent::CatchUp(shown) => library.show_catch_up(shown, cx),
            StoreEvent::UserData(data) => library.show_user_data(data, cx),
            StoreEvent::Clips(shown) => library
                .clips
                .update(cx, |clips, cx| clips.show_clips(*shown, cx)),
            StoreEvent::ClipsSaid(said) => library.show_clips_said(said, cx),
            StoreEvent::Recorder(shown) => library.show_recorder(shown, cx),
            StoreEvent::Judgments(judgments) => library.show_judgments(judgments, cx),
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
    }

    fn show_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        let leaves_settings = self.screen == Screen::Settings && screen != Screen::Settings;
        if let (true, WindowContent::Library(library)) = (leaves_settings, &self.shows) {
            // Thresholds moved there are final now: stored matches catch up.
            library.store.ask(StoreRequest::CatchUpNow);
        }
        self.screen = screen;
        cx.notify();
    }

    /// Shows the review list on one topic of flags, or on all of them.
    fn show_topic(&mut self, topic: Option<FlagTopic>, cx: &mut Context<Self>) {
        if let WindowContent::Library(library) = &self.shows {
            library
                .review
                .update(cx, |review, cx| review.show_topic(topic, cx));
        }
        self.show_screen(Screen::Review, cx);
    }

    /// Shows one card of Settings, or the one shown last.
    fn show_settings(&mut self, part: Option<SettingsPart>, cx: &mut Context<Self>) {
        if let Some(part) = part {
            self.settings_part = part;
        }
        self.show_screen(Screen::Settings, cx);
    }

    fn choose_theme(&mut self, theme: ThemeChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = theme;
        style::show_theme(theme, window, cx);
        cx.notify();
    }

    fn choose_fonts(&mut self, fonts: FontChoice, cx: &mut Context<Self>) {
        self.fonts = fonts;
        style::show_fonts(fonts, cx);
        cx.notify();
    }

    fn sidebar_item(
        &self,
        label: &'static str,
        icon: Ic,
        screen: Screen,
        cx: &Context<Self>,
    ) -> SidebarMenuItem {
        SidebarMenuItem::new(label)
            .icon(icon)
            .active(self.screen == screen)
            .on_click(cx.listener(move |workspace, _, _, cx| workspace.show_screen(screen, cx)))
    }

    /// The open match's own screens, with nothing over them: the match's
    /// card above already names it.
    fn match_group(
        &self,
        library: &Library,
        cx: &Context<Self>,
    ) -> Option<SidebarGroup<SidebarMenu>> {
        library.match_name(cx)?;
        let deaths = library.clips.read(cx).death_count();
        let clips = self.sidebar_item("Deaths & clips", Ic::Video, Screen::Deaths, cx);
        let notes = library
            .notes
            .read(cx)
            .moment_count()
            .filter(|count| *count > 0);
        let menu = SidebarMenu::new()
            .child(self.review_item(library, cx))
            .child(counted(clips, deaths.filter(|count| *count > 0)))
            .child(self.sidebar_item("Scoreboard", Ic::Table, Screen::Scoreboard, cx))
            .child(counted(
                self.sidebar_item("Notes", Ic::NotebookPen, Screen::Notes, cx),
                notes,
            ));
        Some(SidebarGroup::new("THIS MATCH").child(menu))
    }

    /// Review, with the topics of its flags under it while it is on show:
    /// each leads to the list on that topic alone.
    fn review_item(&self, library: &Library, cx: &Context<Self>) -> SidebarMenuItem {
        let review = library.review.read(cx);
        let on_show = (self.screen == Screen::Review).then(|| review.topic());
        let topics = TOPICS.iter().filter(|_| on_show.is_some()).map(|named| {
            let topic = named.topic;
            let item = SidebarMenuItem::new(named.label)
                .active(on_show == Some(Some(topic)))
                .on_click(
                    cx.listener(move |workspace, _, _, cx| workspace.show_topic(Some(topic), cx)),
                );
            counted(item, review.flag_count(Some(topic)))
        });
        let item = SidebarMenuItem::new("Review")
            .id("review")
            .icon(Ic::Inbox)
            .active(on_show == Some(None))
            .default_open(true)
            .on_click(cx.listener(|workspace, _, _, cx| workspace.show_topic(None, cx)))
            .children(topics);
        let Some(count) = review.flag_count(None) else {
            return item;
        };
        item.suffix(move |_, cx| style::count_badge(count, cx))
    }

    /// The newest matches in the library but the open one: one click
    /// opens another. Nothing while there are none.
    fn recent_group(
        &self,
        library: &Library,
        cx: &Context<Self>,
    ) -> Option<SidebarGroup<SidebarMenu>> {
        let open = library.open_match_id(cx);
        let rows: Vec<_> = library
            .list
            .read(cx)
            .matches()
            .iter()
            .filter(|row| Some(row.match_id) != open)
            .take(RECENT_MATCHES)
            .map(|row| {
                let (store, match_id) = (library.store.clone(), row.match_id);
                let (won, lost, day) = (row.score.team_a, row.score.team_b, short_day(row.added));
                SidebarMenuItem::new(map_title(&row.map))
                    .on_click(move |_, _, _| store.ask(StoreRequest::OpenMatch(match_id)))
                    .suffix(move |_, cx| {
                        style::row()
                            .gap_2()
                            .items_center()
                            .child(style::score(won, lost, cx).text_xs())
                            .child(style::note(day.clone(), cx).text_xs())
                    })
            })
            .collect();
        (!rows.is_empty())
            .then(|| SidebarGroup::new("RECENT").child(SidebarMenu::new().children(rows)))
    }

    /// The open match as a card: its map, score, day and how much of it
    /// is reviewed. With nothing open, a line saying how to open one.
    fn match_card(&self, library: &Library, cx: &Context<Self>) -> Div {
        let Some(name) = library.match_name(cx) else {
            return style::column()
                .w_full()
                .px_2()
                .pt_1()
                .gap_1()
                .child(style::fact_name("No match open", cx))
                .child(style::note("Pick one in Matches, or drop a demo here.", cx).text_xs());
        };
        let list = library.list.read(cx);
        let open = library.open_match_id(cx);
        let row = list.matches().iter().find(|row| Some(row.match_id) == open);
        let art = row.and_then(|row| list.map_art(&row.map));
        let day = row.map(|row| short_day(row.added));
        let judged = library.review.read(cx).judged_count();
        style::surface(cx)
            .w_full()
            .p_2()
            .gap_2()
            .flex()
            .flex_col()
            .child(card_head(&name, art, day, cx))
            .children(judged.map(|(judged, all)| judged_bar(judged, all, cx)))
    }

    /// The panel beside the rail: the open match and its screens, then the
    /// newest matches. It folds away whole; the rail stays.
    fn panel(&self, library: &Library, cx: &Context<Self>) -> impl IntoElement + use<> {
        Sidebar::new("sidebar")
            .w(PANEL_WIDTH)
            .collapsible(SidebarCollapsible::Offcanvas)
            .collapsed(self.sidebar_collapsed)
            .bg(style::background_color(cx))
            .header(self.match_card(library, cx))
            .children(self.match_group(library, cx))
            .children(self.recent_group(library, cx))
    }

    /// One of the app's places on the rail, marked while one of its
    /// screens is on show. A click goes to the first of them.
    fn rail_entry(&self, entry: &RailEntry, cx: &Context<Self>) -> Stateful<Div> {
        let to = entry.screens[0];
        rail_item(entry, entry.screens.contains(&self.screen), cx)
            .on_click(cx.listener(move |workspace, _, _, cx| workspace.show_screen(to, cx)))
    }

    /// The app's places, always on show: Matches (and the open match's
    /// screens under it), Focus and Activity at the top, the palette and
    /// Settings at the bottom.
    fn rail(&self, library: &Library, scale: f32, cx: &Context<Self>) -> Div {
        let busy = library.activity.read(cx).open_count() > 0;
        let [matches, focus, activity] = &RAIL_TOP;
        let search =
            rail_item(&RAIL_SEARCH, false, cx).on_click(cx.listener(|workspace, _, window, cx| {
                workspace.run(AppCommand::Palette, window, cx)
            }));
        let toggle = SidebarToggleButton::new()
            .collapsed(self.sidebar_collapsed)
            .on_click(cx.listener(|workspace, _, _, cx| workspace.toggle_sidebar(cx)));
        style::column()
            .w(RAIL_WIDTH)
            .h_full()
            .flex_none()
            .items_center()
            .py_3()
            .gap_1()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(div().pb_3().child(style::app_mark(scale)))
            .child(self.rail_entry(matches, cx))
            .child(self.rail_entry(focus, cx))
            .child(
                self.rail_entry(activity, cx)
                    .children(busy.then(|| busy_dot(cx))),
            )
            .child(div().flex_1())
            .child(search)
            .child(self.rail_entry(&RAIL_SETTINGS, cx))
            .child(div().pt_2().child(toggle))
    }

    /// The map with what moves it, the aim view under it while the moment
    /// on show is a fight, and one list beside them.
    fn match_screen(&self, library: &Library, list: SideList, cx: &Context<Self>) -> AnyElement {
        let Some(name) = library.match_name(cx) else {
            return nothing_open(cx).into_any_element();
        };
        let stage = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(library.replay.clone());
        let aim = library.shows_a_fight(cx).then(|| {
            style::surface(cx)
                .w_full()
                .h(AIM_DRAWER_HEIGHT)
                .flex_none()
                .overflow_hidden()
                .child(library.aim.clone())
        });
        let left = style::column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_4()
            .child(stage)
            .children(aim);
        let body = style::row()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_start()
            .child(left.p_4().pr_3())
            .child(side_column(library, list, cx));
        style::column()
            .size_full()
            .child(top_bar(&name, cx))
            .child(body)
            .into_any_element()
    }

    fn scoreboard_screen(&self, library: &Library, cx: &Context<Self>) -> AnyElement {
        let Some(name) = library.match_name(cx) else {
            return nothing_open(cx).into_any_element();
        };
        let table = style::column()
            .id("scoreboard-screen")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .items_center()
            .p_6()
            .child(
                style::surface(cx)
                    .w_full()
                    .max_w(TABLE_WIDTH)
                    .overflow_hidden()
                    .children(library.replay.read(cx).scoreboard(cx)),
            );
        style::column()
            .size_full()
            .child(top_bar(&name, cx))
            .child(table)
            .into_any_element()
    }

    fn theme_choice(&self, id: &'static str, theme: ThemeChoice, cx: &Context<Self>) -> AnyElement {
        let name = style::theme_choice_name(theme);
        style::choice_button(id, name, self.theme == theme)
            .on_click(cx.listener(move |workspace, _, window, cx| {
                workspace.choose_theme(theme, window, cx);
            }))
            .into_any_element()
    }

    /// The three looks to choose from, the one in use marked.
    fn theme_row(&self, cx: &Context<Self>) -> Div {
        let themes = style::row()
            .gap_1()
            .child(self.theme_choice("theme-system", ThemeChoice::System, cx))
            .child(self.theme_choice("theme-cream", ThemeChoice::Cream, cx))
            .child(self.theme_choice("theme-night", ThemeChoice::Night, cx));
        style::row()
            .w_full()
            .items_center()
            .justify_between()
            .child(style::fact_value("Theme", cx))
            .child(themes)
    }

    /// The typefaces to choose from, the ones in use marked.
    fn font_row(&self, cx: &Context<Self>) -> Div {
        let choices = FONT_CHOICES.iter().map(|fonts| {
            let fonts = *fonts;
            style::font_choice_button(fonts, self.fonts == fonts)
                .on_click(cx.listener(move |workspace, _, _, cx| workspace.choose_fonts(fonts, cx)))
        });
        style::row()
            .w_full()
            .items_center()
            .justify_between()
            .child(style::fact_value("Font", cx))
            .child(style::row().gap_1().children(choices))
    }

    fn recording(&self) -> Option<Entity<RecordingPanel>> {
        let WindowContent::Library(library) = &self.shows else {
            return None;
        };
        Some(library.recording.clone())
    }

    fn folders(&self) -> Option<Entity<FoldersPanel>> {
        let WindowContent::Library(library) = &self.shows else {
            return None;
        };
        Some(library.folders.clone())
    }

    fn thresholds(&self) -> Option<Entity<ThresholdsPanel>> {
        let WindowContent::Library(library) = &self.shows else {
            return None;
        };
        Some(library.thresholds.clone())
    }

    /// What is rarely needed: where demos come from, clips, the
    /// thresholds, the look, how this PC handles the app, and updates.
    /// One card at a time, under a tab for each.
    fn settings_screen(&self, cx: &Context<Self>) -> AnyElement {
        let part = self.settings_part;
        let card = settings_card(cx);
        let card = match part {
            SettingsPart::Library => card.children(self.folders()),
            SettingsPart::Clips => card.children(self.recording()),
            SettingsPart::Thresholds => card.children(self.thresholds()),
            SettingsPart::Appearance => card.child(self.theme_row(cx)).child(self.font_row(cx)),
            SettingsPart::ThisPc => card.child(self.machine.clone()),
            SettingsPart::Performance => card.child(self.frames.clone()),
            SettingsPart::Updates => card.child(self.updates.clone()),
        };
        let page = style::column()
            .w_full()
            .max_w(SETTINGS_WIDTH)
            .gap_5()
            .child(style::title("Settings", cx))
            .child(self.settings_tabs(cx))
            .child(card);
        style::column()
            .id("settings-screen")
            .size_full()
            .overflow_y_scroll()
            .px_10()
            .py_8()
            .items_center()
            .child(page)
            .into_any_element()
    }

    /// A tab for each card of Settings, the one on show underlined.
    fn settings_tabs(&self, cx: &Context<Self>) -> Div {
        let tabs = SETTINGS_PARTS.iter().map(|named| {
            let part = named.part;
            let on_show = self.settings_part == part;
            let (text, line) = if on_show {
                (style::text_color(cx), cx.theme().primary)
            } else {
                (style::quiet_color(cx), gpui_kit::transparent_black())
            };
            let under_pointer = style::text_color(cx);
            div()
                .id(named.label)
                .px_3()
                .py_2()
                .mb(px(-1.))
                .border_b_2()
                .border_color(line)
                .text_color(text)
                .when(on_show, |tab| tab.font_weight(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .hover(move |tab| tab.text_color(under_pointer))
                .on_click(
                    cx.listener(move |workspace, _, _, cx| workspace.show_settings(Some(part), cx)),
                )
                .child(named.label)
        });
        style::row()
            .w_full()
            .gap_1()
            .border_b_1()
            .border_color(style::line_color(cx))
            .children(tabs)
    }

    /// The frame-time check's own window: the test scene, and beside it the
    /// two panels that say how this PC handles it.
    fn check_screen(&self, scene: &Entity<ScenePanel>, cx: &Context<Self>) -> Div {
        let frame_loop = self.frame_loop.clone();
        let label = if frame_loop.read(cx).is_playing() {
            "Pause"
        } else {
            "Play"
        };
        let play = style::quiet_button("play-pause", label).on_click(move |_, _, cx| {
            frame_loop.update(cx, |frame_loop, cx| frame_loop.toggle_playing(cx));
        });
        let side = style::column()
            .id("check-side")
            .w(CHECK_SIDE_WIDTH)
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .p_5()
            .gap_4()
            .child(style::row().child(play))
            .child(self.machine.clone())
            .child(self.frames.clone());
        style::row()
            .size_full()
            .child(div().flex_1().min_w_0().h_full().child(scene.clone()))
            .child(side)
    }

    /// The note that a new match is ready, low in the window's right corner
    /// over every screen.
    fn arrival_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let list = self.library()?.list.clone();
        let note = list.read(cx).arrival_note(list.clone(), cx)?;
        Some(div().absolute().bottom_6().right_6().occlude().child(note))
    }

    /// The palette or the sheet of keys over a veil. A click on the veil
    /// puts it away.
    /// The clip player, while it is full screen: over the whole window.
    fn full_clips_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let player = self.library()?.replay.read(cx).full_clip_player(cx)?;
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(style::background_color(cx))
                .occlude()
                .child(player),
        )
    }

    fn overlay_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let card = match self.overlay.as_ref()? {
            Overlay::Palette(palette) => div().w(PALETTE_WIDTH).child(palette.element(cx)),
            Overlay::Sheet => key_sheet(cx),
        };
        let veil = style::column()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .items_center()
            .pt(OVERLAY_TOP)
            .bg(style::overlay_color(cx))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|workspace, _, window, cx| workspace.close_overlay(window, cx)),
            );
        Some(
            veil.child(
                card.shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            ),
        )
    }

    fn library_screens(&self, library: &Library, scale: f32, cx: &Context<Self>) -> Div {
        let screen = match self.screen {
            Screen::Matches => library.list.clone().into_any_element(),
            Screen::Activity => library.activity.clone().into_any_element(),
            Screen::Review => self.match_screen(library, SideList::Flags, cx),
            Screen::Deaths => self.match_screen(library, SideList::Deaths, cx),
            Screen::Scoreboard => self.scoreboard_screen(library, cx),
            Screen::Notes => self.match_screen(library, SideList::Notes, cx),
            Screen::Focus => library.focus.clone().into_any_element(),
            Screen::Settings => self.settings_screen(cx),
        };
        style::row()
            .size_full()
            .child(self.rail(library, scale, cx))
            .child(self.panel(library, cx))
            .child(div().flex_1().min_w_0().h_full().child(screen))
    }
}

/// The list that belongs to the screen, under the match's name and over
/// the keys that work here.
fn side_column(library: &Library, list: SideList, cx: &App) -> Div {
    let list = match list {
        SideList::Deaths => library.clips.clone().into_any_element(),
        SideList::Flags => library.review.clone().into_any_element(),
        SideList::Notes => library.notes.clone().into_any_element(),
    };
    let hints = MATCH_HINTS
        .iter()
        .map(|hint| style::key_hint(hint.key, hint.does, cx));
    style::column()
        .w(SIDE_COLUMN_WIDTH)
        .h_full()
        .flex_none()
        .border_l_1()
        .border_color(style::line_color(cx))
        .child(div().flex_1().min_h_0().w_full().p_4().child(list))
        .child(
            style::row()
                .w_full()
                .px_4()
                .py_2()
                .gap_3()
                .flex_wrap()
                .border_t_1()
                .border_color(style::line_color(cx))
                .children(hints),
        )
}

/// The bar over a match's screens: where the user is, the map, the score
/// and how long the match was. Every screen of a match has the same one.
fn top_bar(name: &MatchName, cx: &App) -> Div {
    style::row()
        .w_full()
        .h(TOP_BAR_HEIGHT)
        .flex_none()
        .px_5()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(style::line_color(cx))
        .child(style::note("Matches  /", cx))
        .child(style::fact_name(name.map.clone(), cx))
        .child(style::score(name.won, name.lost, cx))
        .child(style::note(format!("{} rounds", name.rounds), cx))
}

/// The card under Settings' tabs. Its tab names it.
fn settings_card(cx: &App) -> Div {
    style::surface(cx).w_full().p_5().flex().flex_col().gap_3()
}

fn nothing_open(cx: &App) -> Div {
    style::column()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .child(style::subtitle("No match open", cx))
        .child(style::note("Pick a match, or drop a demo here.", cx))
}

/// The library's panels, with the demos named on the command line asked
/// for and the workspace following what they show.
fn open_library(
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
    // The sidebar and the aim drawer follow what the replay has open.
    cx.observe(&library.replay, |_, _, cx| cx.notify()).detach();
    // The sidebar counts what the two lists hold.
    cx.observe(&library.review, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.clips, |_, _, cx| cx.notify()).detach();
    cx.observe(&library.activity, |_, _, cx| cx.notify())
        .detach();
    // The note that a new match is ready is drawn over every screen.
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
    Library {
        list: cx.new(|_| LibraryPanel::new(store.clone())),
        review: cx.new(|cx| ReviewPanel::new(replay.clone(), store.clone(), cx)),
        clips: cx.new(|cx| ClipsPanel::new(replay.clone(), store.clone(), cx)),
        recording: cx.new(|_| RecordingPanel::new(store.clone())),
        aim: cx.new(|cx| AimPanel::new(replay.clone(), cx)),
        thresholds: cx
            .new(|cx| ThresholdsPanel::new(replay.read(cx).shared_replay(), store.clone(), cx)),
        notes: cx.new(|cx| NotesPanel::new(replay.clone(), store.clone(), cx)),
        focus: cx.new(|_| FocusPanel::new(store.clone())),
        activity: cx.new(|_| ActivityPanel::new(store.clone())),
        folders: cx.new(|_| FoldersPanel::new(store.clone())),
        replay,
        store,
    }
}

/// Gives the window a place for the focus, and brings the focus back to it
/// when the button that held it leaves the screen. A key binding only
/// reaches the screen while the focus is inside it.
fn keep_the_focus(window: &mut Window, cx: &mut Context<Workspace>) -> FocusHandle {
    let focus = cx.focus_handle();
    focus.focus(window, cx);
    cx.on_focus_lost(window, |workspace, window, cx| {
        workspace.focus.clone().focus(window, cx);
    })
    .detach();
    focus
}

/// A sidebar entry with the size of its list beside it, once that is known.
fn counted(item: SidebarMenuItem, count: Option<usize>) -> SidebarMenuItem {
    let Some(count) = count else {
        return item;
    };
    item.suffix(move |_, cx| style::count(count, cx))
}

/// A place on the rail: its icon over its name, tinted while it is on show.
fn rail_item(entry: &RailEntry, on_show: bool, cx: &App) -> Stateful<Div> {
    let (tint, text) = if on_show {
        (style::tint_color(cx), style::text_color(cx))
    } else {
        (gpui_kit::transparent_black(), style::quiet_color(cx))
    };
    let under_pointer = style::tint_color(cx);
    style::column()
        .id(entry.id)
        .relative()
        .w(RAIL_ITEM_WIDTH)
        .pt_2()
        .pb_1p5()
        .gap_1()
        .items_center()
        .rounded(cx.theme().radius_lg)
        .bg(tint)
        .text_color(text)
        .cursor_pointer()
        .hover(move |item| item.bg(under_pointer))
        .child(style::icon(entry.icon, text).size_5())
        .child(div().text_size(RAIL_LABEL_SIZE).child(entry.label))
}

/// The dot on Activity while an import waits, runs or failed.
fn busy_dot(cx: &App) -> Div {
    div()
        .absolute()
        .top_1()
        .right(px(12.))
        .size(px(7.))
        .rounded_full()
        .bg(cx.theme().primary)
}

/// The top of the open match's card: the map's tile, its name and score,
/// and the day and length under them.
fn card_head(
    name: &MatchName,
    art: Option<std::sync::Arc<gpui_kit::RenderImage>>,
    day: Option<String>,
    cx: &App,
) -> Div {
    let meta = match day {
        Some(day) => format!("{day} · {} rounds", name.rounds),
        None => format!("{} rounds", name.rounds),
    };
    let title = style::row()
        .w_full()
        .justify_between()
        .child(style::fact_name(name.map.clone(), cx))
        .child(style::score(name.won, name.lost, cx).text_sm());
    style::row()
        .w_full()
        .gap_2()
        .items_center()
        .child(map_thumb(art, MATCH_CARD_THUMB, cx).rounded(cx.theme().radius))
        .child(
            style::column()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(style::note(meta, cx).text_xs()),
        )
}

/// How much of the open match is reviewed, as a bar and in words.
fn judged_bar(judged: usize, all: usize, cx: &App) -> Div {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a match has a few hundred flags at most"
    )]
    let part = if all == 0 {
        1.0
    } else {
        judged as f32 / all as f32
    };
    let fill = if judged >= all {
        style::good_color(cx)
    } else {
        style::flag_color(cx)
    };
    let bar = div()
        .w_full()
        .h(px(4.))
        .rounded(px(2.))
        .bg(style::line_color(cx))
        .child(div().h_full().rounded(px(2.)).w(relative(part)).bg(fill));
    let words = if all == 0 {
        "Nothing flagged".to_owned()
    } else if judged >= all {
        "All judged".to_owned()
    } else {
        format!("{judged} of {all} judged")
    };
    style::column()
        .w_full()
        .gap_1()
        .child(bar)
        .child(style::note(words, cx).text_xs())
}

fn listen_to_the_store(
    mut told: UnboundedReceiver<StoreEvent>,
    window: &Window,
    cx: &mut Context<Workspace>,
) {
    cx.spawn_in(window, async move |workspace, cx| {
        // The loop ends when the store thread does, or when the window is gone.
        while let Ok(told) = told.recv().await {
            let shown = workspace.update(cx, |workspace, cx| workspace.told(told, cx));
            if shown.is_err() {
                return;
            }
        }
    })
    .detach();
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        let typing = match &self.shows {
            WindowContent::Library(library) => library.is_typing(window, cx),
            WindowContent::Check(_) => false,
        };
        let window = style::column()
            .id("workspace")
            .relative()
            .size_full()
            .bg(style::background_color(cx))
            .text_color(style::text_color(cx))
            .track_focus(&self.focus)
            .key_context(self.key_context(typing))
            .on_action(cx.listener(Self::run_shortcut));
        let window = match &self.shows {
            WindowContent::Check(scene) => window.child(self.check_screen(scene, cx)),
            WindowContent::Library(library) => {
                let store = library.store.clone();
                window
                    .on_drop(move |dropped: &ExternalPaths, _, _| {
                        store.ask(StoreRequest::ImportDemos(dropped.paths().to_vec()));
                    })
                    .child(self.library_screens(library, scale, cx))
            }
        };
        window
            .children(self.arrival_layer(cx))
            .children(self.full_clips_layer(cx))
            .children(self.overlay_layer(cx))
    }
}
