//! The palette: one field to type in over everything the app can do and
//! every match in the library. It is how a hand that stays on the keyboard
//! reaches what has no key of its own.

use std::rc::Rc;

use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, ParentElement as _, SharedString, Styled as _, Window,
    div, px,
};

use crate::keys::{Do, key_label};
use crate::style;
use crate::workspace::Workspace;

/// About eleven lines show at once: enough to see what a screen offers
/// without the palette covering the map it is over.
const PALETTE_LIST_HEIGHT: f32 = 480.0;

/// One line of the palette: what it says, the key that does the same if
/// there is one, and what choosing it does.
pub(crate) struct PaletteEntry {
    pub(crate) label: SharedString,
    pub(crate) keys: Option<&'static str>,
    pub(crate) run: Do,
}

pub(crate) struct PaletteGroup {
    pub(crate) name: &'static str,
    pub(crate) entries: Vec<PaletteEntry>,
}

/// The palette while it is open. Its lines are made when it opens, from
/// what the app could do at that moment.
pub(crate) struct Palette {
    state: Entity<CommandState>,
    groups: Rc<Vec<PaletteGroup>>,
}

impl Palette {
    /// Opens the palette and puts the keyboard in its field.
    pub(crate) fn open(
        groups: Vec<PaletteGroup>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        Self {
            state,
            groups: Rc::new(groups),
        }
    }

    pub(crate) fn element(&self, cx: &Context<Workspace>) -> Command {
        let (chosen_in, closed_in) = (cx.weak_entity(), cx.weak_entity());
        let chosen_from = self.groups.clone();
        let groups = self.groups.iter().map(|group| {
            CommandGroup::new()
                .label(group.name)
                .items(group.entries.iter().map(line))
        });
        let palette = Command::new(&self.state)
            .placeholder("Search commands and matches")
            .max_h(px(PALETTE_LIST_HEIGHT))
            .on_confirm(move |at, window, cx| {
                let entry = chosen_from
                    .get(at.section)
                    .and_then(|group| group.entries.get(at.row));
                let Some(run) = entry.map(|entry| entry.run) else {
                    return;
                };
                // A window that closed in the meantime has nothing to run it.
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
        groups.fold(palette, Command::group)
    }
}

/// A line as the palette draws it: the words, and the key at the far end.
fn line(entry: &PaletteEntry) -> CommandItem {
    let (label, keys) = (entry.label.clone(), entry.keys);
    CommandItem::new()
        .label(entry.label.clone())
        .child(move |_: &mut Window, cx: &mut App| {
            let key = keys.map(|keys| style::key_cap(key_label(keys)));
            style::row()
                .w_full()
                .gap_3()
                .items_center()
                .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                .children(key)
                .text_color(style::text_color(cx))
        })
}
