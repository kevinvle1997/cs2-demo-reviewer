use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{ListStep, Settings, place_after};
use csmango_feature_clips::{ClipLine, clip_lines, plan_request};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::{
    Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::panels::{ClipToPlay, ClipsToPlay, ReplayPanel};
use crate::store_thread::{Ask, ClipsShown, RecorderShown, StoreHandle, WatchMoment};
use crate::style::{self, Ic};

/// The user's deaths in the open match, each with its two clips: one
/// from their own eyes and one from the killer's. Picking a death plays
/// the replay of it and shows its fight in the Aim view.
pub(crate) struct ClipsPanel {
    store: StoreHandle,
    replay_panel: Entity<ReplayPanel>,
    /// The match on show, shared with the replay panel.
    replay: Rc<RefCell<Option<Replay>>>,
    settings: Settings,
    /// The open match's clips, once the store thread has planned them.
    shown: Option<ClipsShown>,
    /// The line picked, by its place in the list.
    selected: Option<usize>,
    /// How the last run or the last look in the game went.
    said: Option<String>,
    /// Keeps a death reached by key inside the part of the list on show.
    scroll: ScrollHandle,
    /// Whether recording is set up, and what the queue waits for.
    recorder: RecorderShown,
}

impl ClipsPanel {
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
            settings: Settings::default(),
            shown: None,
            selected: None,
            said: None,
            scroll: ScrollHandle::new(),
            recorder: RecorderShown::default(),
        }
    }

    pub(crate) fn show_recorder(&mut self, recorder: RecorderShown, cx: &mut Context<Self>) {
        self.recorder = recorder;
        cx.notify();
    }

    fn set_up_recording(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.store.ask(Ask::SetUpRecorder);
        cx.notify();
    }

    /// The replay panel has a new match: its clips are asked for.
    pub(crate) fn show_match(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        self.selected = None;
        self.said = None;
        self.ask_for_the_plan();
        cx.notify();
    }

    /// The settings as kept. Who the user is decides whose clips these
    /// are, so the plan is asked for again.
    pub(crate) fn show_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        // The thresholds change on every move of a slider and do not
        // decide whose clips these are.
        let changed = settings.my_steam_id != self.settings.my_steam_id
            || settings.clips != self.settings.clips;
        self.settings = settings;
        if changed {
            self.ask_for_the_plan();
        }
        cx.notify();
    }

    /// The open match's flags were made again: clips of whiffed duels
    /// follow them.
    pub(crate) fn findings_changed(&mut self, _: &mut Context<Self>) {
        self.ask_for_the_plan();
    }

    fn ask_for_the_plan(&self) {
        let replay = self.replay.borrow();
        let request = replay
            .as_ref()
            .and_then(|replay| plan_request(replay.open(), &self.settings));
        if let Some(request) = request {
            self.store.ask(Ask::PlanClips(Box::new(request)));
        }
    }

    /// Clips as planned or as a recording run left them. Clips of a
    /// match that is no longer the one on show are dropped.
    pub(crate) fn show_clips(&mut self, shown: ClipsShown, cx: &mut Context<Self>) {
        let open = self
            .replay
            .borrow()
            .as_ref()
            .map(|replay| replay.open().match_id);
        if open == Some(shown.clips.match_id) {
            self.shown = Some(shown);
        } else if let Some(mine) = &mut self.shown {
            // Another match's run started or ended: only that is news here.
            mine.recording = shown.recording;
        }
        cx.notify();
    }

    /// How a run or a look in the game went, said under the button that
    /// started it.
    pub(crate) fn show_said(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        cx.notify();
    }

    /// Picks a death: the replay plays from where its clips start.
    fn select(&mut self, place: usize, line: &ClipLine, cx: &mut Context<Self>) {
        self.selected = Some(place);
        let moment = ReplayMoment {
            round: line.round,
            from: line.from,
            fight: line.fight,
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.go_to_moment(&moment, cx));
        cx.notify();
    }

    /// Picks the death after or before the one picked, the first one if
    /// none is.
    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        let lines = self
            .shown
            .as_ref()
            .map(|shown| clip_lines(&shown.clips))
            .unwrap_or_default();
        let Some(place) = place_after(self.selected, step, lines.len()) else {
            return;
        };
        if let Some(line) = lines.get(place) {
            self.select(place, line, cx);
            self.scroll.scroll_to_item(place);
        }
    }

    /// In full screen: the next or previous death whose clip is recorded,
    /// picked and played, still full screen. Stays put at either end.
    pub(crate) fn step_and_play(
        &mut self,
        step: ListStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = &self.shown else {
            return;
        };
        let lines = clip_lines(&shown.clips);
        let recorded = |place: &usize| {
            lines
                .get(*place)
                .is_some_and(|line| is_recorded(line.own, shown))
        };
        let mut place = self.selected;
        let found = loop {
            match place_after(place, step, lines.len()) {
                Some(next) if Some(next) != place => {
                    if recorded(&next) {
                        break Some(next);
                    }
                    place = Some(next);
                }
                _ => break None,
            }
        };
        let Some(found) = found else {
            return;
        };
        let line = lines[found].clone();
        self.select(found, &line, cx);
        self.scroll.scroll_to_item(found);
        self.play(&line, window, cx);
    }

    /// Plays the picked death again from where its clips start.
    pub(crate) fn replay_selected(&mut self, cx: &mut Context<Self>) {
        let line = self.selected_line();
        if let (Some(place), Some(line)) = (self.selected, line) {
            self.select(place, &line, cx);
        }
    }

    /// Opens the game on the picked death.
    pub(crate) fn watch_selected(&self) {
        if let (Some(line), Some(shown)) = (self.selected_line(), &self.shown) {
            self.watch(&line, shown);
        }
    }

    fn selected_line(&self) -> Option<ClipLine> {
        let lines = clip_lines(&self.shown.as_ref()?.clips);
        lines.into_iter().nth(self.selected?)
    }

    pub(crate) fn record(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        if let Some(shown) = &self.shown {
            self.store
                .ask(Ask::RecordClips(Box::new(shown.clips.clone())));
        }
        cx.notify();
    }

    /// Opens the game on the picked death, through the user's own eyes.
    fn watch(&self, line: &ClipLine, shown: &ClipsShown) {
        let me = shown.clips.players.get(usize::from(line.fight.player.0));
        if let Some(me) = me {
            self.store.ask(Ask::WatchInGame(Box::new(WatchMoment {
                match_id: shown.clips.match_id,
                tick: line.from,
                viewer: me.name.clone(),
            })));
        }
    }

    /// How many deaths the list holds, for the sidebar to say beside Deaths.
    pub(crate) fn death_count(&self) -> Option<usize> {
        let shown = self.shown.as_ref()?;
        shown.clips.subject?;
        Some(clip_lines(&shown.clips).len())
    }

    /// One line over the list: how many deaths, how many of their clips
    /// are recorded, and the one way to record them.
    fn head(&self, shown: &ClipsShown, deaths: usize, cx: &Context<Self>) -> Div {
        let recorded = shown.kept.iter().flatten().count();
        let planned = shown.clips.plan.clips.len();
        let clips = if recorded == 0 {
            "no clips yet".to_owned()
        } else {
            format!("{recorded} of {planned} clips")
        };
        let action = self.head_action(shown, cx);
        let line = style::row()
            .w_full()
            .px_4()
            .items_center()
            .justify_between()
            .child(style::note(
                format!("{} \u{b7} {clips}", deaths_counted(deaths)),
                cx,
            ))
            .child(action);
        let said = self.said.clone().map(|said| style::said_note(said, cx));
        let waiting = self.recorder.waiting.clone();
        style::column()
            .w_full()
            .flex_none()
            .gap_2()
            .child(line)
            .children(waiting.map(|waiting| style::note(waiting, cx).px_4()))
            .children(said)
    }

    /// The one thing to do about recording: set it up, or record.
    fn head_action(&self, shown: &ClipsShown, cx: &Context<Self>) -> gpui_kit::AnyElement {
        if shown.recording {
            return style::note("Recording in CS2", cx).into_any_element();
        }
        if self.recorder.setting_up {
            return style::note("Downloading HLAE and FFmpeg", cx).into_any_element();
        }
        if !self.recorder.set_up {
            return style::small(style::main_button("set-up-recording", "Set up recording"))
                .icon(Ic::Video)
                .on_click(cx.listener(|panel, _, _, cx| panel.set_up_recording(cx)))
                .into_any_element();
        }
        style::small(style::quiet_button("record-clips", "Record clips"))
            .icon(Ic::Video)
            .on_click(cx.listener(|panel, _, _, cx| panel.record(cx)))
            .into_any_element()
    }

    /// Opens one of the picked death's clips, once it is recorded.
    fn clip_button(
        &self,
        id: &'static str,
        label: &'static str,
        clip: usize,
        shown: &ClipsShown,
    ) -> Option<Button> {
        is_recorded(clip, shown).then_some(())?;
        let file = shown.files.get(clip).cloned()?;
        let store = self.store.clone();
        let button = style::small(style::quiet_button(id, label))
            .on_click(move |_, _, _| store.ask(Ask::ShowClip(file.clone())));
        Some(button)
    }

    /// Plays the picked death's recorded clips side by side over the map.
    fn play(&self, line: &ClipLine, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let views = [("My view", Some(line.own)), ("Killer's view", line.killer)];
        let clips = views
            .into_iter()
            .filter_map(|(label, clip)| {
                let clip = clip.filter(|clip| is_recorded(*clip, shown))?;
                let file = shown.files.get(clip)?.clone();
                Some(ClipToPlay { label, file })
            })
            .collect::<Vec<_>>();
        if clips.is_empty() {
            return;
        }
        let play = ClipsToPlay {
            title: line.title.clone().into(),
            clips,
            tools: shown.tools.clone(),
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.play_clips(play, window, cx));
    }

    /// What can be done with the picked death.
    fn actions(&self, line: &ClipLine, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let watched = line.clone();
        let watch = style::small(style::quiet_button("watch-in-cs2", "Watch in CS2"))
            .icon(Ic::ExternalLink)
            .on_click(cx.listener(move |panel, _, _, _| {
                if let Some(shown) = &panel.shown {
                    panel.watch(&watched, shown);
                }
            }));
        let killers = line
            .killer
            .and_then(|clip| self.clip_button("open-killer-clip", "Killer's view", clip, shown));
        let played = line.clone();
        let play = is_recorded(line.own, shown).then(|| {
            style::small(style::main_button("play-clips", "Play here"))
                .icon(Ic::Play)
                .on_click(cx.listener(move |panel, _, window, cx| panel.play(&played, window, cx)))
        });
        style::row()
            .pt_2()
            .gap_2()
            .flex_wrap()
            .children(play)
            .children(self.clip_button("open-own-clip", "My view", line.own, shown))
            .children(killers)
            .child(watch)
    }

    /// The picked death, opened in place: its clip and what to do with it.
    fn open_row(&self, line: &ClipLine, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let clip = if is_recorded(line.own, shown) {
            format!("{} clip", line.length)
        } else {
            format!("{} clip, not recorded yet", line.length)
        };
        style::surface(cx)
            .w_full()
            .flex_none()
            .px_4()
            .py_3()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(line.title.clone()),
            )
            .child(style::note(clip, cx))
            .child(self.actions(line, shown, cx))
    }

    /// A death in the list. The film is lit once its clip is recorded.
    fn closed_row(
        &self,
        place: usize,
        line: ClipLine,
        shown: &ClipsShown,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let film_color = if is_recorded(line.own, shown) {
            style::text_color(cx)
        } else {
            style::line_color(cx)
        };
        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(line.title.clone());
        style::list_row(("clip", place), cx)
            .child(title)
            .child(style::icon(Ic::Film, film_color).small())
            .on_click(cx.listener(move |panel, _, _, cx| panel.select(place, &line, cx)))
    }

    fn rows(&self, body: Div, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let lines = clip_lines(&shown.clips);
        if lines.is_empty() {
            return body.child(style::note("You did not die in this match.", cx).px_4());
        }
        let head = self.head(shown, lines.len(), cx);
        let list = style::column()
            .id("clips-list")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap_1();
        let rows = lines.into_iter().enumerate().map(|(place, line)| {
            if self.selected == Some(place) {
                return self.open_row(&line, shown, cx).into_any_element();
            }
            self.closed_row(place, line, shown, cx).into_any_element()
        });
        body.child(head).child(list.children(rows))
    }
}

fn is_recorded(clip: usize, shown: &ClipsShown) -> bool {
    shown.kept.get(clip).copied().flatten().is_some()
}

fn deaths_counted(deaths: usize) -> String {
    if deaths == 1 {
        return "1 death".to_owned();
    }
    format!("{deaths} deaths")
}

impl Render for ClipsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = style::column().size_full().gap_3();
        let is_open = self.replay.borrow().is_some();
        match (&self.shown, is_open, self.settings.my_steam_id) {
            (_, false, _) => body.child(style::note(
                "Open a match to see the clips of your deaths in it.",
                cx,
            )),
            (_, true, None) => body.child(style::note(
                "Say which player you are first: pick yourself in Review and press This is me.",
                cx,
            )),
            (None, true, Some(_)) => body.child(style::note("Planning the clips.", cx)),
            (Some(shown), true, Some(_)) if shown.clips.subject.is_none() => {
                body.child(style::note("You did not play in this match.", cx))
            }
            (Some(shown), true, Some(_)) => self.rows(body, shown, cx),
        }
    }
}
