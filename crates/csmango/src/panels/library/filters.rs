//! The bar over the list of matches: a search box, a map, a result, only
//! matches with flags, and the column heads that sort the list.

use csmango_engine::{MatchColumn, MatchEnd, MatchQuery, SortOrder, map_title, maps_in};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::{
    AppContext as _, Context, Div, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

use super::LibraryPanel;
use crate::style::{self, Ic};

/// The search box is as wide as a long map name and the words around it.
const SEARCH_WIDTH: f32 = 240.0;
/// The bar shows once there are this many matches: fewer fit on one look.
const FILTERS_FROM: usize = 8;

/// A column head the list can be sorted by.
#[derive(Clone, Copy)]
pub(super) struct SortColumn {
    column: MatchColumn,
    name: &'static str,
    id: &'static str,
}

pub(super) const SORT_MAP: SortColumn = SortColumn {
    column: MatchColumn::Map,
    name: "Map",
    id: "sort-map",
};
pub(super) const SORT_RESULT: SortColumn = SortColumn {
    column: MatchColumn::Result,
    name: "Result",
    id: "sort-result",
};
pub(super) const SORT_KD: SortColumn = SortColumn {
    column: MatchColumn::KillsDeaths,
    name: "K – D",
    id: "sort-kd",
};
pub(super) const SORT_ADR: SortColumn = SortColumn {
    column: MatchColumn::Adr,
    name: "ADR",
    id: "sort-adr",
};
pub(super) const SORT_FLAGS: SortColumn = SortColumn {
    column: MatchColumn::Flags,
    name: "Flags",
    id: "sort-flags",
};
/// The last column says how much is reviewed; a click on its head puts
/// the list back in its own order, newest first.
pub(super) const SORT_ADDED: SortColumn = SortColumn {
    column: MatchColumn::Added,
    name: "Reviewed",
    id: "sort-added",
};

/// One choice of a filter's menu.
struct Choice<T> {
    label: SharedString,
    value: T,
}

impl LibraryPanel {
    fn change_query(&mut self, query: MatchQuery, cx: &mut Context<Self>) {
        self.query = query;
        self.refresh_shown();
        cx.notify();
    }

    /// A column's name, with an arrow while the list is sorted by it. The
    /// list's own order, newest first, has no arrow: it is what the list
    /// is until a head is clicked.
    pub(super) fn sort_head(&self, sort: SortColumn, cx: &Context<Self>) -> impl IntoElement {
        let sorted_here = self.query.column == sort.column && sort.column != MatchColumn::Added;
        let arrow = sorted_here.then(|| {
            let icon = match self.query.order {
                SortOrder::Descending => Ic::ArrowDown,
                SortOrder::Ascending => Ic::ArrowUp,
            };
            style::icon(icon, style::quiet_color(cx)).xsmall()
        });
        style::row()
            .id(sort.id)
            .gap_1()
            .items_center()
            .cursor_pointer()
            .child(style::group_label(sort.name, cx))
            .children(arrow)
            .on_click(cx.listener(move |panel, _, _, cx| {
                let query = panel.query.clone().sorted_by(sort.column);
                panel.change_query(query, cx);
            }))
    }

    fn search_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(search) = &self.search {
            return search.clone();
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search maps"));
        let typed = cx.subscribe_in(
            &search,
            window,
            |panel, search, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    let text = search.read(cx).value().to_string();
                    let query = MatchQuery {
                        text,
                        ..panel.query.clone()
                    };
                    panel.change_query(query, cx);
                }
            },
        );
        self.search = Some(search.clone());
        self._typed = Some(typed);
        search
    }

    /// Whether the search box holds the keyboard, so single keys must rest.
    pub(crate) fn is_typing(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| search.read(cx).focus_handle(cx).is_focused(window))
    }

    /// The bar over the list, once the list is long enough to need it.
    pub(super) fn filters(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let count = self.matches().len();
        if count < FILTERS_FROM {
            return None;
        }
        let search = self.search_box(window, cx);
        let shown = if self.query.narrows() {
            format!("{} of {count}", self.shown.len())
        } else {
            String::new()
        };
        let clear = self.query.narrows().then(|| {
            style::small(style::ghost_button("clear-filters", "Clear"))
                .on_click(cx.listener(|panel, _, window, cx| panel.clear_filters(window, cx)))
        });
        Some(
            style::row()
                .w_full()
                .gap_2()
                .items_center()
                .child(div().w(px(SEARCH_WIDTH)).child(Input::new(&search).small()))
                .child(self.map_menu(cx))
                .child(self.end_menu(cx))
                .child(self.flagged_switch(cx))
                .children(clear)
                .child(div().flex_1())
                .child(style::note(shown, cx)),
        )
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.search {
            search.update(cx, |search, cx| search.set_value("", window, cx));
        }
        let query = MatchQuery {
            column: self.query.column,
            order: self.query.order,
            ..MatchQuery::default()
        };
        self.change_query(query, cx);
    }

    fn map_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let all = Choice {
            label: "All maps".into(),
            value: None,
        };
        let maps = maps_in(self.matches()).into_iter().map(|map| Choice {
            label: map_title(&map).into(),
            value: Some(map),
        });
        let choices: Vec<Choice<Option<String>>> = std::iter::once(all).chain(maps).collect();
        let menu = Menu {
            id: "map-filter",
            choices,
            chosen: self.query.map.clone(),
            set: |query, map| MatchQuery { map, ..query },
        };
        self.menu(menu, cx)
    }

    fn end_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let choice = |label: &'static str, value| Choice {
            label: label.into(),
            value,
        };
        let choices = vec![
            choice("Won or lost", None),
            choice("Won", Some(MatchEnd::Won)),
            choice("Lost", Some(MatchEnd::Lost)),
            choice("Tied", Some(MatchEnd::Tied)),
        ];
        let menu = Menu {
            id: "end-filter",
            choices,
            chosen: self.query.end,
            set: |query, end| MatchQuery { end, ..query },
        };
        self.menu(menu, cx)
    }

    /// A button that names the choice in use and opens the others.
    fn menu<T>(&self, menu: Menu<T>, cx: &Context<Self>) -> impl IntoElement + use<T>
    where
        T: Clone + PartialEq + 'static,
    {
        let Menu {
            id,
            choices,
            chosen,
            set,
        } = menu;
        let label = choices
            .iter()
            .find(|choice| choice.value == chosen)
            .map_or_else(SharedString::default, |choice| choice.label.clone());
        let panel = cx.entity();
        style::small(style::ghost_button(id, label))
            .dropdown_caret(true)
            .dropdown_menu(move |popup, _, _| {
                choices.iter().fold(popup, |popup, choice| {
                    let (panel, value) = (panel.clone(), choice.value.clone());
                    let item = PopupMenuItem::new(choice.label.clone())
                        .checked(choice.value == chosen)
                        .on_click(move |_, _, cx| {
                            panel.update(cx, |panel, cx| {
                                let query = set(panel.query.clone(), value.clone());
                                panel.change_query(query, cx);
                            });
                        });
                    popup.item(item)
                })
            })
    }

    fn flagged_switch(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let on = self.query.flagged_only;
        let button = if on {
            style::quiet_button("flagged-only", "Has flags")
        } else {
            style::ghost_button("flagged-only", "Has flags")
        };
        style::small(button)
            .icon(Ic::Flag)
            .on_click(cx.listener(move |panel, _, _, cx| {
                let query = MatchQuery {
                    flagged_only: !on,
                    ..panel.query.clone()
                };
                panel.change_query(query, cx);
            }))
    }
}

/// A filter's menu: its choices, the one in use, and how picking one
/// changes the query.
struct Menu<T> {
    id: &'static str,
    choices: Vec<Choice<T>>,
    chosen: T,
    set: fn(MatchQuery, T) -> MatchQuery,
}
