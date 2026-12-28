use csmango_engine::{FlagTopic, map_title};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem, SidebarToggleButton,
};
use gpui_kit::{
    App, Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Render, Stateful, StatefulInteractiveElement as _, StyleRefinement, Styled as _, WeakEntity,
    Window, div, prelude::FluentBuilder as _, px, relative,
};

use super::library::MatchName;
use super::{Library, PanelLine, Rail, SCREENS, Screen, Workspace};
use crate::keys::AppCommand;
use crate::panels::library::{map_thumb, played_on};
use crate::space;
use crate::store_thread::StoreRequest;
use crate::style::{self, Ic};

/// The icon rail on the far left; wide enough for the "Settings" label.
const RAIL_WIDTH: Pixels = px(64.);
const RAIL_ITEM_WIDTH: Pixels = px(52.);
const RAIL_LABEL_SIZE: Pixels = px(11.);
pub(super) const PANEL_WIDTH: Pixels = px(208.);
const MATCH_CARD_THUMB: f32 = 34.;
const RECENT_MATCHES: usize = 5;

/// The rail and the match panel as a view of their own. A playing replay
/// draws the window every frame, and building these two again each time
/// was a third of that frame's cost: as a cached view they are built only
/// when the workspace, or a panel they count from, changes.
pub(super) struct SidebarView {
    workspace: WeakEntity<Workspace>,
}

impl SidebarView {
    pub(super) fn new(
        workspace: &Entity<Workspace>,
        library: &Library,
        cx: &mut Context<Self>,
    ) -> Self {
        // The workspace already hears from the other panels the two count
        // from; the notes it does not.
        cx.observe(workspace, |_, _, cx| cx.notify()).detach();
        cx.observe(&library.notes, |_, _, cx| cx.notify()).detach();
        Self {
            workspace: workspace.downgrade(),
        }
    }

    /// The space the two take beside the screen, which a cached view
    /// needs told up front.
    pub(super) fn laid_out(panel: bool, collapsed: bool) -> StyleRefinement {
        let width = if panel && !collapsed {
            RAIL_WIDTH + PANEL_WIDTH
        } else {
            RAIL_WIDTH
        };
        let mut laid = StyleRefinement::default();
        laid.size.width = Some(width.into());
        laid.size.height = Some(relative(1.).into());
        laid.flex_shrink = Some(0.);
        laid
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        let Some(workspace) = self.workspace.upgrade() else {
            return div();
        };
        workspace.update(cx, |workspace, cx| {
            let library = workspace
                .library()
                .expect("a sidebar is made only for a window that shows the library");
            style::row()
                .size_full()
                .child(workspace.rail(library, scale, cx))
                .when(workspace.shows_panel(), |row| {
                    row.child(workspace.panel(library, cx))
                })
        })
    }
}

struct RailEntry {
    id: &'static str,
    icon: Ic,
    label: &'static str,
}

/// The entries that open a screen, each lit while a screen of its own
/// shows.
const RAIL: [(Rail, RailEntry); 5] = [
    (
        Rail::Home,
        RailEntry {
            id: "rail-home",
            icon: Ic::LayoutDashboard,
            label: "Home",
        },
    ),
    (
        Rail::Matches,
        RailEntry {
            id: "rail-matches",
            icon: Ic::Library,
            label: "Matches",
        },
    ),
    (
        Rail::Focus,
        RailEntry {
            id: "rail-focus",
            icon: Ic::Goal,
            label: "Focus",
        },
    ),
    (
        Rail::Activity,
        RailEntry {
            id: "rail-activity",
            icon: Ic::Activity,
            label: "Activity",
        },
    ),
    (
        Rail::Settings,
        RailEntry {
            id: "rail-settings",
            icon: Ic::Settings,
            label: "Settings",
        },
    ),
];

const RAIL_SEARCH: RailEntry = RailEntry {
    id: "rail-search",
    icon: Ic::Search,
    label: "Search",
};

pub(super) struct TopicName {
    pub(super) topic: FlagTopic,
    pub(super) label: &'static str,
}

pub(super) const TOPICS: [TopicName; 3] = [
    TopicName {
        topic: FlagTopic::Positioning,
        label: "Positioning",
    },
    TopicName {
        topic: FlagTopic::Utility,
        label: "Utility",
    },
    TopicName {
        topic: FlagTopic::Aim,
        label: "Aim",
    },
];

impl Workspace {
    fn sidebar_item(
        &self,
        screen: Screen,
        line: &PanelLine,
        cx: &Context<Self>,
    ) -> SidebarMenuItem {
        SidebarMenuItem::new(line.label)
            .icon(style::row_icon(line.icon))
            .active(self.screen == screen)
            .on_click(cx.listener(move |workspace, _, _, cx| workspace.show_screen(screen, cx)))
    }

    fn match_group(
        &self,
        library: &Library,
        cx: &Context<Self>,
    ) -> Option<SidebarGroup<SidebarMenu>> {
        library.match_name(cx)?;
        let lines = SCREENS
            .iter()
            .filter_map(|row| Some((row.screen, row.in_panel.as_ref()?)));
        let items = lines.map(|(screen, line)| {
            if screen == Screen::Review {
                return self.review_item(line, library, cx);
            }
            let count = count_beside(screen, library, cx);
            counted(self.sidebar_item(screen, line, cx), count)
        });
        let menu = SidebarMenu::new().children(items);
        Some(SidebarGroup::new("This match").child(menu))
    }

    fn review_item(
        &self,
        line: &PanelLine,
        library: &Library,
        cx: &Context<Self>,
    ) -> SidebarMenuItem {
        let review = library.review.read(cx);
        let on_show = (self.screen == Screen::Review).then(|| review.topic());
        let topics = TOPICS.iter().filter(|_| on_show.is_some()).map(|named| {
            let topic = named.topic;
            let item = SidebarMenuItem::new(named.label)
                .active(on_show == Some(Some(topic)))
                .on_click(
                    cx.listener(move |workspace, _, _, cx| workspace.show_topic(Some(topic), cx)),
                );
            counted(item, review.flag_count(Some(topic)))
        });
        let item = SidebarMenuItem::new(line.label)
            .id("review")
            .icon(style::row_icon(line.icon))
            .active(on_show == Some(None))
            .default_open(true)
            .on_click(cx.listener(|workspace, _, _, cx| workspace.show_topic(None, cx)))
            .children(topics);
        let Some(count) = review.flag_count(None) else {
            return item;
        };
        item.suffix(move |_, cx| style::count_badge(count, cx))
    }

    fn recent_group(
        &self,
        library: &Library,
        cx: &Context<Self>,
    ) -> Option<SidebarGroup<SidebarMenu>> {
        let open = library.open_match_id(cx);
        let me = library.user.read(cx).settings().my_steam_id;
        let rows: Vec<_> = library
            .list
            .read(cx)
            .matches()
            .iter()
            .filter(|row| Some(row.match_id) != open)
            .take(RECENT_MATCHES)
            .map(|row| {
                let (store, match_id) = (library.store.clone(), row.match_id);
                let ((ours, theirs), day) = (row.score_shown(me), played_on(row));
                SidebarMenuItem::new(map_title(&row.map))
                    .on_click(move |_, _, _| store.ask(StoreRequest::OpenMatch(match_id)))
                    .suffix(move |_, cx| {
                        style::row()
                            .gap(space::S8)
                            .items_center()
                            .child(style::score(ours, theirs, cx).text_size(style::CAPTION))
                            .child(style::note(day.clone(), cx).text_size(style::CAPTION))
                    })
            })
            .collect();
        (!rows.is_empty())
            .then(|| SidebarGroup::new("Recent").child(SidebarMenu::new().children(rows)))
    }

    fn match_card(&self, library: &Library, cx: &Context<Self>) -> Div {
        let Some(name) = library.match_name(cx) else {
            return style::column()
                .w_full()
                .px(space::S8)
                .pt(space::S4)
                .gap(space::S4)
                .child(style::fact_name("No match open", cx))
                .child(style::note("Pick a match or drop a demo.", cx).text_size(style::CAPTION));
        };
        let list = library.list.read(cx);
        let open = library.open_match_id(cx);
        let row = list.matches().iter().find(|row| Some(row.match_id) == open);
        let art = row.and_then(|row| list.map_art(&row.map));
        let day = row.map(played_on);
        let judged = library.review.read(cx).judged_count(cx);
        style::surface(cx)
            .w_full()
            .p(space::S8)
            .gap(space::S8)
            .flex()
            .flex_col()
            .child(card_head(&name, art, day, cx))
            .children(judged.map(|(judged, all)| judged_bar(judged, all, cx)))
    }

    pub(super) fn panel(&self, library: &Library, cx: &Context<Self>) -> impl IntoElement + use<> {
        Sidebar::new("sidebar")
            .w(PANEL_WIDTH)
            .collapsible(SidebarCollapsible::Offcanvas)
            .collapsed(self.sidebar_collapsed)
            .bg(style::background_color(cx))
            .header(self.match_card(library, cx))
            .children(self.match_group(library, cx))
            .children(self.recent_group(library, cx))
    }

    fn rail_entry(&self, (rail, entry): &(Rail, RailEntry), cx: &Context<Self>) -> Stateful<Div> {
        let to = rail.opens();
        rail_item(entry, self.screen.row().rail == *rail, cx)
            .on_click(cx.listener(move |workspace, _, _, cx| workspace.show_screen(to, cx)))
    }

    pub(super) fn rail(&self, library: &Library, scale: f32, cx: &Context<Self>) -> Div {
        let busy = library.activity.read(cx).open_count() > 0;
        let [home, matches, focus, activity, settings] = &RAIL;
        let search =
            rail_item(&RAIL_SEARCH, false, cx).on_click(cx.listener(|workspace, _, window, cx| {
                workspace.run(AppCommand::Palette, window, cx)
            }));
        let toggle = SidebarToggleButton::new()
            .collapsed(self.sidebar_collapsed)
            .on_click(cx.listener(|workspace, _, _, cx| workspace.toggle_sidebar(cx)));
        style::column()
            .w(RAIL_WIDTH)
            .h_full()
            .flex_none()
            .items_center()
            .py(space::S12)
            .gap(space::S4)
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(div().pb(space::S12).child(style::app_mark(scale)))
            .child(self.rail_entry(home, cx))
            .child(self.rail_entry(matches, cx))
            .child(self.rail_entry(focus, cx))
            .child(
                self.rail_entry(activity, cx)
                    .children(busy.then(|| busy_dot(cx))),
            )
            .child(div().flex_1())
            .child(search)
            .child(self.rail_entry(settings, cx))
            .child(div().pt(space::S8).child(toggle))
    }
}

/// The number beside a screen's line in the panel, when it has any to
/// count.
fn count_beside(screen: Screen, library: &Library, cx: &App) -> Option<usize> {
    let count = match screen {
        Screen::Deaths => library.clips.read(cx).death_count(),
        Screen::Peeks => library.peeks.read(cx).peek_count(cx),
        Screen::Notes => library.notes.read(cx).moment_count(cx),
        Screen::Home
        | Screen::Matches
        | Screen::Activity
        | Screen::Review
        | Screen::Scoreboard
        | Screen::Focus
        | Screen::Settings => None,
    };
    count.filter(|count| *count > 0)
}

fn counted(item: SidebarMenuItem, count: Option<usize>) -> SidebarMenuItem {
    let Some(count) = count else {
        return item;
    };
    item.suffix(move |_, cx| style::count(count, cx))
}

fn rail_item(entry: &RailEntry, on_show: bool, cx: &App) -> Stateful<Div> {
    let (tint, text) = if on_show {
        (style::tint_color(cx), style::text_color(cx))
    } else {
        (gpui_kit::transparent_black(), style::quiet_color(cx))
    };
    let under_pointer = style::tint_color(cx);
    style::column()
        .id(entry.id)
        .relative()
        .w(RAIL_ITEM_WIDTH)
        .pt(space::S8)
        .pb(space::S6)
        .gap(space::S4)
        .items_center()
        .rounded(cx.theme().radius_lg)
        .bg(tint)
        .text_color(text)
        .cursor_pointer()
        .hover(move |item| item.bg(under_pointer))
        .child(style::rail_icon(entry.icon, text))
        .child(div().text_size(RAIL_LABEL_SIZE).child(entry.label))
}

fn busy_dot(cx: &App) -> Div {
    div()
        .absolute()
        .top_1()
        .right(px(12.))
        .size(px(7.))
        .rounded_full()
        .bg(cx.theme().primary)
}

fn card_head(
    name: &MatchName,
    art: Option<std::sync::Arc<gpui_kit::RenderImage>>,
    day: Option<String>,
    cx: &App,
) -> Div {
    let meta = match day {
        Some(day) => format!("{day} · {} rounds", name.rounds),
        None => format!("{} rounds", name.rounds),
    };
    let title = style::row()
        .w_full()
        .justify_between()
        .child(style::fact_name(name.map.clone(), cx))
        .child(style::score(name.won, name.lost, cx).text_sm());
    style::row()
        .w_full()
        .gap(space::S8)
        .items_center()
        .child(map_thumb(art, MATCH_CARD_THUMB, cx).rounded(cx.theme().radius))
        .child(
            style::column()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(style::note(meta, cx).text_size(style::CAPTION)),
        )
}

fn judged_bar(judged: usize, all: usize, cx: &App) -> Div {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a match has a few hundred flags at most"
    )]
    let part = if all == 0 {
        1.0
    } else {
        judged as f32 / all as f32
    };
    let fill = if judged >= all {
        style::good_color(cx)
    } else {
        style::flag_color(cx)
    };
    let bar = div()
        .w_full()
        .h(px(4.))
        .rounded(px(2.))
        .bg(style::line_color(cx))
        .child(div().h_full().rounded(px(2.)).w(relative(part)).bg(fill));
    let words = if all == 0 {
        "Nothing flagged".to_owned()
    } else if judged >= all {
        "All judged".to_owned()
    } else {
        format!("{judged} of {all} judged")
    };
    style::column()
        .w_full()
        .gap(space::S4)
        .child(bar)
        .child(style::note(words, cx).text_size(style::CAPTION))
}
