use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

mod filters;

use csmango_driver_os::utc_offset_at;
use csmango_engine::{
    FlagMark, FocusProgress, FocusSuggestion, Habit, ImportStage, JobRow, JobState, JudgedCounts,
    Language, ListStep, MatchEnd, MatchId, MatchQuery, MatchRow, MeFound, MyFlags, MyRecord,
    PlayerLine, RetryWhen, SettingsChange, SteamId, focus_progress, map_title, matches_shown,
    my_record, place_after, recurring_habits, short_day, suggest_focus, up_next, words_in,
};
use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, EventEmitter,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Render, RenderImage,
    ScrollStrategy, Stateful, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Subscription, UniformListScrollHandle, Window, div, img, px, uniform_list,
};

use super::FaceitPanel;
use crate::keys::{AppCommand, Scope, key_in, with_key};
use crate::radar_image::decode_small_then;
use crate::space;
use crate::store_thread::{CatchUpShown, FaceitShown, StoreHandle, StoreRequest};
use crate::style::TypeScale as _;
use crate::style::{self, Ic};
use crate::user_state::{JudgmentsChanged, SettingsChanged, UserState};
use filters::{SORT_ADDED, SORT_ADR, SORT_FLAGS, SORT_KD, SORT_MAP, SORT_RESULT, SortColumn};

const SENTENCES_SHOWN: usize = 3;
/// The table's columns after the map, which takes what is left. Room for
/// "13 : 16" and for the longest numbers, so the columns line up.
const RESULT_COLUMN_WIDTH: f32 = 100.0;
const KD_COLUMN_WIDTH: f32 = 80.0;
const ADR_COLUMN_WIDTH: f32 = 70.0;
const FLAGS_COLUMN_WIDTH: f32 = 60.0;
const REVIEWED_COLUMN_WIDTH: f32 = 110.0;
/// Room for "Mirage" on one line in the smallest window; a longer name or
/// date is cut short there rather than wrapped a letter to a line.
const MAP_COLUMN_LEAST_WIDTH: f32 = 90.0;
const PROGRESS_BAR_WIDTH: f32 = 56.0;
const END_CHIP_SIZE: f32 = 20.0;
const ENDS_SHOWN: usize = 10;
const THUMB_SIZE: f32 = 36.0;
/// The map art and its 12 px above and below, then the rule under it; every
/// row is this tall, so the list knows its height before drawing it.
const MATCH_ROW_HEIGHT: f32 = 64.0;
const ARRIVAL_SHOWN_FOR: std::time::Duration = std::time::Duration::from_secs(20);
const THUMB_ZOOM: f32 = 1.5;

pub(crate) struct LibraryPanel {
    store: StoreHandle,
    matches: Option<Vec<MatchRow>>,
    imports: Vec<JobRow>,
    said: Vec<String>,
    catch_up: CatchUpShown,
    highlighted: Option<usize>,
    scroll: UniformListScrollHandle,
    query: MatchQuery,
    shown: Vec<usize>,
    search: Option<Entity<InputState>>,
    _typed: Option<Subscription>,
    map_art: BTreeMap<String, Arc<RenderImage>>,
    user: Entity<UserState>,
    marks: Vec<FlagMark>,
    /// Worked out when a mark or a judgment changes, since every row of
    /// every list reads it at every draw.
    judged: JudgedCounts,
    arrived: Option<(MatchId, u32)>,
    arrivals: u32,
    faceit: Entity<FaceitPanel>,
    reading: LibraryReading,
}

/// What the user's flags across the library say, worked out at the first
/// draw that asks for it after a change and not at every draw: Home and
/// Focus draw at each hover, key and cursor blink, and at 5,000 matches a
/// reading walks 100,000 marks. One reading is kept, and it is forgotten
/// at every change of what it is worked out from: the matches, the marks,
/// and the user's settings, judgments and habits.
#[derive(Debug, Default, PartialEq)]
struct LibraryReading {
    habits: OnceCell<Vec<Habit>>,
    suggestion: OnceCell<Option<FocusSuggestion>>,
    progress: OnceCell<Option<FocusProgress>>,
}

impl LibraryReading {
    fn forget(&mut self) {
        let Self {
            habits,
            suggestion,
            progress,
        } = self;
        drop(habits.take());
        drop(suggestion.take());
        drop(progress.take());
    }
}

impl LibraryPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        store.ask(StoreRequest::ListMatches);
        cx.observe(&user, |list, _, cx| {
            list.reading.forget();
            cx.notify();
        })
        .detach();
        cx.subscribe(&user, |list, _, _: &JudgmentsChanged, cx| {
            list.count_judged(cx)
        })
        .detach();
        cx.subscribe(&user, |list, user, changed: &SettingsChanged, cx| {
            if user.read(cx).settings().my_steam_id != changed.before.my_steam_id {
                list.refresh_shown(cx);
            }
        })
        .detach();
        let faceit = cx.new(|cx| FaceitPanel::new(user.clone(), store.clone(), cx));
        Self {
            faceit,
            store,
            matches: None,
            imports: Vec::new(),
            said: Vec::new(),
            catch_up: CatchUpShown::default(),
            highlighted: None,
            scroll: UniformListScrollHandle::new(),
            query: MatchQuery::default(),
            shown: Vec::new(),
            search: None,
            _typed: None,
            map_art: BTreeMap::new(),
            user,
            marks: Vec::new(),
            judged: JudgedCounts::default(),
            arrived: None,
            arrivals: 0,
            reading: LibraryReading::default(),
        }
    }

    /// The user's habits across the library, most often first.
    pub(crate) fn my_habits(&self, cx: &App) -> &[Habit] {
        self.reading.habits.get_or_init(|| {
            self.my_flags(cx)
                .map(|flags| recurring_habits(&flags))
                .unwrap_or_default()
        })
    }

    pub(crate) fn focus_suggestion(&self, cx: &App) -> Option<&FocusSuggestion> {
        self.reading
            .suggestion
            .get_or_init(|| {
                let flags = self.my_flags(cx)?;
                suggest_focus(&flags, &words_in(Language::English))
            })
            .as_ref()
    }

    /// How the current focus goes, if there is one.
    pub(crate) fn focus_progress(&self, cx: &App) -> Option<&FocusProgress> {
        self.reading
            .progress
            .get_or_init(|| {
                let flags = self.my_flags(cx)?;
                let focus = self.user.read(cx).habits().current()?;
                focus_progress(&flags, focus)
            })
            .as_ref()
    }

    pub(crate) fn show_marks(&mut self, marks: Vec<FlagMark>, cx: &mut Context<Self>) {
        self.marks = marks;
        self.count_judged(cx);
        cx.notify();
    }

    fn count_judged(&mut self, cx: &App) {
        self.judged = JudgedCounts::of(&self.marks, self.user.read(cx).judgments());
        self.reading.forget();
    }

    /// How many of the user's flags in each match have a verdict.
    pub(crate) fn judged(&self) -> &JudgedCounts {
        &self.judged
    }

    /// The user's flags across the library; `None` until the user is known.
    pub(crate) fn my_flags<'a>(&'a self, cx: &'a App) -> Option<MyFlags<'a>> {
        let user = self.user.read(cx);
        Some(MyFlags {
            rows: self.matches(),
            marks: &self.marks,
            judgments: user.judgments(),
            me: user.settings().my_steam_id?,
        })
    }

    fn me(&self, cx: &App) -> Option<SteamId> {
        self.user.read(cx).settings().my_steam_id
    }

    pub(crate) fn matches(&self) -> &[MatchRow] {
        self.matches.as_deref().unwrap_or_default()
    }

    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        self.highlighted = place_after(self.highlighted, step, self.shown.len());
        if let Some(place) = self.highlighted {
            self.scroll.scroll_to_item(place, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn shown_row(&self, place: usize) -> Option<&MatchRow> {
        self.matches().get(*self.shown.get(place)?)
    }

    fn refresh_shown(&mut self, cx: &App) {
        self.shown = matches_shown(self.matches(), &self.query, self.me(cx));
        self.highlighted = None;
    }

    pub(crate) fn open_up_next(&self, cx: &App) {
        let Some(rows) = self.matches.as_deref() else {
            return;
        };
        let next = up_next(rows, self.me(cx), &self.judged).and_then(|next| rows.get(next.row));
        if let Some(row) = next {
            self.store.ask(StoreRequest::OpenMatch(row.match_id));
        }
    }

    pub(crate) fn open_highlighted(&self) {
        let place = self.highlighted.unwrap_or_default();
        let row = self.shown_row(place);
        if let Some(row) = row {
            self.store.ask(StoreRequest::OpenMatch(row.match_id));
        }
    }

    pub(crate) fn show_catch_up(&mut self, catch_up: CatchUpShown, cx: &mut Context<Self>) {
        self.catch_up = catch_up;
        cx.notify();
    }

    fn catch_up_note(&self, cx: &Context<Self>) -> Option<Div> {
        let CatchUpShown { left, stage } = self.catch_up;
        if left == 0 {
            return None;
        }
        let matches = if left == 1 { "match" } else { "matches" };
        let doing = stage.map_or("waiting", stage_name);
        let text = format!("Updating {left} {matches} ({doing}).");
        Some(
            style::row()
                .gap(space::S8)
                .items_center()
                .child(style::spinner())
                .child(style::note(text, cx)),
        )
    }

    pub(crate) fn show_map_art(&mut self, art: Vec<(String, Vec<u8>)>, cx: &mut Context<Self>) {
        if art.is_empty() {
            return;
        }
        decode_small_then(art, cx, |list, decoded, cx| {
            list.map_art.extend(decoded);
            cx.notify();
        });
    }

    pub(crate) fn show_matches(&mut self, matches: Vec<MatchRow>, cx: &mut Context<Self>) {
        let new = self.matches.as_ref().and_then(|before| {
            let known: HashSet<MatchId> = before.iter().map(|old| old.match_id).collect();
            let newest = matches
                .iter()
                .filter(|row| !known.contains(&row.match_id))
                .max_by_key(|row| row.added)?;
            Some(newest.match_id)
        });
        self.matches = Some(matches);
        self.reading.forget();
        self.refresh_shown(cx);
        if let Some(match_id) = new {
            self.say_arrived(match_id, cx);
        }
        cx.notify();
    }

    fn say_arrived(&mut self, match_id: MatchId, cx: &mut Context<Self>) {
        self.arrivals += 1;
        let this_one = self.arrivals;
        self.arrived = Some((match_id, this_one));
        cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(ARRIVAL_SHOWN_FOR).await;
            let _gone = panel.update(cx, |panel, cx| {
                if panel.arrived.is_some_and(|(_, shown)| shown == this_one) {
                    panel.arrived = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn dismiss_arrival(&mut self, cx: &mut Context<Self>) {
        self.arrived = None;
        cx.notify();
    }

    pub(crate) fn arrival_note(&self, panel: Entity<Self>, cx: &App) -> Option<Div> {
        let (match_id, _) = self.arrived?;
        let row = self.matches().iter().find(|row| row.match_id == match_id)?;
        let (store, map) = (self.store.clone(), map_title(&row.map));
        let closer = panel.clone();
        let text = match row.line_of(self.me(cx)) {
            Some(line) if line.flags > 0 => {
                format!(
                    "{map} is ready. {} to look at.",
                    style::plural(line.flags, "flag", "flags")
                )
            }
            _ => format!("{map} is ready."),
        };
        let review = style::small(style::main_button("arrival-review", "Review")).on_click(
            move |_, _, cx| {
                store.ask(StoreRequest::OpenMatch(match_id));
                panel.update(cx, |panel, cx| panel.dismiss_arrival(cx));
            },
        );
        let close = style::small_icon_button("arrival-close", Ic::X, "Dismiss")
            .on_click(move |_, _, cx| closer.update(cx, |panel, cx| panel.dismiss_arrival(cx)));
        Some(
            style::floating(cx)
                .flex()
                .flex_row()
                .items_center()
                .gap(space::S12)
                .pl(space::S16)
                .pr(space::S8)
                .py(space::S8)
                .child(map_thumb(self.map_art(&row.map), THUMB_SIZE))
                .child(div().small_text().child(text))
                .child(review)
                .child(close),
        )
    }

    fn who_line(&self, cx: &Context<Self>) -> Option<Div> {
        let settings = self.user.read(cx).settings();
        let how = settings.me_found?;
        let text = match (how, &settings.me_name) {
            (MeFound::SteamSignIn, Some(name)) => {
                format!("Reviewing as {name} (Steam).")
            }
            (MeFound::SteamSignIn, None) => "Reviewing as your Steam account.".to_owned(),
            (MeFound::InEveryMatch, _) => "Reviewing as the player in all your demos.".to_owned(),
        };
        let (store, user) = (self.store.clone(), self.user.clone());
        let not_me =
            style::small(style::ghost_button("not-me", "Not you?")).on_click(move |_, _, cx| {
                user.update(cx, |user, cx| {
                    user.change_settings(SettingsChange::NotMe, &store, cx);
                });
            });
        Some(
            style::row()
                .gap(space::S8)
                .items_center()
                .child(style::note(text, cx))
                .child(not_me),
        )
    }

    pub(crate) fn show_faceit(&mut self, shown: FaceitShown, cx: &mut Context<Self>) {
        self.faceit.update(cx, |faceit, cx| faceit.show(shown, cx));
    }

    pub(crate) fn show_imports(&mut self, imports: Vec<JobRow>, cx: &mut Context<Self>) {
        self.imports = imports;
        cx.notify();
    }

    /// A sentence said again is not shown twice: a line added above the
    /// list moves the rows under the pointer.
    pub(crate) fn show_sentence(&mut self, said: String, cx: &mut Context<Self>) {
        if self.said.contains(&said) {
            return;
        }
        self.said.push(said);
        let extra = self.said.len().saturating_sub(SENTENCES_SHOWN);
        self.said.drain(..extra);
        cx.notify();
    }

    fn dismiss_sentence(&mut self, place: usize, cx: &mut Context<Self>) {
        if place < self.said.len() {
            self.said.remove(place);
        }
        cx.notify();
    }

    fn said_lines(&self, cx: &Context<Self>) -> Vec<Div> {
        let line = |(place, said): (usize, &String)| {
            let close = style::small_icon_button(("dismiss-said", place), Ic::X, "Dismiss")
                .on_click(cx.listener(move |panel, _, _, cx| panel.dismiss_sentence(place, cx)));
            style::row()
                .items_center()
                .gap(space::S8)
                .child(style::said_note(said.clone(), cx).flex_1())
                .child(close)
        };
        self.said.iter().enumerate().map(line).collect()
    }

    fn drop_card(cx: &Context<Self>) -> Div {
        style::surface(cx)
            .w_full()
            .py(space::S48)
            .border_dashed()
            .flex()
            .flex_col()
            .items_center()
            .gap(space::S8)
            .child(style::large_icon(Ic::Upload, style::quiet_color(cx)))
            .child(style::fact_name("Drop a demo here", cx))
            .child(style::note("Anywhere on this window.", cx))
    }

    pub(crate) fn map_art(&self, map: &str) -> Option<Arc<RenderImage>> {
        self.map_art.get(map).cloned()
    }

    fn match_row(&self, place: usize, row: &MatchRow, cx: &Context<Self>) -> Stateful<Div> {
        let (store, match_id) = (self.store.clone(), row.match_id);
        let under_pointer = style::tint_color(cx);
        let line = match_list_row(("match", place), cx);
        let line = if self.highlighted == Some(place) {
            line.bg(under_pointer)
        } else {
            line
        };
        let name = style::column()
            .flex_1()
            .min_w(px(MAP_COLUMN_LEAST_WIDTH))
            .child(style::fact_name(map_title(&row.map), cx).truncate())
            .child(style::note(match_note(row), cx).caption_text().truncate());
        line.cursor_pointer()
            .hover(move |row| row.bg(under_pointer))
            .child(map_thumb(self.map_art(&row.map), THUMB_SIZE))
            .child(name)
            .children(self.result_cells(row, cx))
            .child(style::icon(Ic::ChevronRight, style::quiet_color(cx)))
            .on_click(move |_, _, _| store.ask(StoreRequest::OpenMatch(match_id)))
    }

    fn result_cells(&self, row: &MatchRow, cx: &Context<Self>) -> Vec<Div> {
        let Some(line) = row.line_of(self.me(cx)) else {
            let score = match_score(row, cx);
            return vec![
                cell(RESULT_COLUMN_WIDTH).child(score),
                cell(KD_COLUMN_WIDTH).child(dash(cx)),
                cell(ADR_COLUMN_WIDTH).child(dash(cx)),
                cell(FLAGS_COLUMN_WIDTH).child(dash(cx)),
                cell(REVIEWED_COLUMN_WIDTH).child(dash(cx)),
            ];
        };
        let flags = style::digits(line.flags.to_string(), cx).small_text();
        let flags = if line.flags > 0 {
            flags.text_color(style::flag_color(cx))
        } else {
            flags.text_color(style::quiet_color(cx))
        };
        let judged = self.judged.in_match(row.match_id, line.steam_id);
        vec![
            cell(RESULT_COLUMN_WIDTH).child(result(row, line, cx)),
            cell(KD_COLUMN_WIDTH).child(kills_deaths(line.kills.into(), line.deaths.into(), cx)),
            cell(ADR_COLUMN_WIDTH).child(style::digits(adr_text(line.adr()), cx).small_text()),
            cell(FLAGS_COLUMN_WIDTH).child(flags),
            cell(REVIEWED_COLUMN_WIDTH).child(reviewed(judged, line.flags, cx)),
        ]
    }

    fn table_head(&self, cx: &Context<Self>) -> Div {
        let head = |column: SortColumn, width: f32| cell(width).child(self.sort_head(column, cx));
        style::row()
            .w_full()
            .px(space::S16)
            .py(space::S8)
            .gap(space::S12)
            .items_center()
            .border_b_1()
            .border_color(style::line_color(cx))
            .bg(style::background_color(cx))
            .child(div().w(px(THUMB_SIZE)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(px(MAP_COLUMN_LEAST_WIDTH))
                    .child(self.sort_head(SORT_MAP, cx)),
            )
            .child(head(SORT_RESULT, RESULT_COLUMN_WIDTH))
            .child(head(SORT_KD, KD_COLUMN_WIDTH))
            .child(head(SORT_ADR, ADR_COLUMN_WIDTH))
            .child(head(SORT_FLAGS, FLAGS_COLUMN_WIDTH))
            .child(head(SORT_ADDED, REVIEWED_COLUMN_WIDTH))
            .child(div().w(space::S16).flex_none())
    }

    fn rows_in_sight(&self, cx: &Context<Self>) -> gpui_kit::UniformList {
        let line = style::line_color(cx);
        let draw = cx.processor(move |panel, range: std::ops::Range<usize>, _, cx| {
            let row = |place| {
                let row = panel.shown_row(place)?;
                let drawn = panel.match_row(place, row, cx);
                // The card's own edge closes the last row.
                let last = place + 1 == panel.shown.len();
                Some(if last {
                    drawn
                } else {
                    drawn.border_b_1().border_color(line)
                })
            };
            range.filter_map(row).collect::<Vec<_>>()
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "a library holds thousands of matches, far under f32's exact range"
        )]
        let all_rows = MATCH_ROW_HEIGHT * self.shown.len() as f32;
        uniform_list("match-rows", self.shown.len(), draw)
            .track_scroll(&self.scroll)
            .h(px(all_rows))
            .flex_shrink(1.)
            .min_h_0()
            .w_full()
    }

    fn list(&self, cx: &Context<Self>) -> Stateful<Div> {
        let body = if self.shown.is_empty() {
            div()
                .p(space::S24)
                .child(style::note("No matches. Clear the filters.", cx))
                .into_any_element()
        } else {
            self.rows_in_sight(cx).into_any_element()
        };
        // The card is as tall as its rows, up to the page's bottom, where
        // they scroll: a frame round an empty half page was a box of nothing.
        style::surface(cx)
            .id("match-list")
            .w_full()
            .flex_shrink(1.)
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.table_head(cx))
            .child(body)
    }

    fn head(&self, cx: &Context<Self>) -> Div {
        let count = self.matches.as_ref().map_or(0, Vec::len);
        style::row()
            .w_full()
            .items_center()
            .gap(space::S12)
            .child(style::title("Matches", cx))
            .children((count > 0).then(|| style::count(count, cx).small_text()))
            .child(div().flex_1())
            .child(
                style::small(style::quiet_button("matches-add-demos", "Add demos"))
                    .icon(style::button_icon(Ic::Plus))
                    .tooltip(with_key(
                        "Add demos",
                        key_in(Scope::Anywhere, AppCommand::AddDemos),
                    ))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(AddDemosAsked))),
            )
    }

    fn record(&self, cx: &Context<Self>) -> Option<Div> {
        let matches = self
            .matches
            .as_deref()
            .filter(|matches| !matches.is_empty())?;
        let Some(record) = my_record(matches, self.me(cx), &self.judged) else {
            return Some(style::note(
                "Press This is me in Review to see your stats.",
                cx,
            ));
        };
        Some(
            style::row()
                .w_full()
                .gap(space::S12)
                .child(ends_tile(&record, cx))
                .child(tile(
                    kills_deaths(record.kills, record.deaths, cx).title_text(),
                    "Kills – deaths".to_owned(),
                    cx,
                ))
                .child(tile(
                    style::digits(adr_text(record.adr()), cx).title_text(),
                    "ADR".to_owned(),
                    cx,
                ))
                .child(tile(
                    style::digits(record.to_review.to_string(), cx).title_text(),
                    "Flags to review".to_owned(),
                    cx,
                )),
        )
    }

    fn imports_note(&self, cx: &mut Context<Self>) -> Option<Div> {
        // The index keeps no finished import, so every job listed is open.
        let open = &self.imports;
        if open.is_empty() {
            return None;
        }
        let counts = ImportCounts::of(open);
        let text = counts.text();
        let lead = if counts.failed > 0 {
            style::icon(Ic::TriangleAlert, style::warn_color(cx)).into_any_element()
        } else if counts.going > 0 {
            style::spinner().into_any_element()
        } else {
            style::icon(Ic::Clock, style::quiet_color(cx)).into_any_element()
        };
        let open_activity = style::small(style::ghost_button("open-activity", "Open Activity"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ShowActivity)));
        Some(
            style::row()
                .gap(space::S8)
                .items_center()
                .child(lead)
                .child(style::note(text, cx))
                .child(open_activity),
        )
    }

    fn body(&self, cx: &Context<Self>) -> AnyElement {
        let Some(matches) = &self.matches else {
            return style::note("Loading…", cx).into_any_element();
        };
        match (matches.is_empty(), self.imports.is_empty()) {
            (true, true) => Self::drop_card(cx).into_any_element(),
            (true, false) => {
                style::note("Matches show up here as they import.", cx).into_any_element()
            }
            (false, _) => self.list(cx).into_any_element(),
        }
    }
}

pub(crate) struct ShowActivity;

impl EventEmitter<ShowActivity> for LibraryPanel {}

pub(crate) struct AddDemosAsked;

impl EventEmitter<AddDemosAsked> for LibraryPanel {}

/// The open imports by what they wait for. One that waits for a newer
/// build is not being imported, and nothing happens to it until then.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ImportCounts {
    going: usize,
    for_update: usize,
    failed: usize,
}

impl ImportCounts {
    fn of(jobs: &[JobRow]) -> Self {
        let count = |kind: ImportKind| {
            jobs.iter()
                .filter(|job| import_kind(&job.state) == kind)
                .count()
        };
        Self {
            going: count(ImportKind::Going),
            for_update: count(ImportKind::ForUpdate),
            failed: count(ImportKind::Failed),
        }
    }

    fn text(self) -> String {
        let demos = |count: usize| style::plural(count, "demo", "demos");
        let going = (self.going > 0).then(|| format!("Importing {}.", demos(self.going)));
        let for_update = match self.for_update {
            0 => None,
            1 => Some("1 demo waits for an update.".to_owned()),
            count => Some(format!("{count} demos wait for an update.")),
        };
        let failed = match (self.failed, self.going + self.for_update) {
            (0, _) => None,
            (failed, 0) => Some(format!("{} could not be imported.", demos(failed))),
            (failed, _) => Some(format!("{} failed.", demos(failed))),
        };
        let parts: Vec<String> = [going, for_update, failed].into_iter().flatten().collect();
        parts.join(" ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImportKind {
    Going,
    ForUpdate,
    Failed,
}

fn import_kind(state: &JobState) -> ImportKind {
    match state {
        JobState::Failed { .. } => ImportKind::Failed,
        JobState::Waiting {
            until: RetryWhen::NewerApp { .. },
            ..
        } => ImportKind::ForUpdate,
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Done { .. }
        | JobState::Waiting {
            until: RetryWhen::Time { .. },
            ..
        } => ImportKind::Going,
    }
}

impl LibraryPanel {
    /// Only with a FACEIT key: an empty view would still take a gap.
    fn faceit_list(&self, cx: &App) -> Option<Entity<FaceitPanel>> {
        let has_key = self.user.read(cx).settings().faceit.api_key.is_some();
        has_key.then(|| self.faceit.clone())
    }
}

impl Render for LibraryPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = self.filters(window, cx);
        let said = self.said_lines(cx);
        let page = style::column()
            .h_full()
            .child(self.head(cx))
            .children(self.who_line(cx))
            .children(self.record(cx))
            .children(self.catch_up_note(cx))
            .children(said)
            .children(self.imports_note(cx))
            .children(self.faceit_list(cx))
            .children(filters)
            .child(self.body(cx));
        style::page_frame(page, space::PAGE_WIDTH)
    }
}

fn tile(value: Div, label: String, cx: &App) -> Div {
    style::surface(cx)
        .flex_1()
        .min_w_0()
        .px(space::S16)
        .py(space::S12)
        .flex()
        .flex_col()
        .gap(space::S4)
        .child(value.font_weight(gpui_kit::FontWeight::SEMIBOLD))
        .child(style::note(label, cx).caption_text())
}

fn ends_tile(record: &MyRecord, cx: &App) -> Div {
    let mut value = style::row()
        .gap(space::S4)
        .items_center()
        .child(style::digits(record.won.to_string(), cx).title_text())
        .child(
            style::digits("–".to_owned(), cx)
                .title_text()
                .text_color(style::quiet_color(cx)),
        )
        .child(style::digits(record.lost.to_string(), cx).title_text());
    if record.tied > 0 {
        let tied = format!("{} tied", record.tied);
        value = value.child(style::note(tied, cx).caption_text().ml(space::S4));
    }
    let ends = record.ends.iter().take(ENDS_SHOWN).rev();
    let chips = style::row().gap(space::S4).children(ends.map(|end| {
        div()
            .size(px(8.0))
            .flex_none()
            .rounded(style::RADIUS_SM)
            .bg(end_colour(*end, cx))
    }));
    let head = style::row()
        .items_center()
        .gap(space::S12)
        .child(value)
        .child(div().flex_1())
        .child(chips);
    tile(head, "Won – lost".to_owned(), cx)
}

/// The day the match was played, or added when that is not known, on the
/// user's own calendar.
pub(crate) fn played_on(row: &MatchRow) -> String {
    let at = row.listed_at();
    short_day(at, utc_offset_at(at))
}

/// What tells one match from another in the list: its day, said as the
/// day it was added when the demo's file time is not known, and the name
/// of the file it came from.
fn match_note(row: &MatchRow) -> String {
    let day = match row.played {
        Some(_) => played_on(row),
        None => format!("Added {}", played_on(row)),
    };
    let from = row.file_name.as_deref().unwrap_or(&row.map);
    format!("{day} · {from}")
}

fn cell(width: f32) -> Div {
    div().w(px(width)).flex_none()
}

fn dash(cx: &App) -> Div {
    style::digits("–".to_owned(), cx)
        .small_text()
        .text_color(style::quiet_color(cx))
}

fn adr_text(adr: f32) -> String {
    format!("{:.0}", adr.round())
}

fn kills_deaths(kills: u32, deaths: u32, cx: &App) -> Div {
    style::row()
        .gap(space::S4)
        .small_text()
        .child(style::digits(kills.to_string(), cx))
        .child(style::digits("–".to_owned(), cx).text_color(style::quiet_color(cx)))
        .child(style::digits(deaths.to_string(), cx).text_color(style::quiet_color(cx)))
}

fn end_colour(end: MatchEnd, cx: &App) -> gpui_kit::Hsla {
    match end {
        MatchEnd::Won => style::good_color(cx),
        MatchEnd::Lost => style::loss_color(cx),
        MatchEnd::Tied => style::quiet_color(cx),
    }
}

pub(crate) fn end_chip(end: MatchEnd, cx: &App) -> Div {
    let letter = match end {
        MatchEnd::Won => "W",
        MatchEnd::Lost => "L",
        MatchEnd::Tied => "T",
    };
    let colour = end_colour(end, cx);
    div()
        .size(px(END_CHIP_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(style::RADIUS_SM)
        .bg(colour.opacity(style::TINT))
        .text_color(colour)
        .caption_text()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(letter)
}

/// The score of a match the user did not play in, or whose player is not
/// known: winner first.
pub(crate) fn match_score(row: &MatchRow, cx: &App) -> Div {
    let (won, lost) = row.score_shown(None);
    style::score(won, lost, cx)
}

pub(crate) fn result(row: &MatchRow, line: &PlayerLine, cx: &App) -> Div {
    let (ours, theirs) = row.score_shown(Some(line.steam_id));
    style::row()
        .gap(space::S8)
        .items_center()
        .child(end_chip(row.end_for(line.team), cx))
        .child(style::score(ours, theirs, cx).small_text())
}

pub(crate) fn reviewed(judged: u16, flags: u16, cx: &App) -> Div {
    if flags == 0 {
        return dash(cx);
    }
    let done = judged >= flags;
    let fill = if done {
        style::good_color(cx)
    } else {
        style::flag_color(cx)
    };
    let part = f32::from(judged) / f32::from(flags);
    let bar = div()
        .w(px(PROGRESS_BAR_WIDTH))
        .h(px(4.0))
        .rounded(style::RADIUS_SM)
        .bg(style::line_color(cx))
        .child(
            div()
                .h_full()
                .rounded(style::RADIUS_SM)
                .w(px(PROGRESS_BAR_WIDTH * part))
                .bg(fill),
        );
    let text = if done {
        "Done".to_owned()
    } else {
        format!("{judged}/{flags}")
    };
    style::row().gap(space::S8).items_center().child(bar).child(
        style::digits(text, cx)
            .caption_text()
            .text_color(style::quiet_color(cx)),
    )
}

pub(crate) fn map_thumb(art: Option<Arc<RenderImage>>, size: f32) -> Div {
    let tile = style::stage()
        .relative()
        .size(px(size))
        .flex_none()
        .overflow_hidden();
    let Some(art) = art else {
        return tile;
    };
    // A radar image has a wide empty margin: the tile shows its middle.
    let side = size * THUMB_ZOOM;
    let inset = (side - size) / 2.0;
    tile.child(
        img(art)
            .absolute()
            .left(px(-inset))
            .top(px(-inset))
            .size(px(side))
            .object_fit(ObjectFit::Contain),
    )
}

fn match_list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    style::row()
        .id(id)
        .w_full()
        .h(px(MATCH_ROW_HEIGHT))
        .flex_none()
        .px(space::S16)
        .gap(space::S12)
        .items_center()
        .text_color(style::text_color(cx))
}

pub(super) fn stage_name(stage: ImportStage) -> &'static str {
    match stage {
        ImportStage::Store => "Storing",
        ImportStage::Decode => "Reading",
        ImportStage::Analyze => "Analyzing",
        ImportStage::Write => "Writing",
        ImportStage::Check => "Checking",
    }
}

#[cfg(test)]
mod tests {
    use csmango_engine::{
        GameBuild, JobId, JobOrigin, JobRow, JobState, MatchId, MatchRow, Problem, RetryWhen,
        Score, UnixMillis,
    };

    use super::{ImportCounts, LibraryReading, match_note};

    fn job(state: JobState) -> JobRow {
        JobRow {
            id: JobId(1),
            demo: "a.dem".into(),
            state,
            origin: JobOrigin::Handed,
        }
    }

    fn waiting_for_an_update() -> JobState {
        JobState::Waiting {
            problem: Problem::DemoNotDecoded,
            tries: 1,
            until: RetryWhen::NewerApp {
                version: "this one".to_owned(),
            },
        }
    }

    #[test]
    fn a_demo_waiting_for_an_update_is_not_said_to_be_importing() {
        let six = vec![job(waiting_for_an_update()); 6];
        assert_eq!(
            ImportCounts::of(&six).text(),
            "6 demos wait for an update.",
            "nothing is being imported, so no import is said to run"
        );
        let mut mixed = vec![job(JobState::Queued), job(waiting_for_an_update())];
        mixed.push(job(JobState::Failed {
            problem: Problem::NotADemo,
        }));
        assert_eq!(
            ImportCounts::of(&mixed).text(),
            "Importing 1 demo. 1 demo waits for an update. 1 demo failed.",
            "each kind of open import is counted apart"
        );
    }

    fn a_row(played: Option<UnixMillis>, file_name: Option<&str>) -> MatchRow {
        MatchRow {
            match_id: MatchId([1; 32]),
            map: "de_mirage".to_owned(),
            game_build: GameBuild(1),
            rounds: 24,
            score: Score::default(),
            players: 10,
            kills: 0,
            lines: Vec::new(),
            manifest_digest: String::new(),
            analysis: String::new(),
            added: UnixMillis(1_796_904_000_000),
            played,
            file_name: file_name.map(str::to_owned),
        }
    }

    #[test]
    fn a_match_row_says_when_it_was_played_and_the_file_it_came_from() {
        let played = a_row(
            Some(UnixMillis(1_781_524_800_000)),
            Some("faceit-de_mirage.dem"),
        );
        assert_eq!(
            match_note(&played),
            "Jun 15 · faceit-de_mirage.dem",
            "the day played, not the day added, and where the demo came from"
        );
        assert_eq!(
            match_note(&a_row(None, None)),
            "Added Dec 10 · de_mirage",
            "a demo with no file time says its day is the day it was added"
        );
    }

    #[test]
    fn a_forgotten_reading_is_a_fresh_one() {
        let mut reading = LibraryReading::default();
        let _habits = reading.habits.set(Vec::new());
        let _suggestion = reading.suggestion.set(None);
        let _progress = reading.progress.set(None);
        reading.forget();
        assert_eq!(
            reading,
            LibraryReading::default(),
            "nothing worked out before is kept"
        );
    }
}
