use std::cell::RefCell;
use std::iter::successors;
use std::rc::Rc;

use csmango_engine::{
    FindingFilter, Flag, FlagTopic, Focus, Judgments, Language, NOT_ON_ME, NotOnMe, OpenMatch,
    PlayerFact, Settings, SteamId, Verdict, Words, flag_topic, shows, words_in,
};
use csmango_feature_habits::{focus_lines, slips_in};
use csmango_feature_replay::Replay;
use csmango_feature_review::{
    FlagDetail, QueueLine, ReviewQueue, Step, flag_after, flag_detail, flag_title, flagged_rounds,
    judge_request, judged_line, metric_lines, player_after, queue_line, reason_of,
    set_aside_findings, verdict_of,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::panels::ReplayPanel;
use crate::store_thread::{StoreHandle, StoreRequest};
use crate::style::{self, Ic};

/// What the rules flagged in the open match, the gravest first. Picking a
/// flag plays the replay from a little before it and opens its evidence.
/// The same queue can be walked one flag at a time, with the list put away.
pub(crate) struct ReviewPanel {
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
    /// The list holds the whole queue, not only its gravest few.
    lists_all: bool,
    one_at_a_time: bool,
    /// Keeps a flag reached by key inside the part of the list on show.
    scroll: ScrollHandle,
    /// The habit the user works on, shown over the queue.
    focus: Option<Focus>,
    /// The last word the user gave, on one flag or on a kind of them, so
    /// it can be taken back or given a reason.
    last_word: Option<LastWord>,
    /// A flag to select once the judgments come back: one whose "not on
    /// me" was taken back, which the queue shows again.
    select_when_judged: Option<usize>,
}

/// A verdict just given, on the flags it was given on.
#[derive(Clone, Debug, PartialEq)]
struct LastWord {
    findings: Vec<usize>,
    verdict: Verdict,
}

/// Asks the window for Settings, on its card of thresholds: the user said
/// a rule keeps getting it wrong.
pub(crate) struct OpenThresholds;

impl EventEmitter<OpenThresholds> for ReviewPanel {}

/// After how many "the flag is wrong" on one kind the app offers to
/// loosen its rule.
const WRONG_FLAGS_BEFORE_TUNING: usize = 3;

/// One entry of a filter's menu.
struct FilterChoice {
    label: SharedString,
    filter: FindingFilter,
    is_chosen: bool,
}

/// A flag with what its card or its row says of it.
struct ShownFlag {
    index: usize,
    line: QueueLine,
    said: Option<Verdict>,
    detail: FlagDetail,
    topic: FlagTopic,
}

/// Tiles of evidence stand three to a row.
const TILES_A_ROW: usize = 3;
/// The width of "R12" in the rows' round column.
const ROUND_COLUMN: f32 = 32.0;
/// The bar down the left edge of an opened flag.
const FLAG_BAR: f32 = 3.0;

impl ReviewPanel {
    pub(crate) fn new(
        replay_panel: Entity<ReplayPanel>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        Self {
            store,
            replay_panel,
            replay,
            queue: None,
            settings: Settings::default(),
            judgments: Judgments::default(),
            words: words_in(Language::English),
            lists_all: false,
            one_at_a_time: false,
            scroll: ScrollHandle::new(),
            focus: None,
            last_word: None,
            select_when_judged: None,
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
        self.lists_all = false;
        self.last_word = None;
        self.refresh_set_aside(cx);
    }

    /// The open match's flags were made again with other thresholds. The
    /// list keeps its filter; what was selected may be another flag now.
    pub(crate) fn findings_changed(&mut self, cx: &mut Context<Self>) {
        {
            let replay = self.replay.borrow();
            let (Some(replay), Some(queue)) = (replay.as_ref(), self.queue.as_mut()) else {
                return;
            };
            queue.findings_changed(replay.open());
        }
        self.refresh_set_aside(cx);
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
        self.refresh_set_aside(cx);
        if let Some(finding) = self.select_when_judged.take() {
            self.select(finding, cx);
        }
    }

    /// The current focus, if the user has one.
    pub(crate) fn show_focus(&mut self, focus: Option<Focus>, cx: &mut Context<Self>) {
        self.focus = focus;
        cx.notify();
    }

    /// The queue leaves out the flags set aside as not a mistake. One just
    /// set aside gives way to the next, which the replay goes to.
    fn refresh_set_aside(&mut self, cx: &mut Context<Self>) {
        let moved_to = {
            let replay = self.replay.borrow();
            let (Some(replay), Some(queue)) = (replay.as_ref(), self.queue.as_mut()) else {
                return;
            };
            let before = queue.selected();
            queue.set_aside(
                set_aside_findings(&self.judgments, replay.open()),
                replay.open(),
            );
            queue.selected().filter(|_| queue.selected() != before)
        };
        self.mark_flags(cx);
        self.go_to(moved_to, cx);
    }

    /// Shows the flags set aside among the rest, or leaves them out again.
    pub(crate) fn toggle_set_aside(&mut self, cx: &mut Context<Self>) {
        if let (Some(replay), Some(queue)) = (self.replay.borrow().as_ref(), &mut self.queue) {
            queue.toggle_set_aside(replay.open());
        }
        self.mark_flags(cx);
        cx.notify();
    }

    /// How many flags the shown player has on a topic, or on all of them,
    /// for the sidebar to say beside its entries.
    pub(crate) fn flag_count(&self, topic: Option<FlagTopic>) -> Option<usize> {
        let replay = self.replay.borrow();
        let open = replay.as_ref()?.open();
        Some(self.queue.as_ref()?.count_on(topic, open))
    }

    /// How many of the shown player's flags the user has judged, and how
    /// many there are, set aside ones included: the open match's progress
    /// as its card in the sidebar draws it.
    pub(crate) fn judged_count(&self) -> Option<(usize, usize)> {
        let replay = self.replay.borrow();
        let open = replay.as_ref()?.open();
        let everything = FindingFilter {
            topic: None,
            flag: None,
            ..self.queue.as_ref()?.filter()
        };
        let on_show: Vec<usize> = (0..open.findings.len())
            .filter(|finding| shows(&everything, &open.findings[*finding]))
            .collect();
        let judged = on_show
            .iter()
            .filter(|finding| verdict_of(&self.judgments, open, **finding).is_some())
            .count();
        Some((judged, on_show.len()))
    }

    /// The topic the list is on, `None` on all of them.
    pub(crate) fn topic(&self) -> Option<FlagTopic> {
        self.queue.as_ref()?.filter().topic
    }

    /// Shows one topic's flags, or every topic's. A kind picked before is
    /// let go, since it may not be on the topic.
    pub(crate) fn show_topic(&mut self, topic: Option<FlagTopic>, cx: &mut Context<Self>) {
        let Some(filter) = self.queue.as_ref().map(ReviewQueue::filter) else {
            return;
        };
        let on_topic = FindingFilter {
            topic,
            flag: None,
            ..filter
        };
        self.set_filter(on_topic, cx);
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
        let Some(selected) = self.queue.as_ref().and_then(ReviewQueue::selected) else {
            return;
        };
        self.give_word(&[selected], verdict);
        self.last_word = verdict.map(|verdict| LastWord {
            findings: vec![selected],
            verdict,
        });
        cx.notify();
    }

    /// Sends the user's word on each of these flags to be kept.
    fn give_word(&self, findings: &[usize], verdict: Option<Verdict>) {
        let replay = self.replay.borrow();
        let Some(open) = replay.as_ref().map(Replay::open) else {
            return;
        };
        for finding in findings {
            if let Some(request) = judge_request(open, *finding, verdict) {
                self.store.ask(StoreRequest::Judge(Box::new(request)));
            }
        }
    }

    /// Gives every flag of a kind the queue shows, not judged yet, the same
    /// verdict: a mistake made again, judged once.
    fn judge_kind(&mut self, kind: Flag, verdict: Verdict, cx: &mut Context<Self>) {
        let findings: Vec<usize> = {
            let replay = self.replay.borrow();
            let (Some(replay), Some(queue)) = (replay.as_ref(), &self.queue) else {
                return;
            };
            let open = replay.open();
            queue
                .of_kind(kind, open)
                .into_iter()
                .filter(|finding| verdict_of(&self.judgments, open, *finding).is_none())
                .collect()
        };
        if findings.is_empty() {
            return;
        }
        self.give_word(&findings, Some(verdict));
        self.last_word = Some(LastWord { findings, verdict });
        cx.notify();
    }

    /// Takes back the last word given. A flag that comes back into the
    /// queue is selected again.
    pub(crate) fn undo_last(&mut self, cx: &mut Context<Self>) {
        let Some(word) = self.last_word.take() else {
            return;
        };
        self.give_word(&word.findings, None);
        if word.findings.len() == 1 {
            self.select_when_judged = word.findings.first().copied();
        }
        cx.notify();
    }

    /// Why the flag last set aside was not on the user. The same reason
    /// again takes it back.
    fn give_reason(&mut self, reason: NotOnMe, cx: &mut Context<Self>) {
        let Some(LastWord {
            findings,
            verdict: Verdict::Wrong,
        }) = &self.last_word
        else {
            return;
        };
        let [finding] = findings.as_slice() else {
            return;
        };
        let request = {
            let replay = self.replay.borrow();
            replay.as_ref().and_then(|replay| {
                let open = replay.open();
                let said = reason_of(&self.judgments, open, *finding);
                let mut request = judge_request(open, *finding, Some(Verdict::Wrong))?;
                request.reason = (said != Some(reason)).then_some(reason);
                Some(request)
            })
        };
        if let Some(request) = request {
            self.store.ask(StoreRequest::Judge(Box::new(request)));
        }
        cx.notify();
    }

    /// Goes to the flag after or before the selected one.
    pub(crate) fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        let to = self.queue.as_mut().and_then(|queue| queue.step(step));
        // A flag reached by key may lie past the part of the list on show.
        if let Some(place) = self.queue.as_ref().and_then(ReviewQueue::place) {
            self.scroll.scroll_to_item(place);
        }
        self.go_to(to, cx);
    }

    /// Plays the selected flag again from its start.
    pub(crate) fn replay_selected(&mut self, cx: &mut Context<Self>) {
        let selected = self.queue.as_ref().and_then(ReviewQueue::selected);
        self.go_to(selected, cx);
    }

    /// Every filter the two menus offer, named for the palette: whose
    /// flags, then which kind.
    pub(crate) fn filter_choices(&self) -> Vec<(String, FindingFilter)> {
        let replay = self.replay.borrow();
        let (Some(replay), Some(queue)) = (replay.as_ref(), &self.queue) else {
            return Vec::new();
        };
        let filter = queue.filter();
        let players = self
            .player_choices(filter, replay.open())
            .into_iter()
            .map(|choice| (format!("Flags: {}", choice.label), choice.filter));
        let kinds = self
            .flag_choices(filter)
            .into_iter()
            .map(|choice| (format!("Kind: {}", choice.label), choice.filter));
        players.chain(kinds).collect()
    }

    /// The player whose flags are on show, if that is not the user: the
    /// one "This is me" would name.
    fn shown_stranger(&self) -> Option<SteamId> {
        let replay = self.replay.borrow();
        let slot = self.queue.as_ref()?.filter().player?;
        let player = replay.as_ref()?.open().players.get(usize::from(slot.0))?;
        (!self.is_me(player)).then_some(player.steam_id)
    }

    pub(crate) fn can_say_this_is_me(&self) -> bool {
        self.shown_stranger().is_some()
    }

    /// Tells the app that the player whose flags are on show is the user.
    pub(crate) fn say_this_is_me(&self) {
        if let Some(steam_id) = self.shown_stranger() {
            self.store.ask(StoreRequest::SetMe(Some(steam_id)));
        }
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
        // A step past the short list lengthens it, and its rounds with it.
        self.mark_flagged_rounds(cx);
        cx.notify();
    }

    pub(crate) fn set_filter(&mut self, filter: FindingFilter, cx: &mut Context<Self>) {
        if let (Some(replay), Some(queue)) = (self.replay.borrow().as_ref(), &mut self.queue) {
            queue.set_filter(filter, replay.open());
        }
        self.mark_flags(cx);
        cx.notify();
    }

    /// Lists the whole queue in place of its gravest few.
    pub(crate) fn list_all(&mut self, cx: &mut Context<Self>) {
        self.lists_all = true;
        self.mark_flagged_rounds(cx);
        cx.notify();
    }

    /// Walks the queue one flag at a time, or goes back to the list.
    pub(crate) fn toggle_one_at_a_time(&mut self, cx: &mut Context<Self>) {
        self.one_at_a_time = !self.one_at_a_time;
        self.mark_flagged_rounds(cx);
        cx.notify();
    }

    /// The timeline marks the flags this queue shows. With no flag
    /// selected any more, the map shows everyone again.
    fn mark_flags(&self, cx: &mut Context<Self>) {
        let Some(filter) = self.queue.as_ref().map(ReviewQueue::filter) else {
            return;
        };
        if self
            .queue
            .as_ref()
            .and_then(ReviewQueue::selected)
            .is_none()
        {
            self.replay_panel.update(cx, ReplayPanel::leave_flag);
        }
        self.replay_panel
            .update(cx, |panel, cx| panel.show_flags(filter, cx));
        self.mark_flagged_rounds(cx);
    }

    /// The strip of rounds marks the rounds of the flags the list holds,
    /// which is every flag while they are walked one at a time.
    fn mark_flagged_rounds(&self, cx: &mut Context<Self>) {
        let rounds = {
            let replay = self.replay.borrow();
            let (Some(replay), Some(queue)) = (replay.as_ref(), &self.queue) else {
                return;
            };
            let listed = queue.listed(self.lists_all || self.one_at_a_time);
            flagged_rounds(listed, replay.open())
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.show_flagged_rounds(rounds, cx));
    }

    fn is_me(&self, player: &PlayerFact) -> bool {
        self.settings.my_steam_id == Some(player.steam_id)
    }

    fn shown_flag(&self, index: usize, open: &OpenMatch) -> Option<ShownFlag> {
        let finding = open.findings.get(index)?;
        Some(ShownFlag {
            index,
            line: queue_line(finding, open, &self.words),
            said: verdict_of(&self.judgments, open, index),
            detail: flag_detail(finding, open, &self.words),
            topic: flag_topic(finding.flag),
        })
    }

    /// A button that names what a filter shows and opens the other choices.
    fn filter_menu(
        &self,
        id: &'static str,
        choices: Vec<FilterChoice>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = choices.iter().find(|choice| choice.is_chosen);
        let label = chosen.map_or_else(SharedString::default, |choice| choice.label.clone());
        let panel = cx.entity();
        style::small(style::ghost_button(id, label))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                choices.iter().fold(menu, |menu, choice| {
                    let (panel, filter) = (panel.clone(), choice.filter);
                    let item = PopupMenuItem::new(choice.label.clone())
                        .checked(choice.is_chosen)
                        .on_click(move |_, _, cx| {
                            panel.update(cx, |panel, cx| panel.set_filter(filter, cx));
                        });
                    menu.item(item)
                })
            })
    }

    /// Everyone, then each player of the match. The user's own entry says so.
    fn player_choices(&self, filter: FindingFilter, open: &OpenMatch) -> Vec<FilterChoice> {
        let everyone = FilterChoice {
            label: "Everyone".into(),
            filter: FindingFilter {
                player: None,
                ..filter
            },
            is_chosen: filter.player.is_none(),
        };
        let slots = successors(player_after(None, open), |slot| {
            player_after(Some(*slot), open)
        });
        let players = slots.filter_map(|slot| {
            let player = open.players.get(usize::from(slot.0))?;
            let label = if self.is_me(player) {
                "Your flags".into()
            } else {
                player.name.clone().into()
            };
            Some(FilterChoice {
                label,
                filter: FindingFilter {
                    player: Some(slot),
                    ..filter
                },
                is_chosen: filter.player == Some(slot),
            })
        });
        std::iter::once(everyone).chain(players).collect()
    }

    /// Every kind of flag on the topic shown, then each kind in the order
    /// of the rule list.
    fn flag_choices(&self, filter: FindingFilter) -> Vec<FilterChoice> {
        let all_kinds = FilterChoice {
            label: "All kinds".into(),
            filter: FindingFilter {
                flag: None,
                ..filter
            },
            is_chosen: filter.flag.is_none(),
        };
        let kinds = successors(flag_after(None), |flag| flag_after(Some(*flag)))
            .filter(|flag| filter.topic.is_none_or(|topic| flag_topic(*flag) == topic))
            .map(|flag| FilterChoice {
                label: flag_title(flag, &self.words).into(),
                filter: FindingFilter {
                    flag: Some(flag),
                    ..filter
                },
                is_chosen: filter.flag == Some(flag),
            });
        std::iter::once(all_kinds).chain(kinds).collect()
    }

    /// The way to tell the app who the user is, offered while the list
    /// shows a player who is not.
    fn this_is_me(&self, filter: FindingFilter, open: &OpenMatch) -> Option<Button> {
        let player = open.players.get(usize::from(filter.player?.0))?;
        if self.is_me(player) {
            return None;
        }
        let (store, steam_id) = (self.store.clone(), player.steam_id);
        let button = style::small(style::quiet_button("this-is-me", "This is me"))
            .on_click(move |_, _, _| store.ask(StoreRequest::SetMe(Some(steam_id))));
        Some(button)
    }

    /// One quiet line: whose flags, which kind, and the way to one at a time.
    fn filters(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let filter = queue.filter();
        let (icon, tip) = if self.one_at_a_time {
            (Ic::List, "Show the list (F)")
        } else {
            (Ic::Focus, "One at a time (F)")
        };
        let view = style::small(style::icon_button("toggle-one-at-a-time", icon, tip))
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_one_at_a_time(cx)));
        style::row()
            .w_full()
            .flex_none()
            .items_center()
            .child(self.filter_menu("filter-player", self.player_choices(filter, open), cx))
            .child(self.filter_menu("filter-flag", self.flag_choices(filter), cx))
            .child(div().flex_1())
            .children(self.this_is_me(filter, open))
            .child(view)
    }

    fn verdict_button(
        &self,
        verdict: Verdict,
        said: Option<Verdict>,
        cx: &Context<Self>,
    ) -> Button {
        let (id, label, tip) = match verdict {
            Verdict::Right => ("judge-right", "My mistake", "My mistake (R)"),
            Verdict::Wrong => ("judge-wrong", "Not on me", "Not on me (W)"),
        };
        style::small(style::quiet_button(id, label))
            .selected(said == Some(verdict))
            .tooltip(tip)
            .on_click(cx.listener(move |panel, _, _, cx| panel.press_verdict(verdict, cx)))
    }

    /// Was it the user's mistake: two labelled buttons, the one already
    /// said held down.
    fn verdict_marks(&self, said: Option<Verdict>, cx: &Context<Self>) -> Div {
        style::row()
            .gap_1()
            .items_center()
            .child(self.verdict_button(Verdict::Right, said, cx))
            .child(self.verdict_button(Verdict::Wrong, said, cx))
    }

    /// The screen's one filled button: on to the next flag.
    fn next_button(id: &'static str, label: &'static str, cx: &Context<Self>) -> Button {
        style::main_button(id, label)
            .on_click(cx.listener(|panel, _, _, cx| panel.step(Step::Next, cx)))
    }

    /// The selected flag, opened in place: what was seen, and what to do.
    fn open_row(&self, flag: &ShownFlag, cx: &Context<Self>) -> Div {
        let actions = style::row()
            .w_full()
            .pt_2()
            .items_center()
            .child(self.verdict_marks(flag.said, cx))
            .child(div().flex_1())
            .child(style::small(Self::next_button("next-flag", "Next", cx)));
        let body = style::column()
            .flex_1()
            .min_w_0()
            .px_3()
            .py_3()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(flag.line.title.clone()),
            )
            .child(style::note(byline(&flag.line), cx))
            .child(detail(&flag.detail, cx))
            .child(actions);
        flag_card(cx)
            .flex_row()
            .overflow_hidden()
            .child(
                div()
                    .w(px(FLAG_BAR))
                    .flex_none()
                    .bg(topic_color(flag.topic, cx)),
            )
            .child(body)
    }

    /// What a closed row names: where it happened, and whose it is when
    /// the list holds everyone's.
    fn row_text(&self, line: &QueueLine) -> String {
        let everyone = self
            .queue
            .as_ref()
            .is_none_or(|queue| queue.filter().player.is_none());
        match (&line.place, everyone) {
            (Some(place), true) => format!("{} · {place}", line.who),
            (Some(place), false) => place.clone(),
            (None, _) => line.who.clone(),
        }
    }

    fn closed_row(&self, flag: &ShownFlag, cx: &Context<Self>) -> Stateful<Div> {
        let index = flag.index;
        style::list_row(("flag", index), cx)
            .px_2()
            .py_1p5()
            .text_sm()
            .child(
                style::digits(format!("R{}", flag.line.round), cx)
                    .w(px(ROUND_COLUMN))
                    .flex_none()
                    .text_xs()
                    .text_color(style::quiet_color(cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.row_text(&flag.line)),
            )
            .children(said_mark(flag.said, cx))
            .child(
                style::digits(flag.line.clock.clone(), cx)
                    .flex_none()
                    .text_xs()
                    .text_color(style::quiet_color(cx)),
            )
            .on_click(cx.listener(move |panel, _, _, cx| panel.select(index, cx)))
    }

    fn row(
        &self,
        index: usize,
        queue: &ReviewQueue,
        open: &OpenMatch,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let flag = self.shown_flag(index, open)?;
        if queue.selected() == Some(index) {
            return Some(self.open_row(&flag, cx).into_any_element());
        }
        Some(self.closed_row(&flag, cx).into_any_element())
    }

    /// The gravest few flags, and the way to the rest of the queue.
    fn list(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Stateful<Div> {
        let list = style::column()
            .id("review-list")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap_0p5();
        if queue.order().is_empty() {
            return list.child(style::note("Nothing was flagged for this filter.", cx).px_4());
        }
        let listed = queue.listed(self.lists_all);
        let mut kind_before = None;
        let rows = listed.iter().flat_map(|index| {
            let kind = open.findings.get(*index).map(|finding| finding.flag);
            let header = (kind != kind_before)
                .then(|| kind.map(|kind| self.group_header(kind, queue, open, cx)))
                .flatten();
            kind_before = kind;
            header
                .into_iter()
                .chain(self.row(*index, queue, open, cx))
                .collect::<Vec<_>>()
        });
        let rest = queue.order().len() - listed.len();
        let more = (rest > 0).then(|| {
            style::small(style::ghost_button("list-all", format!("Show {rest} more")))
                .on_click(cx.listener(|panel, _, _, cx| panel.list_all(cx)))
        });
        list.children(rows)
            .children(more.map(|more| style::row().px_1().pt_1().child(more)))
    }

    /// Over a run of flags of one kind: the kind, in capitals, and how many
    /// of it the queue holds.
    fn group_header(
        &self,
        kind: csmango_engine::Flag,
        queue: &ReviewQueue,
        open: &OpenMatch,
        cx: &Context<Self>,
    ) -> AnyElement {
        let pattern = queue.pattern(kind, open);
        let where_most = pattern
            .place
            .map(|(place, count)| style::note(format!("{count} at {place}"), cx).text_xs());
        let mark_all = (pattern.count >= 2).then(|| self.mark_all_menu(kind, cx));
        style::row()
            .w_full()
            .px_2()
            .pt_3()
            .pb_1()
            .gap_2()
            .items_center()
            .child(
                div()
                    .size_2()
                    .flex_none()
                    .rounded_sm()
                    .bg(topic_color(flag_topic(kind), cx)),
            )
            .child(style::group_label(flag_title(kind, &self.words), cx))
            .child(style::count(pattern.count, cx))
            .children(where_most)
            .child(div().flex_1())
            .children(mark_all)
            .into_any_element()
    }

    /// One verdict for every flag of a kind not judged yet.
    fn mark_all_menu(&self, kind: Flag, cx: &Context<Self>) -> impl IntoElement + use<> {
        let panel = cx.entity();
        let id = SharedString::from(format!("mark-all-{}", csmango_engine::flag_key(kind)));
        style::small(style::ghost_button(id, "Mark all"))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let (mine, not_mine) = (panel.clone(), panel.clone());
                menu.item(
                    PopupMenuItem::new("All my mistake").on_click(move |_, _, cx| {
                        mine.update(cx, |panel, cx| panel.judge_kind(kind, Verdict::Right, cx));
                    }),
                )
                .item(
                    PopupMenuItem::new("All not on me").on_click(move |_, _, cx| {
                        not_mine.update(cx, |panel, cx| panel.judge_kind(kind, Verdict::Wrong, cx));
                    }),
                )
            })
    }

    /// The last word given, with the way to take it back and, after "not
    /// on me", to say why. Three "the flag is wrong" on one kind bring the
    /// offer to loosen its rule.
    fn last_word_line(&self, open: &OpenMatch, cx: &Context<Self>) -> Option<Div> {
        let word = self.last_word.as_ref()?;
        let first = open.findings.get(*word.findings.first()?)?;
        let what = word_text(word, first, &self.words);
        let undo = style::small(style::ghost_button("undo-verdict", "Undo"))
            .tooltip("Undo (Ctrl Z)")
            .on_click(cx.listener(|panel, _, _, cx| panel.undo_last(cx)));
        let head = style::row()
            .w_full()
            .gap_2()
            .items_center()
            .child(style::icon(Ic::Undo2, style::quiet_color(cx)).small())
            .child(style::note(what, cx).flex_1().min_w_0().truncate())
            .child(undo);
        let single = word.findings.len() == 1 && word.verdict == Verdict::Wrong;
        let reasons = single.then(|| self.reasons_row(open, word.findings[0], cx));
        let tune = single.then(|| self.tune_offer(first.flag, cx)).flatten();
        Some(
            style::surface(cx)
                .w_full()
                .flex_none()
                .px_3()
                .py_2()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(head)
                .children(reasons)
                .children(tune),
        )
    }

    /// Before the first flag: how much there is, what the rules measured,
    /// and the way in.
    fn summary(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let player = queue.filter().player;
        let measures =
            player.map_or_else(Vec::new, |player| metric_lines(open, player, &self.words));
        let facts = measures
            .into_iter()
            .fold(style::column().w_full().gap_2().pt_2(), |facts, line| {
                facts.child(style::fact(line.name, line.value, cx))
            });
        let total = queue.order().len();
        flag_card(cx)
            .p_5()
            .gap_2()
            .child(style::subtitle(moments_to_review(total), cx))
            .child(style::note("Biggest mistakes first.", cx))
            .child(facts)
            .child(style::note(judged_line(&self.judgments), cx).pt_2())
            .child(
                div()
                    .pt_2()
                    .child(Self::next_button("start-review", "Start review", cx).w_full()),
            )
    }

    /// The flag on show with nothing else: what was seen, Back and Next.
    fn lone_card(&self, flag: &ShownFlag, cx: &Context<Self>) -> Div {
        let back = style::quiet_button("previous-flag", "Back")
            .on_click(cx.listener(|panel, _, _, cx| panel.step(Step::Previous, cx)));
        let actions = style::row()
            .w_full()
            .pt_4()
            .gap_2()
            .items_center()
            .child(self.verdict_marks(flag.said, cx))
            .child(div().flex_1())
            .child(back)
            .child(Self::next_button("next-flag", "Next", cx));
        flag_card(cx)
            .p_5()
            .gap_1()
            .child(style::subtitle(flag.line.title.clone(), cx))
            .child(style::note(byline(&flag.line), cx))
            .child(detail(&flag.detail, cx).pt_2())
            .child(actions)
    }

    /// One flag at a time: where the user is in the queue, and the flag.
    fn walk(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let column = style::column().w_full().flex_1().min_h_0().gap_4();
        let total = queue.order().len();
        if total == 0 {
            return column.child(style::note("Nothing was flagged for this filter.", cx).px_4());
        }
        let on_show = queue.place().zip(queue.selected());
        let Some((place, index)) = on_show else {
            return column.child(self.summary(queue, open, cx));
        };
        let Some(flag) = self.shown_flag(index, open) else {
            return column;
        };
        column
            .child(progress(place + 1, total, cx))
            .child(self.lone_card(&flag, cx))
    }
}

impl ReviewPanel {
    /// The habit the user works on, its cue, and how often this match
    /// flags it for the player shown.
    fn focus_banner(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &App) -> Option<Div> {
        let focus = self.focus.as_ref()?;
        let lines = focus_lines(focus, &self.words);
        let slips = slips_in(focus, open, queue.filter().player).zip(lines.watches);
        let slips = slips.map(|(count, flag)| format!("{flag}: {count}"));
        let cue = (!lines.cue.is_empty()).then(|| format!("Cue: {}", lines.cue));
        Some(
            style::surface(cx)
                .w_full()
                .flex_none()
                .px_4()
                .py_3()
                .gap_1()
                .flex()
                .flex_col()
                .child(style::fact_name("Your focus", cx))
                .child(div().text_sm().child(lines.habit))
                .children(cue.map(|cue| style::note(cue, cx)))
                .children(slips.map(|slips| style::note(slips, cx))),
        )
    }

    /// How many flags were set aside as not a mistake, and the way to see
    /// them again.
    fn set_aside_line(
        &self,
        queue: &ReviewQueue,
        open: &OpenMatch,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let count = queue.set_aside_count(open);
        if count == 0 {
            return None;
        }
        let label = if queue.shows_set_aside() {
            "Hide them"
        } else {
            "Show them"
        };
        let toggle = style::small(style::ghost_button("toggle-set-aside", label))
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_set_aside(cx)));
        Some(
            style::row()
                .w_full()
                .flex_none()
                .px_1()
                .gap_2()
                .items_center()
                .child(style::note(format!("{count} marked not on me"), cx))
                .child(toggle),
        )
    }
}

impl ReviewPanel {
    /// "Why?" and a chip for each reason, the one given held down.
    fn reasons_row(&self, open: &OpenMatch, finding: usize, cx: &Context<Self>) -> Div {
        let said = reason_of(&self.judgments, open, finding);
        let lead = style::row()
            .gap_1()
            .items_center()
            .flex_wrap()
            .child(style::note("Why?", cx).pr_1());
        NOT_ON_ME.iter().fold(lead, |row, reason| {
            let reason = *reason;
            let id = SharedString::from(format!("reason-{}", reason_name(reason)));
            let chip = style::small(style::quiet_button(id, reason_name(reason)))
                .selected(said == Some(reason))
                .on_click(cx.listener(move |panel, _, _, cx| panel.give_reason(reason, cx)));
            row.child(chip)
        })
    }

    /// After a few "the flag is wrong" on one kind, the way to its rule's
    /// thresholds.
    fn tune_offer(&self, kind: Flag, cx: &Context<Self>) -> Option<Div> {
        let wrong = self.judgments.wrong_flags(kind);
        if wrong < WRONG_FLAGS_BEFORE_TUNING {
            return None;
        }
        let open_thresholds = style::small(style::ghost_button("loosen-rule", "Loosen it"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenThresholds)));
        Some(
            style::row()
                .gap_2()
                .items_center()
                .child(style::note(
                    format!("You said this flag was wrong {wrong} times."),
                    cx,
                ))
                .child(open_thresholds),
        )
    }
}

/// "Not on me: Untraded, teammate close, R8", or for a kind marked at
/// once, "My mistake: 4 × Crosshair far off".
fn word_text(word: &LastWord, first: &csmango_engine::Finding, words: &Words) -> String {
    let said = match word.verdict {
        Verdict::Right => "My mistake",
        Verdict::Wrong => "Not on me",
    };
    let title = flag_title(first.flag, words);
    match word.findings.len() {
        1 => format!("{said}: {title}, R{}", first.round),
        count => format!("{said}: {count} × {title}"),
    }
}

/// A reason the user may give for "not on me", as its chip says it.
fn reason_name(reason: NotOnMe) -> &'static str {
    match reason {
        NotOnMe::TeammatesJob => "Teammate's job",
        NotOnMe::InfoPlay => "Info play",
        NotOnMe::SaveRound => "Save round",
        NotOnMe::FlagIsWrong => "The flag is wrong",
    }
}

/// The surface a flag's evidence opens on.
fn flag_card(cx: &App) -> Div {
    style::surface(cx).w_full().flex_none().flex().flex_col()
}

/// Who, which round, and when in it: "21airo · Round 1 · 0:34".
fn byline(line: &QueueLine) -> String {
    format!("{} · Round {} · {}", line.who, line.round, line.clock)
}

/// Each topic of flags has its own mark: the colour of its swatch in the
/// list and of the bar down an opened flag.
fn topic_color(topic: FlagTopic, cx: &App) -> Hsla {
    match topic {
        FlagTopic::Positioning => style::flag_color(cx),
        FlagTopic::Utility => style::warn_color(cx),
        FlagTopic::Aim => style::side_color(csmango_engine::Side::Ct, cx),
        FlagTopic::Decisions => style::good_color(cx),
    }
}

/// Why the flag matters, its numbers as tiles, then who and where.
fn detail(detail: &FlagDetail, cx: &App) -> Div {
    let rows =
        detail
            .tiles
            .chunks(TILES_A_ROW)
            .fold(style::column().w_full().gap_1p5(), |rows, chunk| {
                let row = chunk.iter().fold(
                    style::row().w_full().items_stretch().gap_1p5(),
                    |row, tile| row.child(evidence_tile(tile, cx)),
                );
                rows.child(row)
            });
    let lines = detail
        .lines
        .iter()
        .fold(style::column().w_full(), |column, line| {
            column.child(style::note(line.clone(), cx))
        });
    style::column()
        .w_full()
        .gap_2()
        .pt_1()
        .child(style::note(detail.why.clone(), cx))
        .child(rows)
        .child(lines)
}

fn evidence_tile(tile: &csmango_feature_review::EvidenceTile, cx: &App) -> Div {
    style::column()
        .flex_1()
        .min_w_0()
        .px_2()
        .py_1p5()
        .rounded(px(6.0))
        .border_1()
        .border_color(style::line_color(cx))
        .bg(style::background_color(cx))
        .child(style::measure(&tile.value, cx))
        .child(
            div()
                .text_xs()
                .text_color(style::quiet_color(cx))
                .child(tile.label.clone()),
        )
        .children(tile.limit.clone().map(|limit| {
            div()
                .text_xs()
                .text_color(style::quiet_color(cx).opacity(0.75))
                .child(limit)
        }))
}

/// A closed row keeps the user's word on its flag as a small mark.
fn said_mark(said: Option<Verdict>, cx: &App) -> Option<gpui_kit::component::Icon> {
    let mark = match said? {
        Verdict::Right => style::icon(Ic::ThumbsUp, style::good_color(cx)),
        Verdict::Wrong => style::icon(Ic::ThumbsDown, style::quiet_color(cx)),
    };
    Some(mark.small())
}

fn moments_to_review(total: usize) -> String {
    if total == 1 {
        return "1 moment to review".to_owned();
    }
    format!("{total} moments to review")
}

/// "3 of 34" beside a bar filled that far.
fn progress(at: usize, total: usize, cx: &App) -> Div {
    let percent = at as f32 / total as f32 * 100.0;
    style::row()
        .w_full()
        .gap_3()
        .items_center()
        .child(style::mono(format!("{at} of {total}"), cx))
        .child(
            div()
                .flex_1()
                .child(Progress::new("review-progress").value(percent).xsmall()),
        )
}

impl Render for ReviewPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let replay = self.replay.clone();
        let replay = replay.borrow();
        let body = style::column().size_full().gap_3();
        let (Some(replay), Some(queue)) = (replay.as_ref(), &self.queue) else {
            return body.child(style::note("Open a match to review it.", cx));
        };
        let open = replay.open();
        let body = body
            .children(self.focus_banner(queue, open, cx))
            .child(self.filters(queue, open, cx))
            .children(self.last_word_line(open, cx));
        let body = if self.one_at_a_time {
            body.child(self.walk(queue, open, cx))
        } else {
            body.child(self.list(queue, open, cx))
        };
        body.children(self.set_aside_line(queue, open, cx))
    }
}
