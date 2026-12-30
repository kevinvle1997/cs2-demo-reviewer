use std::iter::successors;

use csmango_driver_os::utc_offset_at;
use csmango_engine::{
    Flag, Focus, FocusPlan, FocusProgress, FocusSpot, FocusSuggestion, Habit, HabitChange,
    Language, Words, flag_title, focus_plan_for, focus_progress, recurring_habits, spot_title,
    suggest_focus, words_in,
};
use csmango_feature_habits::{FocusLines, focus_lines};
use csmango_feature_review::flag_after;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px, relative,
};

use crate::panels::LibraryPanel;
use crate::space;
use crate::store_thread::{StoreHandle, StoreRequest};
use crate::style;
use crate::style::TypeScale as _;
use crate::user_state::UserState;

/// The goal and cue boxes: wide enough for a habit in a sentence, narrow
/// enough to read at a glance.
const FORM_WIDTH: f32 = 640.0;
const HABITS_LISTED: usize = 5;
const SINCE_BAR_HEIGHT: f32 = 36.0;
const SINCE_BAR_WIDTH: f32 = 14.0;

pub(crate) struct FocusPanel {
    store: StoreHandle,
    list: Entity<LibraryPanel>,
    user: Entity<UserState>,
    words: Words,
    inputs: Option<FocusInputs>,
    flag: Option<Flag>,
    spot: Option<FocusSpot>,
    /// Words to put in the form the next time it is drawn.
    filling: Option<FocusPlan>,
    /// Start focus was pressed with no goal written.
    asked_without_goal: bool,
}

struct FocusInputs {
    habit: Entity<InputState>,
    cue: Entity<InputState>,
}

/// What the user's flags across matches say, worked out once a draw.
struct Reading {
    suggestion: Option<FocusSuggestion>,
    habits: Vec<Habit>,
    progress: Option<FocusProgress>,
}

impl FocusPanel {
    pub(crate) fn new(
        list: Entity<LibraryPanel>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            list,
            user,
            words: words_in(Language::English),
            inputs: None,
            flag: None,
            spot: None,
            filling: None,
            asked_without_goal: false,
        }
    }

    /// Puts a plan in the form, for the user to change or start.
    pub(crate) fn fill(&mut self, plan: FocusPlan, cx: &mut Context<Self>) {
        self.flag = plan.flag;
        self.spot.clone_from(&plan.spot);
        self.filling = Some(plan);
        cx.notify();
    }

    fn reading(&self, cx: &App) -> Reading {
        let list = self.list.read(cx);
        let Some(flags) = list.my_flags(cx) else {
            return Reading {
                suggestion: None,
                habits: Vec::new(),
                progress: None,
            };
        };
        Reading {
            suggestion: suggest_focus(&flags, &self.words),
            habits: recurring_habits(&flags),
            progress: self
                .user
                .read(cx)
                .habits()
                .current()
                .and_then(|focus| focus_progress(&flags, focus)),
        }
    }

    fn inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Entity<InputState>) {
        let inputs = match &self.inputs {
            Some(inputs) => (inputs.habit.clone(), inputs.cue.clone()),
            None => {
                let habit = cx.new(|cx| {
                    InputState::new(window, cx).placeholder("Goal, e.g. stop before I shoot")
                });
                let cue = cx.new(|cx| {
                    InputState::new(window, cx).placeholder("Cue, e.g. when I hear steps")
                });
                self.inputs = Some(FocusInputs {
                    habit: habit.clone(),
                    cue: cue.clone(),
                });
                (habit, cue)
            }
        };
        if let Some(plan) = self.filling.take() {
            let (habit, cue) = &inputs;
            habit.update(cx, |input, cx| input.set_value(plan.habit, window, cx));
            cue.update(cx, |input, cx| input.set_value(plan.cue, window, cx));
        }
        inputs
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inputs) = &self.inputs else {
            return;
        };
        let habit = inputs.habit.read(cx).value().trim().to_owned();
        if habit.is_empty() {
            self.asked_without_goal = true;
            cx.notify();
            return;
        }
        self.asked_without_goal = false;
        let cue = inputs.cue.read(cx).value().trim().to_owned();
        let plan = FocusPlan {
            habit,
            cue,
            flag: self.flag,
            spot: self.spot.take().filter(|_| self.flag.is_some()),
            flag_of_another_build: None,
        };
        self.store
            .ask(StoreRequest::Habit(HabitChange::Start(plan)));
        for input in [&inputs.habit, &inputs.cue] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.flag = None;
        window.blur(cx);
        cx.notify();
    }

    fn pick_flag(&mut self, flag: Option<Flag>, cx: &mut Context<Self>) {
        if flag != self.flag {
            self.spot = None;
        }
        self.flag = flag;
        cx.notify();
    }

    fn flag_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name = |flag: Option<Flag>| {
            flag.map_or_else(
                || "No flag".to_owned(),
                |flag| flag_title(flag, &self.words),
            )
        };
        let choices: Vec<(Option<Flag>, String)> = std::iter::once(None)
            .chain(successors(flag_after(None), |flag| flag_after(Some(*flag))).map(Some))
            .map(|flag| (flag, name(flag)))
            .collect();
        let (panel, picked) = (cx.entity(), self.flag);
        style::small(style::ghost_button("focus-flag", name(picked)))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                choices.iter().fold(menu, |menu, (flag, label)| {
                    let (panel, flag) = (panel.clone(), *flag);
                    let item = PopupMenuItem::new(label.clone())
                        .checked(flag == picked)
                        .on_click(move |_, _, cx| {
                            panel.update(cx, |panel, cx| panel.pick_flag(flag, cx));
                        });
                    menu.item(item)
                })
            })
    }

    /// With no focus there is no card: the suggestion and the form under
    /// it are the page.
    fn current(&self, progress: Option<&FocusProgress>, cx: &Context<Self>) -> Option<Div> {
        let card = card(cx).child(style::fact_name("Your focus", cx));
        let focus = self.user.read(cx).habits().current()?;
        let looks_done = progress.is_some_and(|progress| progress.looks_done);
        let end = if looks_done {
            style::main_button("end-focus", "End focus")
        } else {
            style::small(style::quiet_button("end-focus", "End focus"))
        }
        .on_click(
            cx.listener(|panel, _, _, _| panel.store.ask(StoreRequest::Habit(HabitChange::End))),
        );
        let lines = lines_of(focus_lines(focus, &self.words, &utc_offset_at), cx);
        Some(
            card.child(lines)
                .children(progress.map(|progress| progress_block(progress, cx)))
                .child(style::row().pt(space::S8).child(end)),
        )
    }

    fn suggestion(&self, suggestion: Option<&FocusSuggestion>, cx: &Context<Self>) -> Option<Div> {
        let suggestion = suggestion?;
        let current = self
            .user
            .read(cx)
            .habits()
            .current()
            .map(|focus| &focus.plan);
        let same = current.is_some_and(|plan| {
            plan.flag == suggestion.plan.flag && plan.spot == suggestion.plan.spot
        });
        if same {
            return None;
        }
        let plan = suggestion.plan.clone();
        let take = style::small(style::quiet_button("use-suggestion", "Use this"))
            .on_click(cx.listener(move |panel, _, _, cx| panel.fill(plan.clone(), cx)));
        Some(
            card(cx)
                .child(style::fact_name("Suggested focus", cx))
                .child(style::subtitle(suggestion.plan.habit.clone(), cx))
                .child(style::note(suggestion.why.clone(), cx))
                .child(style::note(format!("Cue: {}", suggestion.plan.cue), cx))
                .child(style::row().pt(space::S8).child(take)),
        )
    }

    fn habit_list(&self, habits: &[Habit], cx: &Context<Self>) -> Option<Div> {
        if habits.is_empty() {
            return None;
        }
        let rows = habits
            .iter()
            .take(HABITS_LISTED)
            .enumerate()
            .map(|(at, habit)| {
                let plan = focus_plan_for(habit.flag, Some(habit.spot.clone()), &self.words);
                let id = SharedString::from(format!("focus-habit-{at}"));
                let work_on = style::small(style::ghost_button(id, "Work on this"))
                    .on_click(cx.listener(move |panel, _, _, cx| panel.fill(plan.clone(), cx)));
                habit_line(habit, &self.words, cx).child(work_on)
            });
        Some(
            card(cx)
                .child(style::fact_name("Your habits", cx))
                .child(style::note(
                    "Same flag, same spot, in several of your last 20 matches.",
                    cx,
                ))
                .children(rows),
        )
    }

    fn form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (habit, cue) = self.inputs(window, cx);
        let replaces = self
            .user
            .read(cx)
            .habits()
            .current()
            .is_some()
            .then(|| style::note("Replaces your current focus.", cx));
        let spot = self.spot.as_ref().map(|spot| {
            let anywhere = style::small(style::ghost_button("focus-any-spot", "Anywhere"))
                .on_click(cx.listener(|panel, _, _, cx| {
                    panel.spot = None;
                    cx.notify();
                }));
            style::row()
                .gap(space::S8)
                .items_center()
                .child(style::note(format!("At {}", spot_title(spot)), cx))
                .child(anywhere)
        });
        card(cx)
            .child(style::fact_name("A new focus", cx))
            .child(
                style::column()
                    .w_full()
                    .max_w(px(FORM_WIDTH))
                    .gap(space::S8)
                    .child(Input::new(&habit))
                    .child(Input::new(&cue)),
            )
            .child(
                style::row()
                    .gap(space::S8)
                    .items_center()
                    .child(style::note("Track with flag:", cx))
                    .child(self.flag_menu(cx)),
            )
            .children(spot)
            .children(replaces)
            .child(self.start_row(&habit, cx))
    }

    /// Start focus, and why it did nothing if it was pressed with no goal.
    fn start_row(&self, habit: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let start = style::main_button("start-focus", "Start focus")
            .on_click(cx.listener(|panel, _, window, cx| panel.start(window, cx)));
        let still_missing = self.asked_without_goal && habit.read(cx).value().trim().is_empty();
        let goal_missing = still_missing
            .then(|| style::note("Write a goal first.", cx).text_color(style::warn_color(cx)));
        style::row()
            .pt(space::S8)
            .gap(space::S12)
            .items_center()
            .child(start)
            .children(goal_missing)
    }

    fn history(&self, cx: &Context<Self>) -> Option<Div> {
        let mut past = self.user.read(cx).habits().history().peekable();
        past.peek()?;
        let card = card(cx).child(style::fact_name("Before", cx));
        Some(past.fold(card, |card, focus: &Focus| {
            card.child(lines_of(focus_lines(focus, &self.words, &utc_offset_at), cx).pt(space::S8))
        }))
    }
}

/// One habit in a line: the kind, where, and how often.
pub(crate) fn habit_line(habit: &Habit, words: &Words, cx: &App) -> Div {
    style::row()
        .w_full()
        .gap(space::S12)
        .items_center()
        .child(
            style::column()
                .flex_1()
                .min_w_0()
                .child(div().small_text().child(flag_title(habit.flag, words)))
                .child(style::note(spot_title(&habit.spot), cx).caption_text()),
        )
        .child(style::digits(format!("{}×", habit.times), cx).small_text())
        .child(style::note(format!("in {} matches", habit.matches), cx).caption_text())
}

/// The watched flag per 10 rounds before the focus and since, in words.
pub(crate) fn progress_words(progress: &FocusProgress) -> Vec<String> {
    let matches = |count: usize| style::plural(count, "match", "matches");
    let mut lines = Vec::new();
    match progress.before {
        Some(before) => lines.push(format!(
            "Before: {:.1} per 10 rounds, over {}.",
            before.per_ten_rounds,
            matches(before.matches)
        )),
        None => lines.push("Before: no earlier matches.".to_owned()),
    }
    match progress.since {
        Some(since) => lines.push(format!(
            "Since: {:.1} per 10 rounds, over {}.",
            since.per_ten_rounds,
            matches(since.matches)
        )),
        None => lines.push("Since: play a match to see.".to_owned()),
    }
    if progress.looks_done {
        lines.push("Half your old rate or less for 5 matches. Looks done.".to_owned());
    }
    lines
}

fn progress_block(progress: &FocusProgress, cx: &App) -> Div {
    let top = progress
        .each_since
        .iter()
        .copied()
        .chain(progress.before.map(|before| before.per_ten_rounds))
        .fold(0.0_f32, f32::max);
    let bars = (top > 0.0 && !progress.each_since.is_empty()).then(|| {
        progress.each_since.iter().fold(
            style::row()
                .gap(space::S4)
                .items_end()
                .h(px(SINCE_BAR_HEIGHT)),
            |row, rate| {
                row.child(
                    div()
                        .w(px(SINCE_BAR_WIDTH))
                        .h(relative((rate / top).max(0.04)))
                        .rounded(style::RADIUS_SM)
                        .bg(style::this_color(cx)),
                )
            },
        )
    });
    let done = progress.looks_done;
    let lines = progress_words(progress).into_iter().map(move |line| {
        let note = style::note(line, cx);
        if done {
            note.text_color(style::good_color(cx))
        } else {
            note
        }
    });
    style::column()
        .pt(space::S8)
        .gap(space::S4)
        .children(lines)
        .children(bars)
}

fn card(cx: &App) -> Div {
    style::surface(cx)
        .w_full()
        .p(space::INSET)
        .gap(space::S8)
        .flex()
        .flex_col()
}

fn lines_of(lines: FocusLines, cx: &App) -> Div {
    let cue = (!lines.cue.is_empty()).then(|| style::note(format!("Cue: {}", lines.cue), cx));
    let watches = lines
        .watches
        .map(|flag| style::note(format!("Watches: {flag}"), cx));
    let spot = lines
        .spot
        .map(|spot| style::note(format!("At: {spot}"), cx));
    style::column()
        .gap(space::S4)
        .child(style::subtitle(lines.habit, cx))
        .children(cue)
        .children(watches)
        .children(spot)
        .child(style::note(lines.dates, cx))
}

impl Render for FocusPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reading = self.reading(cx);
        let form = self.form(window, cx);
        let page = style::column()
            .child(style::title("Focus", cx))
            .children(self.current(reading.progress.as_ref(), cx))
            .children(self.suggestion(reading.suggestion.as_ref(), cx))
            .children(self.habit_list(&reading.habits, cx))
            .child(form)
            .children(self.history(cx));
        style::page_frame(page, space::PAGE_WIDTH)
            .id("focus-screen")
            .overflow_y_scroll()
    }
}
