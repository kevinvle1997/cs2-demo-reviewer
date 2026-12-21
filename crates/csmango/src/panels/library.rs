use std::collections::BTreeMap;
use std::sync::Arc;

mod filters;

use csmango_engine::{
    ImportStage, JobRow, JobState, Judgments, ListStep, MatchEnd, MatchId, MatchQuery, MatchRow,
    MeFound, MyRecord, PlayerLine, Settings, SteamId, UpNext, judged_in, map_title, matches_shown,
    my_record, place_after, short_day, up_next,
};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Entity, EventEmitter, Image, ImageFormat,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Render, RenderImage,
    ScrollStrategy, Stateful, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Subscription, UniformListScrollHandle, Window, div, img, px, uniform_list,
};

use crate::store_thread::{Ask, CatchUpShown, StoreHandle, sentence};
use crate::style::{self, Ic};
use filters::{SORT_ADDED, SORT_ADR, SORT_FLAGS, SORT_KD, SORT_MAP, SORT_RESULT, SortColumn};

/// The newest things the user was told stay on show. Older ones scroll away.
const SENTENCES_SHOWN: usize = 3;
/// The list reads as a table up to here; wider, a score drifts from its map.
const PAGE_WIDTH: f32 = 1040.0;
/// The table's columns after the map, which takes what is left. Room for
/// "13 : 16" and for the longest numbers, so the columns line up.
const RESULT_COLUMN_WIDTH: f32 = 130.0;
const KD_COLUMN_WIDTH: f32 = 90.0;
const ADR_COLUMN_WIDTH: f32 = 70.0;
const FLAGS_COLUMN_WIDTH: f32 = 60.0;
const REVIEWED_COLUMN_WIDTH: f32 = 130.0;
/// The bar of how much of a match's flags are judged.
const PROGRESS_BAR_WIDTH: f32 = 56.0;
/// The win or loss letter's square.
const END_CHIP_SIZE: f32 = 20.0;
/// How many matches the tile of wins and losses draws, newest last.
const ENDS_SHOWN: usize = 10;
/// The map's radar image, small, at the start of its row.
const THUMB_SIZE: f32 = 36.0;
/// The same, on the card of the match to look at next.
const UP_NEXT_THUMB_SIZE: f32 = 72.0;
/// How long the note that a new match is ready stays, unless used.
const ARRIVAL_SHOWN_FOR: std::time::Duration = std::time::Duration::from_secs(20);
/// How far the tile zooms into the radar image.
const THUMB_ZOOM: f32 = 1.5;

/// The Matches page: every match in the library, newest first, and the
/// imports that are not done yet. It is where a match is picked.
pub(crate) struct LibraryPanel {
    store: StoreHandle,
    /// `None` until the store thread has listed the library once.
    matches: Option<Vec<MatchRow>>,
    imports: Vec<JobRow>,
    said: Vec<String>,
    /// Stored matches being brought up to this build and the user's thresholds.
    catch_up: CatchUpShown,
    /// The match the keyboard is on, by its place in the list on show.
    highlighted: Option<usize>,
    /// Keeps the match the keyboard is on inside the part of the list on show.
    scroll: UniformListScrollHandle,
    /// What the user narrowed the list to, and how it is sorted.
    query: MatchQuery,
    /// The places in `matches` of the rows on show, in the query's order.
    shown: Vec<usize>,
    /// The search box, made at the first draw: it needs the window.
    search: Option<Entity<InputState>>,
    _typed: Option<Subscription>,
    /// Each map's radar image, by the map's name in the game.
    map_art: BTreeMap<String, Arc<RenderImage>>,
    /// Whose results the table shows: the user, once they have said who
    /// they are.
    me: Option<SteamId>,
    /// The user's word on flags, for how much of each match is reviewed.
    judgments: Judgments,
    /// How the app worked out who the user is, when it did.
    me_found: Option<MeFound>,
    me_name: Option<String>,
    /// A match that came into the library while the app ran, for a short
    /// note over every screen. Counts up so an old timer leaves a newer
    /// note alone.
    arrived: Option<(MatchId, u32)>,
    arrivals: u32,
}

impl LibraryPanel {
    pub(crate) fn new(store: StoreHandle) -> Self {
        store.ask(Ask::ListMatches);
        Self {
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
            me: None,
            judgments: Judgments::default(),
            me_found: None,
            me_name: None,
            arrived: None,
            arrivals: 0,
        }
    }

    /// Who the user is, and how the app knows when it worked it out.
    pub(crate) fn show_me(&mut self, settings: &Settings, cx: &mut Context<Self>) {
        self.me = settings.my_steam_id;
        self.me_found = settings.me_found;
        self.me_name.clone_from(&settings.me_name);
        self.refresh_shown();
        cx.notify();
    }

    pub(crate) fn show_judgments(&mut self, judgments: Judgments, cx: &mut Context<Self>) {
        self.judgments = judgments;
        cx.notify();
    }

    /// Who the user is, once known.
    pub(crate) fn me(&self) -> Option<SteamId> {
        self.me
    }

    /// The user's name as Steam has it, when the app found them there.
    pub(crate) fn me_name(&self) -> Option<&str> {
        self.me_name.as_deref()
    }

    /// How the app worked out who the user is, when it did it itself.
    pub(crate) fn me_found(&self) -> Option<MeFound> {
        self.me_found
    }

    pub(crate) fn judgments(&self) -> &Judgments {
        &self.judgments
    }

    /// Every match in the library, newest first, for the palette to offer.
    pub(crate) fn matches(&self) -> &[MatchRow] {
        self.matches.as_deref().unwrap_or_default()
    }

    /// Moves the keyboard's place one match down or up the list on show.
    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        self.highlighted = place_after(self.highlighted, step, self.shown.len());
        if let Some(place) = self.highlighted {
            self.scroll.scroll_to_item(place, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    /// The match at a place in the list on show.
    fn shown_row(&self, place: usize) -> Option<&MatchRow> {
        self.matches().get(*self.shown.get(place)?)
    }

    /// Works out the rows on show again, after the matches, the user or
    /// the query changed. The keyboard's place starts over.
    fn refresh_shown(&mut self) {
        self.shown = matches_shown(self.matches(), &self.query, self.me);
        self.highlighted = None;
    }

    /// Opens the match the keyboard is on. Before it has moved, that is
    /// the first match on show.
    /// Opens the match Up next names: the newest with flags of the
    /// user's left to judge.
    pub(crate) fn open_up_next(&self) {
        let Some(rows) = self.matches.as_deref() else {
            return;
        };
        let next = up_next(rows, self.me, &self.judgments).and_then(|next| rows.get(next.row));
        if let Some(row) = next {
            self.store.ask(Ask::OpenMatch(row.match_id));
        }
    }

    pub(crate) fn open_highlighted(&self) {
        let place = self.highlighted.unwrap_or_default();
        let row = self.shown_row(place);
        if let Some(row) = row {
            self.store.ask(Ask::OpenMatch(row.match_id));
        }
    }

    pub(crate) fn show_catch_up(&mut self, catch_up: CatchUpShown, cx: &mut Context<Self>) {
        self.catch_up = catch_up;
        cx.notify();
    }

    /// How many stored matches still wait for their flags to be made again.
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
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(style::note(text, cx)),
        )
    }

    /// Maps' radar images, for their rows. A file that is not a picture
    /// leaves the rows without one.
    pub(crate) fn show_map_art(&mut self, art: Vec<(String, Vec<u8>)>, cx: &mut Context<Self>) {
        for (map, png) in art {
            let image = Image::from_bytes(ImageFormat::Png, png);
            if let Ok(art) = image.to_image_data(cx.svg_renderer()) {
                self.map_art.insert(map, art);
            }
        }
        cx.notify();
    }

    pub(crate) fn show_matches(&mut self, matches: Vec<MatchRow>, cx: &mut Context<Self>) {
        let new = self.matches.as_ref().and_then(|before| {
            let newest = matches
                .iter()
                .filter(|row| before.iter().all(|old| old.match_id != row.match_id))
                .max_by_key(|row| row.added)?;
            Some(newest.match_id)
        });
        self.matches = Some(matches);
        self.refresh_shown();
        if let Some(match_id) = new {
            self.say_arrived(match_id, cx);
        }
        cx.notify();
    }

    /// Puts up the note that a match is ready, and takes it down later.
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

    /// A small note over every screen that a new match is ready, with the
    /// way into it.
    pub(crate) fn arrival_note(&self, panel: Entity<Self>, cx: &App) -> Option<Div> {
        let (match_id, _) = self.arrived?;
        let row = self.matches().iter().find(|row| row.match_id == match_id)?;
        let (store, map) = (self.store.clone(), map_title(&row.map));
        let closer = panel.clone();
        let text = match row.line_of(self.me) {
            Some(line) if line.flags > 0 => {
                format!("{map} is ready. {} to look at.", flags_text(line.flags))
            }
            _ => format!("{map} is ready."),
        };
        let review = style::small(style::main_button("arrival-review", "Review")).on_click(
            move |_, _, cx| {
                store.ask(Ask::OpenMatch(match_id));
                panel.update(cx, |panel, cx| panel.dismiss_arrival(cx));
            },
        );
        let close = style::small(style::icon_button("arrival-close", Ic::X, "Dismiss"))
            .on_click(move |_, _, cx| closer.update(cx, |panel, cx| panel.dismiss_arrival(cx)));
        Some(
            style::surface(cx)
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .pl_4()
                .pr_2()
                .py_2()
                .shadow_lg()
                .child(map_thumb(self.map_art(&row.map), THUMB_SIZE, cx))
                .child(div().text_sm().child(text))
                .child(review)
                .child(close),
        )
    }

    /// The match to look at next, as a card over the list, with the one
    /// way in. Once every flag is judged, a line that says so.
    fn up_next_card(&self, cx: &Context<Self>) -> Option<Div> {
        let matches = self.matches.as_deref().filter(|rows| !rows.is_empty())?;
        let Some(next) = up_next(matches, self.me, &self.judgments) else {
            return Some(caught_up_card(cx));
        };
        let row = matches.get(next.row)?;
        let (store, match_id) = (self.store.clone(), row.match_id);
        let (label, left) = up_next_words(next, row);
        let result = match row.line_of(self.me) {
            Some(line) => result(row, line, cx),
            None => style::score(row.score.team_a, row.score.team_b, cx),
        };
        let start = style::main_button("up-next-open", "Start review")
            .on_click(move |_, _, _| store.ask(Ask::OpenMatch(match_id)));
        let thumb = map_thumb(self.map_art(&row.map), UP_NEXT_THUMB_SIZE, cx).rounded(px(6.0));
        let about = style::column()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(style::group_label(label, cx))
            .child(
                style::row()
                    .gap_3()
                    .items_center()
                    .child(style::subtitle(map_title(&row.map), cx))
                    .child(result),
            )
            .child(style::note(
                format!("{} · {left}", short_day(row.added)),
                cx,
            ));
        let card = style::surface(cx).w_full().p_4().flex().flex_row();
        Some(
            card.items_center()
                .gap_5()
                .child(thumb)
                .child(about)
                .child(start),
        )
    }

    /// Who the app takes the user to be, when it worked that out itself,
    /// and the way to say it is wrong.
    fn who_line(&self, cx: &Context<Self>) -> Option<Div> {
        let how = self.me_found?;
        let text = match (how, &self.me_name) {
            (MeFound::SteamSignIn, Some(name)) => {
                format!("Reviewing as {name}, the account signed in to Steam.")
            }
            (MeFound::SteamSignIn, None) => {
                "Reviewing as the account signed in to Steam.".to_owned()
            }
            (MeFound::InEveryMatch, _) => {
                "Reviewing as the player who is in all your demos.".to_owned()
            }
        };
        let store = self.store.clone();
        let not_me = style::small(style::ghost_button("not-me", "Not you?"))
            .on_click(move |_, _, _| store.ask(Ask::NotMe));
        Some(
            style::row()
                .gap_2()
                .items_center()
                .child(style::note(text, cx))
                .child(not_me),
        )
    }

    pub(crate) fn show_imports(&mut self, imports: Vec<JobRow>, cx: &mut Context<Self>) {
        self.imports = imports;
        cx.notify();
    }

    pub(crate) fn show_sentence(&mut self, said: String, cx: &mut Context<Self>) {
        self.said.push(said);
        let extra = self.said.len().saturating_sub(SENTENCES_SHOWN);
        self.said.drain(..extra);
        cx.notify();
    }

    /// What an empty library shows where its list will be.
    fn drop_card(cx: &Context<Self>) -> Div {
        style::surface(cx)
            .w_full()
            .py_12()
            .border_dashed()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(style::icon(Ic::Upload, style::quiet_color(cx)).large())
            .child(style::fact_name("Drop a demo file here", cx))
            .child(style::note("Anywhere on this window.", cx))
    }

    /// A map's radar image, once the store thread has sent it.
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
            .min_w_0()
            .child(style::fact_name(map_title(&row.map), cx))
            .child(style::note(format!("{} · {}", short_day(row.added), row.map), cx).text_xs());
        line.cursor_pointer()
            .hover(move |row| row.bg(under_pointer))
            .child(map_thumb(self.map_art(&row.map), THUMB_SIZE, cx))
            .child(name)
            .children(self.result_cells(row, cx))
            .child(style::icon(Ic::ChevronRight, style::quiet_color(cx)).small())
            .on_click(move |_, _, _| store.ask(Ask::OpenMatch(match_id)))
    }

    /// How the match went for the user: the result, their kills and
    /// deaths, their damage a round, their flags and how many are judged.
    /// Dashes while the user has not said who they are, or did not play.
    fn result_cells(&self, row: &MatchRow, cx: &Context<Self>) -> Vec<Div> {
        let Some(line) = row.line_of(self.me) else {
            let score = style::score(row.score.team_a, row.score.team_b, cx);
            return vec![
                cell(RESULT_COLUMN_WIDTH).child(score),
                cell(KD_COLUMN_WIDTH).child(dash(cx)),
                cell(ADR_COLUMN_WIDTH).child(dash(cx)),
                cell(FLAGS_COLUMN_WIDTH).child(dash(cx)),
                cell(REVIEWED_COLUMN_WIDTH).child(dash(cx)),
            ];
        };
        let flags = style::digits(line.flags.to_string(), cx).text_sm();
        let flags = if line.flags > 0 {
            flags.text_color(style::flag_color(cx))
        } else {
            flags.text_color(style::quiet_color(cx))
        };
        let judged = judged_in(&self.judgments, row.match_id, line);
        vec![
            cell(RESULT_COLUMN_WIDTH).child(result(row, line, cx)),
            cell(KD_COLUMN_WIDTH).child(kills_deaths(line.kills.into(), line.deaths.into(), cx)),
            cell(ADR_COLUMN_WIDTH).child(style::digits(adr_text(line.adr()), cx).text_sm()),
            cell(FLAGS_COLUMN_WIDTH).child(flags),
            cell(REVIEWED_COLUMN_WIDTH).child(reviewed(
                Reviewed {
                    judged,
                    flags: line.flags,
                },
                cx,
            )),
        ]
    }

    /// The names of the table's columns, over its rows. A click on one
    /// sorts by it, and again the other way.
    fn table_head(&self, cx: &Context<Self>) -> Div {
        let head =
            |column: SortColumn, width: f32| div().w(px(width)).child(self.sort_head(column, cx));
        style::row()
            .w_full()
            .px_4()
            .py_2()
            .gap_4()
            .items_center()
            .border_b_1()
            .border_color(style::line_color(cx))
            .bg(style::background_color(cx))
            .child(div().w(px(THUMB_SIZE)).flex_none())
            .child(div().flex_1().child(self.sort_head(SORT_MAP, cx)))
            .child(head(SORT_RESULT, RESULT_COLUMN_WIDTH))
            .child(head(SORT_KD, KD_COLUMN_WIDTH))
            .child(head(SORT_ADR, ADR_COLUMN_WIDTH))
            .child(head(SORT_FLAGS, FLAGS_COLUMN_WIDTH))
            .child(head(SORT_ADDED, REVIEWED_COLUMN_WIDTH))
            .child(div().w_4().flex_none())
    }

    /// Only the rows in sight are drawn, so a library of thousands of
    /// matches scrolls as one of ten does.
    fn rows_in_sight(&self, cx: &Context<Self>) -> gpui_kit::UniformList {
        let line = style::line_color(cx);
        let draw = cx.processor(move |panel, range: std::ops::Range<usize>, _, cx| {
            let row = |place| {
                let row = panel.shown_row(place)?;
                let drawn = panel.match_row(place, row, cx);
                Some(drawn.border_b_1().border_color(line))
            };
            range.filter_map(row).collect::<Vec<_>>()
        });
        uniform_list("match-rows", self.shown.len(), draw)
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .w_full()
    }

    fn list(&self, cx: &Context<Self>) -> Stateful<Div> {
        let body = if self.shown.is_empty() {
            div()
                .p_6()
                .child(style::note("No matches. Clear the filters.", cx))
                .into_any_element()
        } else {
            self.rows_in_sight(cx).into_any_element()
        };
        style::surface(cx)
            .id("match-list")
            .w_full()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.table_head(cx))
            .child(body)
    }

    /// The page's title with how many matches there are, and how to add one.
    fn head(&self, cx: &Context<Self>) -> Div {
        let count = self.matches.as_ref().map_or(0, Vec::len);
        style::row()
            .w_full()
            .items_center()
            .gap_3()
            .child(style::title("Matches", cx))
            .children((count > 0).then(|| style::count(count, cx).text_sm()))
            .child(div().flex_1())
            .child(style::key_hint("Ctrl O", "add a demo", cx))
    }

    /// The user's matches added up, over the table. Until the user has
    /// said who they are, a line on how to.
    fn record(&self, cx: &Context<Self>) -> Option<Div> {
        let matches = self
            .matches
            .as_deref()
            .filter(|matches| !matches.is_empty())?;
        let Some(record) = my_record(matches, self.me, &self.judgments) else {
            return Some(style::note(
                "Open a match and press This is me in Review to see your own stats.",
                cx,
            ));
        };
        let games = record.ends.len();
        let over = if games == 1 {
            "1 match".to_owned()
        } else {
            format!("{games} matches")
        };
        Some(
            style::row()
                .w_full()
                .gap_3()
                .child(ends_tile(&record, cx))
                .child(tile(
                    kills_deaths(record.kills, record.deaths, cx).text_2xl(),
                    format!("Kills – deaths, {over}"),
                    cx,
                ))
                .child(tile(
                    style::digits(adr_text(record.adr()), cx).text_2xl(),
                    format!("ADR, {over}"),
                    cx,
                ))
                .child(tile(
                    style::digits(record.to_review.to_string(), cx).text_2xl(),
                    "Flags to review".to_owned(),
                    cx,
                )),
        )
    }

    /// One line on the imports that are not done, which the Activity
    /// screen lists one by one.
    fn imports_note(&self, cx: &mut Context<Self>) -> Option<Div> {
        let open: Vec<&JobRow> = self
            .imports
            .iter()
            .filter(|job| !is_done(&job.state))
            .collect();
        if open.is_empty() {
            return None;
        }
        let failed = open.iter().filter(|job| is_failed(&job.state)).count();
        let text = imports_text(open.len(), failed);
        let lead = if failed > 0 {
            style::icon(Ic::TriangleAlert, style::warn_color(cx))
                .small()
                .into_any_element()
        } else {
            Spinner::new().small().into_any_element()
        };
        let open_activity = style::small(style::ghost_button("open-activity", "Open Activity"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ShowActivity)));
        Some(
            style::row()
                .gap_2()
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

/// Asks the window for the Activity screen.
pub(crate) struct ShowActivity;

impl EventEmitter<ShowActivity> for LibraryPanel {}

/// What the card of the match to look at next calls it, and what is left
/// in it: the user's flags, or its rounds while the user is not known.
fn up_next_words(next: UpNext, row: &MatchRow) -> (&'static str, String) {
    match next.flags_left {
        Some(left) => ("UP NEXT", format!("{} to look at", flags_text(left))),
        None => ("NEWEST MATCH", format!("{} rounds", row.rounds)),
    }
}

/// Where the card of the match to look at next goes once every flag of
/// the user's is judged.
fn caught_up_card(cx: &App) -> Div {
    style::surface(cx)
        .w_full()
        .px_5()
        .py_4()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .child(style::icon(Ic::Check, style::good_color(cx)))
        .child(style::note(
            "All caught up. Every flag of yours is judged.",
            cx,
        ))
}

/// "1 flag", "4 flags".
fn flags_text(count: u16) -> String {
    if count == 1 {
        return "1 flag".to_owned();
    }
    format!("{count} flags")
}

/// "Importing 3 demos, 1 of them failed."
fn imports_text(open: usize, failed: usize) -> String {
    let importing = open - failed;
    let demos = |count: usize| {
        if count == 1 {
            "1 demo".to_owned()
        } else {
            format!("{count} demos")
        }
    };
    match (importing, failed) {
        (_, 0) => format!("Importing {}.", demos(importing)),
        (0, _) => format!("{} could not be imported.", demos(failed)),
        (_, _) => format!(
            "Importing {}. {} could not be imported.",
            demos(importing),
            demos(failed)
        ),
    }
}

impl Render for LibraryPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = self.filters(window, cx);
        let said = self
            .said
            .iter()
            .map(|said| style::said_note(said.clone(), cx).mx_0());
        let page = style::column()
            .w_full()
            .h_full()
            .max_w(px(PAGE_WIDTH))
            .gap_5()
            .child(self.head(cx))
            .children(self.who_line(cx))
            .children(self.up_next_card(cx))
            .children(self.record(cx))
            .children(self.catch_up_note(cx))
            .children(said)
            .children(self.imports_note(cx))
            .children(filters)
            .child(self.body(cx));
        style::column()
            .size_full()
            .items_center()
            .px_10()
            .py_8()
            .child(page)
    }
}

/// One number of the user's record, with what it counts under it.
fn tile(value: Div, label: String, cx: &App) -> Div {
    style::surface(cx)
        .flex_1()
        .min_w_0()
        .px_4()
        .py_3()
        .flex()
        .flex_col()
        .gap_1()
        .child(value.font_weight(gpui_kit::FontWeight::SEMIBOLD))
        .child(style::note(label, cx).text_xs())
}

/// Wins and losses, with a letter for each of the last few matches,
/// newest last.
fn ends_tile(record: &MyRecord, cx: &App) -> Div {
    let mut value = style::row()
        .gap_1()
        .items_center()
        .child(style::digits(record.won.to_string(), cx).text_2xl())
        .child(
            style::digits("–".to_owned(), cx)
                .text_2xl()
                .text_color(style::quiet_color(cx)),
        )
        .child(style::digits(record.lost.to_string(), cx).text_2xl());
    if record.tied > 0 {
        let tied = format!("{} tied", record.tied);
        value = value.child(style::note(tied, cx).text_xs().ml_1());
    }
    let ends = record.ends.iter().take(ENDS_SHOWN).rev();
    let chips = style::row().gap_1().children(ends.map(|end| {
        end_chip(*end, cx)
            .size(px(14.0))
            .text_color(gpui_kit::transparent_black())
    }));
    style::surface(cx)
        .flex_1()
        .min_w_0()
        .px_4()
        .py_3()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            style::row()
                .items_center()
                .gap_3()
                .child(value.font_weight(gpui_kit::FontWeight::SEMIBOLD))
                .child(div().flex_1())
                .child(chips),
        )
        .child(style::note("Won – lost", cx).text_xs())
}

/// One column of the table, as wide as its head.
fn cell(width: f32) -> Div {
    div().w(px(width)).flex_none()
}

fn dash(cx: &App) -> Div {
    style::digits("–".to_owned(), cx)
        .text_sm()
        .text_color(style::quiet_color(cx))
}

fn adr_text(adr: f32) -> String {
    format!("{:.0}", adr.round())
}

/// "27 – 1": kills first, in full colour, the deaths quieter.
fn kills_deaths(kills: u32, deaths: u32, cx: &App) -> Div {
    style::row()
        .gap_1()
        .text_sm()
        .child(style::digits(kills.to_string(), cx))
        .child(style::digits("–".to_owned(), cx).text_color(style::quiet_color(cx)))
        .child(style::digits(deaths.to_string(), cx).text_color(style::quiet_color(cx)))
}

/// The letter of a match's end on its colour: W, L or T.
fn end_chip(end: MatchEnd, cx: &App) -> Div {
    let (letter, colour) = match end {
        MatchEnd::Won => ("W", style::good_color(cx)),
        MatchEnd::Lost => ("L", style::loss_color(cx)),
        MatchEnd::Tied => ("T", style::quiet_color(cx)),
    };
    div()
        .size(px(END_CHIP_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .bg(colour)
        .text_color(gpui_kit::white())
        .text_xs()
        .font_weight(gpui_kit::FontWeight::BOLD)
        .child(letter)
}

/// The win or loss and the score, the user's side first.
pub(crate) fn result(row: &MatchRow, line: &PlayerLine, cx: &App) -> Div {
    let (ours, theirs) = match line.team {
        csmango_engine::Team::A => (row.score.team_a, row.score.team_b),
        csmango_engine::Team::B => (row.score.team_b, row.score.team_a),
    };
    style::row()
        .gap_2()
        .items_center()
        .child(end_chip(row.end_for(line.team), cx))
        .child(style::score(ours, theirs, cx).text_sm())
}

#[derive(Clone, Copy)]
pub(crate) struct Reviewed {
    pub(crate) judged: u16,
    pub(crate) flags: u16,
}

/// A short bar of the judged part of a match's flags, and the count, or
/// Done once every flag is judged.
pub(crate) fn reviewed(count: Reviewed, cx: &App) -> Div {
    let Reviewed { judged, flags } = count;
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
        .rounded(px(2.0))
        .bg(style::line_color(cx))
        .child(
            div()
                .h_full()
                .rounded(px(2.0))
                .w(px(PROGRESS_BAR_WIDTH * part))
                .bg(fill),
        );
    let text = if done {
        "Done".to_owned()
    } else {
        format!("{judged}/{flags}")
    };
    style::row().gap_2().items_center().child(bar).child(
        style::digits(text, cx)
            .text_xs()
            .text_color(style::quiet_color(cx)),
    )
}

/// The map's radar image on the dark of the replay's stage, or the stage
/// alone while there is no image: a match's tile in a list or a card.
pub(crate) fn map_thumb(art: Option<Arc<RenderImage>>, size: f32, cx: &App) -> Div {
    let tile = style::stage(cx)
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

/// A row of the list of matches: wider set than a row of a side list.
fn match_list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    style::row()
        .id(id)
        .w_full()
        .px_4()
        .py_2p5()
        .gap_4()
        .items_center()
        .text_color(style::text_color(cx))
}

fn is_failed(state: &JobState) -> bool {
    match state {
        JobState::Failed { .. } => true,
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Done { .. }
        | JobState::Waiting { .. } => false,
    }
}

fn is_done(state: &JobState) -> bool {
    match state {
        JobState::Done { .. } => true,
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Failed { .. }
        | JobState::Waiting { .. } => false,
    }
}

pub(super) fn import_state(state: &JobState) -> String {
    match state {
        JobState::Queued => "Waiting".to_owned(),
        JobState::Running { stage: None } => "Starting".to_owned(),
        JobState::Running { stage: Some(stage) } => stage_name(*stage).to_owned(),
        JobState::Done { .. } => "Done".to_owned(),
        JobState::Failed { problem } => sentence(problem),
        JobState::Waiting { .. } => "Failed, retrying".to_owned(),
    }
}

/// A job's demo by its file name alone.
pub(super) fn job_file_name(job: &JobRow) -> String {
    let name = job.demo.file_name().unwrap_or(job.demo.as_os_str());
    name.to_string_lossy().into_owned()
}

fn stage_name(stage: ImportStage) -> &'static str {
    match stage {
        ImportStage::Store => "Storing",
        ImportStage::Decode => "Reading",
        ImportStage::Analyze => "Analyzing",
        ImportStage::Write => "Writing",
        ImportStage::Check => "Checking",
    }
}
