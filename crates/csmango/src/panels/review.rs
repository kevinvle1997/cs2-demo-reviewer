use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{
    FindingFilter, Judgments, Language, OpenMatch, Settings, Verdict, Words, words_in,
};
use csmango_feature_replay::Replay;
use csmango_feature_review::{
    ReviewQueue, Step, evidence_sentences, flag_after, flag_title, judge_request, judged_line,
    metric_lines, player_after, queue_line, verdict_of,
};
use gpui_kit::{
    Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
};

use crate::panels::{ReplayPanel, dock_panel};
use crate::store_thread::{Ask, StoreHandle};
use crate::style;

/// What the rules flagged in the open match, the gravest first. Picking a
/// flag plays the replay from a little before it and shows its evidence.
pub(crate) struct ReviewPanel {
    focus_handle: FocusHandle,
    store: StoreHandle,
    replay_panel: Entity<ReplayPanel>,
    /// The match on show, shared with the replay panel.
    replay: Rc<RefCell<Option<Replay>>>,
    /// `None` until a match is open.
    queue: Option<ReviewQueue>,
    settings: Settings,
    /// What the user has said of flags so far, in every match.
    judgments: Judgments,
    words: Words,
}

dock_panel!(ReviewPanel, name: "ReviewPanel", title: "Review");

impl ReviewPanel {
    pub(crate) fn new(
        replay_panel: Entity<ReplayPanel>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        Self {
            focus_handle: cx.focus_handle(),
            store,
            replay_panel,
            replay,
            queue: None,
            settings: Settings::default(),
            judgments: Judgments::default(),
            words: words_in(Language::English),
        }
    }

    /// The replay panel has a new match: its queue replaces the old one.
    pub(crate) fn show_match(&mut self, cx: &mut Context<Self>) {
        let queue = self
            .replay
            .borrow()
            .as_ref()
            .map(|replay| ReviewQueue::new(replay.open(), &self.settings));
        self.queue = queue;
        self.mark_flags(cx);
        cx.notify();
    }

    /// The settings as kept. They decide whose flags the next match opens
    /// on; the queue on show keeps the filter the user gave it.
    pub(crate) fn show_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// The judgments as kept, after the start and after each new one.
    pub(crate) fn show_judgments(&mut self, judgments: Judgments, cx: &mut Context<Self>) {
        self.judgments = judgments;
        cx.notify();
    }

    /// Says the selected flag was right or wrong. Saying it twice says
    /// it once, so a key held down cannot undo itself.
    pub(crate) fn judge_selected(&mut self, verdict: Verdict, cx: &mut Context<Self>) {
        self.judge(Some(verdict), cx);
    }

    /// What a verdict button does: says its verdict, or takes it back if
    /// it is the one already said.
    fn press_verdict(&mut self, verdict: Verdict, cx: &mut Context<Self>) {
        let said = self.queue.as_ref().and_then(|queue| {
            let replay = self.replay.borrow();
            verdict_of(&self.judgments, replay.as_ref()?.open(), queue.selected()?)
        });
        self.judge((said != Some(verdict)).then_some(verdict), cx);
    }

    fn judge(&mut self, verdict: Option<Verdict>, cx: &mut Context<Self>) {
        let selected = self.queue.as_ref().and_then(ReviewQueue::selected);
        let request = selected.and_then(|finding| {
            let replay = self.replay.borrow();
            judge_request(replay.as_ref()?.open(), finding, verdict)
        });
        if let Some(request) = request {
            self.store.ask(Ask::Judge(Box::new(request)));
        }
        cx.notify();
    }

    /// Goes to the flag after or before the selected one.
    pub(crate) fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        let to = self.queue.as_mut().and_then(|queue| queue.step(step));
        self.go_to(to, cx);
    }

    fn select(&mut self, finding: usize, cx: &mut Context<Self>) {
        let selected = self.queue.as_mut().and_then(|queue| {
            queue.select(finding);
            queue.selected()
        });
        self.go_to(selected, cx);
    }

    fn go_to(&mut self, finding: Option<usize>, cx: &mut Context<Self>) {
        if let Some(finding) = finding {
            self.replay_panel
                .update(cx, |panel, cx| panel.go_to_flag(finding, cx));
        }
        cx.notify();
    }

    /// Changes the filter with what the open match says comes next.
    fn change_filter(
        &mut self,
        change: fn(FindingFilter, &OpenMatch) -> FindingFilter,
        cx: &mut Context<Self>,
    ) {
        if let (Some(replay), Some(queue)) = (self.replay.borrow().as_ref(), &mut self.queue) {
            queue.set_filter(change(queue.filter(), replay.open()), replay.open());
        }
        self.mark_flags(cx);
        cx.notify();
    }

    /// The timeline marks the flags this queue shows.
    fn mark_flags(&self, cx: &mut Context<Self>) {
        let Some(filter) = self.queue.as_ref().map(ReviewQueue::filter) else {
            return;
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.show_flags(filter, cx));
    }

    fn filters(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let filter = queue.filter();
        let shown_player = filter
            .player
            .and_then(|slot| open.players.get(usize::from(slot.0)));
        let whose =
            shown_player.map_or_else(|| "Everyone".to_owned(), |player| player.name.clone());
        let what = filter.flag.map_or_else(
            || "Every flag".to_owned(),
            |flag| flag_title(flag, &self.words),
        );
        let next_player = |filter: FindingFilter, open: &OpenMatch| FindingFilter {
            player: player_after(filter.player, open),
            ..filter
        };
        let next_flag = |filter: FindingFilter, _: &OpenMatch| FindingFilter {
            flag: flag_after(filter.flag),
            ..filter
        };
        let row =
            style::row()
                .flex_wrap()
                .gap_2()
                .child(style::quiet_button("filter-player", whose).on_click(
                    cx.listener(move |panel, _, _, cx| panel.change_filter(next_player, cx)),
                ))
                .child(style::quiet_button("filter-flag", what).on_click(
                    cx.listener(move |panel, _, _, cx| panel.change_filter(next_flag, cx)),
                ));
        let Some(player) = shown_player else {
            return row;
        };
        if self.settings.my_steam_id == Some(player.steam_id) {
            return row.child(style::note("This is you", cx));
        }
        let (store, steam_id) = (self.store.clone(), player.steam_id);
        row.child(
            style::quiet_button("this-is-me", "This is me")
                .on_click(move |_, _, _| store.ask(Ask::SetMe(Some(steam_id)))),
        )
    }

    /// What the rules measured for the player the queue is filtered to.
    fn measures(
        &self,
        body: Div,
        queue: &ReviewQueue,
        open: &OpenMatch,
        cx: &Context<Self>,
    ) -> Div {
        let Some(player) = queue.filter().player else {
            return body;
        };
        let lines = metric_lines(open, player, &self.words);
        lines.into_iter().fold(body, |body, line| {
            body.child(
                style::row()
                    .w_full()
                    .justify_between()
                    .gap_4()
                    .child(style::fact_value(line.name, cx))
                    .child(style::fact_name(line.value, cx)),
            )
        })
    }

    /// The two buttons under a selected flag's evidence, with the one the
    /// user already picked standing out.
    fn verdict_buttons(&self, said: Option<Verdict>, cx: &Context<Self>) -> Div {
        let button = |id, label, verdict| {
            let button = if said == Some(verdict) {
                style::main_button(id, label)
            } else {
                style::quiet_button(id, label)
            };
            button.on_click(cx.listener(move |panel, _, _, cx| panel.press_verdict(verdict, cx)))
        };
        style::row()
            .pl_4()
            .pb_2()
            .gap_2()
            .child(button("judge-right", "Right (R)", Verdict::Right))
            .child(button("judge-wrong", "Wrong (W)", Verdict::Wrong))
    }

    fn steps(&self, queue: &ReviewQueue, cx: &Context<Self>) -> Div {
        let shown = queue.order().len();
        let place = queue
            .selected()
            .and_then(|finding| queue.order().iter().position(|shown| *shown == finding));
        let count = match place {
            Some(place) => format!("{} of {shown}", place + 1),
            None if shown == 1 => "1 flag".to_owned(),
            None => format!("{shown} flags"),
        };
        let step_button = |id, label, step| {
            style::quiet_button(id, label)
                .on_click(cx.listener(move |panel, _, _, cx| panel.step(step, cx)))
        };
        style::row()
            .gap_2()
            .child(step_button("previous-flag", "Previous (P)", Step::Previous))
            .child(step_button("next-flag", "Next (N)", Step::Next))
            .child(style::fact_value(count, cx))
    }

    fn rows(&self, body: Div, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        if queue.order().is_empty() {
            return body.child(style::note("Nothing was flagged for this filter.", cx));
        }
        queue.order().iter().fold(body, |body, index| {
            let (index, selected) = (*index, queue.selected() == Some(*index));
            let Some(finding) = open.findings.get(index) else {
                return body;
            };
            let line = queue_line(finding, open, &self.words);
            let said = verdict_of(&self.judgments, open, index);
            let title = match said {
                Some(Verdict::Right) => format!("{} (judged right)", line.title),
                Some(Verdict::Wrong) => format!("{} (judged wrong)", line.title),
                None => line.title,
            };
            let row = style::flag_row(("flag", index), selected, cx)
                .child(style::fact_name(title, cx))
                .child(style::fact_value(
                    format!("{}, {}", line.who, line.when),
                    cx,
                ))
                .on_click(cx.listener(move |panel, _, _, cx| panel.select(index, cx)));
            if !selected {
                return body.child(row);
            }
            let sentences = evidence_sentences(finding, open, &self.words);
            body.child(row)
                .child(style::evidence(sentences, cx))
                .child(self.verdict_buttons(said, cx))
        })
    }
}

impl Render for ReviewPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let replay = self.replay.clone();
        let replay = replay.borrow();
        let body = style::panel_body(cx);
        let body = match (replay.as_ref(), &self.queue) {
            (Some(replay), Some(queue)) => {
                let open = replay.open();
                let body = body.child(self.filters(queue, open, cx));
                let body = self
                    .measures(body, queue, open, cx)
                    .child(self.steps(queue, cx))
                    .child(style::note(judged_line(&self.judgments), cx));
                self.rows(body, queue, open, cx)
            }
            (_, _) => body.child(style::note(
                "Open a match to see what is worth a second look in it.",
                cx,
            )),
        };
        scrolling(body)
    }
}

fn scrolling(body: Div) -> Stateful<Div> {
    body.id("review-panel").overflow_y_scroll()
}
