use csmango_engine::{MatchColumn, MatchEnd, MatchQuery, SortOrder, map_title, maps_in};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

use super::LibraryPanel;
use crate::space;
use crate::style::{self, Ic};

const SEARCH_WIDTH: f32 = 240.0;
const FILTERS_FROM: usize = 8;
/// A column head that can't sort yet, faded as a disabled button is.
const UNUSABLE_OPACITY: f32 = 0.5;
/// Why the result, flag and stat filters and sorts can't be used yet.
const NEEDS_ME: &str = "Press This is me in Review first.";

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
// The column shows how much is reviewed but sorts by date played, the list's own order.
pub(super) const SORT_ADDED: SortColumn = SortColumn {
    column: MatchColumn::Added,
    name: "Reviewed",
    id: "sort-added",
};

struct Choice<T> {
    label: SharedString,
    value: T,
}

impl LibraryPanel {
    fn change_query(&mut self, query: MatchQuery, cx: &mut Context<Self>) {
        self.query = query;
        self.refresh_shown(cx);
        cx.notify();
    }

    /// The query as the list asks it: before the user is known, without
    /// what reads their own line.
    pub(super) fn query_in_use(&self, cx: &App) -> MatchQuery {
        self.query.for_me(self.me(cx))
    }

    fn knows_me(&self, cx: &App) -> bool {
        self.me(cx).is_some()
    }

    pub(super) fn sort_head(&self, sort: SortColumn, cx: &Context<Self>) -> impl IntoElement {
        let query = self.query_in_use(cx);
        let sorted_here = query.column == sort.column && sort.column != MatchColumn::Added;
        let arrow = sorted_here.then(|| {
            let icon = match query.order {
                SortOrder::Descending => Ic::ArrowDown,
                SortOrder::Ascending => Ic::ArrowUp,
            };
            style::icon(icon, style::quiet_color(cx))
        });
        let head = style::row()
            .id(sort.id)
            .gap(space::S4)
            .items_center()
            .child(style::group_label(sort.name, cx))
            .children(arrow);
        if sort.column.is_of_my_line() && !self.knows_me(cx) {
            return head
                .opacity(UNUSABLE_OPACITY)
                .tooltip(|window, cx| Tooltip::new(NEEDS_ME).build(window, cx));
        }
        head.cursor_pointer()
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

    pub(super) fn filters(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let count = self.matches().len();
        if count < FILTERS_FROM {
            return None;
        }
        let search = self.search_box(window, cx);
        let shown = if self.query_in_use(cx).narrows() {
            format!("{} of {count}", self.shown.len())
        } else {
            String::new()
        };
        let clear = self.query_in_use(cx).narrows().then(|| {
            style::small(style::ghost_button("clear-filters", "Clear"))
                .on_click(cx.listener(|panel, _, window, cx| panel.clear_filters(window, cx)))
        });
        Some(
            style::row()
                .w_full()
                .gap(space::S8)
                .items_center()
                .child(
                    div()
                        .w(px(SEARCH_WIDTH))
                        .child(Input::new(&search).h(space::CONTROL)),
                )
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
            chosen: self.query_in_use(cx).end,
            set: |query, end| MatchQuery { end, ..query },
        };
        if !self.knows_me(cx) {
            return style::small(style::ghost_button("end-filter", "Won or lost"))
                .dropdown_caret(true)
                .disabled(true)
                .tooltip(NEEDS_ME)
                .into_any_element();
        }
        self.menu(menu, cx).into_any_element()
    }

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
        let on = self.query_in_use(cx).flagged_only;
        let switch = style::small_button_with_icon(
            style::ButtonKind::choice(on),
            "flagged-only",
            Ic::Flag,
            "Has flags",
        );
        if !self.knows_me(cx) {
            return switch.disabled(true).tooltip(NEEDS_ME);
        }
        switch.on_click(cx.listener(move |panel, _, _, cx| {
            let query = MatchQuery {
                flagged_only: !on,
                ..panel.query.clone()
            };
            panel.change_query(query, cx);
        }))
    }
}

struct Menu<T> {
    id: &'static str,
    choices: Vec<Choice<T>>,
    chosen: T,
    set: fn(MatchQuery, T) -> MatchQuery,
}
