use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use csmango_engine::{ListStep, RecordingTools, place_after};
use csmango_feature_clips::{ClipLine, ClipLineKind, ClipsToDelete, clip_lines, plan_request};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::component::button::Button;
use gpui_kit::{
    App, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::panels::{
    ClipToPlay, ClipsToPlay, FindingsChanged, MatchOpened, PlayerStart, ReplayPanel,
};
use crate::space;
use crate::store_thread::{ClipsShown, RecorderShown, StoreHandle, StoreRequest, WatchMoment};
use crate::style::{self, Ic};
use crate::user_state::{SettingsChanged, UserState};
use crate::workspace::Screen;

const READ_EARLY_AFTER: std::time::Duration = std::time::Duration::from_millis(150);

pub(crate) struct ClipsPanel {
    store: StoreHandle,
    replay_panel: Entity<ReplayPanel>,
    replay: Rc<RefCell<Option<Replay>>>,
    user: Entity<UserState>,
    shown: Option<ClipsShown>,
    selected: Option<usize>,
    said: Option<String>,
    scroll: ScrollHandle,
    recorder: RecorderShown,
    /// Asking whether to delete every clip of the match: one more click.
    asking_to_delete: bool,
}

impl ClipsPanel {
    /// The replay and the user's settings this panel was made with, for the
    /// Peeks list that shares them.
    pub(crate) fn panels(&self) -> (Entity<ReplayPanel>, Entity<UserState>) {
        (self.replay_panel.clone(), self.user.clone())
    }

    pub(crate) fn new(
        replay_panel: Entity<ReplayPanel>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        cx.subscribe(&replay_panel, |clips, _, _: &MatchOpened, cx| {
            clips.show_match(cx);
        })
        .detach();
        cx.subscribe(&replay_panel, |clips, _, _: &FindingsChanged, cx| {
            clips.ask_for_the_plan(cx);
        })
        .detach();
        cx.subscribe(&user, |clips, user, changed: &SettingsChanged, cx| {
            let before = &changed.before;
            let now = user.read(cx).settings();
            let plan_changes = now.my_steam_id != before.my_steam_id || now.clips != before.clips;
            if plan_changes {
                clips.ask_for_the_plan(cx);
            }
            cx.notify();
        })
        .detach();
        Self {
            store,
            replay_panel,
            replay,
            user,
            shown: None,
            selected: None,
            said: None,
            scroll: ScrollHandle::new(),
            recorder: RecorderShown::default(),
            asking_to_delete: false,
        }
    }

    pub(crate) fn show_recorder(&mut self, recorder: RecorderShown, cx: &mut Context<Self>) {
        self.recorder = recorder;
        cx.notify();
    }

    fn set_up_recording(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.store.ask(StoreRequest::SetUpRecorder);
        cx.notify();
    }

    fn show_match(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        self.selected = None;
        self.said = None;
        self.asking_to_delete = false;
        self.ask_for_the_plan(cx);
        cx.notify();
    }

    /// Clips were deleted, here or in Settings: what is on disk is read
    /// again with the plan.
    pub(crate) fn clips_deleted(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        self.ask_for_the_plan(cx);
        cx.notify();
    }

    /// The recorded views of a death or peek, for the trash button. One
    /// click deletes them: they can be recorded again from the demo.
    pub(crate) fn delete_line(
        &mut self,
        line: &ClipLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = &self.shown else {
            return;
        };
        let files = recorded_files(line, shown);
        self.delete(files, window, cx);
    }

    fn delete_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking_to_delete = false;
        let Some(shown) = &self.shown else {
            return;
        };
        let files = all_recorded(shown);
        self.delete(files, window, cx);
    }

    fn delete(&mut self, files: ClipsToDelete, window: &mut Window, cx: &mut Context<Self>) {
        self.said = None;
        if files.is_empty() {
            return cx.notify();
        }
        self.replay_panel
            .update(cx, |panel, cx| panel.let_go_of(&files.files, window, cx));
        self.store.ask(StoreRequest::DeleteClips(files.files));
        cx.notify();
    }

    fn ask_to_delete(&mut self, asking: bool, cx: &mut Context<Self>) {
        self.asking_to_delete = asking;
        cx.notify();
    }

    fn ask_for_the_plan(&self, cx: &App) {
        let replay = self.replay.borrow();
        let settings = self.user.read(cx).settings();
        let request = replay
            .as_ref()
            .and_then(|replay| plan_request(replay.open(), settings));
        if let Some(request) = request {
            self.store.ask(StoreRequest::PlanClips(Box::new(request)));
        }
    }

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

    pub(crate) fn show_said(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        cx.notify();
    }

    fn select(&mut self, place: usize, line: &ClipLine, cx: &mut Context<Self>) {
        self.selected = Some(place);
        let moment = ReplayMoment {
            round: line.round,
            from: line.from,
            fight: line.fight,
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.go_to_moment(&moment, cx));
        self.read_clips_early_soon(place, cx);
        cx.notify();
    }

    /// Rows passed over with j and k start no FFmpeg: only a row that
    /// stays open has its clips read early.
    fn read_clips_early_soon(&mut self, place: usize, cx: &mut Context<Self>) {
        cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(READ_EARLY_AFTER).await;
            let _gone = panel.update(cx, |panel, cx| {
                if panel.selected == Some(place) {
                    panel.read_clips_early(place, cx);
                }
            });
        })
        .detach();
    }

    fn read_clips_early(&self, place: usize, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let lines = clip_lines(&shown.clips);
        let Some(line) = lines.get(place) else {
            return;
        };
        let files: Vec<PathBuf> = clips_of(line, shown)
            .into_iter()
            .map(|clip| clip.file)
            .collect();
        self.replay_panel.update(cx, |panel, cx| {
            panel.read_clips_early(&files, &shown.video, cx)
        });
    }

    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        let lines = self
            .shown
            .as_ref()
            .map(|shown| clip_lines(&shown.clips))
            .unwrap_or_default();
        let Some(place) = place_after(self.selected, step, lines.len()) else {
            return;
        };
        self.select(place, &lines[place], cx);
        self.scroll.scroll_to_item(place);
    }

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
        let found = recorded_after(self.selected, step, &lines, shown);
        let Some(found) = found else {
            return;
        };
        let line = lines[found].clone();
        self.select(found, &line, cx);
        self.scroll.scroll_to_item(found);
        self.play(&line, Some(found), window, cx);
    }

    pub(crate) fn replay_selected(&mut self, cx: &mut Context<Self>) {
        let line = self.selected_line();
        if let (Some(place), Some(line)) = (self.selected, line) {
            self.select(place, &line, cx);
        }
    }

    pub(crate) fn watch_selected(&self) {
        if let Some(line) = self.selected_line() {
            self.watch_at(line.from);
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
                .ask(StoreRequest::RecordClips(Box::new(shown.clips.clone())));
        }
        cx.notify();
    }

    pub(crate) fn death_count(&self) -> Option<usize> {
        let shown = self.shown.as_ref()?;
        shown.clips.subject?;
        Some(deaths_in(&clip_lines(&shown.clips)))
    }

    fn head(&self, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let recorded = shown.kept.iter().flatten().count();
        let action = self.head_action(shown, cx);
        let trash = (recorded > 0 && !shown.recording).then(|| {
            style::small_icon_button("delete-match-clips", Ic::Trash, "Delete this match's clips")
                .on_click(cx.listener(|panel, _, _, cx| panel.ask_to_delete(true, cx)))
        });
        let counted = count_text(recorded, shown.clips.plan.clips.len());
        let line = style::row()
            .w_full()
            .items_center()
            .justify_between()
            .child(style::note(counted, cx))
            .child(
                style::row()
                    .gap(space::S8)
                    .items_center()
                    .child(action)
                    .children(trash),
            );
        let asking =
            (self.asking_to_delete && recorded > 0).then(|| self.delete_question(shown, cx));
        let said = self.said.clone().map(|said| style::said_note(said, cx));
        // Off Windows the head already says clips need Windows.
        let waiting = (self.recorder.tools != RecordingTools::NeedsWindows)
            .then(|| self.recorder.waiting.clone())
            .flatten();
        let gave_up = shown.gave_up.as_deref().map(gave_up_text);
        style::column()
            .w_full()
            .flex_none()
            .gap(space::S8)
            .child(line)
            .children(asking)
            .children(gave_up.map(|gave_up| style::note(gave_up, cx)))
            .children(waiting.map(|waiting| style::note(waiting, cx)))
            .children(said)
    }

    fn delete_question(&self, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let files = all_recorded(shown);
        let question = format!(
            "Delete this match's {}? You can record them again.",
            files.size_line()
        );
        let delete = style::small_button_with_icon(
            style::ButtonKind::Main,
            "confirm-delete-match-clips",
            Ic::Trash,
            "Delete",
        )
        .on_click(cx.listener(|panel, _, window, cx| panel.delete_all(window, cx)));
        let keep = style::small(style::ghost_button("keep-match-clips", "Keep"))
            .on_click(cx.listener(|panel, _, _, cx| panel.ask_to_delete(false, cx)));
        style::said_note(question, cx).child(
            style::row()
                .pt(space::S8)
                .gap(space::S8)
                .child(delete)
                .child(keep),
        )
    }

    fn trash_button(
        &self,
        id: (&'static str, usize),
        line: &ClipLine,
        cx: &Context<Self>,
    ) -> Button {
        let deleted = line.clone();
        style::small_icon_button(id, Ic::Trash, "Delete this clip").on_click(cx.listener(
            move |panel, _, window, cx| {
                cx.stop_propagation();
                panel.delete_line(&deleted, window, cx);
            },
        ))
    }

    fn head_action(&self, shown: &ClipsShown, cx: &Context<Self>) -> gpui_kit::AnyElement {
        if shown.recording {
            return style::note("Recording in CS2", cx).into_any_element();
        }
        if self.recorder.setting_up {
            return style::note("Downloading tools", cx).into_any_element();
        }
        match self.recorder.tools {
            RecordingTools::NeedsWindows => {
                return style::note("Clips need Windows", cx).into_any_element();
            }
            RecordingTools::NotDownloaded => return self.set_up_button(cx),
            RecordingTools::GameNotFound => {
                return style::note("CS2 not found", cx).into_any_element();
            }
            RecordingTools::Ready => {}
        }
        style::small_button_with_icon(
            style::ButtonKind::Quiet,
            "record-clips",
            Ic::Video,
            "Record clips",
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.record(cx)))
        .into_any_element()
    }

    fn set_up_button(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        style::small_button_with_icon(
            style::ButtonKind::Main,
            "set-up-recording",
            Ic::Video,
            "Set up recording",
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.set_up_recording(cx)))
        .into_any_element()
    }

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
            .on_click(move |_, _, _| store.ask(StoreRequest::ShowClip(file.clone())));
        Some(button)
    }

    /// The last thing said of clips: a run's result or a delete's.
    pub(crate) fn said(&self) -> Option<&str> {
        self.said.as_deref()
    }

    pub(crate) fn shown(&self) -> Option<&ClipsShown> {
        self.shown.as_ref()
    }

    /// Whether Record clips would start a run now.
    pub(crate) fn can_record(&self) -> bool {
        let busy = self.shown.as_ref().is_some_and(|shown| shown.recording);
        let ready = self.recorder.tools == RecordingTools::Ready;
        ready && !self.recorder.setting_up && !busy
    }

    /// Opens CS2 on the demo at a tick, from the subject's eyes.
    pub(crate) fn watch_at(&self, tick: csmango_engine::Tick) {
        let Some(shown) = &self.shown else {
            return;
        };
        let me = shown
            .clips
            .subject
            .and_then(|me| shown.clips.players.get(usize::from(me.0)));
        if let Some(me) = me {
            self.store
                .ask(StoreRequest::WatchInGame(Box::new(WatchMoment {
                    match_id: shown.clips.match_id,
                    tick,
                    viewer: me.name.clone(),
                })));
        }
    }

    /// Plays a line's clips. `place` is the line's place in the list of
    /// deaths, where N and P step; a peek has none.
    pub(crate) fn play(
        &self,
        line: &ClipLine,
        place: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = &self.shown else {
            return;
        };
        let clips = clips_of(line, shown);
        if clips.is_empty() {
            return;
        }
        let lines = clip_lines(&shown.clips);
        let next = place
            .and_then(|place| recorded_after(Some(place), ListStep::Next, &lines, shown))
            .and_then(|next| lines.get(next));
        let next_clip = next
            .map(|next| {
                clips_of(next, shown)
                    .into_iter()
                    .map(|clip| clip.file)
                    .collect()
            })
            .unwrap_or_default();
        // A peek has no place among the deaths, and is played from Peeks.
        let list = if place.is_some() {
            Screen::Deaths
        } else {
            Screen::Peeks
        };
        let play = ClipsToPlay {
            title: line.title.clone().into(),
            clips,
            video: shown.video.clone(),
            next_clip,
            list,
            start: self.player_start(cx),
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.play_clips(play, window, cx));
    }

    fn player_start(&self, cx: &App) -> PlayerStart {
        let clips = &self.user.read(cx).settings().clips;
        PlayerStart {
            speed: clips.start_speed,
            full: clips.open_full,
            then_next: clips.play_next,
        }
    }

    fn actions(&self, line: &ClipLine, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let from = line.from;
        let watch = style::small_button_with_icon(
            style::ButtonKind::Quiet,
            "watch-in-cs2",
            Ic::ExternalLink,
            "Watch in CS2",
        )
        .on_click(cx.listener(move |panel, _, _, _| panel.watch_at(from)));
        let killers = line
            .killer
            .and_then(|clip| self.clip_button("open-killer-clip", second_view(line), clip, shown));
        let played = line.clone();
        let play = is_recorded(line.own, shown).then(|| {
            style::small_button_with_icon(
                style::ButtonKind::Main,
                "play-clips",
                Ic::Play,
                "Play here",
            )
            .on_click(cx.listener(move |panel, _, window, cx| {
                panel.play(&played, panel.selected, window, cx);
            }))
        });
        style::row()
            .pt(space::S8)
            .gap(space::S8)
            .flex_wrap()
            .children(play)
            .children(self.clip_button("open-own-clip", "My view", line.own, shown))
            .children(killers)
            .child(watch)
            .children(self.delete_button(line, shown, cx))
    }

    fn delete_button(
        &self,
        line: &ClipLine,
        shown: &ClipsShown,
        cx: &Context<Self>,
    ) -> Option<Button> {
        (has_recorded(line, shown) && !shown.recording).then_some(())?;
        let deleted = line.clone();
        let button = style::small_button_with_icon(
            style::ButtonKind::Ghost,
            "delete-clip",
            Ic::Trash,
            "Delete",
        )
        .on_click(cx.listener(move |panel, _, window, cx| {
            panel.delete_line(&deleted, window, cx);
        }));
        Some(button)
    }

    fn open_row(&self, line: &ClipLine, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        // A recorded clip keeps the length it was recorded with, which the
        // plan made with today's settings may not be.
        let clip = if is_recorded(line.own, shown) {
            "Recorded clip".to_owned()
        } else {
            format!("{}, not recorded", line.length)
        };
        style::raised(cx)
            .w_full()
            .flex_none()
            .px(space::ROW_BLEED)
            .py(space::S12)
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

    fn closed_row(
        &self,
        place: usize,
        line: ClipLine,
        shown: &ClipsShown,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        // A greyed film on every row with no clip was noise on a list
        // that has none yet: the mark shows only what is there.
        let film = if is_recorded(line.own, shown) {
            style::icon(Ic::Film, style::text_color(cx)).into_any_element()
        } else {
            div()
                .size(gpui_kit::px(f32::from(crate::icons::ICON_BOX)))
                .flex_none()
                .into_any_element()
        };
        let trash = if has_recorded(&line, shown) && !shown.recording {
            self.trash_button(("delete-clip-row", place), &line, cx)
                .into_any_element()
        } else {
            trash_room().into_any_element()
        };
        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(line.title.clone());
        style::list_row(("clip", place), cx)
            .child(title)
            .child(film)
            .child(trash)
            .on_click(cx.listener(move |panel, _, _, cx| panel.select(place, &line, cx)))
    }

    fn rows(&self, body: Div, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let lines = clip_lines(&shown.clips);
        if lines.is_empty() {
            return body.child(style::note("No deaths this match.", cx));
        }
        let head = self.head(shown, cx);
        let list = style::column()
            .id("clips-list")
            .mx(-space::ROW_BLEED)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(space::S4);
        let rows = lines.into_iter().enumerate().map(|(place, line)| {
            if self.selected == Some(place) {
                return self.open_row(&line, shown, cx).into_any_element();
            }
            self.closed_row(place, line, shown, cx).into_any_element()
        });
        body.child(head).child(list.children(rows))
    }
}

/// The next or previous death with a recorded clip, skipping the others.
fn recorded_after(
    from: Option<usize>,
    step: ListStep,
    lines: &[ClipLine],
    shown: &ClipsShown,
) -> Option<usize> {
    let recorded = |place: usize| {
        lines
            .get(place)
            .is_some_and(|line| is_recorded(line.own, shown))
    };
    let mut place = from;
    loop {
        match place_after(place, step, lines.len()) {
            Some(next) if Some(next) != place => {
                if recorded(next) {
                    return Some(next);
                }
                place = Some(next);
            }
            _ => return None,
        }
    }
}

fn clips_of(line: &ClipLine, shown: &ClipsShown) -> Vec<ClipToPlay> {
    let views = [
        ("My view", Some(line.own)),
        (second_view(line), line.killer),
    ];
    views
        .into_iter()
        .filter_map(|(label, clip)| {
            let clip = clip.filter(|clip| is_recorded(*clip, shown))?;
            let file = shown.files.get(clip)?.clone();
            Some(ClipToPlay { label, file })
        })
        .collect()
}

fn second_view(line: &ClipLine) -> &'static str {
    match line.kind {
        ClipLineKind::Death => "Killer's view",
        ClipLineKind::Peek => "Their view",
    }
}

/// Where a row's trash button goes, kept when it has none, so the film
/// marks stay in one column.
pub(crate) fn trash_room() -> Div {
    div().size(space::SMALL_CONTROL).flex_none()
}

/// The line's views that are on disk, with their sizes.
fn recorded_files(line: &ClipLine, shown: &ClipsShown) -> ClipsToDelete {
    recorded_of(std::iter::once(line.own).chain(line.killer), shown)
}

fn all_recorded(shown: &ClipsShown) -> ClipsToDelete {
    recorded_of(0..shown.files.len(), shown)
}

fn recorded_of(clips: impl Iterator<Item = usize>, shown: &ClipsShown) -> ClipsToDelete {
    let mut files = ClipsToDelete::default();
    for clip in clips {
        let kept = shown.kept.get(clip).copied().flatten();
        if let (Some(bytes), Some(file)) = (kept, shown.files.get(clip)) {
            files.add(file.clone(), bytes);
        }
    }
    files
}

pub(crate) fn has_recorded(line: &ClipLine, shown: &ClipsShown) -> bool {
    std::iter::once(line.own)
        .chain(line.killer)
        .any(|clip| is_recorded(clip, shown))
}

pub(crate) fn is_recorded(clip: usize, shown: &ClipsShown) -> bool {
    shown.kept.get(clip).copied().flatten().is_some()
}

/// The sidebar already counts the deaths, so this counts only clips.
fn count_text(recorded: usize, planned: usize) -> String {
    if recorded == 0 {
        return "No clips yet".to_owned();
    }
    format!("{recorded} of {planned} clips")
}

/// Shown until the match is recorded by hand, which takes it out of the
/// queue.
fn gave_up_text(why: &str) -> String {
    format!("Couldn't record this match by itself. {why}")
}

fn deaths_in(lines: &[ClipLine]) -> usize {
    let is_death = |line: &&ClipLine| line.kind == ClipLineKind::Death;
    lines.iter().filter(is_death).count()
}

impl Render for ClipsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = style::column().size_full().gap(space::S12);
        let is_open = self.replay.borrow().is_some();
        match (
            &self.shown,
            is_open,
            self.user.read(cx).settings().my_steam_id,
        ) {
            (_, false, _) => body.child(style::note("Open a match to see your clips.", cx)),
            (_, true, None) => body.child(style::note(
                "Pick yourself in Review and press This is me.",
                cx,
            )),
            (None, true, Some(_)) => body.child(style::note("Planning clips…", cx)),
            (Some(shown), true, Some(_)) if shown.clips.subject.is_none() => {
                body.child(style::note("You're not in this match.", cx))
            }
            (Some(shown), true, Some(_)) => self.rows(body, shown, cx),
        }
    }
}
