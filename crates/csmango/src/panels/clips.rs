use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::Settings;
use csmango_feature_clips::{ClipLine, clip_lines, clips_summary, line_state, plan_request};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::{
    Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
};

use crate::panels::{ReplayPanel, dock_panel};
use crate::store_thread::{Ask, ClipsShown, StoreHandle, WatchMoment};
use crate::style;

/// The user's deaths in the open match, each with its two clips: one
/// from their own eyes and one from the killer's. Picking a death plays
/// the replay of it and shows its fight in the Aim view.
pub(crate) struct ClipsPanel {
    focus_handle: FocusHandle,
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
}

dock_panel!(ClipsPanel, name: "ClipsPanel", title: "Clips");

impl ClipsPanel {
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
            settings: Settings::default(),
            shown: None,
            selected: None,
            said: None,
        }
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
        let changed = settings != self.settings;
        self.settings = settings;
        if changed {
            self.ask_for_the_plan();
        }
        cx.notify();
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

    fn record(&mut self, cx: &mut Context<Self>) {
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

    /// The summary and the button that starts a run.
    fn head(&self, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let summary = style::note(clips_summary(&shown.clips, &shown.kept), cx);
        let button = if shown.recording {
            style::note(
                "Recording. CS2 opens, plays each moment and closes by itself. Leave it be.",
                cx,
            )
        } else {
            style::row().child(
                style::main_button("record-clips", "Record this match's clips")
                    .on_click(cx.listener(|panel, _, _, cx| panel.record(cx))),
            )
        };
        let said = self.said.clone().map(|said| style::note(said, cx));
        style::column()
            .gap_2()
            .child(summary)
            .child(button)
            .children(said)
    }

    /// What can be done with the picked death: its clips, once they are
    /// recorded, and the game itself.
    fn actions(&self, line: &ClipLine, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let open = |id, label, clip: usize| {
            let file = shown.files.get(clip).cloned();
            let kept = shown.kept.get(clip).copied().flatten().is_some();
            let store = self.store.clone();
            file.filter(|_| kept).map(|file| {
                style::quiet_button(id, label)
                    .on_click(move |_, _, _| store.ask(Ask::ShowClip(file.clone())))
            })
        };
        let watched = line.clone();
        let watch = style::quiet_button("watch-in-cs2", "Watch in CS2").on_click(cx.listener(
            move |panel, _, _, _| {
                if let Some(shown) = &panel.shown {
                    panel.watch(&watched, shown);
                }
            },
        ));
        style::row()
            .pl_4()
            .pb_2()
            .gap_2()
            .flex_wrap()
            .children(open("open-own-clip", "My view", line.own))
            .children(
                line.killer
                    .and_then(|clip| open("open-killer-clip", "Killer's view", clip)),
            )
            .child(watch)
    }

    fn rows(&self, body: Div, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let lines = clip_lines(&shown.clips);
        if lines.is_empty() {
            return body.child(style::note("You did not die in this match.", cx));
        }
        lines
            .into_iter()
            .enumerate()
            .fold(body, |body, (place, line)| {
                let selected = self.selected == Some(place);
                let views = line_state(&line, &shown.kept);
                let picked = line.clone();
                let row = style::flag_row(("clip", place), selected, cx)
                    .child(style::fact_name(line.title.clone(), cx))
                    .child(style::fact_value(views, cx))
                    .on_click(cx.listener(move |panel, _, _, cx| panel.select(place, &picked, cx)));
                if !selected {
                    return body.child(row);
                }
                body.child(row).child(self.actions(&line, shown, cx))
            })
    }
}

impl Render for ClipsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = style::panel_body(cx);
        let is_open = self.replay.borrow().is_some();
        let body = match (&self.shown, is_open, self.settings.my_steam_id) {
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
            (Some(shown), true, Some(_)) => {
                let body = body.child(self.head(shown, cx));
                self.rows(body, shown, cx)
            }
        };
        scrolling(body)
    }
}

fn scrolling(body: Div) -> Stateful<Div> {
    body.id("clips-panel").overflow_y_scroll()
}
