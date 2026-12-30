use std::rc::Rc;

use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::{
    App, AppContext as _, Context, Entity, ParentElement as _, SharedString, Styled as _, Window,
    div, px,
};

use crate::keys::{AppCommand, key_label};
use crate::space;
use crate::style;
use crate::workspace::Workspace;

/// About eleven lines show at once: enough to see what a screen offers
/// without the palette covering the map it is over.
const PALETTE_LIST_HEIGHT: f32 = 480.0;

pub(crate) struct PaletteEntry {
    pub(crate) label: SharedString,
    pub(crate) keys: Option<String>,
    pub(crate) run: AppCommand,
}

pub(crate) struct PaletteGroup {
    pub(crate) name: &'static str,
    pub(crate) entries: Vec<PaletteEntry>,
}

pub(crate) struct Palette {
    state: Entity<CommandState>,
    groups: Rc<Vec<PaletteGroup>>,
    /// The groups' lines, made once when the palette opens: the Kit takes
    /// them anew at every draw, and with every match listed that is
    /// thousands of lines.
    lines: Vec<CommandGroup>,
}

impl Palette {
    pub(crate) fn open(
        groups: Vec<PaletteGroup>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        let lines = groups
            .iter()
            .map(|group| {
                CommandGroup::new()
                    .label(group.name)
                    .items(group.entries.iter().map(line))
            })
            .collect();
        Self {
            state,
            groups: Rc::new(groups),
            lines,
        }
    }

    pub(crate) fn element(&self, cx: &Context<Workspace>) -> Command {
        let (chosen_in, closed_in) = (cx.weak_entity(), cx.weak_entity());
        let chosen_from = self.groups.clone();
        let palette = Command::new(&self.state)
            .placeholder("Search")
            .max_h(px(PALETTE_LIST_HEIGHT))
            .on_confirm(move |at, window, cx| {
                let entry = chosen_from
                    .get(at.section)
                    .and_then(|group| group.entries.get(at.row));
                let Some(run) = entry.map(|entry| entry.run) else {
                    return;
                };
                let _gone = chosen_in.update(cx, |workspace, cx| {
                    workspace.run_from_palette(run, window, cx);
                });
            })
            .on_cancel(move |window, cx| {
                let closed_in = closed_in.clone();
                // The palette is still handling its own Escape here, so it
                // is taken away once that is over.
                window.defer(cx, move |window, cx| {
                    let _gone = closed_in.update(cx, |workspace, cx| {
                        workspace.close_overlay(window, cx);
                    });
                });
            });
        self.lines.iter().cloned().fold(palette, Command::group)
    }
}

fn line(entry: &PaletteEntry) -> CommandItem {
    let (label, keys) = (entry.label.clone(), entry.keys.clone());
    CommandItem::new()
        .label(entry.label.clone())
        .child(move |_: &mut Window, cx: &mut App| {
            let key = keys.as_deref().map(|keys| Kbd::label(key_label(keys)));
            style::row()
                .w_full()
                .gap(space::S12)
                .items_center()
                .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                .children(key)
                .text_color(style::text_color(cx))
        })
}
