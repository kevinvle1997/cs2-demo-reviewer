//! Settings: every setting on one page that scrolls, a section for each
//! part, with the list of parts beside it to jump to and a box that finds
//! a setting by name. The page opens on a row of tiles that say how each
//! part stands.

use csmango_engine::MeFound;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};

use super::{SETTINGS_PARTS, SettingsPart, WindowContent, Workspace};
use crate::panels::this_build;
use crate::store_thread::StoreRequest;
use crate::style::{self, FONT_CHOICES, Ic, ThemeChoice};

/// The list of parts beside the page.
const NAV_WIDTH: Pixels = px(220.);
const NAV_ITEM_HEIGHT: Pixels = px(34.);
/// A section reads as a form up to here; wider, a name drifts from its control.
const SECTION_WIDTH: Pixels = px(920.);
/// The list of parts, the gap, and the sections.
const BODY_WIDTH: Pixels = px(220. + 32. + 920.);
/// The small picture on a theme's card.
const SWATCH_HEIGHT: Pixels = px(84.);
const SWATCH_SIDE: Pixels = px(20.);
/// The sample of a font choice: big enough to see the letters' shapes.
const FONT_SAMPLE_SIZE: Pixels = px(28.);
const FONT_DIGITS_SIZE: Pixels = px(18.);

/// Where Settings is: the part asked for last, the page's scroll, and the
/// box that finds a setting.
pub(crate) struct SettingsPage {
    pub(super) part: SettingsPart,
    scroll: ScrollHandle,
    /// The part to bring to the top of the page at the next draw.
    scroll_to: Option<SettingsPart>,
    search: Option<Entity<InputState>>,
    query: String,
    _typed: Option<Subscription>,
}

impl SettingsPage {
    pub(super) fn new() -> Self {
        Self {
            part: SettingsPart::Account,
            scroll: ScrollHandle::new(),
            scroll_to: None,
            search: None,
            query: String::new(),
            _typed: None,
        }
    }

    /// Brings a part to the top of the page.
    pub(super) fn go_to(&mut self, part: SettingsPart) {
        self.part = part;
        self.scroll_to = Some(part);
    }

    /// Whether the find box holds the keyboard, so single keys must rest.
    pub(super) fn is_typing(&self, window: &Window, cx: &App) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| search.read(cx).focus_handle(cx).is_focused(window))
    }

    /// The parts the find box leaves on show, in the page's order.
    fn shown_parts(&self) -> Vec<SettingsPart> {
        let query = self.query.trim().to_lowercase();
        SETTINGS_PARTS
            .iter()
            .filter(|named| {
                query.is_empty()
                    || named.label.to_lowercase().contains(&query)
                    || named.words.contains(&query)
            })
            .map(|named| named.part)
            .collect()
    }

    /// The part at the top of the page as it is scrolled now.
    fn part_on_show(&self, shown: &[SettingsPart]) -> Option<SettingsPart> {
        let top = self.scroll.top_item();
        // The first child of the page is the row of tiles, when it shows.
        let first_part = usize::from(self.query.trim().is_empty());
        top.checked_sub(first_part)
            .and_then(|place| shown.get(place).copied())
    }
}

impl Workspace {
    /// Before a draw of Settings: makes the find box, which needs the
    /// window, and brings the part asked for to the top.
    pub(super) fn prepare_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(part) = self.settings.scroll_to.take() {
            let shown = self.settings.shown_parts();
            let first_part = usize::from(self.settings.query.trim().is_empty());
            if let Some(place) = shown.iter().position(|shown| *shown == part) {
                self.settings
                    .scroll
                    .scroll_to_top_of_item(place + first_part);
            }
        }
        if self.settings.search.is_some() {
            return;
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a setting"));
        let typed = cx.subscribe_in(
            &search,
            window,
            |workspace, search, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    workspace.settings.query = search.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
        self.settings.search = Some(search);
        self.settings._typed = Some(typed);
    }

    pub(super) fn settings_screen(&self, cx: &Context<Self>) -> AnyElement {
        let shown = self.settings.shown_parts();
        let body = style::row()
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(BODY_WIDTH)
            .gap_8()
            .items_start()
            .child(self.settings_nav(&shown, cx))
            .child(self.settings_sections(&shown, cx));
        let head = style::column()
            .w_full()
            .max_w(BODY_WIDTH)
            .gap_1()
            .pb_5()
            .child(style::title("Settings", cx))
            .child(style::note("Saved as you go.", cx));
        style::column()
            .size_full()
            .items_center()
            .px_10()
            .pt_8()
            .child(head)
            .child(body)
            .into_any_element()
    }

    /// The page that scrolls: the tiles, unless the find box holds words,
    /// then a section for each part on show.
    fn settings_sections(&self, shown: &[SettingsPart], cx: &Context<Self>) -> Stateful<Div> {
        let tiles = self
            .settings
            .query
            .trim()
            .is_empty()
            .then(|| self.overview_tiles(cx));
        let sections = shown.iter().map(|part| self.section(*part, cx));
        let nothing = shown
            .is_empty()
            .then(|| style::note("No setting has that name.", cx));
        style::column()
            .id("settings-page")
            .track_scroll(&self.settings.scroll)
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .pr_2()
            .pb_10()
            .children(tiles)
            .children(sections)
            .children(nothing)
    }

    /// The find box over a list of the parts. A click brings the part to
    /// the top of the page.
    fn settings_nav(&self, shown: &[SettingsPart], cx: &Context<Self>) -> Div {
        let on_show = self
            .settings
            .part_on_show(shown)
            .unwrap_or(self.settings.part);
        let search = self.settings.search.as_ref().map(|search| {
            Input::new(search)
                .small()
                .prefix(style::icon(Ic::Search, style::quiet_color(cx)))
        });
        let items = SETTINGS_PARTS
            .iter()
            .filter(|named| shown.contains(&named.part))
            .map(|named| {
                let part = named.part;
                nav_item(named.id, named.icon, named.label, on_show == part, cx).on_click(
                    cx.listener(move |workspace, _, _, cx| {
                        workspace.settings.go_to(part);
                        cx.notify();
                    }),
                )
            });
        style::column()
            .w(NAV_WIDTH)
            .flex_none()
            .gap_0p5()
            .children(search.map(|search| div().pb_3().child(search)))
            .children(items)
    }

    /// How each part stands, at a glance.
    fn overview_tiles(&self, cx: &Context<Self>) -> Div {
        let WindowContent::Library(library) = &self.shows else {
            return div();
        };
        let tiles = overview_facts(library, cx);
        let tiles = tiles.into_iter().map(|(id, label, value, said, part)| {
            overview_tile(id, label, value, said, cx).on_click(cx.listener(
                move |workspace, _, _, cx| {
                    workspace.settings.go_to(part);
                    cx.notify();
                },
            ))
        });
        style::row()
            .w_full()
            .max_w(SECTION_WIDTH)
            .gap_3()
            .pb_8()
            .children(tiles)
    }

    /// One part: its name with its icon, over what it holds.
    fn section(&self, part: SettingsPart, cx: &Context<Self>) -> Div {
        let Some(named) = SETTINGS_PARTS.iter().find(|named| named.part == part) else {
            return div();
        };
        let body: AnyElement = match (part, &self.shows) {
            (SettingsPart::Account, WindowContent::Library(library)) => {
                self.account_group(library, cx).into_any_element()
            }
            (SettingsPart::Library, WindowContent::Library(library)) => {
                library.folders.clone().into_any_element()
            }
            (SettingsPart::Clips, WindowContent::Library(library)) => {
                library.recording.clone().into_any_element()
            }
            (SettingsPart::Thresholds, WindowContent::Library(library)) => {
                library.thresholds.clone().into_any_element()
            }
            (SettingsPart::Appearance, _) => self.appearance(cx).into_any_element(),
            (SettingsPart::ThisPc, _) => facts_card(cx)
                .child(self.machine.clone())
                .into_any_element(),
            (SettingsPart::Performance, _) => {
                facts_card(cx).child(self.frames.clone()).into_any_element()
            }
            (SettingsPart::Updates, _) => self.updates.clone().into_any_element(),
            (_, WindowContent::Check(_)) => div().into_any_element(),
        };
        let head = style::row()
            .gap_2p5()
            .items_center()
            .child(style::icon(named.icon, style::text_color(cx)))
            .child(style::heading(named.label, cx).pt_0().text_lg());
        style::column()
            .w_full()
            .max_w(SECTION_WIDTH)
            .gap_3()
            .pb_8()
            .child(head)
            .child(body)
    }

    /// Who the app takes the user to be, and the way to say it is wrong.
    fn account_group(&self, library: &super::Library, cx: &Context<Self>) -> Div {
        let list = library.list.read(cx);
        let group = style::settings_group(cx);
        let Some(me) = list.me() else {
            return group.child(style::setting_row(
                "Not set",
                "Open a match and press This is me in Review. Your stats, deaths and clips are counted for that player.",
                div(),
                cx,
            ));
        };
        let name = list
            .me_name()
            .map_or_else(|| format!("Steam ID {}", me.0), str::to_owned);
        let how = match list.me_found() {
            Some(MeFound::SteamSignIn) => "The account signed in to Steam on this PC.",
            Some(MeFound::InEveryMatch) => "The player who is in all your demos.",
            None => "Picked with This is me.",
        };
        let store = library.store.clone();
        let not_me = style::small(style::quiet_button("settings-not-me", "Not you?"))
            .on_click(move |_, _, _| store.ask(StoreRequest::NotMe));
        group.child(
            style::group_row(cx)
                .child(account_badge(cx))
                .child(
                    style::column()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(style::fact_name(name, cx))
                        .child(style::note(
                            format!(
                                "{how} Your stats, deaths and clips are counted for this player."
                            ),
                            cx,
                        )),
                )
                .child(not_me),
        )
    }

    /// The themes as cards with a small picture of each, and the font
    /// choices as cards that show their own letters.
    fn appearance(&self, cx: &Context<Self>) -> Div {
        let theme_cards = [ThemeChoice::Cream, ThemeChoice::Night, ThemeChoice::System]
            .into_iter()
            .map(|theme| {
                theme_card(theme, self.theme == theme, cx).on_click(cx.listener(
                    move |workspace, _, window, cx| workspace.choose_theme(theme, window, cx),
                ))
            });
        let font_cards = FONT_CHOICES.iter().map(|fonts| {
            let fonts = *fonts;
            font_card(fonts, self.fonts == fonts, cx)
                .on_click(cx.listener(move |workspace, _, _, cx| workspace.choose_fonts(fonts, cx)))
        });
        style::column()
            .w_full()
            .gap_3()
            .child(style::row().w_full().gap_3().children(theme_cards))
            .child(div().pt_2().child(style::group_label("Font", cx)))
            .child(style::row().w_full().gap_3().children(font_cards))
    }
}

/// A tile's id, name, value, words under it, and the part it opens.
type OverviewFact = (&'static str, &'static str, String, String, SettingsPart);

/// What the tiles over the page say.
fn overview_facts(library: &super::Library, cx: &App) -> [OverviewFact; 4] {
    let list = library.list.read(cx);
    let (who, how) = match (list.me(), list.me_name()) {
        (Some(_), Some(name)) => (name.to_owned(), "Found in Steam on this PC"),
        (Some(id), None) => (format!("{}", id.0), "Picked with This is me"),
        (None, _) => ("Not set".to_owned(), "Press This is me in Review"),
    };
    let matches = list.matches().len();
    let folders = library.folders.read(cx).watched_count();
    let (clips, clips_said) = clips_state(library.recording.read(cx));
    [
        (
            "tile-account",
            "Steam account",
            who,
            how.to_owned(),
            SettingsPart::Account,
        ),
        (
            "tile-library",
            "Library",
            plural(matches, "match", "matches"),
            format!("{} watched", plural(folders, "folder", "folders")),
            SettingsPart::Library,
        ),
        (
            "tile-clips",
            "Clips",
            clips,
            clips_said,
            SettingsPart::Clips,
        ),
        (
            "tile-updates",
            "CsMango",
            this_build(),
            "Get the newest build below".to_owned(),
            SettingsPart::Updates,
        ),
    ]
}

/// Whether clips can be recorded, and when they are.
fn clips_state(recording: &crate::panels::RecordingPanel) -> (String, String) {
    if !recording.tools_ready() {
        return ("Not set up".to_owned(), "Set up recording below".to_owned());
    }
    let when = match recording.waiting() {
        Some(waiting) => waiting.to_owned(),
        None if recording.records_by_itself() => "Records when CS2 closes".to_owned(),
        None => "Records when you ask".to_owned(),
    };
    ("Ready".to_owned(), when)
}

/// The round mark beside the account's name.
fn account_badge(cx: &App) -> Div {
    div()
        .size(px(40.))
        .flex_none()
        .rounded(cx.theme().radius_lg)
        .bg(style::tint_color(cx))
        .flex()
        .items_center()
        .justify_center()
        .child(style::icon(Ic::CircleUser, style::quiet_color(cx)))
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// A part in the list beside the page, marked while it is at the top.
fn nav_item(
    id: &'static str,
    icon: Ic,
    label: &'static str,
    on_show: bool,
    cx: &App,
) -> Stateful<Div> {
    let under_pointer = style::tint_color(cx);
    let item = style::row()
        .id(id)
        .w_full()
        .h(NAV_ITEM_HEIGHT)
        .px_2p5()
        .gap_2p5()
        .items_center()
        .rounded(cx.theme().radius)
        .cursor_pointer()
        .hover(move |item| item.bg(under_pointer))
        .child(style::icon(icon, style::quiet_color(cx)))
        .child(label);
    if on_show {
        return item
            .bg(cx.theme().group_box)
            .border_1()
            .border_color(cx.theme().border)
            .font_weight(FontWeight::MEDIUM)
            .text_color(style::text_color(cx));
    }
    item.text_color(style::quiet_color(cx))
}

fn overview_tile(
    id: &'static str,
    label: &'static str,
    value: String,
    said: String,
    cx: &App,
) -> Stateful<Div> {
    let under_pointer = style::tint_color(cx);
    style::surface(cx)
        .id(id)
        .flex_1()
        .min_w_0()
        .px_4()
        .py_3()
        .flex()
        .flex_col()
        .gap_1()
        .cursor_pointer()
        .hover(move |tile| tile.bg(under_pointer))
        .child(style::group_label(label, cx))
        .child(style::subtitle(value, cx).truncate())
        .child(style::note(said, cx).text_xs().truncate())
}

/// The plain card the facts of This PC and Performance sit on.
fn facts_card(cx: &App) -> Div {
    style::surface(cx).w_full().p_5().flex().flex_col()
}

/// A theme as a card: a small picture of a window in it, and its name.
fn theme_card(theme: ThemeChoice, chosen: bool, cx: &App) -> Stateful<Div> {
    let picture = match theme {
        ThemeChoice::Cream => swatch(false),
        ThemeChoice::Night => swatch(true),
        ThemeChoice::System => style::row()
            .w_full()
            .h(SWATCH_HEIGHT)
            .rounded(cx.theme().radius)
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(style::theme_swatch(false).ground),
            )
            .child(div().flex_1().h_full().bg(style::theme_swatch(true).ground)),
    };
    choice_card(("theme-card", theme as usize), chosen, cx)
        .child(picture)
        .child(card_foot(style::theme_choice_name(theme), chosen, cx))
}

/// A window drawn small in one theme's colours.
fn swatch(dark: bool) -> Div {
    let colors = style::theme_swatch(dark);
    style::row()
        .w_full()
        .h(SWATCH_HEIGHT)
        .rounded(px(6.))
        .overflow_hidden()
        .border_1()
        .border_color(colors.line)
        .bg(colors.ground)
        .child(div().w(SWATCH_SIDE).h_full().bg(colors.side))
        .child(swatch_page(&colors))
}

/// The page of the small window: a stage and a card over a card and a
/// button.
fn swatch_page(colors: &style::ThemeSwatch) -> Div {
    let block = |color| div().h_full().rounded(px(3.)).bg(color);
    let raised = || {
        div()
            .h_full()
            .rounded(px(3.))
            .bg(colors.card)
            .border_1()
            .border_color(colors.line)
    };
    style::column()
        .flex_1()
        .h_full()
        .p_2()
        .gap_1p5()
        .child(
            style::row()
                .flex_1()
                .gap_1p5()
                .child(block(style::stage_color()).flex_1())
                .child(raised().w(px(56.))),
        )
        .child(
            style::row()
                .flex_1()
                .gap_1p5()
                .child(
                    raised()
                        .flex_1()
                        .flex()
                        .items_end()
                        .p_1()
                        .child(div().w(px(48.)).h(px(4.)).rounded(px(2.)).bg(colors.mark)),
                )
                .child(block(colors.button).w(px(56.))),
        )
}

/// A font choice as a card: its letters and digits in its own typefaces.
fn font_card(fonts: style::FontChoice, chosen: bool, cx: &App) -> Stateful<Div> {
    let sample = style::row()
        .gap_2()
        .items_end()
        .font_family(style::font_choice_heading(fonts))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_size(FONT_SAMPLE_SIZE).child("Aa"))
        .child(
            div()
                .pb_0p5()
                .text_size(FONT_DIGITS_SIZE)
                .text_color(style::quiet_color(cx))
                .child("13:10"),
        );
    choice_card(("font-card", fonts as usize), chosen, cx)
        .child(sample)
        .child(card_foot(style::font_choice_name(fonts), chosen, cx))
}

/// A card that picks one of a few choices, ringed while chosen.
fn choice_card(id: (&'static str, usize), chosen: bool, cx: &App) -> Stateful<Div> {
    let ring = if chosen {
        style::this_color(cx)
    } else {
        cx.theme().border
    };
    let under_pointer = style::tint_color(cx);
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .p_2p5()
        .flex()
        .flex_col()
        .gap_2()
        .rounded(cx.theme().radius_lg)
        .bg(cx.theme().group_box)
        .border_2()
        .border_color(ring)
        .cursor_pointer()
        .hover(move |card| card.bg(under_pointer))
}

fn card_foot(name: impl Into<SharedString>, chosen: bool, cx: &App) -> Div {
    let mark = chosen.then(|| style::icon(Ic::CircleCheck, style::good_color(cx)));
    style::row()
        .w_full()
        .justify_between()
        .items_center()
        .child(style::fact_name(name, cx))
        .children(mark)
}
