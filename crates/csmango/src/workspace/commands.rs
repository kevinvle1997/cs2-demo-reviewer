//! What the keys and the palette ask of the window. A key and a palette
//! line that do the same thing end in the same arm of `run`.

use csmango_engine::{FlagTopic, ListStep, MatchId, PlaybackCommand, map_title};
use csmango_feature_review::Step;
use gpui_kit::{Context, KeyContext, PathPromptOptions, SharedString, Window};

use super::{Library, Overlay, SETTINGS_PARTS, Screen, TOPICS, WindowContent, Workspace};
use crate::keys::{
    AppCommand, ClipsCommand, ReviewCommand, Run, SHORTCUTS, SPEEDS, Scope, context, scope_context,
    scope_name, scopes_on,
};
use crate::palette::{Palette, PaletteEntry, PaletteGroup};
use crate::panels::{ClipsPanel, ReplayPanel, ReviewPanel};
use crate::store_thread::StoreRequest;
use crate::style::{self, FONT_CHOICES, ThemeChoice};

/// The scopes in the order the palette lists them: what is about the screen
/// on show first, what is always there last.
const PALETTE_SCOPES: [Scope; 6] = [
    Scope::Review,
    Scope::Deaths,
    Scope::Match,
    Scope::List,
    Scope::Window,
    Scope::Anywhere,
];

const LOOKS: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Cream, ThemeChoice::Night];

/// What the app says when the system has no way to show a file dialog.
const NO_FILE_DIALOG: &str = "Couldn't open the file picker. Drop the demo here instead.";

fn queue_step(step: ListStep) -> Step {
    match step {
        ListStep::Next => Step::Next,
        ListStep::Previous => Step::Previous,
    }
}

/// A palette line with no key of its own.
fn entry(label: impl Into<SharedString>, run: AppCommand) -> PaletteEntry {
    PaletteEntry {
        label: label.into(),
        keys: None,
        run,
    }
}

/// The lines of the keys that work in a scope, each with its first key.
/// The two that open and close the palette itself are left out.
fn key_entries(scope: Scope) -> Vec<PaletteEntry> {
    SHORTCUTS
        .iter()
        .filter(|shortcut| shortcut.scope == scope)
        .filter(|shortcut| !matches!(shortcut.run, AppCommand::Palette | AppCommand::Close))
        .map(|shortcut| PaletteEntry {
            label: shortcut.does.into(),
            keys: shortcut.keys.first().copied(),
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

impl Workspace {
    pub(super) fn library(&self) -> Option<&Library> {
        match &self.shows {
            WindowContent::Library(library) => Some(library),
            WindowContent::Check(_) => None,
        }
    }

    /// The scopes whose keys work on the screen on show.
    fn live_scopes(&self) -> &'static [Scope] {
        if self.library().is_none() {
            return &[];
        }
        scopes_on(self.screen)
    }

    /// The tags the keys are matched against. While something lies over the
    /// screen the screen's own keys rest, so a letter typed in the palette
    /// is only a letter.
    pub(super) fn key_context(&self, typing: bool) -> KeyContext {
        let mut tags = KeyContext::default();
        if typing {
            // A note being typed takes letters as the palette does.
            tags.add(context::PALETTE);
            return tags;
        }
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

    /// Every key of the table lands here.
    pub(super) fn run_shortcut(&mut self, run: &Run, window: &mut Window, cx: &mut Context<Self>) {
        if self.library().is_some() {
            self.run(run.0, window, cx);
        }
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
            AppCommand::Look(theme) => self.choose_theme(theme, window, cx),
            AppCommand::Fonts(fonts) => self.choose_fonts(fonts, cx),
            AppCommand::OpenMatch(match_id) => self.open_match(match_id),
            AppCommand::Row(step) => self.step_row(step, window, cx),
            AppCommand::OpenRow => self.open_row(cx),
            AppCommand::Playback(command) => self.play(command, cx),
            AppCommand::Players => self.toggle_players(cx),
            AppCommand::Loop => {
                if let Some(library) = self.library() {
                    library.replay.update(cx, ReplayPanel::toggle_loop);
                }
            }
            AppCommand::Zoom => {
                if let Some(library) = self.library() {
                    library.replay.update(cx, ReplayPanel::toggle_zoom);
                }
            }
            AppCommand::Bookmark => {
                if let Some(library) = self.library() {
                    library.notes.read(cx).bookmark_here();
                }
            }
            AppCommand::Review(what) => self.run_in_review(what, cx),
            AppCommand::Clips(what) => self.run_in_clips(what, window, cx),
        }
    }

    /// A line of the palette was chosen: the palette goes, then the line
    /// is done as its key would do it.
    pub(crate) fn run_from_palette(
        &mut self,
        what: AppCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overlay(window, cx);
        self.run(what, window, cx);
    }

    /// Puts away the palette or the sheet of keys and gives the keyboard
    /// back to the screen.
    pub(crate) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn close_what_is_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        } else if let Some(library) = self.library() {
            library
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

    /// Asks the system for demo files and imports the ones picked.
    fn add_demos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        let Some(store) = self.library().map(|library| library.store.clone()) else {
            return;
        };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        self.show_screen(Screen::Matches, cx);
        cx.spawn(async move |workspace, cx| {
            match picked.await {
                // Nothing picked is the user's own answer.
                Ok(Ok(None)) => {}
                Ok(Ok(Some(demos))) => store.ask(StoreRequest::ImportDemos(demos)),
                Ok(Err(_)) | Err(_) => {
                    // A window that closed in the meantime has no one to tell.
                    let _gone = workspace.update(cx, Self::say_no_file_dialog);
                }
            }
        })
        .detach();
    }

    fn say_no_file_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(library) = self.library() {
            library.list.update(cx, |list, cx| {
                list.show_sentence(NO_FILE_DIALOG.to_owned(), cx)
            });
        }
    }

    fn open_match(&self, match_id: MatchId) {
        if let Some(library) = self.library() {
            library.store.ask(StoreRequest::OpenMatch(match_id));
        }
    }

    /// Steps through the list of the screen on show.
    fn step_row(&self, step: ListStep, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        // In full screen N and P go from clip to clip.
        if self.screen == Screen::Deaths && library.replay.read(cx).clips_are_full(cx) {
            library
                .clips
                .update(cx, |clips, cx| clips.step_and_play(step, window, cx));
            return;
        }
        match self.screen {
            Screen::Matches => library.list.update(cx, |list, cx| list.step(step, cx)),
            Screen::Review => library
                .review
                .update(cx, |review, cx| review.step(queue_step(step), cx)),
            Screen::Deaths => library.clips.update(cx, |clips, cx| clips.step(step, cx)),
            Screen::Activity
            | Screen::Scoreboard
            | Screen::Notes
            | Screen::Focus
            | Screen::Settings => {}
        }
    }

    /// Opens the match the keyboard is on, or plays the picked flag or
    /// death again.
    fn open_row(&self, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        match self.screen {
            Screen::Matches => library.list.read(cx).open_highlighted(),
            Screen::Review => library.review.update(cx, ReviewPanel::replay_selected),
            Screen::Deaths => library.clips.update(cx, ClipsPanel::replay_selected),
            Screen::Activity
            | Screen::Scoreboard
            | Screen::Notes
            | Screen::Focus
            | Screen::Settings => {}
        }
    }

    fn play(&self, command: PlaybackCommand, cx: &mut Context<Self>) {
        if let Some(library) = self.library() {
            library
                .replay
                .update(cx, |replay, cx| replay.command(command, cx));
        }
    }

    fn toggle_players(&self, cx: &mut Context<Self>) {
        if let Some(library) = self.library() {
            library.replay.update(cx, ReplayPanel::toggle_players);
        }
    }

    /// Does something to the flags, on the Review screen: asked from
    /// elsewhere through the palette, Review is shown first.
    fn run_in_review(&mut self, what: ReviewCommand, cx: &mut Context<Self>) {
        let Some(review) = self.library().map(|library| library.review.clone()) else {
            return;
        };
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
            ReviewCommand::ThisIsMe => review.read(cx).say_this_is_me(),
            ReviewCommand::Undo => review.update(cx, ReviewPanel::undo_last),
        }
    }

    fn run_in_clips(&mut self, what: ClipsCommand, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        let (clips, replay) = (library.clips.clone(), library.replay.clone());
        if what == ClipsCommand::FullScreen {
            replay.update(cx, |replay, cx| replay.toggle_full_clips(window, cx));
            return;
        }
        self.show_screen(Screen::Deaths, cx);
        match what {
            ClipsCommand::Record => clips.update(cx, ClipsPanel::record),
            ClipsCommand::WatchInGame => clips.read(cx).watch_selected(),
            ClipsCommand::FullScreen => {}
        }
    }

    /// What the palette offers, made as it opens. First what the screen on
    /// show is for: on Matches the matches themselves, elsewhere the keys
    /// of the screen. Then the open match's other commands, then every
    /// match, then Settings.
    fn palette_groups(&self, cx: &Context<Self>) -> Vec<PaletteGroup> {
        let Some(library) = self.library() else {
            return Vec::new();
        };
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

    /// What a scope can do to the open match that no key does.
    fn unkeyed_entries(
        &self,
        scope: Scope,
        library: &Library,
        cx: &Context<Self>,
    ) -> Vec<PaletteEntry> {
        match scope {
            Scope::Review => review_entries(library, cx),
            Scope::Deaths => vec![
                entry(
                    "Record this match's clips",
                    AppCommand::Clips(ClipsCommand::Record),
                ),
                entry(
                    "Watch death in CS2",
                    AppCommand::Clips(ClipsCommand::WatchInGame),
                ),
            ],
            Scope::Match if self.screen.plays_the_match() => SPEEDS
                .iter()
                .map(|(speed, name)| {
                    entry(
                        *name,
                        AppCommand::Playback(PlaybackCommand::SetSpeed(*speed)),
                    )
                })
                .collect(),
            Scope::Match | Scope::Anywhere | Scope::Window | Scope::List | Scope::Sheet => {
                Vec::new()
            }
        }
    }
}

/// The topic T goes to from a topic: all flags, then each topic in the
/// sidebar's order, then all flags again.
fn topic_after(topic: Option<FlagTopic>) -> Option<FlagTopic> {
    let Some(topic) = topic else {
        return TOPICS.first().map(|named| named.topic);
    };
    let place = TOPICS.iter().position(|named| named.topic == topic)?;
    TOPICS.get(place + 1).map(|named| named.topic)
}

/// The topics and the two filters of the flags, and "This is me" while the
/// flags on show are someone else's.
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
        .filter_choices()
        .into_iter()
        .map(|(label, filter)| entry(label, AppCommand::Review(ReviewCommand::Filter(filter))));
    let me = review
        .can_say_this_is_me()
        .then(|| entry("This is me", AppCommand::Review(ReviewCommand::ThisIsMe)));
    [all]
        .into_iter()
        .chain(topics)
        .chain(filters)
        .chain(me)
        .collect()
}

/// Every match in the library, to open by its map and score.
fn match_entries(library: &Library, cx: &Context<Workspace>) -> Vec<PaletteEntry> {
    let rows = library.list.read(cx).matches().iter();
    rows.map(|row| {
        let (map, score) = (map_title(&row.map), row.score);
        let label = format!("Open {map} {} : {}", score.team_a, score.team_b);
        entry(label, AppCommand::OpenMatch(row.match_id))
    })
    .collect()
}
