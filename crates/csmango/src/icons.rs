//! The app's icons: Phosphor's, in place of the Kit's Lucide.
//!
//! The Kit asks for its icons by Lucide name (`icons/search.svg`). Each name
//! the Kit or the app uses is answered here with the Phosphor icon that means
//! the same thing, drawn in Phosphor's Regular weight: its strokes sit on
//! whole pixels at 16 px, where Lucide's 2-unit strokes come out 1.33 px wide
//! and soft. The files and their licence are in `crates/csmango/icons/`.
//!
//! A Lucide name with no Phosphor icon below still loads from the Kit, its
//! strokes thinned to 1.5 units, which is exactly one pixel at 16 px.

use std::borrow::Cow;

use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, Result, SharedString};

const ICON_FOLDER: &str = "icons/";
const SVG: &str = ".svg";
const KIT_STROKE: &str = "stroke-width=\"2\"";
const THIN_STROKE: &str = "stroke-width=\"1.5\"";

/// Lucide's name for an icon, and the Phosphor icon drawn in its place.
const PHOSPHOR: &[(&str, &[u8])] = &[
    ("a-large-small", include_bytes!("../icons/text-aa.svg")),
    ("arrow-down", include_bytes!("../icons/arrow-down.svg")),
    ("arrow-left", include_bytes!("../icons/arrow-left.svg")),
    ("arrow-right", include_bytes!("../icons/arrow-right.svg")),
    ("arrow-up", include_bytes!("../icons/arrow-up.svg")),
    ("asterisk", include_bytes!("../icons/asterisk.svg")),
    ("ban", include_bytes!("../icons/prohibit.svg")),
    ("battery", include_bytes!("../icons/battery-empty.svg")),
    (
        "battery-charging",
        include_bytes!("../icons/battery-charging.svg"),
    ),
    ("battery-full", include_bytes!("../icons/battery-full.svg")),
    ("battery-low", include_bytes!("../icons/battery-low.svg")),
    (
        "battery-medium",
        include_bytes!("../icons/battery-medium.svg"),
    ),
    (
        "battery-warning",
        include_bytes!("../icons/battery-warning.svg"),
    ),
    ("bell", include_bytes!("../icons/bell.svg")),
    ("book-open", include_bytes!("../icons/book-open.svg")),
    ("bookmark", include_bytes!("../icons/bookmark-simple.svg")),
    ("bot", include_bytes!("../icons/robot.svg")),
    ("building-2", include_bytes!("../icons/buildings.svg")),
    ("calendar", include_bytes!("../icons/calendar-blank.svg")),
    ("case-sensitive", include_bytes!("../icons/text-aa.svg")),
    ("chart-pie", include_bytes!("../icons/chart-pie.svg")),
    ("check", include_bytes!("../icons/check.svg")),
    ("chevron-down", include_bytes!("../icons/caret-down.svg")),
    ("chevron-left", include_bytes!("../icons/caret-left.svg")),
    ("chevron-right", include_bytes!("../icons/caret-right.svg")),
    ("chevron-up", include_bytes!("../icons/caret-up.svg")),
    (
        "chevrons-up-down",
        include_bytes!("../icons/caret-up-down.svg"),
    ),
    (
        "circle-alert",
        include_bytes!("../icons/warning-circle.svg"),
    ),
    ("circle-check", include_bytes!("../icons/check-circle.svg")),
    ("circle-user", include_bytes!("../icons/user-circle.svg")),
    ("circle-x", include_bytes!("../icons/x-circle.svg")),
    ("close", include_bytes!("../icons/x.svg")),
    ("copy", include_bytes!("../icons/copy.svg")),
    ("cpu", include_bytes!("../icons/cpu.svg")),
    ("crosshair", include_bytes!("../icons/crosshair.svg")),
    ("dash", include_bytes!("../icons/minus.svg")),
    ("delete", include_bytes!("../icons/backspace.svg")),
    ("ellipsis", include_bytes!("../icons/dots-three.svg")),
    (
        "ellipsis-vertical",
        include_bytes!("../icons/dots-three-vertical.svg"),
    ),
    (
        "external-link",
        include_bytes!("../icons/arrow-square-out.svg"),
    ),
    ("eye", include_bytes!("../icons/eye.svg")),
    ("eye-off", include_bytes!("../icons/eye-slash.svg")),
    ("file", include_bytes!("../icons/file.svg")),
    ("file-text", include_bytes!("../icons/file-text.svg")),
    ("film", include_bytes!("../icons/film-strip.svg")),
    ("focus", include_bytes!("../icons/crosshair-simple.svg")),
    ("folder", include_bytes!("../icons/folder.svg")),
    ("folder-closed", include_bytes!("../icons/folder.svg")),
    ("folder-open", include_bytes!("../icons/folder-open.svg")),
    ("frame", include_bytes!("../icons/frame-corners.svg")),
    ("gallery-vertical-end", include_bytes!("../icons/cards.svg")),
    ("github", include_bytes!("../icons/github-logo.svg")),
    ("globe", include_bytes!("../icons/globe.svg")),
    ("goal", include_bytes!("../icons/target.svg")),
    ("hard-drive", include_bytes!("../icons/hard-drive.svg")),
    ("heart", include_bytes!("../icons/heart.svg")),
    ("heart-off", include_bytes!("../icons/heart-break.svg")),
    ("inbox", include_bytes!("../icons/tray.svg")),
    ("info", include_bytes!("../icons/info.svg")),
    ("inspector", include_bytes!("../icons/cursor-click.svg")),
    ("keyboard", include_bytes!("../icons/keyboard.svg")),
    (
        "layout-dashboard",
        include_bytes!("../icons/squares-four.svg"),
    ),
    ("library", include_bytes!("../icons/books.svg")),
    ("list", include_bytes!("../icons/list-bullets.svg")),
    ("loader", include_bytes!("../icons/spinner.svg")),
    ("loader-circle", include_bytes!("../icons/circle-notch.svg")),
    ("map", include_bytes!("../icons/map-trifold.svg")),
    ("maximize", include_bytes!("../icons/corners-out.svg")),
    ("memory-stick", include_bytes!("../icons/memory.svg")),
    ("menu", include_bytes!("../icons/list.svg")),
    ("mic", include_bytes!("../icons/microphone.svg")),
    ("minimize", include_bytes!("../icons/corners-in.svg")),
    ("minus", include_bytes!("../icons/minus.svg")),
    ("moon", include_bytes!("../icons/moon.svg")),
    ("network", include_bytes!("../icons/tree-structure.svg")),
    ("notebook-pen", include_bytes!("../icons/note-pencil.svg")),
    ("palette", include_bytes!("../icons/palette.svg")),
    (
        "panel-bottom",
        include_bytes!("../icons/square-split-vertical.svg"),
    ),
    (
        "panel-bottom-open",
        include_bytes!("../icons/square-split-vertical.svg"),
    ),
    ("panel-left", include_bytes!("../icons/sidebar-simple.svg")),
    (
        "panel-left-close",
        include_bytes!("../icons/sidebar-simple.svg"),
    ),
    (
        "panel-left-open",
        include_bytes!("../icons/sidebar-simple.svg"),
    ),
    ("panel-right", include_bytes!("../icons/sidebar-simple.svg")),
    (
        "panel-right-close",
        include_bytes!("../icons/sidebar-simple.svg"),
    ),
    (
        "panel-right-open",
        include_bytes!("../icons/sidebar-simple.svg"),
    ),
    ("pause", include_bytes!("../icons/pause.svg")),
    ("play", include_bytes!("../icons/play.svg")),
    ("plus", include_bytes!("../icons/plus.svg")),
    ("redo", include_bytes!("../icons/arrow-clockwise.svg")),
    ("redo-2", include_bytes!("../icons/arrow-u-up-right.svg")),
    (
        "refresh-cw",
        include_bytes!("../icons/arrows-clockwise.svg"),
    ),
    ("replace", include_bytes!("../icons/swap.svg")),
    (
        "resize-corner",
        include_bytes!("../icons/arrows-out-simple.svg"),
    ),
    ("rewind", include_bytes!("../icons/rewind.svg")),
    (
        "rotate-ccw",
        include_bytes!("../icons/arrow-counter-clockwise.svg"),
    ),
    ("rotate-cw", include_bytes!("../icons/arrow-clockwise.svg")),
    ("search", include_bytes!("../icons/magnifying-glass.svg")),
    ("settings", include_bytes!("../icons/gear.svg")),
    (
        "settings-2",
        include_bytes!("../icons/sliders-horizontal.svg"),
    ),
    ("skip-back", include_bytes!("../icons/skip-back.svg")),
    ("skip-forward", include_bytes!("../icons/skip-forward.svg")),
    (
        "sort-ascending",
        include_bytes!("../icons/sort-ascending.svg"),
    ),
    (
        "sort-descending",
        include_bytes!("../icons/sort-descending.svg"),
    ),
    ("square", include_bytes!("../icons/square.svg")),
    (
        "square-terminal",
        include_bytes!("../icons/terminal-window.svg"),
    ),
    ("star", include_bytes!("../icons/star.svg")),
    ("star-fill", include_bytes!("../icons/star-fill.svg")),
    ("star-off", include_bytes!("../icons/star.svg")),
    ("step-back", include_bytes!("../icons/skip-back.svg")),
    ("step-forward", include_bytes!("../icons/skip-forward.svg")),
    ("sun", include_bytes!("../icons/sun.svg")),
    ("table", include_bytes!("../icons/table.svg")),
    ("thumbs-down", include_bytes!("../icons/thumbs-down.svg")),
    ("thumbs-up", include_bytes!("../icons/thumbs-up.svg")),
    ("trash", include_bytes!("../icons/trash.svg")),
    ("triangle-alert", include_bytes!("../icons/warning.svg")),
    (
        "undo",
        include_bytes!("../icons/arrow-counter-clockwise.svg"),
    ),
    ("undo-2", include_bytes!("../icons/arrow-u-up-left.svg")),
    ("upload", include_bytes!("../icons/upload-simple.svg")),
    ("user", include_bytes!("../icons/user.svg")),
    ("users", include_bytes!("../icons/users.svg")),
    ("video", include_bytes!("../icons/video-camera.svg")),
    ("whole-word", include_bytes!("../icons/text-t.svg")),
    ("window-close", include_bytes!("../icons/x.svg")),
    ("window-maximize", include_bytes!("../icons/square.svg")),
    ("window-minimize", include_bytes!("../icons/minus.svg")),
    ("window-restore", include_bytes!("../icons/copy.svg")),
    ("x", include_bytes!("../icons/x.svg")),
];

/// Every asset the Kit ships, with its icons drawn from Phosphor.
pub(crate) struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(svg) = phosphor(path) {
            return Ok(Some(Cow::Borrowed(svg)));
        }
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

fn phosphor(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix(ICON_FOLDER)?.strip_suffix(SVG)?;
    PHOSPHOR
        .iter()
        .find(|(lucide, _)| *lucide == name)
        .map(|(_, svg)| *svg)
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
    use gpui_kit::assets::Assets;

    use super::*;
    use crate::style::Ic;

    fn loaded(path: &str) -> String {
        let svg = Icons
            .load(path)
            .expect("the icon loads")
            .expect("the icon has bytes");
        String::from_utf8(svg.into_owned()).expect("an SVG is text")
    }

    #[test]
    fn a_kit_icon_is_drawn_from_phosphor() {
        // Phosphor draws on a 256-unit square; Lucide on a 24-unit one.
        assert!(loaded("icons/search.svg").contains("viewBox=\"0 0 256 256\""));
    }

    #[test]
    fn every_icon_the_kit_draws_its_widgets_with_has_a_phosphor_icon() {
        let kit = Assets.list(ICON_FOLDER).expect("the Kit lists its icons");
        let missing: Vec<_> = kit.iter().filter(|path| phosphor(path).is_none()).collect();
        assert!(missing.is_empty(), "no Phosphor icon for {missing:?}");
    }

    /// Every icon the app names itself.
    const APP_ICONS: [Ic; 33] = [
        Ic::Bookmark,
        Ic::ChevronRight,
        Ic::Crosshair,
        Ic::ExternalLink,
        Ic::Film,
        Ic::Focus,
        Ic::Goal,
        Ic::Inbox,
        Ic::Keyboard,
        Ic::Library,
        Ic::List,
        Ic::Maximize,
        Ic::Minimize,
        Ic::NotebookPen,
        Ic::Pause,
        Ic::Play,
        Ic::Rewind,
        Ic::RotateCcw,
        Ic::Search,
        Ic::Settings,
        Ic::SkipBack,
        Ic::SkipForward,
        Ic::StepBack,
        Ic::StepForward,
        Ic::Table,
        Ic::ThumbsDown,
        Ic::ThumbsUp,
        Ic::Trash,
        Ic::TriangleAlert,
        Ic::Upload,
        Ic::Users,
        Ic::Video,
        Ic::X,
    ];

    #[test]
    fn every_icon_the_app_names_has_a_phosphor_icon() {
        let missing: Vec<_> = APP_ICONS
            .into_iter()
            .map(Ic::path)
            .filter(|path| phosphor(path).is_none())
            .collect();
        assert!(missing.is_empty(), "no Phosphor icon for {missing:?}");
    }

    #[test]
    fn an_icon_without_a_phosphor_icon_loads_from_the_kit_with_thin_strokes() {
        let text = loaded("icons/a-arrow-down.svg");
        assert!(text.contains(THIN_STROKE), "{text}");
        assert!(!text.contains(KIT_STROKE), "{text}");
    }

    #[test]
    fn an_svg_without_two_unit_strokes_is_left_alone() {
        let svg = br#"<svg stroke-width="1"></svg>"#;
        assert_eq!(&*thin_strokes(Cow::Borrowed(svg)), svg);
    }
}
