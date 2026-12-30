pub(crate) use csmango_engine::{FontChoice, ThemeChoice};
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use csmango_engine::{GrenadeKind, Look, Side};
pub(crate) use gpui_kit::assets::IconName as Ic;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Theme, ThemeConfig, ThemeMode, ThemeRegistry, h_flex,
    v_flex,
};
use gpui_kit::{
    Animation, AnimationExt as _, App, Div, ElementId, FontFeatures, FontWeight, Global, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Rems, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Transformation, Window, div, percentage, px,
    rems, rgb,
};

use crate::icons::{BUTTON_ICON_BOX, ICON_BOX, LARGE_ICON_BOX, RAIL_ICON_BOX, icon_path};
use crate::setting_inputs::{Setting, setting};
use crate::space;

const SPINNER_TURN: Duration = Duration::from_millis(800);
/// The spinner's drawing has eight spokes: a step moves each onto the next.
const SPINNER_SPOKES: usize = 8;

const MANGO_CREAM: &str = include_str!("../themes/csmango-warm-cream.json");
const MANGO_NIGHT: &str = include_str!("../themes/csmango-warm-night.json");
const LIGHT_THEME: &str = "Mango Cream";
const DARK_THEME: &str = "Mango Night";

/// Every typeface the font choices name, each in the weights the app sets:
/// 400 to 700 for text, 500 to 700 for headings, 400 for numbers.
const FONT_FILES: [&[u8]; 32] = [
    include_bytes!("../fonts/Figtree-Regular.ttf"),
    include_bytes!("../fonts/Figtree-Medium.ttf"),
    include_bytes!("../fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../fonts/Figtree-Bold.ttf"),
    include_bytes!("../fonts/Outfit-Medium.ttf"),
    include_bytes!("../fonts/Outfit-SemiBold.ttf"),
    include_bytes!("../fonts/Outfit-Bold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Medium.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/Geist-Bold.ttf"),
    include_bytes!("../fonts/GeistMono-Regular.ttf"),
    include_bytes!("../fonts/Barlow-Regular.ttf"),
    include_bytes!("../fonts/Barlow-Medium.ttf"),
    include_bytes!("../fonts/Barlow-SemiBold.ttf"),
    include_bytes!("../fonts/Barlow-Bold.ttf"),
    include_bytes!("../fonts/BarlowSemiCondensed-Medium.ttf"),
    include_bytes!("../fonts/BarlowSemiCondensed-SemiBold.ttf"),
    include_bytes!("../fonts/BarlowSemiCondensed-Bold.ttf"),
    include_bytes!("../fonts/PixelifySans-Medium.ttf"),
    include_bytes!("../fonts/PixelifySans-SemiBold.ttf"),
    include_bytes!("../fonts/PixelifySans-Bold.ttf"),
    include_bytes!("../fonts/DMSans-Regular.ttf"),
    include_bytes!("../fonts/DMSans-Medium.ttf"),
    include_bytes!("../fonts/DMSans-SemiBold.ttf"),
    include_bytes!("../fonts/DMSans-Bold.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-Regular.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-Medium.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-SemiBold.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Regular.ttf"),
];

// "This duel" orange and "your usual" blue from the palette: the two colours
// measured to stay apart from each other and from both backgrounds.
const T_ON_CREAM: u32 = 0x00e0_6d00;
const T_ON_NIGHT: u32 = 0x00e1_7f20;
const CT_ON_CREAM: u32 = 0x0020_6ea6;
const CT_ON_NIGHT: u32 = 0x004b_99d7;
const GOOD_ON_CREAM: u32 = 0x0014_764a;
const GOOD_ON_NIGHT: u32 = 0x0057_bc80;
const WARN_ON_CREAM: u32 = 0x008f_5d04;
const WARN_ON_NIGHT: u32 = 0x00e4_b750;
// A flagged moment is violet: the one hue left that is neither side's,
// nor the bomb's red, nor the green and amber of good and warn.
const FLAG_ON_CREAM: u32 = 0x007b_3fa8;
const FLAG_ON_NIGHT: u32 = 0x00b9_8ee6;

// What a grenade does where it lands, and the bomb, as flat colours that
// read on both themes and over any radar image: grey smoke, orange-red
// fire, pale yellow flash, dark red explosion, and the red the game's own
// radar gives the bomb.
const SMOKE: u32 = 0x009a_a0a6;
const FIRE: u32 = 0x00e2_531f;
const FLASH: u32 = 0x00f7_e27a;
const EXPLOSION: u32 = 0x00c0_392b;
const DECOY: u32 = 0x007a_7a7a;
const BOMB: u32 = 0x00d7_2638;

const OVERLAY_OPACITY: f32 = 0.85;
/// A border's width: the one length under the 4 px step.
const HAIRLINE: Pixels = px(1.);

/// The type scale: every text size in the app, each with its line height,
/// and nothing between them. Sizes are whole pixels at the usual 14 px
/// text, line heights sit on the 4 px grid, and both are rems of the text
/// size so Settings > Appearance > Text size moves them together.
///
/// | role    | size | line | weight   | for                                 |
/// |---------|------|------|----------|-------------------------------------|
/// | caption | 12   | 16   | 400, 500 | units, key hints, rail labels, meta |
/// | small   | 13   | 20   | 400, 500 | notes, secondary lines, table heads |
/// | body    | 14   | 20   | 400, 500 | everything else (the theme's size)  |
/// | heading | 16   | 24   | 600      | a card's or a section's title       |
/// | title   | 24   | 32   | 600      | a page's title, a big number        |
/// | display | 32   | 40   | 600      | one hero number on Home             |
pub(crate) const CAPTION: Rems = at_usual_size(12.);
const CAPTION_LINE: Rems = at_usual_size(16.);
const SMALL: Rems = at_usual_size(13.);
const BODY_LINE: Rems = at_usual_size(20.);
const HEADING: Rems = at_usual_size(16.);
const HEADING_LINE: Rems = at_usual_size(24.);
const TITLE: Rems = at_usual_size(24.);
const TITLE_LINE: Rems = at_usual_size(32.);
const DISPLAY: Rems = at_usual_size(32.);
const DISPLAY_LINE: Rems = at_usual_size(40.);

/// The type scale on any element, so a size never goes without its line.
pub(crate) trait TypeScale: gpui_kit::Styled + Sized {
    fn caption_text(self) -> Self {
        self.text_size(CAPTION).line_height(CAPTION_LINE)
    }
    fn small_text(self) -> Self {
        self.text_size(SMALL).line_height(BODY_LINE)
    }
    fn heading_text(self) -> Self {
        self.text_size(HEADING).line_height(HEADING_LINE)
    }
    fn title_text(self) -> Self {
        self.text_size(TITLE).line_height(TITLE_LINE)
    }
    fn display_text(self) -> Self {
        self.text_size(DISPLAY).line_height(DISPLAY_LINE)
    }
}

impl<E: gpui_kit::Styled> TypeScale for E {}

/// Three corner radii, each for one kind of thing. A shape inside another
/// takes the outer radius less the space between them, so corners nest:
/// a 12 px card with an 8 px bleed holds 4 px rows.
///
/// | radius | for                                                   |
/// |--------|-------------------------------------------------------|
/// | 4      | chips, badges, round cells, rows inside a card, bars  |
/// | 8      | buttons, inputs, menu items, tiles, thumbnails        |
/// | 12     | cards, the map stage, menus, dialogs, toasts          |
///
/// The theme files carry 8 and 12 as `radius` and `radius.lg`, so the Kit's
/// own controls match.
pub(crate) const RADIUS_SM: Pixels = px(4.);
pub(crate) const RADIUS_MD: Pixels = px(8.);
pub(crate) const RADIUS_LG: Pixels = px(12.);

/// How strongly a colour is laid under its own text: a chip, a band, a
/// found setting, a round on the other side. One strength, so a tint reads
/// as one idea everywhere.
pub(crate) const TINT: f32 = 0.12;

/// The body text size the app was drawn at. Text set in rems of it grows
/// and shrinks with Settings > Appearance > Text size.
const USUAL_TEXT: f32 = 14.0;

/// A size drawn for 14 px text, as rems, so it follows the text size.
const fn at_usual_size(pixels: f32) -> Rems {
    rems(pixels / USUAL_TEXT)
}

// The map stage is Mango Night's ground in both themes: a near-neutral
// dark with only a trace of warmth, so it reads as black and not brown.
const STAGE: u32 = 0x0016_1513;
const STAGE_RAISED: u32 = 0x001d_1b19;
const STAGE_TEXT: u32 = 0x00f0_eeeb;
const STAGE_QUIET: u32 = 0x00be_bab5;
const STAGE_LINE: u32 = 0x002a_2724;
const STAGE_OVERLAY_OPACITY: f32 = 0.72;
const T_ON_STAGE: u32 = T_ON_NIGHT;
const CT_ON_STAGE: u32 = CT_ON_NIGHT;

pub(crate) fn install_themes(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    for theme_file in [MANGO_CREAM, MANGO_NIGHT] {
        registry
            .load_themes_from_str(theme_file)
            .expect("the theme files built into the app parse");
    }
    let themes = registry.themes();
    let light = themes.get(LIGHT_THEME).cloned();
    let dark = themes.get(DARK_THEME).cloned();
    let light = light.expect("the light theme file names Mango Cream");
    let dark = dark.expect("the dark theme file names Mango Night");
    cx.set_global(ThemeFiles {
        light: light.clone(),
        dark: dark.clone(),
    });
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::sync_system_appearance(None, cx);
    show_look(Look::default(), cx);
}

/// The two themes as their files have them, which every look is made from.
struct ThemeFiles {
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
}

impl Global for ThemeFiles {}

pub(crate) fn install_fonts(cx: &mut App) {
    let fonts = FONT_FILES.iter().map(|file| Cow::Borrowed(*file)).collect();
    cx.text_system()
        .add_fonts(fonts)
        .expect("the font files built into the app load");
}

pub(crate) fn theme_choice_name(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "Match the system",
        ThemeChoice::Cream => LIGHT_THEME,
        ThemeChoice::Night => DARK_THEME,
    }
}

pub(crate) fn show_theme(choice: ThemeChoice, window: &mut Window, cx: &mut App) {
    match choice {
        ThemeChoice::System => Theme::sync_system_appearance(Some(window), cx),
        ThemeChoice::Cream => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemeChoice::Night => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
}

pub(crate) const FONT_CHOICES: [FontChoice; 5] = [
    FontChoice::Figtree,
    FontChoice::Geist,
    FontChoice::Barlow,
    FontChoice::Pixel,
    FontChoice::DmSans,
];

struct Typefaces {
    text: &'static str,
    heading: &'static str,
    numbers: &'static str,
    /// Whether the text face has tabular figures (`tnum`). When it does,
    /// numbers are set in it with every digit one width; when it does not,
    /// they fall back to the numbers face.
    tabular: bool,
}

fn typefaces(choice: FontChoice) -> Typefaces {
    let (text, heading, numbers, tabular) = match choice {
        FontChoice::Figtree => ("Figtree", "Outfit", "JetBrains Mono", true),
        FontChoice::Geist => ("Geist", "Geist", "Geist Mono", true),
        FontChoice::Barlow => ("Barlow", "Barlow Semi Condensed", "JetBrains Mono", true),
        FontChoice::Pixel => ("Figtree", "Pixelify Sans", "JetBrains Mono", true),
        FontChoice::DmSans => ("DM Sans", "Bricolage Grotesque", "IBM Plex Mono", false),
    };
    Typefaces {
        text,
        heading,
        numbers,
        tabular,
    }
}

pub(crate) fn font_choice_name(choice: FontChoice) -> &'static str {
    match choice {
        FontChoice::Figtree => "Figtree",
        FontChoice::Geist => "Geist",
        FontChoice::Barlow => "Barlow",
        FontChoice::Pixel => "Pixel",
        FontChoice::DmSans => "DM Sans",
    }
}

pub(crate) fn font_choice_heading(choice: FontChoice) -> &'static str {
    typefaces(choice).heading
}

#[derive(Clone, Copy)]
pub(crate) struct ThemeSwatch {
    pub(crate) ground: Hsla,
    pub(crate) side: Hsla,
    pub(crate) card: Hsla,
    pub(crate) line: Hsla,
    pub(crate) button: Hsla,
    pub(crate) mark: Hsla,
}

pub(crate) fn theme_swatch(dark: bool) -> ThemeSwatch {
    let hex = |cream: u32, night: u32| -> Hsla { rgb(if dark { night } else { cream }).into() };
    ThemeSwatch {
        ground: hex(0x00fa_f6f2, 0x0016_1513),
        side: hex(0x00f4_efea, 0x0010_0f0e),
        card: hex(0x00fd_fbf9, 0x001d_1b19),
        line: hex(0x00e1_dbd4, 0x002a_2724),
        button: hex(0x00bf_5300, 0x00f5_ae39),
        mark: hex(T_ON_CREAM, T_ON_NIGHT),
    }
}

struct ChosenFonts(FontChoice);

impl Global for ChosenFonts {}

fn chosen_faces(cx: &App) -> Typefaces {
    typefaces(cx.global::<ChosenFonts>().0)
}

fn heading_font(cx: &App) -> &'static str {
    chosen_faces(cx).heading
}

/// Numbers in the text face with tabular figures, so columns line up and
/// a score never jitters, without the code-editor look of a mono face.
fn numbers_font(element: Div, cx: &App) -> Div {
    let faces = chosen_faces(cx);
    if faces.tabular {
        element
            .font_family(faces.text)
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
    } else {
        element.font_family(faces.numbers)
    }
}

/// The fonts, text size and accent of a look, on both themes. The theme
/// itself (Cream, Night or the system's) is [`show_theme`]'s.
pub(crate) fn show_look(look: Look, cx: &mut App) {
    cx.set_global(ChosenFonts(look.fonts));
    let faces = typefaces(look.fonts);
    let size = look.text_size.pixels();
    let made = |file: &Rc<ThemeConfig>, dark: bool| {
        let mut config = ThemeConfig::clone(file);
        config.font_family = Some(faces.text.into());
        config.mono_font_family = Some(faces.numbers.into());
        config.font_size = Some(size);
        config.colors = crate::accents::recolored(&file.colors, look.accent, dark);
        Rc::new(config)
    };
    let files = cx.global::<ThemeFiles>();
    let (light, dark) = (made(&files.light, false), made(&files.dark, true));
    let mode = Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
        theme.mode
    });
    // Asking for the mode it is already in loads the new file's colours.
    Theme::change(mode, None, cx);
}

fn by_theme(on_cream: u32, on_night: u32, cx: &App) -> Hsla {
    let hex = if cx.theme().is_dark() {
        on_night
    } else {
        on_cream
    };
    rgb(hex).into()
}

pub(crate) fn side_color(side: Side, cx: &App) -> Hsla {
    match side {
        Side::T => by_theme(T_ON_CREAM, T_ON_NIGHT, cx),
        Side::Ct => by_theme(CT_ON_CREAM, CT_ON_NIGHT, cx),
    }
}

pub(crate) fn grenade_color(kind: GrenadeKind) -> Hsla {
    let hex = match kind {
        GrenadeKind::Smoke => SMOKE,
        GrenadeKind::Fire => FIRE,
        GrenadeKind::Flash => FLASH,
        GrenadeKind::He => EXPLOSION,
        GrenadeKind::Decoy => DECOY,
    };
    rgb(hex).into()
}

pub(crate) fn bomb_color() -> Hsla {
    rgb(BOMB).into()
}

pub(crate) fn flag_color(cx: &App) -> Hsla {
    by_theme(FLAG_ON_CREAM, FLAG_ON_NIGHT, cx)
}

/// The accent's strong mark: what is picked, changed or new. In Mango it
/// is the T orange; another accent moves it and leaves T alone.
pub(crate) fn this_color(cx: &App) -> Hsla {
    cx.theme().ring
}

pub(crate) fn usual_color(cx: &App) -> Hsla {
    by_theme(CT_ON_CREAM, CT_ON_NIGHT, cx)
}

pub(crate) fn quiet_color(cx: &App) -> Hsla {
    cx.theme().muted_foreground
}

pub(crate) fn overlay_color(cx: &App) -> Hsla {
    cx.theme().background.opacity(OVERLAY_OPACITY)
}

pub(crate) fn good_color(cx: &App) -> Hsla {
    by_theme(GOOD_ON_CREAM, GOOD_ON_NIGHT, cx)
}

pub(crate) fn warn_color(cx: &App) -> Hsla {
    by_theme(WARN_ON_CREAM, WARN_ON_NIGHT, cx)
}

pub(crate) fn loss_color(cx: &App) -> Hsla {
    cx.theme().danger
}

pub(crate) fn background_color(cx: &App) -> Hsla {
    cx.theme().background
}

pub(crate) fn line_color(cx: &App) -> Hsla {
    cx.theme().border
}

pub(crate) fn dot_outline_color(cx: &App) -> Hsla {
    cx.theme().background
}

pub(crate) fn main_button(id: &'static str, label: impl Into<SharedString>) -> Button {
    ButtonKind::Main.button(id).label(label)
}

pub(crate) fn quiet_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    ButtonKind::Quiet.button(id).label(label)
}

/// The app's mark: a mango drawn on an 8 by 8 grid, one letter for each
/// square. A dot is left clear.
const MANGO: [&str; 8] = [
    "......sG", "....oosG", "..ooyYOo", ".oywYOOo", ".oyYOORo", "oYOORRo.", "oORRro..", ".ooo....",
];

/// How wide one of the mark's squares is meant to be, before it is fitted
/// to whole screen pixels: 8 squares make a 32 px mark.
const MARK_SQUARE: f32 = 4.;

fn mango_color(letter: u8) -> Option<u32> {
    let hex = match letter {
        b'o' => 0x004a_2410, // outline
        b'w' => 0x00ff_f6d6, // shine
        b'y' => 0x00ff_d23f, // lit skin
        b'Y' => 0x00ff_b627,
        b'O' => 0x00f5_851f,
        b'R' => 0x00e2_531f,
        b'r' => 0x00c2_3a1e, // skin turned from the light
        b'g' => 0x007b_c043, // leaf
        b'G' => 0x002f_7d32,
        b's' => 0x006b_3b17, // stem
        _ => return None,
    };
    Some(hex)
}

fn runs(row: &str) -> Vec<(u8, u16)> {
    let mut runs: Vec<(u8, u16)> = Vec::new();
    for letter in row.bytes() {
        match runs.last_mut() {
            Some((last, count)) if *last == letter => *count += 1,
            Some(_) | None => runs.push((letter, 1)),
        }
    }
    runs
}

pub(crate) fn app_mark(scale: f32) -> Div {
    let scale = scale.max(1.);
    let square = (MARK_SQUARE * scale).round().max(1.) / scale;
    let rows = MANGO.iter().map(|row| {
        let boxes = runs(row).into_iter().map(|(letter, count)| {
            let run = div().h(px(square)).w(px(square * f32::from(count)));
            match mango_color(letter) {
                Some(hex) => run.bg(rgb(hex)),
                None => run,
            }
        });
        div().flex().flex_none().children(boxes)
    });
    div().flex().flex_col().flex_none().children(rows)
}

pub(crate) fn column() -> Div {
    v_flex()
}

pub(crate) fn row() -> Div {
    h_flex()
}

/// The frame of a page that reads top to bottom: its blocks in one column
/// `width` wide, centred, with the same margins on every screen.
pub(crate) fn page_frame(blocks: Div, width: Pixels) -> Div {
    column()
        .size_full()
        .items_center()
        .px(space::PAGE_SIDE)
        .pt(space::PAGE_TOP)
        .pb(space::PAGE_BOTTOM)
        .child(blocks.w_full().max_w(width).gap(space::SECTION_GAP))
}

pub(crate) fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .heading_text()
        .font_family(heading_font(cx))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .small_text()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn fact_name(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn fact_value(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let under_pointer = cx.theme().sidebar_accent;
    h_flex()
        .id(id)
        .w_full()
        .flex_none()
        .px(space::ROW_BLEED)
        .py(space::S8)
        .gap(space::S12)
        .items_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(move |row| row.bg(under_pointer))
}

pub(crate) fn said_note(said: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px(space::S12)
        .py(space::S8)
        .rounded(RADIUS_MD)
        .bg(cx.theme().sidebar_accent)
        .child(note(said, cx))
}

pub(crate) fn setting_row(
    name: &'static str,
    does: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    setting(Setting::new(name, does), control, cx)
}

/// A setting whose short line says what it does, with the rest of the
/// explanation in a tooltip on the info mark beside its name.
pub(crate) fn setting_row_tip(
    name: &'static str,
    does: impl Into<SharedString>,
    tip: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    setting(Setting::new(name, does).tip(tip), control, cx)
}

/// A group label with an info mark that holds its explanation.
pub(crate) fn group_label_tip(text: &'static str, tip: impl Into<SharedString>, cx: &App) -> Div {
    row()
        .gap(space::S4)
        .items_center()
        .child(group_label(text, cx))
        .child(info_mark(text, tip, cx))
}

/// A small info mark that shows `tip` on hover.
pub(crate) fn info_mark(
    id: impl Into<ElementId>,
    tip: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let tip: SharedString = tip.into();
    div()
        .id(id)
        .flex_none()
        .child(icon(Ic::Info, quiet_color(cx)))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

pub(crate) fn group_row(cx: &App) -> Div {
    row()
        .w_full()
        .min_h(space::SETTING_ROW)
        .px(space::INSET)
        .py(space::S12)
        .gap(space::S16)
        .items_center()
        .border_t_1()
        .border_color(cx.theme().border)
}

pub(crate) fn settings_group(cx: &App) -> Div {
    surface(cx)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(div().mt(-HAIRLINE))
}

pub(crate) fn pill(text: impl Into<SharedString>, color: Hsla) -> Div {
    h_flex()
        .flex_none()
        .h(px(20.))
        .px(space::S8)
        .gap(space::S4)
        .items_center()
        .rounded(RADIUS_SM)
        .bg(color.opacity(TINT))
        .caption_text()
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(text.into())
}

pub(crate) fn fact(name: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .gap(space::S16)
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(name.into()),
        )
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(value.into()),
        )
}

pub(crate) fn status(text: impl Into<SharedString>, color: Hsla) -> Div {
    h_flex()
        .gap(space::S8)
        .items_center()
        .child(div().size(px(8.)).rounded_full().bg(color))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(text.into()),
        )
}

pub(crate) fn surface(cx: &App) -> Div {
    div()
        .bg(cx.theme().group_box)
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(cx.theme().border)
}

/// The one row of a list that is open, lifted off the list: the card's
/// fill and a soft shadow, no border, so its text stays where the row's was.
pub(crate) fn raised(cx: &App) -> Div {
    div().bg(cx.theme().popover).rounded(RADIUS_MD).shadow_sm()
}

/// Something that floats over the page: a menu, the palette, a toast.
pub(crate) fn floating(cx: &App) -> Div {
    div()
        .bg(cx.theme().popover)
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(cx.theme().border)
        .shadow_lg()
}

pub(crate) fn stage() -> Div {
    div()
        .bg(stage_color())
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(stage_line_color())
        .text_color(stage_text_color())
}

pub(crate) fn stage_color() -> Hsla {
    rgb(STAGE).into()
}

pub(crate) fn stage_raised_color() -> Hsla {
    rgb(STAGE_RAISED).into()
}

pub(crate) fn stage_text_color() -> Hsla {
    rgb(STAGE_TEXT).into()
}

pub(crate) fn stage_quiet_color() -> Hsla {
    rgb(STAGE_QUIET).into()
}

pub(crate) fn stage_line_color() -> Hsla {
    rgb(STAGE_LINE).into()
}

pub(crate) fn stage_overlay_color() -> Hsla {
    stage_color().opacity(STAGE_OVERLAY_OPACITY)
}

pub(crate) fn stage_side_color(side: Side) -> Hsla {
    match side {
        Side::T => rgb(T_ON_STAGE).into(),
        Side::Ct => rgb(CT_ON_STAGE).into(),
    }
}

/// A small label over a group. Sentence case, not capitals: GPUI cannot
/// space letters out, and capitals without tracking read cramped.
pub(crate) fn group_label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .small_text()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn score(won: u16, lost: u16, cx: &App) -> Div {
    let (first, second) = if won >= lost {
        (cx.theme().foreground, cx.theme().muted_foreground)
    } else {
        (cx.theme().muted_foreground, cx.theme().foreground)
    };
    numbers_font(h_flex(), cx)
        .flex_none()
        .gap(space::S4)
        .child(div().text_color(first).child(won.to_string()))
        .child(div().text_color(cx.theme().muted_foreground).child(":"))
        .child(div().text_color(second).child(lost.to_string()))
}

/// A measure as the fact a card is about: the number at heading size, its
/// unit beside it in caption.
pub(crate) fn measure(value: &str, cx: &App) -> Div {
    let (number, unit) = value.split_once(' ').unwrap_or((value, ""));
    h_flex()
        .gap(space::S4)
        .items_baseline()
        .child(
            digits(number.to_owned(), cx)
                .font_weight(FontWeight::SEMIBOLD)
                .heading_text(),
        )
        .child(
            div()
                .caption_text()
                .text_color(cx.theme().muted_foreground)
                .child(unit.to_owned()),
        )
}

pub(crate) fn digits(text: impl Into<SharedString>, cx: &App) -> Div {
    numbers_font(div(), cx)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn tint_color(cx: &App) -> Hsla {
    cx.theme().sidebar_accent
}

pub(crate) fn text_color(cx: &App) -> Hsla {
    cx.theme().foreground
}

pub(crate) fn title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(heading_font(cx))
        .font_weight(FontWeight::SEMIBOLD)
        .title_text()
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn subtitle(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(heading_font(cx))
        .font_weight(FontWeight::SEMIBOLD)
        .heading_text()
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn mono(text: impl Into<SharedString>, cx: &App) -> Div {
    numbers_font(div(), cx)
        .small_text()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn icon(name: Ic, color: Hsla) -> Icon {
    boxed_icon(name, ICON_BOX).text_color(color)
}

pub(crate) fn large_icon(name: Ic, color: Hsla) -> Icon {
    boxed_icon(name, LARGE_ICON_BOX).text_color(color)
}

pub(crate) fn rail_icon(name: Ic, color: Hsla) -> Icon {
    boxed_icon(name, RAIL_ICON_BOX).text_color(color)
}

/// Takes its colour from the row it is in.
pub(crate) fn row_icon(name: Ic) -> Icon {
    boxed_icon(name, ICON_BOX)
}

fn boxed_icon(name: Ic, box_px: u16) -> Icon {
    Icon::new(name)
        .path(icon_path(name, box_px))
        .size(px(f32::from(box_px)))
}

/// A job is running. The Kit's own spinner turns smoothly, which asks for
/// a new frame of the whole window at every refresh of the display: 240 a
/// second on a fast one, behind a game too. This one moves one spoke at a
/// time, ten times a second.
pub(crate) fn spinner() -> impl IntoElement {
    let turn = Animation::new(SPINNER_TURN)
        .repeat()
        .with_steps(SPINNER_SPOKES);
    boxed_icon(Ic::Loader, ICON_BOX).with_animation("spinner", turn, |icon, turned| {
        icon.transform(Transformation::rotate(percentage(turned.clamp(0.0, 1.0))))
    })
}

/// The Kit sizes a button's icon itself, so the drawing is made for the box
/// it will get.
pub(crate) fn button_icon(name: Ic) -> Icon {
    Icon::new(name).path(icon_path(name, BUTTON_ICON_BOX))
}

/// How a button reads: the one thing to do, a quiet choice, or barely there.
#[derive(Clone, Copy)]
pub(crate) enum ButtonKind {
    Main,
    Quiet,
    Ghost,
}

impl ButtonKind {
    pub(crate) fn choice(chosen: bool) -> Self {
        if chosen { Self::Quiet } else { Self::Ghost }
    }

    fn button(self, id: impl Into<ElementId>) -> Button {
        let button = control(Button::new(id));
        match self {
            Self::Main => button.primary(),
            Self::Quiet => button.secondary(),
            Self::Ghost => button.ghost(),
        }
    }
}

/// A small button with an icon before its label. The Kit draws a Small
/// button's own icon 0.875 rem square, 12 px in 14 px type, and most Phosphor
/// drawings are wider than that, so they would be scaled and soft. Here the
/// icon is a child in a box it fits, at the same size it has everywhere.
pub(crate) fn small_button_with_icon(
    kind: ButtonKind,
    id: impl Into<ElementId>,
    name: Ic,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    small(kind.button(id))
        .accessibility_label(label.clone())
        .child(row_icon(name))
        .child(div().min_w_0().text_ellipsis().child(label))
}

pub(crate) fn icon_button(id: &'static str, name: Ic, tip: impl Into<SharedString>) -> Button {
    icon_control(Button::new(id))
        .ghost()
        .icon(button_icon(name))
        .tooltip(tip)
}

/// Square like the Kit's small icon button, with the icon as a child for the
/// reason `small_button_with_icon` gives.
pub(crate) fn small_icon_button(
    id: impl Into<ElementId>,
    name: Ic,
    tip: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .size(space::SMALL_CONTROL)
        .px(px(0.))
        .child(row_icon(name))
        .tooltip(tip)
}

pub(crate) fn ghost_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    ButtonKind::Ghost.button(id).label(label)
}

/// The Kit sizes its controls in rems, which at 14 px text are 21 and 28 px
/// tall: off the grid, and a pixel off from one another where they round.
/// These put a control on the app's two heights, 24 and 32.
pub(crate) fn small(button: Button) -> Button {
    button.small().h(space::SMALL_CONTROL).px(space::S8)
}

pub(crate) fn control(button: Button) -> Button {
    button.h(space::CONTROL).px(space::S12)
}

/// A usual control with an icon and no label: square.
pub(crate) fn icon_control(button: Button) -> Button {
    button.size(space::CONTROL).px(px(0.))
}

pub(crate) fn plural(count: impl Into<usize>, one: &str, many: &str) -> String {
    let count = count.into();
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

pub(crate) fn count(count: usize, cx: &App) -> Div {
    numbers_font(div(), cx)
        .caption_text()
        .text_color(cx.theme().muted_foreground)
        .child(count.to_string())
}

pub(crate) fn plain_body(cx: &App) -> Div {
    v_flex()
        .w_full()
        .gap(space::S8)
        .text_color(cx.theme().foreground)
}

#[cfg(test)]
mod tests {
    use super::{MANGO, mango_color, runs};

    #[test]
    fn the_mark_is_eight_squares_each_way_in_known_colours() {
        for row in MANGO {
            assert_eq!(row.len(), 8, "{row}");
            for letter in row.bytes().filter(|letter| *letter != b'.') {
                assert!(mango_color(letter).is_some(), "{}", char::from(letter));
            }
        }
    }

    #[test]
    fn a_row_becomes_runs_of_one_letter() {
        assert_eq!(
            runs("..oo.y"),
            vec![(b'.', 2), (b'o', 2), (b'.', 1), (b'y', 1)]
        );
    }
}
