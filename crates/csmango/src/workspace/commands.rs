use csmango_engine::{FlagTopic, ListStep, MatchId, PlaybackCommand, map_title, place_after};
use gpui_kit::{Context, KeyContext, PathPromptOptions, SharedString, Window};

use super::home::LISTED_MATCHES;
use super::{Library, Overlay, SETTINGS_PARTS, Screen, TOPICS, WindowContent, Workspace};
use crate::keys::{
    AppCommand, ClipsCommand, ReviewCommand, Run, SHORTCUTS, Scope, context, keys_now,
    scope_context, scope_name, scopes_on, works_anywhere,
};
use crate::palette::{Palette, PaletteEntry, PaletteGroup};
use crate::panels::{ClipsPanel, PeeksPanel, ReplayPanel, ReviewPanel, SPEEDS, speed_label};
use crate::store_thread::StoreRequest;
use crate::style::{self, FONT_CHOICES, ThemeChoice};

const PALETTE_SCOPES: [Scope; 7] = [
    Scope::Review,
    Scope::Deaths,
    Scope::Peeks,
    Scope::Match,
    Scope::List,
    Scope::Window,
    Scope::Anywhere,
];

const LOOKS: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Cream, ThemeChoice::Night];

const NO_FILE_DIALOG: &str = "File picker failed. Drop the demo here.";

fn entry(label: impl Into<SharedString>, run: AppCommand) -> PaletteEntry {
    PaletteEntry {
        label: label.into(),
        keys: None,
        run,
    }
}

fn key_entries(scope: Scope) -> Vec<PaletteEntry> {
    SHORTCUTS
        .iter()
        .filter(|shortcut| shortcut.scope == scope)
        .filter(|shortcut| !matches!(shortcut.run, AppCommand::Palette | AppCommand::Close))
        .map(|shortcut| PaletteEntry {
            label: shortcut.does.into(),
            keys: keys_now(shortcut).into_iter().next(),
            run: shortcut.run,
        })
        .collect()
}

fn settings_entries() -> Vec<PaletteEntry> {
    let parts = SETTINGS_PARTS.iter().map(|named| {
        entry(
            format!("Settings: {}", named.label),
            AppCommand::Settings(named.part),
        )
    });
    let looks = LOOKS.iter().map(|look| {
        let name = style::theme_choice_name(*look);
        entry(format!("Theme: {name}"), AppCommand::Look(*look))
    });
    let fonts = FONT_CHOICES.iter().map(|fonts| {
        let name = style::font_choice_name(*fonts);
        entry(format!("Font: {name}"), AppCommand::Fonts(*fonts))
    });
    parts.chain(looks).chain(fonts).collect()
}

const NO_CLIP_TO_FILL: &str = "No clip is playing to fill the window.";

impl Workspace {
    pub(super) fn library(&self) -> Option<&Library> {
        match &self.shows {
            WindowContent::Library(library) => Some(library),
            WindowContent::Check(_) => None,
        }
    }

    /// The library a command acts on. A command runs only in a library
    /// window: `run_shortcut` checks, and the palette and the sidebar are
    /// made only there.
    fn shown_library(&self) -> &Library {
        self.library()
            .expect("commands run only in a window that shows the library")
    }

    fn live_scopes(&self) -> &'static [Scope] {
        if self.library().is_none() {
            return &[];
        }
        scopes_on(self.screen)
    }

    pub(super) fn key_context(&self) -> KeyContext {
        let mut tags = KeyContext::default();
        match &self.overlay {
            Some(Overlay::Palette(_)) => tags.add(context::PALETTE),
            Some(Overlay::Sheet) => tags.add(context::SHEET),
            None => {
                let live = self.live_scopes().iter();
                live.filter_map(|scope| scope_context(*scope))
                    .for_each(|tag| tags.add(tag));
            }
        }
        tags
    }

    pub(super) fn run_shortcut(&mut self, run: &Run, window: &mut Window, cx: &mut Context<Self>) {
        if self.library().is_none() {
            return;
        }
        if run.0 == AppCommand::Close && holds_a_text_box(window) {
            return self.leave_the_text_box(window, cx);
        }
        // The key is text to a text box, or a letter over a menu: theirs.
        if typed_keys_are_taken(window) && !works_anywhere(run.0) {
            return cx.propagate();
        }
        self.run(run.0, window, cx);
    }

    /// The text box has had its Esc and let it go on: leaving the box is
    /// what is left of it, so the screen's keys work again.
    fn leave_the_text_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn run(&mut self, what: AppCommand, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            AppCommand::Go(Screen::Settings) => self.show_settings(None, cx),
            AppCommand::Go(screen) => self.show_screen(screen, cx),
            AppCommand::Settings(part) => self.show_settings(Some(part), cx),
            AppCommand::Sidebar => self.toggle_sidebar(cx),
            AppCommand::Palette => self.toggle_palette(window, cx),
            AppCommand::KeySheet => self.toggle_key_sheet(window, cx),
            AppCommand::Close => self.close_what_is_open(window, cx),
            AppCommand::AddDemos => self.add_demos(window, cx),
            AppCommand::Look(theme) => self.choose_theme(theme, cx),
            AppCommand::Fonts(fonts) => self.choose_fonts(fonts, cx),
            AppCommand::OpenMatch(match_id) => self.open_match(match_id),
            AppCommand::Row(step) => self.step_row(step, window, cx),
            AppCommand::OpenRow => self.open_row(cx),
            AppCommand::Playback(command) => self.play(command, cx),
            AppCommand::Players => self.toggle_players(cx),
            AppCommand::Loop => self
                .shown_library()
                .replay
                .update(cx, ReplayPanel::toggle_loop),
            AppCommand::Zoom => self
                .shown_library()
                .replay
                .update(cx, ReplayPanel::toggle_zoom),
            AppCommand::Bookmark => self.shown_library().notes.read(cx).bookmark_here(),
            AppCommand::Review(what) => self.run_in_review(what, cx),
            AppCommand::Clips(what) => self.run_in_clips(what, window, cx),
        }
    }

    pub(crate) fn run_from_palette(
        &mut self,
        what: AppCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overlay(window, cx);
        self.run(what, window, cx);
    }

    pub(crate) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn close_what_is_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        } else {
            self.shown_library()
                .replay
                .update(cx, |replay, cx| replay.close_what_lies_over(window, cx));
        }
    }

    fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Some(Overlay::Palette(_))) {
            self.close_overlay(window, cx);
            return;
        }
        let groups = self.palette_groups(cx);
        self.overlay = Some(Overlay::Palette(Palette::open(groups, window, cx)));
        cx.notify();
    }

    fn toggle_key_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Some(Overlay::Sheet)) {
            self.close_overlay(window, cx);
            return;
        }
        self.overlay = Some(Overlay::Sheet);
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    pub(super) fn add_demos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        let store = self.shown_library().store.clone();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        self.show_screen(Screen::Matches, cx);
        cx.spawn(async move |workspace, cx| match picked.await {
            Ok(Ok(None)) => {}
            Ok(Ok(Some(demos))) => store.ask(StoreRequest::ImportDemos(demos)),
            Ok(Err(_)) | Err(_) => {
                let _gone = workspace.update(cx, Self::say_no_file_dialog);
            }
        })
        .detach();
    }

    fn say_no_file_dialog(&mut self, cx: &mut Context<Self>) {
        self.shown_library().list.update(cx, |list, cx| {
            list.show_sentence(NO_FILE_DIALOG.to_owned(), cx)
        });
    }

    fn open_match(&self, match_id: MatchId) {
        self.shown_library()
            .store
            .ask(StoreRequest::OpenMatch(match_id));
    }

    fn step_row(&mut self, step: ListStep, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen == Screen::Home {
            return self.step_home_row(step, cx);
        }
        let library = self.shown_library();
        if self.screen == Screen::Deaths && library.replay.read(cx).full_clip_player(cx).is_some() {
            library
                .clips
                .update(cx, |clips, cx| clips.step_and_play(step, window, cx));
            return;
        }
        match self.screen {
            Screen::Matches => library.list.update(cx, |list, cx| list.step(step, cx)),
            Screen::Review => library
                .review
                .update(cx, |review, cx| review.step(step, cx)),
            Screen::Deaths => library.clips.update(cx, |clips, cx| clips.step(step, cx)),
            Screen::Peeks => library.peeks.update(cx, |peeks, cx| peeks.step(step, cx)),
            Screen::Home
            | Screen::Activity
            | Screen::Scoreboard
            | Screen::Notes
            | Screen::Focus
            | Screen::Settings => {}
        }
    }

    fn step_home_row(&mut self, step: ListStep, cx: &mut Context<Self>) {
        let listed = self.shown_library().list.read(cx).matches().len();
        self.home_row = place_after(self.home_row, step, listed.min(LISTED_MATCHES));
        cx.notify();
    }

    fn open_row(&self, cx: &mut Context<Self>) {
        let library = self.shown_library();
        let home_row = self
            .home_row
            .and_then(|place| library.list.read(cx).matches().get(place));
        match self.screen {
            Screen::Home => match home_row {
                Some(row) => self.open_match(row.match_id),
                None => library.list.read(cx).open_up_next(cx),
            },
            Screen::Matches => library.list.read(cx).open_highlighted(),
            Screen::Review => library.review.update(cx, ReviewPanel::replay_selected),
            Screen::Deaths => library.clips.update(cx, ClipsPanel::replay_selected),
            Screen::Peeks => library.peeks.update(cx, PeeksPanel::replay_selected),
            Screen::Activity
            | Screen::Scoreboard
            | Screen::Notes
            | Screen::Focus
            | Screen::Settings => {}
        }
    }

    fn play(&self, command: PlaybackCommand, cx: &mut Context<Self>) {
        self.shown_library()
            .replay
            .update(cx, |replay, cx| replay.command(command, cx));
    }

    fn toggle_players(&self, cx: &mut Context<Self>) {
        self.shown_library()
            .replay
            .update(cx, ReplayPanel::toggle_players);
    }

    fn run_in_review(&mut self, what: ReviewCommand, cx: &mut Context<Self>) {
        let review = self.shown_library().review.clone();
        self.show_screen(Screen::Review, cx);
        match what {
            ReviewCommand::Judge(verdict) => {
                review.update(cx, |review, cx| review.judge_selected(verdict, cx));
            }
            ReviewCommand::ShowAll => review.update(cx, ReviewPanel::list_all),
            ReviewCommand::OneAtATime => review.update(cx, ReviewPanel::toggle_one_at_a_time),
            ReviewCommand::NextTopic => {
                let next = topic_after(review.read(cx).topic());
                review.update(cx, |review, cx| review.show_topic(next, cx));
            }
            ReviewCommand::Topic(topic) => {
                review.update(cx, |review, cx| review.show_topic(topic, cx))
            }
            ReviewCommand::Filter(filter) => {
                review.update(cx, |review, cx| review.set_filter(filter, cx));
            }
            ReviewCommand::ThisIsMe => review.update(cx, ReviewPanel::say_this_is_me),
            ReviewCommand::Undo => review.update(cx, ReviewPanel::undo_last),
        }
    }

    fn run_in_clips(&mut self, what: ClipsCommand, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.shown_library();
        let (clips, replay) = (library.clips.clone(), library.replay.clone());
        if what == ClipsCommand::FullScreen {
            let filled = replay.update(cx, |replay, cx| replay.toggle_full_clips(window, cx));
            if !filled {
                self.show_said(NO_CLIP_TO_FILL.to_owned(), cx);
            }
            return;
        }
        self.show_screen(Screen::Deaths, cx);
        match what {
            ClipsCommand::Record => clips.update(cx, ClipsPanel::record),
            ClipsCommand::WatchInGame => clips.read(cx).watch_selected(),
            ClipsCommand::FullScreen => {}
        }
    }

    fn palette_groups(&self, cx: &Context<Self>) -> Vec<PaletteGroup> {
        let library = self.shown_library();
        let has_match = library.match_name(cx).is_some();
        let live = self.live_scopes();
        let group_of = |scope: Scope| {
            let keys = live.contains(&scope).then(|| key_entries(scope));
            let mut entries = keys.unwrap_or_default();
            if has_match {
                entries.extend(self.unkeyed_entries(scope, library, cx));
            }
            PaletteGroup {
                name: scope_name(scope),
                entries,
            }
        };
        let (on_screen, elsewhere): (Vec<Scope>, Vec<Scope>) = PALETTE_SCOPES
            .iter()
            .partition(|scope| live.contains(scope));
        let matches = PaletteGroup {
            name: "Matches",
            entries: match_entries(library, cx),
        };
        let settings = PaletteGroup {
            name: "Settings",
            entries: settings_entries(),
        };
        let mut groups = Vec::with_capacity(PALETTE_SCOPES.len() + 2);
        let (matches_first, matches_later) = if self.screen == Screen::Matches {
            (Some(matches), None)
        } else {
            (None, Some(matches))
        };
        groups.extend(matches_first);
        groups.extend(on_screen.into_iter().map(group_of));
        groups.extend(elsewhere.into_iter().map(group_of));
        groups.extend(matches_later);
        groups.push(settings);
        groups.retain(|group| !group.entries.is_empty());
        groups
    }

    fn unkeyed_entries(
        &self,
        scope: Scope,
        library: &Library,
        cx: &Context<Self>,
    ) -> Vec<PaletteEntry> {
        match scope {
            Scope::Review => review_entries(library, cx),
            Scope::Deaths => vec![
                entry("Record clips", AppCommand::Clips(ClipsCommand::Record)),
                entry(
                    "Watch death in CS2",
                    AppCommand::Clips(ClipsCommand::WatchInGame),
                ),
            ],
            Scope::Match => self.speed_entries(),
            Scope::Anywhere | Scope::Window | Scope::List | Scope::Peeks | Scope::Sheet => {
                Vec::new()
            }
        }
    }

    /// The replay's speeds, on a screen that shows the replay.
    fn speed_entries(&self) -> Vec<PaletteEntry> {
        if !self.live_scopes().contains(&Scope::Match) {
            return Vec::new();
        }
        let speeds = SPEEDS.map(|speed| {
            entry(
                format!("Speed {}", speed_label(speed)),
                AppCommand::Playback(PlaybackCommand::SetSpeed(speed)),
            )
        });
        speeds.into()
    }
}

/// The Kit's own names for its text box and its menu, on the path from
/// the window to whatever holds the keyboard.
const TEXT_BOX: &str = "Input";
const TAKES_TYPED_KEYS: [&str; 2] = [TEXT_BOX, "PopupMenu"];

/// Asked when a key arrives, of the tree the key is sent through, so it
/// holds for every text box and menu there is and for the first key after
/// one opens.
fn typed_keys_are_taken(window: &Window) -> bool {
    let holding = window.context_stack();
    holding
        .iter()
        .any(|context| TAKES_TYPED_KEYS.iter().any(|taker| context.contains(taker)))
}

fn holds_a_text_box(window: &Window) -> bool {
    let holding = window.context_stack();
    holding.iter().any(|context| context.contains(TEXT_BOX))
}

fn topic_after(topic: Option<FlagTopic>) -> Option<FlagTopic> {
    let Some(topic) = topic else {
        return TOPICS.first().map(|named| named.topic);
    };
    let place = TOPICS.iter().position(|named| named.topic == topic)?;
    TOPICS.get(place + 1).map(|named| named.topic)
}

fn review_entries(library: &Library, cx: &Context<Workspace>) -> Vec<PaletteEntry> {
    let review = library.review.read(cx);
    let all = entry(
        "Topic: All flags",
        AppCommand::Review(ReviewCommand::Topic(None)),
    );
    let topics = TOPICS.iter().map(|named| {
        let to = ReviewCommand::Topic(Some(named.topic));
        entry(format!("Topic: {}", named.label), AppCommand::Review(to))
    });
    let filters = review
        .filter_choices(cx)
        .into_iter()
        .map(|(label, filter)| entry(label, AppCommand::Review(ReviewCommand::Filter(filter))));
    let me = review
        .can_say_this_is_me(cx)
        .then(|| entry("This is me", AppCommand::Review(ReviewCommand::ThisIsMe)));
    [all]
        .into_iter()
        .chain(topics)
        .chain(filters)
        .chain(me)
        .collect()
}

fn match_entries(library: &Library, cx: &Context<Workspace>) -> Vec<PaletteEntry> {
    let rows = library.list.read(cx).matches().iter();
    let me = library.user.read(cx).settings().my_steam_id;
    rows.map(|row| {
        let ((ours, theirs), map) = (row.score_shown(me), map_title(&row.map));
        let label = format!("Open {map} {ours} : {theirs}");
        entry(label, AppCommand::OpenMatch(row.match_id))
    })
    .collect()
}
