use std::iter::successors;

use csmango_engine::{Flag, Focus, FocusPlan, HabitChange, Habits, Language, Words, words_in};
use csmango_feature_habits::{FocusLines, flag_name, focus_lines};
use csmango_feature_review::flag_after;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window,
    px,
};

use crate::store_thread::{Ask, StoreHandle};
use crate::style;

/// Wide enough for a habit in a sentence, narrow enough to read at a glance.
const FOCUS_WIDTH: f32 = 640.0;

/// The Focus screen: the one habit the user works on, its cue, a way to
/// start the next one, and the ones before (HB1).
pub(crate) struct FocusPanel {
    store: StoreHandle,
    habits: Habits,
    words: Words,
    /// Made on the first draw, which has the window an input needs.
    inputs: Option<FocusInputs>,
    /// The flag the next focus watches, if any.
    flag: Option<Flag>,
}

struct FocusInputs {
    habit: Entity<InputState>,
    cue: Entity<InputState>,
}

impl FocusPanel {
    pub(crate) fn new(store: StoreHandle) -> Self {
        Self {
            store,
            habits: Habits::default(),
            words: words_in(Language::English),
            inputs: None,
            flag: None,
        }
    }

    pub(crate) fn show_habits(&mut self, habits: Habits, cx: &mut Context<Self>) {
        self.habits = habits;
        cx.notify();
    }

    /// Whether a box of the form holds the keyboard: the screen's single
    /// keys rest while it does.
    pub(crate) fn is_typing(&self, window: &Window, cx: &App) -> bool {
        self.inputs.as_ref().is_some_and(|inputs| {
            [&inputs.habit, &inputs.cue]
                .iter()
                .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
        })
    }

    fn inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Entity<InputState>) {
        if let Some(inputs) = &self.inputs {
            return (inputs.habit.clone(), inputs.cue.clone());
        }
        let habit = cx.new(|cx| {
            InputState::new(window, cx).placeholder("What to work on, such as: stop before I shoot")
        });
        let cue = cx.new(|cx| {
            InputState::new(window, cx).placeholder("What reminds you, such as: when I hear steps")
        });
        self.inputs = Some(FocusInputs {
            habit: habit.clone(),
            cue: cue.clone(),
        });
        (habit, cue)
    }

    /// Starts the focus the form holds, ending the one before.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inputs) = &self.inputs else {
            return;
        };
        let habit = inputs.habit.read(cx).value().trim().to_owned();
        if habit.is_empty() {
            return;
        }
        let cue = inputs.cue.read(cx).value().trim().to_owned();
        let plan = FocusPlan {
            habit,
            cue,
            flag: self.flag,
        };
        self.store.ask(Ask::Habit(HabitChange::Start(plan)));
        for input in [&inputs.habit, &inputs.cue] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.flag = None;
        window.blur(cx);
        cx.notify();
    }

    fn pick_flag(&mut self, flag: Option<Flag>, cx: &mut Context<Self>) {
        self.flag = flag;
        cx.notify();
    }

    /// The flag the next focus watches, picked from a menu of every kind.
    fn flag_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name = |flag: Option<Flag>| {
            flag.map_or_else(|| "No flag".to_owned(), |flag| flag_name(flag, &self.words))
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

    fn current(&self, cx: &Context<Self>) -> Div {
        let card = card(cx).child(style::fact_name("Your focus", cx));
        let Some(focus) = self.habits.current() else {
            return card.child(style::note(
                "No focus yet. Pick one thing to work on for your next few matches.",
                cx,
            ));
        };
        let end = style::small(style::quiet_button("end-focus", "End this focus"))
            .on_click(cx.listener(|panel, _, _, _| panel.store.ask(Ask::Habit(HabitChange::End))));
        card.child(lines_of(focus_lines(focus, &self.words), cx))
            .child(style::row().pt_2().child(end))
    }

    fn form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (habit, cue) = self.inputs(window, cx);
        let start = style::main_button("start-focus", "Start this focus")
            .on_click(cx.listener(|panel, _, window, cx| panel.start(window, cx)));
        let replaces = self
            .habits
            .current()
            .is_some()
            .then(|| style::note("Starting a new focus ends the one you have now.", cx));
        card(cx)
            .child(style::fact_name("A new focus", cx))
            .child(Input::new(&habit))
            .child(Input::new(&cue))
            .child(
                style::row()
                    .gap_2()
                    .items_center()
                    .child(style::note("The flag that shows it slipping:", cx))
                    .child(self.flag_menu(cx)),
            )
            .children(replaces)
            .child(style::row().pt_2().child(start))
    }

    fn history(&self, cx: &Context<Self>) -> Option<Div> {
        let mut past = self.habits.history().peekable();
        past.peek()?;
        let card = card(cx).child(style::fact_name("Before", cx));
        Some(past.fold(card, |card, focus: &Focus| {
            card.child(lines_of(focus_lines(focus, &self.words), cx).pt_2())
        }))
    }
}

fn card(cx: &App) -> Div {
    style::surface(cx).w_full().p_5().gap_2().flex().flex_col()
}

fn lines_of(lines: FocusLines, cx: &App) -> Div {
    let cue = (!lines.cue.is_empty()).then(|| style::note(format!("Cue: {}", lines.cue), cx));
    let watches = lines
        .watches
        .map(|flag| style::note(format!("Watches: {flag}"), cx));
    style::column()
        .gap_1()
        .child(style::subtitle(lines.habit, cx))
        .children(cue)
        .children(watches)
        .child(style::note(lines.dates, cx))
}

impl Render for FocusPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = self.form(window, cx);
        style::column()
            .id("focus-screen")
            .size_full()
            .overflow_y_scroll()
            .px_10()
            .py_8()
            .gap_5()
            .child(style::title("Focus", cx))
            .child(
                style::column()
                    .w_full()
                    .max_w(px(FOCUS_WIDTH))
                    .gap_5()
                    .child(self.current(cx))
                    .child(form)
                    .children(self.history(cx)),
            )
    }
}
