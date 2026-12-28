//! The accent colours: what Mango's oranges in the two theme files become
//! for each other accent. Only the theme's own colours move (buttons,
//! switches, sliders, the focus ring, selection); the T side keeps its
//! orange, since it means a side and not a choice.

use csmango_engine::Accent;
use gpui_kit::component::ThemeConfigColors;

/// One accent's colours, in the order of [`MANGO_CREAM`] and
/// [`MANGO_NIGHT`]: the strong mark, the button, its hover, its press, the
/// pale tint behind a picked row, and the text on a button.
type Ramp = [&'static str; 6];

const MANGO_CREAM: Ramp = [
    "#e06d00", "#bf5300", "#d05d0d", "#a84a0a", "#fbe7d6", "#ffffff",
];
const MANGO_NIGHT: Ramp = [
    "#e17f20", "#f5ae39", "#ffbd59", "#e49e22", "#3a2c18", "#25170c",
];

// Each ramp keeps Mango's lightness steps, so text on a button and a
// picked row read as well as they do in Mango.
const TEAL_CREAM: Ramp = [
    "#0f8a83", "#0b7069", "#0d7d75", "#095e58", "#d9efed", "#ffffff",
];
const TEAL_NIGHT: Ramp = [
    "#2fb3a8", "#5fd0c4", "#7adbd0", "#4cbfb3", "#17302d", "#0b1f1d",
];
const BERRY_CREAM: Ramp = [
    "#b8356e", "#a02a5e", "#b03268", "#8b2252", "#f7dfe9", "#ffffff",
];
const BERRY_NIGHT: Ramp = [
    "#e0679b", "#f08ab6", "#f6a3c6", "#e276a5", "#3a1a28", "#2a0d19",
];
const GRAPHITE_CREAM: Ramp = [
    "#5b5752", "#45413c", "#524e48", "#393530", "#ebe7e2", "#ffffff",
];
const GRAPHITE_NIGHT: Ramp = [
    "#a9a49d", "#d6d1ca", "#e3dfd9", "#c4bfb7", "#2e2b28", "#1f1c19",
];

pub(crate) fn accent_name(accent: Accent) -> &'static str {
    match accent {
        Accent::Mango => "Mango",
        Accent::Teal => "Teal",
        Accent::Berry => "Berry",
        Accent::Graphite => "Graphite",
    }
}

/// The strong mark of an accent, for its swatch.
pub(crate) fn accent_mark(accent: Accent, dark: bool) -> &'static str {
    ramp(accent, dark)[0]
}

fn ramp(accent: Accent, dark: bool) -> Ramp {
    match (accent, dark) {
        (Accent::Mango, false) => MANGO_CREAM,
        (Accent::Mango, true) => MANGO_NIGHT,
        (Accent::Teal, false) => TEAL_CREAM,
        (Accent::Teal, true) => TEAL_NIGHT,
        (Accent::Berry, false) => BERRY_CREAM,
        (Accent::Berry, true) => BERRY_NIGHT,
        (Accent::Graphite, false) => GRAPHITE_CREAM,
        (Accent::Graphite, true) => GRAPHITE_NIGHT,
    }
}

/// The theme file's colours with Mango's swapped for the accent's. A
/// colour with an alpha after it (`#e06d0044`) keeps its alpha.
pub(crate) fn recolored(
    colors: &ThemeConfigColors,
    accent: Accent,
    dark: bool,
) -> ThemeConfigColors {
    let (from, to) = (ramp(Accent::Mango, dark), ramp(accent, dark));
    let mut value = serde_json::to_value(colors).expect("theme colours are plain strings");
    if let Some(entries) = value.as_object_mut() {
        for entry in entries.values_mut() {
            let Some(hex) = entry.as_str() else { continue };
            let swapped = from.iter().zip(to).find_map(|(mango, other)| {
                hex.to_ascii_lowercase()
                    .strip_prefix(mango)
                    .map(|alpha| format!("{other}{alpha}"))
            });
            if let Some(swapped) = swapped {
                *entry = serde_json::Value::String(swapped);
            }
        }
    }
    serde_json::from_value(value).expect("the swapped colours are still colours")
}
