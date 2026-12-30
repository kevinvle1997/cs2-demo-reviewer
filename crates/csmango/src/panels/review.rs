use std::cell::RefCell;
use std::iter::successors;
use std::rc::Rc;

use csmango_driver_os::utc_offset_at;
use csmango_engine::{
    FindingFilter, Flag, FlagTopic, Language, ListStep, NOT_ON_ME, NotOnMe, OpenMatch, PlayerFact,
    SettingsChange, SteamId, Verdict, Words, flag_title, flag_topic, shows, words_in,
};
use csmango_feature_habits::{focus_lines, slips_in};
use csmango_feature_replay::Replay;
use csmango_feature_review::{
    FlagDetail, QueueLine, ReviewQueue, flag_after, flag_detail, flagged_rounds, judge_request,
    judged_line, metric_lines, peek_lines, player_after, queue_line, reason_of, set_aside_findings,
    verdict_of,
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

use crate::keys::{AppCommand, ReviewCommand, Scope, key_in, with_key};
use crate::panels::peek_table::peek_table;
use crate::panels::{FindingsChanged, MatchOpened, ReplayPanel};
use crate::space;
use crate::store_thread::{StoreHandle, StoreRequest};
use crate::style::TypeScale as _;
use crate::style::{self, Ic};
use crate::user_state::{JudgmentsChanged, SettingsChanged, UserState};

pub(crate) struct ReviewPanel {
    store: StoreHandle,
    replay_panel: Entity<ReplayPanel>,
    replay: Rc<RefCell<Option<Replay>>>,
    queue: Option<ReviewQueue>,
    user: Entity<UserState>,
    words: Words,
    lists_all: bool,
    one_at_a_time: bool,
    scroll: ScrollHandle,
    last_word: Option<LastWord>,
    select_when_judged: Option<usize>,
    /// A verdict was asked for with no flag picked.
    asked_without_flag: bool,
}

/// The last change of verdict, with what each flag held before it, so
/// that undo gives that back.
#[derive(Clone, Debug, PartialEq)]
struct LastWord {
    findings: Vec<usize>,
    verdict: Option<Verdict>,
    before: Vec<SaidBefore>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SaidBefore {
    verdict: Option<Verdict>,
    reason: Option<NotOnMe>,
}

pub(crate) struct OpenThresholds;

impl EventEmitter<OpenThresholds> for ReviewPanel {}

const WRONG_FLAGS_BEFORE_TUNING: usize = 3;

struct FilterChoice {
    label: SharedString,
    filter: FindingFilter,
    is_chosen: bool,
}

struct ShownFlag {
    index: usize,
    line: QueueLine,
    said: Option<Verdict>,
    detail: FlagDetail,
    topic: Option<FlagTopic>,
    /// The user's own flag, whose byline needs no name.
    mine: bool,
}

/// What a control of the Flags list does, with its key on Review.
fn said_with_key(does: &str, run: ReviewCommand) -> String {
    with_key(does, key_in(Scope::Review, AppCommand::Review(run)))
}

const TILES_A_ROW: usize = 3;
/// The width of "R12" in the rows' round column.
const ROUND_COLUMN: f32 = 32.0;
const FLAG_BAR: f32 = 4.0;

impl ReviewPanel {
    pub(crate) fn new(
        replay_panel: Entity<ReplayPanel>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&user, |review, _, _: &JudgmentsChanged, cx| {
            review.judgments_changed(cx);
        })
        .detach();
        cx.subscribe(&user, |review, _, _: &SettingsChanged, cx| {
            review.review_settings_changed(cx);
        })
        .detach();
        cx.subscribe(&replay_panel, |review, _, _: &MatchOpened, cx| {
            review.show_match(cx);
        })
        .detach();
        cx.subscribe(&replay_panel, |review, _, _: &FindingsChanged, cx| {
            review.findings_changed(cx);
        })
        .detach();
        Self {
            store,
            replay_panel,
            replay,
            queue: None,
            user,
            words: words_in(Language::English),
            lists_all: false,
            one_at_a_time: false,
            scroll: ScrollHandle::new(),
            last_word: None,
            select_when_judged: None,
            asked_without_flag: false,
        }
    }

    fn show_match(&mut self, cx: &mut Context<Self>) {
        let queue = self
            .replay
            .borrow()
            .as_ref()
            .map(|replay| ReviewQueue::new(replay.open(), self.user.read(cx).settings()));
        self.queue = queue;
        self.lists_all = false;
        self.forget_the_last_word();
        self.refresh_set_aside(cx);
        // Drawn as a cached view: it shows the new match only once told.
        cx.notify();
    }

    /// The last word holds places in the list of findings, which name
    /// other findings once the list is a new one.
    fn forget_the_last_word(&mut self) {
        self.last_word = None;
        self.select_when_judged = None;
    }

    fn findings_changed(&mut self, cx: &mut Context<Self>) {
        self.forget_the_last_word();
        {
            let replay = self.replay.borrow();
            let (Some(replay), Some(queue)) = (replay.as_ref(), self.queue.as_mut()) else {
                return;
            };
            queue.findings_changed(replay.open());
        }
        self.refresh_set_aside(cx);
        cx.notify();
    }

    /// The queue's order, length and greyed flags follow the review
    /// settings at once; the flags themselves are not touched.
    fn review_settings_changed(&mut self, cx: &mut Context<Self>) {
        let review = self.user.read(cx).settings().review.clone();
        let replay = self.replay.borrow();
        let (Some(replay), Some(queue)) = (replay.as_ref(), self.queue.as_mut()) else {
            return;
        };
        queue.set_review(&review, replay.open());
        cx.notify();
    }

    fn judgments_changed(&mut self, cx: &mut Context<Self>) {
        self.refresh_set_aside(cx);
        if let Some(finding) = self.select_when_judged.take() {
            self.select(finding, cx);
        }
    }

    fn refresh_set_aside(&mut self, cx: &mut Context<Self>) {
        let moved_to = {
            let replay = self.replay.borrow();
            let (Some(replay), Some(queue)) = (replay.as_ref(), self.queue.as_mut()) else {
                return;
            };
            let before = queue.selected();
            queue.set_aside(
                set_aside_findings(self.user.read(cx).judgments(), replay.open()),
                replay.open(),
            );
            queue.selected().filter(|_| queue.selected() != before)
        };
        self.mark_flags(cx);
        self.go_to(moved_to, cx);
    }

    pub(crate) fn toggle_set_aside(&mut self, cx: &mut Context<Self>) {
        if let (Some(replay), Some(queue)) = (self.replay.borrow().as_ref(), &mut self.queue) {
            queue.toggle_set_aside(replay.open());
        }
        self.mark_flags(cx);
        cx.notify();
    }

    pub(crate) fn flag_count(&self, topic: Option<FlagTopic>) -> Option<usize> {
        let replay = self.replay.borrow();
        let open = replay.as_ref()?.open();
        Some(self.queue.as_ref()?.count_on(topic, open))
    }

    pub(crate) fn judged_count(&self, cx: &App) -> Option<(usize, usize)> {
        let replay = self.replay.borrow();
        let open = replay.as_ref()?.open();
        let on_show = findings_on_show(self.queue.as_ref()?, open);
        let judged = on_show
            .iter()
            .filter(|finding| verdict_of(self.user.read(cx).judgments(), open, **finding).is_some())
            .count();
        Some((judged, on_show.len()))
    }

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

    pub(crate) fn judge_selected(&mut self, verdict: Verdict, cx: &mut Context<Self>) {
        self.judge(Some(verdict), cx);
    }

    fn press_verdict(&mut self, verdict: Verdict, cx: &mut Context<Self>) {
        let said = self.queue.as_ref().and_then(|queue| {
            let replay = self.replay.borrow();
            verdict_of(
                self.user.read(cx).judgments(),
                replay.as_ref()?.open(),
                queue.selected()?,
            )
        });
        self.judge((said != Some(verdict)).then_some(verdict), cx);
    }

    fn judge(&mut self, verdict: Option<Verdict>, cx: &mut Context<Self>) {
        let Some(selected) = self.queue.as_ref().and_then(ReviewQueue::selected) else {
            self.asked_without_flag = true;
            cx.notify();
            return;
        };
        let before = self.said_before(&[selected], cx);
        self.give_word(&[selected], verdict);
        self.last_word = Some(LastWord {
            findings: vec![selected],
            verdict,
            before,
        });
        cx.notify();
    }

    fn said_before(&self, findings: &[usize], cx: &App) -> Vec<SaidBefore> {
        let replay = self.replay.borrow();
        let Some(open) = replay.as_ref().map(Replay::open) else {
            return Vec::new();
        };
        let judgments = self.user.read(cx).judgments();
        findings
            .iter()
            .map(|finding| SaidBefore {
                verdict: verdict_of(judgments, open, *finding),
                reason: reason_of(judgments, open, *finding),
            })
            .collect()
    }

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

    fn give_back(&self, word: &LastWord) {
        let replay = self.replay.borrow();
        let Some(open) = replay.as_ref().map(Replay::open) else {
            return;
        };
        for (finding, said) in word.findings.iter().zip(&word.before) {
            if let Some(mut request) = judge_request(open, *finding, said.verdict) {
                request.reason = said.reason;
                self.store.ask(StoreRequest::Judge(Box::new(request)));
            }
        }
    }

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
                .filter(|finding| {
                    verdict_of(self.user.read(cx).judgments(), open, *finding).is_none()
                })
                .collect()
        };
        if findings.is_empty() {
            return;
        }
        let before = self.said_before(&findings, cx);
        self.give_word(&findings, Some(verdict));
        self.last_word = Some(LastWord {
            findings,
            verdict: Some(verdict),
            before,
        });
        cx.notify();
    }

    pub(crate) fn undo_last(&mut self, cx: &mut Context<Self>) {
        let Some(word) = self.last_word.take() else {
            return;
        };
        self.give_back(&word);
        if word.findings.len() == 1 {
            self.select_when_judged = word.findings.first().copied();
        }
        cx.notify();
    }

    fn give_reason(&mut self, reason: NotOnMe, cx: &mut Context<Self>) {
        let Some(LastWord {
            findings,
            verdict: Some(Verdict::Wrong),
            ..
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
                let said = reason_of(self.user.read(cx).judgments(), open, *finding);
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

    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        let to = self.queue.as_mut().and_then(|queue| queue.step(step));
        if let Some(place) = self.queue.as_ref().and_then(ReviewQueue::place) {
            self.scroll.scroll_to_item(place);
        }
        self.go_to(to, cx);
    }

    pub(crate) fn replay_selected(&mut self, cx: &mut Context<Self>) {
        let selected = self.queue.as_ref().and_then(ReviewQueue::selected);
        self.go_to(selected, cx);
    }

    pub(crate) fn filter_choices(&self, cx: &App) -> Vec<(String, FindingFilter)> {
        let replay = self.replay.borrow();
        let (Some(replay), Some(queue)) = (replay.as_ref(), &self.queue) else {
            return Vec::new();
        };
        let filter = queue.filter();
        let players = self
            .player_choices(filter, replay.open(), cx)
            .into_iter()
            .map(|choice| (format!("Flags: {}", choice.label), choice.filter));
        let kinds = self
            .flag_choices(filter)
            .into_iter()
            .map(|choice| (format!("Kind: {}", choice.label), choice.filter));
        players.chain(kinds).collect()
    }

    fn shown_stranger(&self, cx: &App) -> Option<SteamId> {
        let replay = self.replay.borrow();
        let slot = self.queue.as_ref()?.filter().player?;
        let player = replay.as_ref()?.open().players.get(usize::from(slot.0))?;
        (!self.is_me(player, cx)).then_some(player.steam_id)
    }

    pub(crate) fn can_say_this_is_me(&self, cx: &App) -> bool {
        self.shown_stranger(cx).is_some()
    }

    pub(crate) fn say_this_is_me(&mut self, cx: &mut Context<Self>) {
        if let Some(steam_id) = self.shown_stranger(cx) {
            let store = &self.store;
            self.user.update(cx, |user, cx| {
                user.change_settings(SettingsChange::Me(Some(steam_id)), store, cx);
            });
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
        if finding.is_some() {
            self.asked_without_flag = false;
        }
        if let Some(finding) = finding {
            self.replay_panel
                .update(cx, |panel, cx| panel.go_to_flag(finding, cx));
        }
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

    pub(crate) fn list_all(&mut self, cx: &mut Context<Self>) {
        self.lists_all = true;
        self.mark_flagged_rounds(cx);
        cx.notify();
    }

    pub(crate) fn toggle_one_at_a_time(&mut self, cx: &mut Context<Self>) {
        self.one_at_a_time = !self.one_at_a_time;
        self.mark_flagged_rounds(cx);
        cx.notify();
    }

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

    fn is_me(&self, player: &PlayerFact, cx: &App) -> bool {
        self.user.read(cx).settings().my_steam_id == Some(player.steam_id)
    }

    fn shown_flag(&self, index: usize, open: &OpenMatch, cx: &App) -> Option<ShownFlag> {
        let finding = open.findings.get(index)?;
        let player = open.players.get(usize::from(finding.player.0));
        Some(ShownFlag {
            mine: player.is_some_and(|player| self.is_me(player, cx)),
            index,
            line: queue_line(finding, open, &self.words),
            said: verdict_of(self.user.read(cx).judgments(), open, index),
            detail: flag_detail(finding, open, &self.words),
            topic: flag_topic(finding.flag),
        })
    }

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

    fn player_choices(
        &self,
        filter: FindingFilter,
        open: &OpenMatch,
        cx: &App,
    ) -> Vec<FilterChoice> {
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
            let label = if self.is_me(player, cx) {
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
            .filter(|flag| {
                filter
                    .topic
                    .is_none_or(|topic| flag_topic(*flag) == Some(topic))
            })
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

    fn this_is_me(&self, cx: &Context<Self>) -> Option<Button> {
        self.shown_stranger(cx)?;
        let button = style::small(style::quiet_button("this-is-me", "This is me"))
            .on_click(cx.listener(|panel, _, _, cx| panel.say_this_is_me(cx)));
        Some(button)
    }

    fn filters(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let filter = queue.filter();
        let (icon, does) = if self.one_at_a_time {
            (Ic::List, "Show the list")
        } else {
            (Ic::Focus, "One at a time")
        };
        let tip = said_with_key(does, ReviewCommand::OneAtATime);
        let view = style::small_icon_button("toggle-one-at-a-time", icon, tip)
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_one_at_a_time(cx)));
        // Ghost menus: their words, not their boxes, line up with the list.
        style::row()
            .mx(-space::ROW_BLEED)
            .flex_none()
            .items_center()
            .child(self.filter_menu("filter-player", self.player_choices(filter, open, cx), cx))
            .child(self.filter_menu("filter-flag", self.flag_choices(filter), cx))
            .child(div().flex_1())
            .children(self.this_is_me(cx))
            .child(view)
    }

    fn verdict_button(
        &self,
        verdict: Verdict,
        said: Option<Verdict>,
        cx: &Context<Self>,
    ) -> Button {
        let (id, label) = match verdict {
            Verdict::Right => ("judge-right", "My mistake"),
            Verdict::Wrong => ("judge-wrong", "Not on me"),
        };
        style::small(style::quiet_button(id, label))
            .selected(said == Some(verdict))
            .tooltip(said_with_key(label, ReviewCommand::Judge(verdict)))
            .on_click(cx.listener(move |panel, _, _, cx| panel.press_verdict(verdict, cx)))
    }

    fn verdict_marks(&self, said: Option<Verdict>, cx: &Context<Self>) -> Div {
        style::row()
            .gap(space::S4)
            .items_center()
            .child(self.verdict_button(Verdict::Right, said, cx))
            .child(self.verdict_button(Verdict::Wrong, said, cx))
    }

    fn next_button(id: &'static str, label: &'static str, cx: &Context<Self>) -> Button {
        style::main_button(id, label)
            .on_click(cx.listener(|panel, _, _, cx| panel.step(ListStep::Next, cx)))
    }

    fn open_row(&self, flag: &ShownFlag, cx: &Context<Self>) -> Div {
        let actions = style::row()
            .w_full()
            .pt(space::S8)
            .items_center()
            .child(self.verdict_marks(flag.said, cx))
            .child(div().flex_1())
            .child(style::small(Self::next_button("next-flag", "Next", cx)));
        let body = style::column()
            .flex_1()
            .min_w_0()
            .pl(space::ROW_BLEED - px(FLAG_BAR))
            .pr(space::ROW_BLEED)
            .py(space::S12)
            .gap(space::S4)
            .child(titled(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(flag.line.title.clone()),
                &flag.detail,
                cx,
            ))
            .child(style::note(byline(flag), cx))
            .child(detail(&flag.detail, cx))
            .child(actions);
        style::raised(cx)
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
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
            .small_text()
            .child(
                style::digits(format!("R{}", flag.line.round), cx)
                    .w(px(ROUND_COLUMN))
                    .flex_none()
                    .caption_text()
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
                    .caption_text()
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
        let flag = self.shown_flag(index, open, cx)?;
        if queue.selected() == Some(index) {
            return Some(self.open_row(&flag, cx).into_any_element());
        }
        Some(self.closed_row(&flag, cx).into_any_element())
    }

    fn list(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Stateful<Div> {
        let list = style::column()
            .id("review-list")
            .mx(-space::ROW_BLEED)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(space::S4);
        if queue.order().is_empty() {
            return list.child(style::note("Nothing flagged.", cx).px(space::ROW_BLEED));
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
            .children(more.map(|more| style::row().pt(space::S4).child(more)))
    }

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
            .map(|(place, count)| style::note(format!("{count} at {place}"), cx).caption_text());
        let mark_all = (pattern.count >= 2).then(|| self.mark_all_menu(kind, cx));
        style::row()
            .w_full()
            .px(space::ROW_BLEED)
            .pt(space::S12)
            .pb(space::S4)
            .gap(space::S8)
            .items_center()
            .child(
                div()
                    .size(px(8.))
                    .flex_none()
                    .rounded(style::RADIUS_SM)
                    .bg(topic_color(flag_topic(kind), cx)),
            )
            .child(style::group_label(flag_title(kind, &self.words), cx))
            .child(style::count(pattern.count, cx))
            .children(where_most)
            .child(div().flex_1())
            .children(mark_all)
            .into_any_element()
    }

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

    fn last_word_line(&self, open: &OpenMatch, cx: &Context<Self>) -> Option<Div> {
        let word = self.last_word.as_ref()?;
        let first = open.findings.get(*word.findings.first()?)?;
        let what = word_text(word, first, &self.words);
        let undo = style::small(style::ghost_button("undo-verdict", "Undo"))
            .tooltip(said_with_key("Undo", ReviewCommand::Undo))
            .on_click(cx.listener(|panel, _, _, cx| panel.undo_last(cx)));
        let head = style::row()
            .w_full()
            .gap(space::S8)
            .items_center()
            .child(style::icon(Ic::Undo2, style::quiet_color(cx)))
            .child(style::note(what, cx).flex_1().min_w_0().truncate())
            .child(undo);
        let single = word.findings.len() == 1 && word.verdict == Some(Verdict::Wrong);
        let reasons = single.then(|| self.reasons_row(open, word.findings[0], cx));
        let tune = single.then(|| self.tune_offer(first.flag, cx)).flatten();
        Some(
            style::surface(cx)
                .w_full()
                .flex_none()
                .px(space::S12)
                .py(space::S8)
                .flex()
                .flex_col()
                .gap(space::S8)
                .child(head)
                .children(reasons)
                .children(tune),
        )
    }

    fn pick_a_flag_line(&self, cx: &Context<Self>) -> Option<Div> {
        if !self.asked_without_flag {
            return None;
        }
        let next = key_in(Scope::Review, AppCommand::Row(ListStep::Next));
        let words = match next {
            Some(key) => format!("Pick a flag first. {key} goes to the next one."),
            None => "Pick a flag first.".to_owned(),
        };
        Some(style::note(words, cx))
    }

    /// Before the first flag: how much there is, what the rules measured,
    /// and the way in.
    fn summary(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let player = queue.filter().player;
        let measures =
            player.map_or_else(Vec::new, |player| metric_lines(open, player, &self.words));
        let peeks = player.map_or_else(Vec::new, |player| peek_lines(open, player, &self.words));
        let facts = measures.into_iter().fold(
            style::column().w_full().gap(space::S8).pt(space::S8),
            |facts, line| facts.child(style::fact(line.name, line.value, cx)),
        );
        let total = queue.order().len();
        flag_card(cx)
            .p(space::INSET)
            .gap(space::S8)
            .child(style::subtitle(moments_to_review(total), cx))
            .child(style::note("Biggest mistakes first.", cx))
            .child(facts)
            .children(peek_table(&peeks, cx))
            .child(style::note(self.judged_line(queue, open, cx), cx).pt(space::S8))
            .child(
                div()
                    .pt(space::S8)
                    .child(Self::next_button("start-review", "Start review", cx).w_full()),
            )
    }

    fn judged_line(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &App) -> String {
        let on_show = findings_on_show(queue, open);
        judged_line(self.user.read(cx).judgments(), open, &on_show)
    }

    fn lone_card(&self, flag: &ShownFlag, cx: &Context<Self>) -> Div {
        let back = style::quiet_button("previous-flag", "Back")
            .on_click(cx.listener(|panel, _, _, cx| panel.step(ListStep::Previous, cx)));
        let actions = style::row()
            .w_full()
            .pt(space::S16)
            .gap(space::S8)
            .items_center()
            .child(self.verdict_marks(flag.said, cx))
            .child(div().flex_1())
            .child(back)
            .child(Self::next_button("next-flag", "Next", cx));
        flag_card(cx)
            .p(space::INSET)
            .gap(space::S4)
            .child(titled(
                style::subtitle(flag.line.title.clone(), cx),
                &flag.detail,
                cx,
            ))
            .child(style::note(byline(flag), cx))
            .child(detail(&flag.detail, cx).pt(space::S8))
            .child(actions)
    }

    fn walk(&self, queue: &ReviewQueue, open: &OpenMatch, cx: &Context<Self>) -> Div {
        let column = style::column().w_full().flex_1().min_h_0().gap(space::S16);
        let total = queue.order().len();
        if total == 0 {
            return column.child(style::note("Nothing flagged.", cx));
        }
        let on_show = queue.place().zip(queue.selected());
        let Some((place, index)) = on_show else {
            return column.child(self.summary(queue, open, cx));
        };
        let Some(flag) = self.shown_flag(index, open, cx) else {
            return column;
        };
        column
            .child(progress(place + 1, total, cx))
            .child(self.lone_card(&flag, cx))
    }
}

impl ReviewPanel {
    fn focus_banner(&self, open: &OpenMatch, cx: &App) -> Option<Div> {
        let focus = self.user.read(cx).habits().current()?;
        let lines = focus_lines(focus, &self.words, &utc_offset_at);
        let mine = self.my_counted_flags(open, cx);
        let slips = mine.and_then(|mine| slips_in(focus, open, &mine));
        let slips = slips.zip(lines.watches);
        let slips = slips.map(|(count, flag)| format!("{flag}: {count}"));
        let cue = (!lines.cue.is_empty()).then(|| format!("Cue: {}", lines.cue));
        Some(
            style::surface(cx)
                .w_full()
                .flex_none()
                .px(space::S16)
                .py(space::S12)
                .gap(space::S4)
                .flex()
                .flex_col()
                .child(style::fact_name("Your focus", cx))
                .child(div().small_text().child(lines.habit))
                .children(cue.map(|cue| style::note(cue, cx)))
                .children(slips.map(|slips| style::note(slips, cx))),
        )
    }

    /// The user's flags in the match that count, as the Focus screen
    /// counts them: none marked not on me. `None` when the user is not in
    /// the match, or not known.
    fn my_counted_flags(&self, open: &OpenMatch, cx: &App) -> Option<Vec<usize>> {
        let me = open.players.iter().find(|player| self.is_me(player, cx))?;
        let judgments = self.user.read(cx).judgments();
        let mine = (0..open.findings.len()).filter(|finding| {
            open.findings[*finding].player == me.slot
                && verdict_of(judgments, open, *finding) != Some(Verdict::Wrong)
        });
        Some(mine.collect())
    }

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
                .px(space::S4)
                .gap(space::S8)
                .items_center()
                .child(style::note(format!("{count} marked not on me"), cx))
                .child(toggle),
        )
    }
}

impl ReviewPanel {
    fn reasons_row(&self, open: &OpenMatch, finding: usize, cx: &Context<Self>) -> Div {
        let said = reason_of(self.user.read(cx).judgments(), open, finding);
        let lead = style::row()
            .gap(space::S4)
            .items_center()
            .flex_wrap()
            .child(style::note("Why?", cx).pr(space::S4));
        NOT_ON_ME.iter().fold(lead, |row, reason| {
            let reason = *reason;
            let id = SharedString::from(format!("reason-{}", reason_name(reason)));
            let chip = style::small(style::quiet_button(id, reason_name(reason)))
                .selected(said == Some(reason))
                .on_click(cx.listener(move |panel, _, _, cx| panel.give_reason(reason, cx)));
            row.child(chip)
        })
    }

    fn tune_offer(&self, kind: Flag, cx: &Context<Self>) -> Option<Div> {
        let wrong = self.user.read(cx).judgments().wrong_flags(kind);
        if wrong < WRONG_FLAGS_BEFORE_TUNING {
            return None;
        }
        let open_thresholds = style::small(style::ghost_button("loosen-rule", "Loosen it"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenThresholds)));
        Some(
            style::row()
                .gap(space::S8)
                .items_center()
                .child(style::note(format!("Marked wrong {wrong} times."), cx))
                .child(open_thresholds),
        )
    }
}

fn word_text(word: &LastWord, first: &csmango_engine::Finding, words: &Words) -> String {
    let said = match word.verdict {
        Some(Verdict::Right) => "My mistake",
        Some(Verdict::Wrong) => "Not on me",
        None => "Verdict cleared",
    };
    let title = flag_title(first.flag, words);
    match word.findings.len() {
        1 => format!("{said}: {title}, R{}", first.round),
        count => format!("{said}: {count} × {title}"),
    }
}

/// The flags of the player on show, over every topic and kind: what
/// "judged" is counted of.
fn findings_on_show(queue: &ReviewQueue, open: &OpenMatch) -> Vec<usize> {
    let everything = FindingFilter {
        topic: None,
        flag: None,
        ..queue.filter()
    };
    (0..open.findings.len())
        .filter(|finding| shows(&everything, &open.findings[*finding]))
        .collect()
}

fn reason_name(reason: NotOnMe) -> &'static str {
    match reason {
        NotOnMe::TeammatesJob => "Teammate's job",
        NotOnMe::InfoPlay => "Info play",
        NotOnMe::SaveRound => "Save round",
        NotOnMe::FlagIsWrong => "The flag is wrong",
    }
}

fn flag_card(cx: &App) -> Div {
    style::surface(cx).w_full().flex_none().flex().flex_col()
}

fn byline(flag: &ShownFlag) -> String {
    let line = &flag.line;
    if flag.mine {
        return format!("Round {} · {}", line.round, line.clock);
    }
    format!("{} · Round {} · {}", line.who, line.round, line.clock)
}

/// A mistake is marked in its topic's colour. A good play has no topic.
fn topic_color(topic: Option<FlagTopic>, cx: &App) -> Hsla {
    match topic {
        Some(FlagTopic::Positioning) => style::flag_color(cx),
        Some(FlagTopic::Utility) => style::warn_color(cx),
        Some(FlagTopic::Aim) => style::side_color(csmango_engine::Side::Ct, cx),
        None => style::good_color(cx),
    }
}

/// The flag's name with its why line behind an info mark: the tiles under it
/// already show what happened.
fn titled(title: Div, detail: &FlagDetail, cx: &App) -> Div {
    style::row()
        .gap(space::S4)
        .items_center()
        .child(title)
        .child(style::info_mark("flag-why", detail.why.clone(), cx))
}

fn detail(detail: &FlagDetail, cx: &App) -> Div {
    let rows = detail.tiles.chunks(TILES_A_ROW).fold(
        style::column().w_full().gap(space::S8),
        |rows, chunk| {
            let row = chunk.iter().fold(
                style::row().w_full().items_stretch().gap(space::S8),
                |row, tile| row.child(evidence_tile(tile, cx)),
            );
            rows.child(row)
        },
    );
    let lines = detail
        .lines
        .iter()
        .fold(style::column().w_full(), |column, line| {
            column.child(style::note(line.clone(), cx))
        });
    style::column()
        .w_full()
        .gap(space::S8)
        .pt(space::S4)
        .child(rows)
        .child(lines)
}

fn evidence_tile(tile: &csmango_feature_review::EvidenceTile, cx: &App) -> Div {
    style::column()
        .flex_1()
        .min_w_0()
        .p(space::S8)
        .rounded(style::RADIUS_MD)
        .bg(style::tint_color(cx))
        .child(style::measure(&tile.value, cx))
        .child(
            div()
                .caption_text()
                .text_color(style::quiet_color(cx))
                .child(tile.label.clone()),
        )
        .children(tile.limit.clone().map(|limit| {
            div()
                .caption_text()
                .text_color(style::quiet_color(cx))
                .child(limit)
        }))
}

fn said_mark(said: Option<Verdict>, cx: &App) -> Option<gpui_kit::component::Icon> {
    let mark = match said? {
        Verdict::Right => style::icon(Ic::ThumbsUp, style::good_color(cx)),
        Verdict::Wrong => style::icon(Ic::ThumbsDown, style::quiet_color(cx)),
    };
    Some(mark)
}

fn moments_to_review(total: usize) -> String {
    if total == 1 {
        return "1 moment to review".to_owned();
    }
    format!("{total} moments to review")
}

fn progress(at: usize, total: usize, cx: &App) -> Div {
    let percent = at as f32 / total as f32 * 100.0;
    style::row()
        .w_full()
        .gap(space::S12)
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
        let body = style::column().size_full().gap(space::S12);
        let (Some(replay), Some(queue)) = (replay.as_ref(), &self.queue) else {
            return body.child(style::note("Open a match to review it.", cx));
        };
        let open = replay.open();
        let body = body
            .children(self.focus_banner(open, cx))
            .child(self.filters(queue, open, cx))
            .children(self.pick_a_flag_line(cx))
            .children(self.last_word_line(open, cx));
        let body = if self.one_at_a_time {
            body.child(self.walk(queue, open, cx))
        } else {
            body.child(self.list(queue, open, cx))
        };
        body.children(self.set_aside_line(queue, open, cx))
    }
}
