use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Cream,
    Night,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontChoice {
    #[default]
    Figtree,
    Geist,
    Barlow,
    Pixel,
    DmSans,
}

/// The colour of buttons, switches, sliders and the focus ring. The T and
/// CT colours stay what they are, since they mean a side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    Mango,
    Teal,
    Berry,
    Graphite,
}

pub const ACCENTS: [Accent; 4] = [Accent::Mango, Accent::Teal, Accent::Berry, Accent::Graphite];

/// The size of body text. Captions and headings grow with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSize {
    Small,
    #[default]
    Usual,
    Large,
    Larger,
}

pub const TEXT_SIZES: [TextSize; 4] = [
    TextSize::Small,
    TextSize::Usual,
    TextSize::Large,
    TextSize::Larger,
];

impl TextSize {
    /// The body text size in pixels. 14 is what the themes were drawn at.
    pub fn pixels(self) -> f32 {
        match self {
            TextSize::Small => 13.0,
            TextSize::Usual => 14.0,
            TextSize::Large => 15.0,
            TextSize::Larger => 16.0,
        }
    }
}

/// The screen the window shows when CsMango opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenOn {
    #[default]
    Home,
    Matches,
    Focus,
}

pub const OPEN_ON: [OpenOn; 3] = [OpenOn::Home, OpenOn::Matches, OpenOn::Focus];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default)]
    pub theme: ThemeChoice,
    #[serde(default)]
    pub fonts: FontChoice,
    #[serde(default)]
    pub accent: Accent,
    #[serde(default)]
    pub text_size: TextSize,
    #[serde(default)]
    pub open_on: OpenOn,
}

/// A change to the look, past the theme and the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookChange {
    Accent(Accent),
    TextSize(TextSize),
    OpenOn(OpenOn),
}

impl Look {
    pub fn change(&mut self, change: LookChange) {
        match change {
            LookChange::Accent(accent) => self.accent = accent,
            LookChange::TextSize(size) => self.text_size = size,
            LookChange::OpenOn(screen) => self.open_on = screen,
        }
    }
}
