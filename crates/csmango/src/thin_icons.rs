//! The Kit's icons, drawn with thinner strokes.
//!
//! The icons are Lucide's: drawn on a 24-unit square with strokes 2 units
//! wide. Most of the app shows them 16 pixels tall, where a stroke comes out
//! 1.33 pixels wide. That never lands on whole pixels, so every icon looks a
//! little thick and a little soft. A stroke 1.5 units wide is exactly one
//! pixel at 16 pixels, and lighter beside 15-pixel text at any size.

use std::borrow::Cow;

use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, Result, SharedString};

const ICON_FOLDER: &str = "icons/";
const KIT_STROKE: &str = "stroke-width=\"2\"";
const THIN_STROKE: &str = "stroke-width=\"1.5\"";

/// Every asset the Kit ships, with its icons' strokes thinned as they load.
pub(crate) struct ThinIcons;

impl AssetSource for ThinIcons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let loaded = AllAssets.load(path)?;
        if !path.starts_with(ICON_FOLDER) {
            return Ok(loaded);
        }
        Ok(loaded.map(thin_strokes))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

/// The same SVG with its 2-unit strokes made 1.5. An icon drawn some other
/// way is left as it is.
fn thin_strokes(svg: Cow<'static, [u8]>) -> Cow<'static, [u8]> {
    match std::str::from_utf8(&svg) {
        Ok(text) if text.contains(KIT_STROKE) => {
            Cow::Owned(text.replace(KIT_STROKE, THIN_STROKE).into_bytes())
        }
        _ => svg,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_loads_with_strokes_one_pixel_wide_at_16_pixels() {
        let icon = ThinIcons
            .load("icons/search.svg")
            .expect("the Kit ships a search icon")
            .expect("the search icon has bytes");
        let text = std::str::from_utf8(&icon).expect("an SVG is text");
        assert!(text.contains(THIN_STROKE), "{text}");
        assert!(!text.contains(KIT_STROKE), "{text}");
    }

    #[test]
    fn an_svg_without_two_unit_strokes_is_left_alone() {
        let svg = br#"<svg stroke-width="1"></svg>"#;
        assert_eq!(&*thin_strokes(Cow::Borrowed(svg)), svg);
    }
}
