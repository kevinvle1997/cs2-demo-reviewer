use std::rc::Rc;

use csmango_engine::{
    BehindTheGame, ClipChange, ClipFolder, ClipLength, ClipSwitch, Distances, FaceitChange,
    History, ImportChange, Language, LookChange, MeFound, PackLevel, PcChange, PremierChange,
    RecordingTools, ReplayChange, ReviewChange, ReviewOrder, RuleWeight, Settings, SettingsChange,
    SteamId, TRIGGERS, WatchChange, map_title, seconds_shown, trigger_name, words_in,
};
use csmango_feature_review::rule_title;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};

use super::sidebar::PANEL_WIDTH;
use super::{Library, SETTINGS_PARTS, SettingsPart, Workspace};
use crate::accents::accent_name;
use crate::panels::{
    KeepLook, data_options, faceit_look_name, look_every_name, look_options, names_shown_name,
    open_on_name, pc_options, player_speed_label, preset_name, replay_options, speed_label,
    this_build,
};
use crate::setting_inputs;
use crate::space;
use crate::store_thread::StoreRequest;
use crate::style::{self, FONT_CHOICES, Ic, ThemeChoice};

const NAV_ITEM_HEIGHT: Pixels = px(34.);
/// Settings reads top to bottom like the other pages, at their width.
const SECTION_WIDTH: Pixels = space::PAGE_WIDTH;
const SWATCH_HEIGHT: Pixels = px(84.);
const SWATCH_SIDE: Pixels = px(20.);
/// The sample of a font choice: big enough to see the letters' shapes.
const FONT_SAMPLE_SIZE: Pixels = px(28.);
const FONT_DIGITS_SIZE: Pixels = px(18.);

pub(crate) struct SettingsPage {
    pub(super) part: SettingsPart,
    scroll: ScrollHandle,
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

    pub(super) fn go_to(&mut self, part: SettingsPart) {
        self.part = part;
        self.scroll_to = Some(part);
    }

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

    fn part_on_show(&self, shown: &[SettingsPart]) -> Option<SettingsPart> {
        let top = self.scroll.top_item();
        let first_part = usize::from(self.query.trim().is_empty());
        top.checked_sub(first_part)
            .and_then(|place| shown.get(place).copied())
    }
}

impl Workspace {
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
                    setting_inputs::show_setting_found(&workspace.settings.query, cx);
                    cx.notify();
                }
            },
        );
        self.settings.search = Some(search);
        self.settings._typed = Some(typed);
    }

    /// The section list sits right beside the rail, where the open match's
    /// panel sits on other screens; the sections scroll in the space left.
    pub(super) fn settings_screen(&self, library: &Library, cx: &Context<Self>) -> AnyElement {
        let shown = self.settings.shown_parts();
        style::row()
            .size_full()
            .child(self.settings_nav(&shown, cx))
            .child(self.settings_sections(library, &shown, cx))
            .into_any_element()
    }

    fn settings_sections(
        &self,
        library: &Library,
        shown: &[SettingsPart],
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let tiles = self
            .settings
            .query
            .trim()
            .is_empty()
            .then(|| self.overview_tiles(library, cx));
        let not_read = library
            .user
            .read(cx)
            .settings_not_read()
            .then(|| settings_not_read_banner(library, cx));
        let sections = shown.iter().map(|part| self.section(library, *part, cx));
        let nothing = shown.is_empty().then(|| {
            style::note("No setting has that name.", cx)
                .w_full()
                .max_w(SECTION_WIDTH)
        });
        style::column()
            .id("settings-page")
            .track_scroll(&self.settings.scroll)
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .items_center()
            .px(space::PAGE_SIDE)
            .pt(space::PAGE_TOP)
            .pb(space::PAGE_BOTTOM)
            .children(not_read)
            .children(tiles)
            .children(sections)
            .children(nothing)
    }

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
        let head = style::column()
            .gap(space::LINE_GAP)
            .pb(space::S20)
            .child(style::title("Settings", cx))
            .children(self.saved_note(cx).map(|note| style::note(note, cx)));
        style::column()
            .w(PANEL_WIDTH)
            .h_full()
            .flex_none()
            .px(space::S12)
            .pt(space::PAGE_TOP)
            .gap(space::S2)
            .bg(style::background_color(cx))
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(head)
            .children(search.map(|search| div().pb(space::S12).child(search)))
            .children(items)
    }

    /// Only a problem is worth a line: settings saving as they change is
    /// what anyone expects.
    fn saved_note(&self, cx: &App) -> Option<&'static str> {
        let not_read = self
            .library()
            .is_some_and(|library| library.user.read(cx).settings_not_read());
        not_read.then_some("Not saved: the file can't be read.")
    }

    fn overview_tiles(&self, library: &Library, cx: &Context<Self>) -> Div {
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
            .gap(space::S12)
            .pb(space::S32)
            .children(tiles)
    }

    fn section(&self, library: &Library, part: SettingsPart, cx: &Context<Self>) -> Div {
        let named = SETTINGS_PARTS
            .iter()
            .find(|named| named.part == part)
            .expect("every part shown is one of SETTINGS_PARTS");
        let body = self.section_body(library, part, cx);
        let head = style::row()
            .gap(space::S10)
            .items_center()
            .child(style::icon(named.icon, style::text_color(cx)))
            .child(style::heading(named.label, cx).pt_0().text_lg());
        style::column()
            .w_full()
            .max_w(SECTION_WIDTH)
            .gap(space::S12)
            .pb(space::S32)
            .child(head)
            .child(body)
    }

    fn section_body(
        &self,
        library: &Library,
        part: SettingsPart,
        cx: &Context<Self>,
    ) -> AnyElement {
        match part {
            SettingsPart::Account => self.account_group(library, cx).into_any_element(),
            SettingsPart::Library => library.folders.clone().into_any_element(),
            SettingsPart::Premier => library.premier.clone().into_any_element(),
            SettingsPart::Faceit => library.faceit_key.clone().into_any_element(),
            SettingsPart::Clips => library.recording.clone().into_any_element(),
            SettingsPart::Thresholds => library.thresholds.clone().into_any_element(),
            SettingsPart::Replay => {
                replay_options(&library.user, &library.store, cx).into_any_element()
            }
            SettingsPart::Appearance => self.appearance(cx).into_any_element(),
            SettingsPart::ThisPc => style::column()
                .w_full()
                .gap(space::SECTION_GAP)
                .child(facts_card(cx).child(self.machine.clone()))
                .child(pc_options(&library.user, &library.store, cx))
                .into_any_element(),
            SettingsPart::Performance => style::column()
                .child(facts_card(cx).child(self.frames.clone()))
                .child(self.reports.clone())
                .into_any_element(),
            SettingsPart::Data => {
                data_options(&library.user, &library.store, cx).into_any_element()
            }
            SettingsPart::Keys => library.keys.clone().into_any_element(),
            SettingsPart::Updates => self.updates.clone().into_any_element(),
        }
    }

    fn account_group(&self, library: &Library, cx: &Context<Self>) -> Div {
        let group = style::settings_group(cx).child(self.who_row(library, cx));
        group.child(find_me_row(library, cx))
    }

    fn who_row(&self, library: &Library, cx: &Context<Self>) -> Div {
        let settings = library.user.read(cx).settings();
        let Some(me) = settings.my_steam_id else {
            return style::setting_row(
                "Not set",
                "Press This is me in Review. Stats and clips follow that player.",
                div(),
                cx,
            );
        };
        let (name, how) = who_i_am(settings, me);
        let (user, store) = (library.user.clone(), library.store.clone());
        let not_me = style::small(style::quiet_button("settings-not-me", "Not you?")).on_click(
            move |_, _, cx| {
                user.update(cx, |user, cx| {
                    user.change_settings(SettingsChange::NotMe, &store, cx);
                });
            },
        );
        style::group_row(cx)
            .child(account_badge(cx))
            .child(
                style::column()
                    .flex_1()
                    .min_w_0()
                    .gap(space::LINE_GAP)
                    .child(style::fact_name(name, cx))
                    .child(style::note(
                        format!("{how}. Stats and clips follow this player."),
                        cx,
                    )),
            )
            .child(not_me)
    }

    fn appearance(&self, cx: &Context<Self>) -> Div {
        let look = self.look(cx);
        let theme_cards = [ThemeChoice::Cream, ThemeChoice::Night, ThemeChoice::System]
            .into_iter()
            .map(|theme| {
                // The Kit's tests see its own controls. A card is the
                // app's, so it is shown to them here: a test clicks one.
                theme_card(theme, look.theme == theme, cx)
                    .on_click(
                        cx.listener(move |workspace, _, _, cx| workspace.choose_theme(theme, cx)),
                    )
                    .test_support()
            });
        let font_cards = FONT_CHOICES.iter().map(|fonts| {
            let fonts = *fonts;
            font_card(fonts, look.fonts == fonts, cx)
                .on_click(cx.listener(move |workspace, _, _, cx| workspace.choose_fonts(fonts, cx)))
        });
        style::column()
            .w_full()
            .gap(space::S12)
            .child(style::row().w_full().gap(space::S12).children(theme_cards))
            .child(div().pt(space::S8).child(style::group_label("Font", cx)))
            .child(style::row().w_full().gap(space::S12).children(font_cards))
            .child(
                div()
                    .pt(space::S8)
                    .child(look_options(look, &self.keep_look(cx), cx)),
            )
    }

    fn keep_look(&self, cx: &Context<Self>) -> KeepLook {
        let workspace = cx.entity().downgrade();
        Rc::new(move |change, cx: &mut App| {
            // A window that has closed keeps nothing.
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.keep(SettingsChange::Look(change), cx);
            });
        })
    }
}

fn find_me_row(library: &Library, cx: &App) -> Div {
    let on = !library.user.read(cx).settings().me_guess_off;
    let (user, store) = (library.user.clone(), library.store.clone());
    let switch = Switch::new("find-me")
        .checked(on)
        .on_click(move |on, _, cx| {
            let on = *on;
            user.update(cx, |user, cx| {
                user.change_settings(SettingsChange::FindMe(on), &store, cx);
            });
        });
    let row = setting_inputs::Setting::new(
        "Find me by itself",
        "From Steam on this PC, or the player in every demo.",
    )
    .tip("Not you? turns this off, so the wrong player isn't picked again.");
    setting_inputs::setting(row, switch, cx)
}

fn who_i_am(settings: &Settings, me: SteamId) -> (String, &'static str) {
    let name = settings
        .me_name
        .clone()
        .unwrap_or_else(|| format!("Steam ID {}", me.0));
    let how = match settings.me_found {
        Some(MeFound::SteamSignIn) => "Your Steam account on this PC",
        Some(MeFound::InEveryMatch) => "The player in all your demos",
        None => "Picked with This is me",
    };
    (name, how)
}

/// A tile's id, label, value, the line under the value when it adds
/// something, and the part it opens.
type OverviewFact = (
    &'static str,
    &'static str,
    String,
    Option<String>,
    SettingsPart,
);

/// Only an unknown account needs a line: how to set it.
fn account_fact(settings: &Settings) -> (String, Option<String>) {
    match settings.my_steam_id {
        Some(me) => (who_i_am(settings, me).0, None),
        None => (
            "Not set".to_owned(),
            Some("Press This is me in Review".to_owned()),
        ),
    }
}

fn watched_line(folders: usize) -> String {
    format!("{} watched", style::plural(folders, "folder", "folders"))
}

fn overview_facts(library: &Library, cx: &App) -> [OverviewFact; 4] {
    let list = library.list.read(cx);
    let settings = library.user.read(cx).settings();
    let (who, how) = account_fact(settings);
    let matches = list.matches().len();
    let folders = library.folders.read(cx).watched_count(cx);
    let (clips, clips_said) = clips_state(library.recording.read(cx), cx);
    [
        (
            "tile-account",
            "Steam account",
            who,
            how,
            SettingsPart::Account,
        ),
        (
            "tile-library",
            "Library",
            style::plural(matches, "match", "matches"),
            Some(watched_line(folders)),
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
            None,
            SettingsPart::Updates,
        ),
    ]
}

/// The value says what is missing; only a ready recorder needs the line
/// under it, to say when it records.
fn clips_state(recording: &crate::panels::RecordingPanel, cx: &App) -> (String, Option<String>) {
    match recording.tools() {
        RecordingTools::NeedsWindows => return ("Needs Windows".to_owned(), None),
        RecordingTools::NotDownloaded => return ("Not set up".to_owned(), None),
        RecordingTools::GameNotFound => return ("CS2 not found".to_owned(), None),
        RecordingTools::Ready => {}
    }
    let when = match recording.waiting() {
        Some(waiting) => waiting.to_owned(),
        None if recording.records_by_itself(cx) => "Records when CS2 closes".to_owned(),
        None => "Records when you ask".to_owned(),
    };
    ("Ready".to_owned(), Some(when))
}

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
        .px(space::S10)
        .gap(space::S10)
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
    said: Option<String>,
    cx: &App,
) -> Stateful<Div> {
    let under_pointer = style::tint_color(cx);
    style::surface(cx)
        .id(id)
        .flex_1()
        .min_w_0()
        .px(space::INSET)
        .py(space::S12)
        .flex()
        .flex_col()
        .gap(space::LINE_GAP)
        .cursor_pointer()
        .hover(move |tile| tile.bg(under_pointer))
        .child(style::group_label(label, cx))
        .child(style::subtitle(value, cx).truncate())
        .children(said.map(|said| style::note(said, cx).text_size(style::CAPTION).truncate()))
}

fn facts_card(cx: &App) -> Div {
    style::surface(cx)
        .w_full()
        .p(space::INSET)
        .flex()
        .flex_col()
}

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
        .p(space::S8)
        .gap(space::S6)
        .child(
            style::row()
                .flex_1()
                .gap(space::S6)
                .child(block(style::stage_color()).flex_1())
                .child(raised().w(px(56.))),
        )
        .child(
            style::row()
                .flex_1()
                .gap(space::S6)
                .child(
                    raised()
                        .flex_1()
                        .flex()
                        .items_end()
                        .p(space::S4)
                        .child(div().w(px(48.)).h(px(4.)).rounded(px(2.)).bg(colors.mark)),
                )
                .child(block(colors.button).w(px(56.))),
        )
}

fn font_card(fonts: style::FontChoice, chosen: bool, cx: &App) -> Stateful<Div> {
    let sample = style::row()
        .gap(space::ITEM_GAP)
        .items_end()
        .font_family(style::font_choice_heading(fonts))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_size(FONT_SAMPLE_SIZE).child("Aa"))
        .child(
            div()
                .pb(space::S2)
                .text_size(FONT_DIGITS_SIZE)
                .text_color(style::quiet_color(cx))
                .child("13:10"),
        );
    choice_card(("font-card", fonts as usize), chosen, cx)
        .child(sample)
        .child(card_foot(style::font_choice_name(fonts), chosen, cx))
}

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
        .p(space::S10)
        .flex()
        .flex_col()
        .gap(space::ITEM_GAP)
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

/// While the settings file does not read, the page shows the defaults and
/// keeps no change, so it says so where the user looks, with the two ways
/// out.
fn settings_not_read_banner(library: &Library, cx: &Context<Workspace>) -> Div {
    let open_store = library.store.clone();
    let open = style::small(style::ghost_button("open-settings-file", "Open the file"))
        .on_click(move |_, _, _| open_store.ask(StoreRequest::ShowSettingsFile));
    let over_store = library.store.clone();
    let start_over = style::small(style::ghost_button("start-settings-over", "Start over"))
        .on_click(move |_, _, _| over_store.ask(StoreRequest::StartSettingsOver));
    style::surface(cx)
        .w_full()
        .max_w(SECTION_WIDTH)
        .mb(space::SECTION_GAP)
        .p(space::INSET)
        .gap(space::S12)
        .flex()
        .flex_col()
        .child(
            style::row()
                .gap(space::ITEM_GAP)
                .items_center()
                .child(style::small_icon(Ic::TriangleAlert, style::warn_color(cx)))
                .child(style::fact_name("Your settings file can't be read", cx)),
        )
        .child(style::note(
            "CsMango uses the defaults and keeps no change made here. Fix the file and restart, \
             or start over: the file is kept beside, ending in .damaged.",
            cx,
        ))
        .child(
            style::row()
                .gap(space::ITEM_GAP)
                .child(open)
                .child(start_over),
        )
}

/// What a change did, said in the note that offers to take it back.
pub(super) fn change_said(change: &SettingsChange) -> String {
    match change {
        SettingsChange::Clips(change) => clip_change_said(change),
        SettingsChange::ResetThresholds => "Flag rules are back to their defaults.".to_owned(),
        SettingsChange::RuleOn { rule, on } => {
            turned(&rule_title(rule, &words_in(Language::English)), *on)
        }
        SettingsChange::Preset(preset) => format!("Flag rules: {}.", preset_name(*preset)),
        SettingsChange::Review(change) => review_change_said(change),
        SettingsChange::Theme(theme) => format!("Theme: {}.", style::theme_choice_name(*theme)),
        SettingsChange::Fonts(fonts) => format!("Font: {}.", style::font_choice_name(*fonts)),
        SettingsChange::Look(change) => look_change_said(*change),
        SettingsChange::Pc(change) => pc_change_said(*change),
        SettingsChange::Replay(change) => replay_change_said(*change),
        SettingsChange::Watch(WatchChange::GameReplays(on)) => turned("CS2's replays folder", *on),
        SettingsChange::Watch(WatchChange::Add(folder)) => {
            format!("Watching {}.", folder.display())
        }
        SettingsChange::Watch(WatchChange::Remove(folder)) => {
            format!("No longer watching {}.", folder.display())
        }
        SettingsChange::Premier(change) => premier_change_said(change),
        SettingsChange::Faceit(change) => faceit_change_said(*change),
        SettingsChange::Import(change) => import_change_said(*change),
        SettingsChange::Threshold { .. }
        | SettingsChange::FaceitKey(_)
        | SettingsChange::Me(_)
        | SettingsChange::MeFound(_)
        | SettingsChange::NotMe
        | SettingsChange::Restore(_) => "Setting changed.".to_owned(),
        SettingsChange::FindMe(on) => turned("Find me by itself", *on),
        SettingsChange::BackupDays(days) => format!("Backups are kept {} days.", days.days()),
        SettingsChange::Key { shortcut, keys } => key_said(shortcut, keys.as_deref()),
        SettingsChange::PackLevel(level) => {
            format!("New demos are packed {}.", pack_level_said(*level))
        }
    }
}

fn key_said(shortcut: &str, keys: Option<&str>) -> String {
    let does = crate::keys::shortcut_named(shortcut).map_or(shortcut, |named| named.does);
    match keys {
        Some(keys) => format!("{does}: {}.", crate::keys::key_label(keys)),
        None => format!("{does} has its own key again."),
    }
}

fn pack_level_said(level: PackLevel) -> &'static str {
    match level {
        PackLevel::Fast => "fast",
        PackLevel::Balanced => "balanced",
        PackLevel::Smallest => "smallest",
    }
}

fn faceit_change_said(change: FaceitChange) -> String {
    match change {
        FaceitChange::LookEvery(every) => {
            format!("FACEIT: {}.", faceit_look_name(every).to_lowercase())
        }
        FaceitChange::ListDays(days) => format!("FACEIT lists the last {} days.", days.days()),
    }
}

fn import_change_said(change: ImportChange) -> String {
    match change {
        ImportChange::LeastRounds(0) => "Every demo is imported.".to_owned(),
        ImportChange::LeastRounds(rounds) => format!("Demos under {rounds} rounds are skipped."),
        ImportChange::OnlyMine(on) => turned("Skip demos I'm not in", on),
        ImportChange::SkipMap(map, true) => format!("{} demos are skipped.", map_title(map)),
        ImportChange::SkipMap(map, false) => format!("{} demos are imported.", map_title(map)),
    }
}

fn replay_change_said(change: ReplayChange) -> String {
    match change {
        ReplayChange::StartSpeed(speed) => format!("Replays start at {}.", speed_label(speed)),
        ReplayChange::Names(names) => format!("Names on the map: {}.", names_shown_name(names)),
        ReplayChange::Grenades(on) => turned("Grenades on the map", on),
        ReplayChange::Bomb(on) => turned("The bomb on the map", on),
    }
}

fn pc_change_said(change: PcChange) -> String {
    match change {
        PcChange::ImportWhilePlaying(on) => turned("Import while CS2 runs", on),
        PcChange::BehindTheGame(BehindTheGame::Thirty) => "Replays behind CS2: 30 fps.".to_owned(),
        PcChange::BehindTheGame(BehindTheGame::Ten) => "Replays behind CS2: 10 fps.".to_owned(),
        PcChange::WriteReports(on) => turned("Performance reports", on),
    }
}

fn look_change_said(change: LookChange) -> String {
    match change {
        LookChange::Accent(accent) => format!("Accent: {}.", accent_name(accent)),
        LookChange::TextSize(size) => format!("Text size: {} px.", size.pixels()),
        LookChange::OpenOn(screen) => format!("CsMango opens on {}.", open_on_name(screen)),
    }
}

fn premier_change_said(change: &PremierChange) -> String {
    match change {
        PremierChange::On(on) => turned("Download my matches", *on),
        PremierChange::LookEvery(every) => {
            format!("Premier: {}.", look_every_name(*every).to_lowercase())
        }
        PremierChange::LookAtStart(on) => turned("Look when CsMango opens", *on),
        PremierChange::History(History::LastEight) => {
            "Premier: only your last 8 matches.".to_owned()
        }
        PremierChange::History(History::Everything) => {
            "Premier: every match back to your share code.".to_owned()
        }
        PremierChange::WebApiKey(_) | PremierChange::AuthCode(_) | PremierChange::FirstCode(_) => {
            "Setting changed.".to_owned()
        }
    }
}

fn review_change_said(change: &ReviewChange) -> String {
    match change {
        ReviewChange::Order(order) => {
            let order = match order {
                ReviewOrder::CostliestFirst => "costliest first",
                ReviewOrder::MatchOrder => "match order",
                ReviewOrder::ByRule => "by rule",
            };
            format!("Review order: {order}.")
        }
        ReviewChange::Session(session) => match session.flags() {
            Some(flags) => format!("Sessions show {flags} flags."),
            None => "Sessions show every flag.".to_owned(),
        },
        ReviewChange::ShowSetAside(show) => turned("Hide flags marked Not on me", !*show),
        ReviewChange::Distances(Distances::GameUnits) => "Distances in game units.".to_owned(),
        ReviewChange::Distances(Distances::Metres) => "Distances in metres.".to_owned(),
        ReviewChange::WeeklyGoal(goal) => match goal.matches() {
            Some(matches) => format!("Weekly goal: {matches} matches."),
            None => "Weekly goal off.".to_owned(),
        },
        ReviewChange::Weight { rule, weight } => {
            let weight = match weight {
                RuleWeight::Low => "low",
                RuleWeight::Normal => "normal",
                RuleWeight::High => "high",
            };
            let title = rule_title(rule, &words_in(Language::English));
            format!("{title} counts {weight}.")
        }
    }
}

fn clip_change_said(change: &ClipChange) -> String {
    match change {
        ClipChange::Switch(switch, on) => turned(clip_switch_name(*switch), *on),
        ClipChange::Length(length, millis) => {
            let name = match length {
                ClipLength::BeforeFight => "Before the fight",
                ClipLength::AfterDeath => "After the death",
            };
            format!("{name}: {} s.", seconds_shown(*millis))
        }
        ClipChange::FramesPerSecond(frames) => format!("Clips record at {frames} fps."),
        ClipChange::Trigger { key, on } => trigger_said(key, *on),
        ClipChange::IdleMinutes(minutes) => {
            format!(
                "Records after {}.",
                style::plural(*minutes, "minute", "minutes")
            )
        }
        ClipChange::Folder(folder, place) => folder_said(*folder, place.as_deref()),
        ClipChange::DeleteAfterDays(0) => "Old clips are kept.".to_owned(),
        ClipChange::DeleteAfterDays(days) => format!("Clips go after {days} days."),
        ClipChange::MostMoments(0) => "Every moment is recorded.".to_owned(),
        ClipChange::MostMoments(most) => format!("At most {most} moments a match."),
        ClipChange::KeepAtMostGb(0) => "Clips have no size limit.".to_owned(),
        ClipChange::KeepAtMostGb(gb) => format!("Clips stay under {gb} GB."),
        ClipChange::StartSpeed(speed) => format!("Clips start at {}.", player_speed_label(*speed)),
    }
}

fn trigger_said(key: &str, on: bool) -> String {
    let words = words_in(Language::English);
    let name = TRIGGERS
        .iter()
        .find(|trigger| trigger.key == key)
        .map_or_else(|| key.to_owned(), |trigger| trigger_name(trigger, &words));
    if on {
        format!("{name} are clipped.")
    } else {
        format!("{name} are not clipped.")
    }
}

fn folder_said(folder: ClipFolder, place: Option<&str>) -> String {
    let name = match folder {
        ClipFolder::Hlae => "HLAE",
        ClipFolder::Game => "CS2",
    };
    match place {
        Some(place) => format!("{name} folder: {place}."),
        None => format!("{name} folder is found by itself."),
    }
}

pub(crate) fn clip_switch_name(switch: ClipSwitch) -> &'static str {
    match switch {
        ClipSwitch::RecordByItself => "Record by itself",
        ClipSwitch::FillWide => "Stretch to 16:9",
        ClipSwitch::KillerView => "The killer's view",
        ClipSwitch::PlayNext => "Play the next death",
        ClipSwitch::OpenFull => "Open clips full screen",
    }
}

fn turned(name: &str, on: bool) -> String {
    if on {
        format!("{name} is on.")
    } else {
        format!("{name} is off.")
    }
}
