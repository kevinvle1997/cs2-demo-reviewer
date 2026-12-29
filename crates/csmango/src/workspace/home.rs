use std::sync::Arc;

use csmango_driver_os::utc_offset_at;
use csmango_engine::{
    Flag, FlagRate, FocusProgress, Habit, JudgedCounts, Language, MatchId, MatchRow, MistakeCount,
    SteamId, UpNext, Words, flag_rates, flag_title, focus_plan_for, focus_progress,
    last_matches_text, map_title, mistakes_by_kind, my_record, recurring_habits, same_week,
    up_next, usual_rate, words_in,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ObjectFit, ParentElement as _, RenderImage, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, div, img, px, relative,
};

use super::{Library, Screen, Workspace};
use crate::keys::{AppCommand, key_on, with_key};
use crate::log_file::now;
use crate::panels::focus::{habit_line, progress_words};
use crate::panels::library::{match_score, played_on, result, reviewed};
use crate::space;
use crate::store_thread::StoreRequest;
use crate::style::{self, Ic};

const RECENT_MATCHES: usize = 20;
pub(super) const LISTED_MATCHES: usize = 5;
const KINDS_SHOWN: usize = 6;
const HABITS_SHOWN: usize = 3;
const STAGE_HEIGHT: f32 = 300.0;
const MAP_SIZE: f32 = 280.0;
const TREND_HEIGHT: f32 = 120.0;
const BAR_GAP: f32 = 3.0;
/// A bar is never wider than this, so a few matches do not read as blocks.
const BAR_MAX_WIDTH: f32 = 40.0;
/// Room over the tallest bar, so the usual's line never sits on the edge.
const TREND_HEADROOM: f32 = 1.25;
const STEADY_WITHIN: f32 = 0.05;
const KIND_NAME_WIDTH: f32 = 170.0;
const KIND_BAR_HEIGHT: f32 = 10.0;
const LINE_HEIGHT: f32 = 2.0;
const RECENT_ROW_HEIGHT: f32 = 44.0;
const MAP_NAME_WIDTH: f32 = 90.0;

struct Board<'a> {
    rows: &'a [MatchRow],
    judged: &'a JudgedCounts,
    me: Option<SteamId>,
    rates: Vec<FlagRate>,
    mistakes: Vec<MistakeCount>,
    habits: Vec<Habit>,
    progress: Option<FocusProgress>,
    /// Read once a draw: reading the words parses the whole file.
    words: Words,
}

impl<'a> Board<'a> {
    fn of(library: &'a Library, cx: &'a App) -> Self {
        let list = library.list.read(cx);
        let flags = list.my_flags(cx);
        let habits = flags.as_ref().map(recurring_habits).unwrap_or_default();
        let focus = library.user.read(cx).habits().current();
        let progress = flags
            .as_ref()
            .zip(focus)
            .and_then(|(flags, focus)| focus_progress(flags, focus));
        let rows = list.matches();
        let me = library.me(cx);
        let rates = flag_rates(rows, me, RECENT_MATCHES);
        let played: Vec<MatchId> = rates.iter().map(|rate| rate.match_id).collect();
        let mistakes = me
            .map(|me| mistakes_by_kind(library.user.read(cx).judgments(), me, &played))
            .unwrap_or_default();
        Self {
            rows,
            judged: list.judged(),
            me,
            rates,
            mistakes,
            habits,
            progress,
            words: words_in(Language::English),
        }
    }
}

impl Workspace {
    pub(super) fn home_screen(&self, library: &Library, cx: &Context<Self>) -> AnyElement {
        let board = Board::of(library, cx);
        let watched = library
            .user
            .read(cx)
            .habits()
            .current()
            .and_then(|focus| focus.plan.flag);
        // With no match there is nothing newest to list.
        let recent = (!board.rows.is_empty()).then(|| self.recent_tile(library, &board, cx));
        let left = self.bottom_left(library, &board, watched, cx);
        // With nothing under Up next, the newest matches fill the hole under
        // the tiles beside it instead of sitting alone on a row of their own.
        let (beside, bottom) = match left {
            Some(left) => (None, Some(tile_row().child(left).children(recent))),
            None => (recent, None),
        };
        let right = style::column()
            .flex_1()
            .min_w_0()
            .gap(space::GRID_GAP)
            .child(trend_tile(&board, cx))
            .child(
                tile_row()
                    .child(self.focus_tile(library, &board, cx))
                    .child(record_tile(&board, cx)),
            )
            .children(beside);
        let top = tile_row()
            .child(self.up_next_tile(library, &board, cx))
            .child(right);
        let tiles = style::column()
            .gap(space::GRID_GAP)
            .child(top)
            .children(bottom);
        let page = style::column()
            .child(head(library, &board, cx))
            .child(tiles);
        style::page_frame(page, space::HOME_WIDTH)
            .id("home-screen")
            .overflow_y_scroll()
            .into_any_element()
    }

    fn up_next_tile(&self, library: &Library, board: &Board<'_>, cx: &Context<Self>) -> Div {
        let tile = tile(cx).w_1_2().flex_none().overflow_hidden();
        if board.rows.is_empty() {
            return tile.child(empty_library(cx));
        }
        let Some(next) = up_next(board.rows, board.me, board.judged) else {
            return tile.child(caught_up(cx));
        };
        let row = &board.rows[next.row];
        let art = library.list.read(cx).map_art(&row.map);
        let result = match row.line_of(board.me) {
            Some(line) => result(row, line, cx),
            None => match_score(row, cx),
        };
        let about = style::column()
            .w_full()
            .px(space::INSET)
            .pt(space::INSET)
            .pb(space::INSET)
            .gap(space::S12)
            .child(
                style::row()
                    .gap(space::S12)
                    .items_center()
                    .child(style::subtitle(map_title(&row.map), cx))
                    .child(result),
            )
            .child(style::note(up_next_words(next, row), cx))
            .child(self.up_next_actions(library, row.match_id, cx));
        tile.child(map_stage(art, row, board.me, cx)).child(about)
    }

    fn up_next_actions(&self, library: &Library, match_id: MatchId, cx: &Context<Self>) -> Div {
        let store = library.store.clone();
        let start = style::main_button("home-start-review", "Start review")
            .icon(style::button_icon(Ic::Play))
            .tooltip(with_key(
                "Start review",
                key_on(Screen::Home, AppCommand::OpenRow),
            ))
            .on_click(move |_, _, _| store.ask(StoreRequest::OpenMatch(match_id)));
        let all = style::quiet_button("home-all-matches", "All matches").on_click(
            cx.listener(|workspace, _, _, cx| workspace.show_screen(Screen::Matches, cx)),
        );
        style::row()
            .gap(space::ITEM_GAP)
            .items_center()
            .child(start)
            .child(all)
    }

    fn focus_tile(&self, library: &Library, board: &Board<'_>, cx: &Context<Self>) -> Div {
        let to_focus = cx.listener(|workspace, _, _, cx| workspace.show_screen(Screen::Focus, cx));
        let tile = padded_tile(cx).flex_1().min_w_0();
        let Some(focus) = library.user.read(cx).habits().current() else {
            return tile
                .child(tile_head(style::group_label("Your focus", cx), None::<Div>))
                .child(
                    style::row().child(
                        style::small(style::quiet_button("home-pick-focus", "Pick a focus"))
                            .on_click(to_focus),
                    ),
                );
        };
        let watched = match &board.progress {
            Some(progress) => Some(
                progress_words(progress)
                    .into_iter()
                    .fold(style::column().gap(space::S2), |lines, line| {
                        lines.child(style::note(line, cx).text_size(style::CAPTION))
                    }),
            ),
            None => focus.plan.flag.map(|flag| watched_words(flag, board, cx)),
        };
        let cue = (!focus.plan.cue.is_empty()).then(|| style::note(focus.plan.cue.clone(), cx));
        tile.child(tile_head(
            style::group_label("Your focus", cx),
            Some(
                style::small(style::ghost_button("home-focus", "Change"))
                    .mr(-space::ROW_BLEED)
                    .on_click(to_focus),
            ),
        ))
        .child(style::fact_name(focus.plan.habit.clone(), cx).text_lg())
        .children(cue)
        .children(watched)
    }

    fn bottom_left(
        &self,
        library: &Library,
        board: &Board<'_>,
        watched: Option<Flag>,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let mistakes = mistakes_tile(board, watched, cx);
        let habits = self.habits_tile(library, board, cx);
        if mistakes.is_none() && habits.is_none() {
            return None;
        }
        Some(
            style::column()
                .w_1_2()
                .flex_none()
                .gap(space::GRID_GAP)
                .children(mistakes)
                .children(habits),
        )
    }

    fn habits_tile(&self, library: &Library, board: &Board<'_>, cx: &Context<Self>) -> Option<Div> {
        if board.habits.is_empty() {
            return None;
        }
        let words = &board.words;
        let rows = board
            .habits
            .iter()
            .take(HABITS_SHOWN)
            .enumerate()
            .map(|(at, habit)| {
                let plan = focus_plan_for(habit.flag, Some(habit.spot.clone()), words);
                let focus = library.focus.clone();
                let id = gpui_kit::SharedString::from(format!("home-habit-{at}"));
                let work_on = style::small(style::ghost_button(id, "Work on this")).on_click(
                    cx.listener(move |workspace, _, _, cx| {
                        let plan = plan.clone();
                        focus.update(cx, |focus, cx| focus.fill(plan, cx));
                        workspace.show_screen(Screen::Focus, cx);
                    }),
                );
                habit_line(habit, words, cx).child(work_on)
            });
        Some(
            padded_tile(cx)
                .w_full()
                .child(tile_head(
                    style::group_label("Your habits", cx),
                    over_last_matches(board, cx),
                ))
                .children(rows),
        )
    }

    fn recent_tile(&self, library: &Library, board: &Board<'_>, cx: &Context<Self>) -> Div {
        let rows = board
            .rows
            .iter()
            .take(LISTED_MATCHES)
            .enumerate()
            .map(|(place, row)| {
                let store = library.store.clone();
                let match_id = row.match_id;
                let row_line = recent_row(place, row, cx);
                let row_line = if self.home_row == Some(place) {
                    row_line.bg(style::tint_color(cx))
                } else {
                    row_line
                };
                row_line
                    .on_click(move |_, _, _| store.ask(StoreRequest::OpenMatch(match_id)))
                    .child(how_it_went(row, board, cx))
            });
        let all = style::small(style::ghost_button("home-recent-all", "All matches"))
            .mr(-space::ROW_BLEED)
            .on_click(
                cx.listener(|workspace, _, _, cx| workspace.show_screen(Screen::Matches, cx)),
            );
        tile(cx)
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .px(space::INSET)
                    .pt(space::INSET)
                    .pb(space::S12)
                    .child(tile_head(
                        style::group_label("Newest matches", cx),
                        Some(all),
                    )),
            )
            .children(rows)
    }
}

fn watched_words(flag: Flag, board: &Board<'_>, cx: &App) -> Div {
    let count = board
        .mistakes
        .iter()
        .find(|counted| counted.flag == flag)
        .map_or(0, |counted| counted.count);
    let times = if count == 1 { "time" } else { "times" };
    style::note(
        format!(
            "{}: your mistake {count} {times} in your {}.",
            flag_title(flag, &board.words),
            last_matches_text(board.rates.len())
        ),
        cx,
    )
    .text_size(style::CAPTION)
}

/// How many of the user's matches a tile counts over, once there are any.
fn over_last_matches(board: &Board<'_>, cx: &App) -> Option<Div> {
    let counted = board.rates.len();
    (counted > 0).then(|| style::note(last_matches_text(counted), cx).text_size(style::CAPTION))
}

/// Tiles side by side are one height, so their bottom edges line up too.
fn tile_row() -> Div {
    style::row().w_full().gap(space::GRID_GAP).items_stretch()
}

fn head(library: &Library, board: &Board<'_>, cx: &App) -> Div {
    let settings = library.user.read(cx).settings();
    let who = match (settings.my_steam_id, &settings.me_name) {
        (None, _) if board.rows.is_empty() => "Drop a demo to start.".to_owned(),
        (Some(_), Some(name)) => format!("Reviewing as {name}."),
        (Some(_), None) => String::new(),
        (None, _) => "Press This is me in Review to see your progress.".to_owned(),
    };
    let goal = settings.review.weekly_goal.matches();
    // With no match yet there is nothing to count toward it.
    let line = match goal.zip(board.me).filter(|_| !board.rows.is_empty()) {
        Some((goal, me)) => {
            let done = reviewed_this_week(board.rows, me, board.judged);
            let counted = format!("{done} of {goal} reviewed this week.");
            if who.is_empty() {
                counted
            } else {
                format!("{who} {counted}")
            }
        }
        None => who,
    };
    style::column()
        .gap(space::LINE_GAP)
        .child(style::title("Home", cx))
        .children((!line.is_empty()).then(|| style::note(line, cx)))
}

/// Matches played since Monday with a flag of mine, every one looked at.
fn reviewed_this_week(rows: &[MatchRow], me: SteamId, judged: &JudgedCounts) -> usize {
    let now = now();
    let offset = utc_offset_at(now);
    rows.iter()
        .filter(|row| same_week(row.listed_at(), now, offset))
        .filter_map(|row| row.line_of(Some(me)).map(|line| (row, line)))
        .filter(|(row, line)| {
            line.flags > 0 && judged.in_match(row.match_id, line.steam_id) >= line.flags
        })
        .count()
}

fn recent_row(place: usize, row: &MatchRow, cx: &App) -> gpui_kit::Stateful<Div> {
    let under_pointer = style::tint_color(cx);
    style::row()
        .id(("home-recent", place))
        .w_full()
        .h(px(RECENT_ROW_HEIGHT))
        .px(space::INSET)
        .gap(space::S12)
        .items_center()
        .border_t_1()
        .border_color(style::line_color(cx))
        .cursor_pointer()
        .hover(move |row| row.bg(under_pointer))
        .child(
            style::fact_name(map_title(&row.map), cx)
                .w(px(MAP_NAME_WIDTH))
                .flex_none(),
        )
}

fn how_it_went(row: &MatchRow, board: &Board<'_>, cx: &App) -> Div {
    let (result, progress) = match row.line_of(board.me) {
        Some(line) => {
            let judged = board.judged.in_match(row.match_id, line.steam_id);
            (result(row, line, cx), reviewed(judged, line.flags, cx))
        }
        None => (match_score(row, cx), div()),
    };
    style::row()
        .flex_1()
        .gap(space::S12)
        .items_center()
        .child(result)
        .child(
            style::note(played_on(row), cx)
                .text_size(style::CAPTION)
                .flex_1(),
        )
        .child(progress)
}

fn tile(cx: &App) -> Div {
    style::surface(cx).flex().flex_col()
}

fn padded_tile(cx: &App) -> Div {
    tile(cx).p(space::INSET).gap(space::S8)
}

/// A tile's label line, one height whether or not a small button sits at
/// its end, so labels in tiles side by side line up.
fn tile_head(label: impl IntoElement, aside: Option<impl IntoElement>) -> Div {
    style::row()
        .w_full()
        .h(space::S24)
        .flex_none()
        .justify_between()
        .items_center()
        .child(label)
        .children(aside)
}

fn map_stage(art: Option<Arc<RenderImage>>, row: &MatchRow, me: Option<SteamId>, cx: &App) -> Div {
    let map = match art {
        Some(art) => img(art)
            .size(px(MAP_SIZE))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => style::title(map_title(&row.map), cx)
            .text_size(px(40.))
            .text_color(style::stage_line_color())
            .into_any_element(),
    };
    style::column()
        .relative()
        .w_full()
        .h(px(STAGE_HEIGHT))
        .flex_none()
        .items_center()
        .justify_center()
        .bg(style::stage_color())
        .child(map)
        .child(stage_corner(row, me, cx))
}

fn stage_corner(row: &MatchRow, me: Option<SteamId>, cx: &App) -> Div {
    let (ours, theirs) = row.score_shown(me);
    let chip = div()
        .px(space::S6)
        .py(space::S2)
        .rounded(px(4.))
        .bg(style::this_color(cx).opacity(0.22))
        .text_size(style::CAPTION)
        .font_weight(FontWeight::MEDIUM)
        .text_color(style::stage_text_color())
        .child("Up next");
    style::row()
        .absolute()
        .top_4()
        .left_4()
        .right_4()
        .justify_between()
        .items_center()
        .child(
            style::row()
                .gap(space::S8)
                .items_center()
                .child(chip)
                .child(
                    div()
                        .text_size(style::CAPTION)
                        .text_color(style::stage_quiet_color())
                        .child(played_on(row)),
                ),
        )
        .child(
            style::digits(format!("{ours} : {theirs}"), cx).text_color(style::stage_text_color()),
        )
}

fn up_next_words(next: UpNext, row: &MatchRow) -> String {
    let day = played_on(row);
    match next.flags_left {
        Some(1) => format!("{day} · 1 flag"),
        Some(left) => format!("{day} · {left} flags"),
        None => format!("{day} · {} rounds", row.rounds),
    }
}

fn empty_library(cx: &App) -> Div {
    style::column()
        .w_full()
        .p(space::S32)
        .gap(space::S8)
        .child(style::subtitle("No matches yet", cx))
        .child(style::note(
            "Drop a demo here, or download a match in CS2.",
            cx,
        ))
}

fn caught_up(cx: &App) -> Div {
    style::row()
        .w_full()
        .p(space::S32)
        .gap(space::S12)
        .items_center()
        .child(style::icon(Ic::CircleCheck, style::good_color(cx)))
        .child(style::note("All caught up.", cx))
}

fn trend_tile(board: &Board<'_>, cx: &App) -> Div {
    let tile = padded_tile(cx).w_full();
    let label = style::group_label("Your flags per 10 rounds", cx);
    let (Some(newest), Some(usual)) = (board.rates.last(), usual_rate(&board.rates)) else {
        return tile
            .child(tile_head(label, None::<Div>))
            .child(style::note("Trend shows after two matches.", cx));
    };
    let now = newest.per_ten_rounds;
    let (words, color) = trend_words(now, usual, cx);
    let headline = style::row()
        .gap(space::S12)
        .items_end()
        .child(big_number(format!("{now:.1}"), cx))
        .child(div().pb(space::S4).text_sm().text_color(color).child(words));
    let legend = style::row()
        .gap(space::S16)
        .items_center()
        .child(legend_key(style::this_color(cx), "newest match", cx))
        .child(legend_key(
            style::usual_color(cx),
            format!("your usual {usual:.1}"),
            cx,
        ));
    tile.child(tile_head(label, Some(legend)))
        .child(headline)
        .child(trend_bars(&board.rates, usual, cx))
        .child(trend_ends(board.rates.len(), cx))
}

fn trend_ends(matches: usize, cx: &App) -> Div {
    style::row()
        .w_full()
        .justify_between()
        .child(style::note(format!("{matches} matches ago"), cx).text_size(style::CAPTION))
        .child(style::note("newest", cx).text_size(style::CAPTION))
}

fn trend_words(now: f32, usual: f32, cx: &App) -> (String, Hsla) {
    let step = now - usual;
    if step.abs() < STEADY_WITHIN {
        return (
            "→ the same as your usual".to_owned(),
            style::quiet_color(cx),
        );
    }
    if step < 0.0 {
        return (
            format!("↓ {:.1} under your usual", -step),
            style::good_color(cx),
        );
    }
    (
        format!("↑ {step:.1} over your usual"),
        style::loss_color(cx),
    )
}

fn trend_bars(rates: &[FlagRate], usual: f32, cx: &App) -> Div {
    let top = rates
        .iter()
        .map(|rate| rate.per_ten_rounds)
        .fold(usual, f32::max)
        .max(f32::EPSILON)
        * TREND_HEADROOM;
    let newest = rates.len().saturating_sub(1);
    let bars = rates.iter().enumerate().map(|(place, rate)| {
        let color = if place == newest {
            style::this_color(cx)
        } else {
            cx.theme().border
        };
        let share = (rate.per_ten_rounds / top).max(0.02);
        div()
            .flex_1()
            .max_w(px(BAR_MAX_WIDTH))
            .h(relative(share))
            .rounded_t(px(2.))
            .bg(color)
    });
    let usual_line = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(relative(usual / top))
        .h(px(LINE_HEIGHT))
        .bg(style::usual_color(cx));
    style::row()
        .relative()
        .w_full()
        .h(px(TREND_HEIGHT))
        .gap(px(BAR_GAP))
        .justify_end()
        .items_end()
        .children(bars)
        .child(usual_line)
}

fn legend_key(color: Hsla, text: impl Into<gpui_kit::SharedString>, cx: &App) -> Div {
    style::row()
        .gap(space::S6)
        .items_center()
        .child(div().w(px(12.)).h(px(LINE_HEIGHT)).bg(color))
        .child(style::note(text, cx).text_size(style::CAPTION))
}

fn big_number(text: String, cx: &App) -> Div {
    style::title(text, cx)
        .text_size(px(34.))
        .line_height(px(38.))
}

fn record_tile(board: &Board<'_>, cx: &App) -> Div {
    let tile = padded_tile(cx).flex_1().min_w_0();
    let played: Vec<MatchRow> = board
        .rows
        .iter()
        .filter(|row| board.rates.iter().any(|rate| rate.match_id == row.match_id))
        .cloned()
        .collect();
    let Some(record) = my_record(&played, board.me, board.judged) else {
        return tile
            .child(tile_head(
                style::group_label("Your record", cx),
                None::<Div>,
            ))
            .child(style::note("Shows once you press This is me.", cx));
    };
    let kd = f64::from(record.kills) / f64::from(record.deaths.max(1));
    tile.child(tile_head(
        style::group_label(format!("Your record · last {}", played.len()), cx),
        None::<Div>,
    ))
    .child(big_number(format!("{} – {}", record.won, record.lost), cx))
    .child(style::note(
        format!("Won – lost · K/D {kd:.2} · ADR {:.0}", record.adr()),
        cx,
    ))
}

/// Left out until a flag is marked My mistake: an empty card says nothing.
fn mistakes_tile(board: &Board<'_>, watched: Option<Flag>, cx: &App) -> Option<Div> {
    let tile = padded_tile(cx).w_full();
    let label = tile_head(
        style::group_label("Your mistakes, by kind", cx),
        over_last_matches(board, cx),
    );
    let top = board.mistakes.first()?.count;
    let words = &board.words;
    let lines = board
        .mistakes
        .iter()
        .take(KINDS_SHOWN)
        .enumerate()
        .map(|(place, counted)| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a few hundred judgments at most"
            )]
            let share = counted.count as f32 / top as f32;
            let marked = match watched {
                Some(flag) => counted.flag == flag,
                None => place == 0,
            };
            kind_line(counted, words, share, marked, cx)
        });
    Some(tile.child(label).children(lines))
}

fn kind_line(counted: &MistakeCount, words: &Words, share: f32, marked: bool, cx: &App) -> Div {
    let color = if marked {
        style::this_color(cx)
    } else {
        cx.theme().border
    };
    style::row()
        .w_full()
        .gap(space::S12)
        .items_center()
        .child(
            div()
                .w(px(KIND_NAME_WIDTH))
                .flex_none()
                .text_sm()
                .child(flag_title(counted.flag, words)),
        )
        .child(
            div()
                .flex_1()
                .h(px(KIND_BAR_HEIGHT))
                .rounded(px(3.))
                .bg(cx.theme().muted)
                .child(div().h_full().w(relative(share)).rounded(px(3.)).bg(color)),
        )
        .child(style::digits(counted.count.to_string(), cx).text_sm())
}
