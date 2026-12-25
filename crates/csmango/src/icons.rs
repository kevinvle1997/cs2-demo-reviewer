//! The app's icons: Phosphor's, drawn on whole pixels.
//!
//! The Kit asks for icons by Lucide name, so each name maps to the Phosphor
//! icon that means the same thing. Phosphor draws on a 256-unit square, 16
//! units to a pixel at 16 px. Drawn at any other size its lines fall between
//! pixels and look fuzzy, and the Kit sizes icons by the theme's 14 px type:
//! 12, 14 or 18 px. So an icon is never scaled: its square is cropped to the
//! size of the box it is drawn in, 16 units to a pixel, and moved by the part
//! of a pixel that puts most of its edges on whole pixels.

use std::borrow::Cow;

use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, Result, SharedString};

use crate::style::Ic;

const ICON_FOLDER: &str = "icons/";
const SVG: &str = ".svg";
const KIT_STROKE: &str = "stroke-width=\"2\"";
const THIN_STROKE: &str = "stroke-width=\"1.5\"";
const PHOSPHOR_VIEW: &str = "viewBox=\"0 0 256 256\"";
const UNITS_PER_PIXEL: i32 = 16;
const PHOSPHOR_SIDE: i32 = 256;

/// The box, in layout pixels, of an icon the app places itself.
pub(crate) const ICON_BOX: u16 = 16;
/// Beside small type, and in the rail where the label sits under the icon.
pub(crate) const SMALL_ICON_BOX: u16 = 13;
pub(crate) const RAIL_ICON_BOX: u16 = 20;
/// Twice the drawing's own size, where every Phosphor edge is on a pixel.
pub(crate) const LARGE_ICON_BOX: u16 = 32;
/// The Kit's Medium button draws its icon 1 rem square: 14 px in the
/// theme's 14 px type.
pub(crate) const BUTTON_ICON_BOX: u16 = 14;
/// An icon the Kit asks for by its bare name is one of its own: a caret, a
/// check, a close mark. Nearly all of them are drawn Small, 0.875 rem, laid
/// out to 12 px. The app's own small buttons put their icon in as a child
/// instead (`style::small_button_with_icon`).
const KIT_ICON_BOX: u16 = 12;

pub(crate) struct PhosphorIcon {
    lucide: &'static str,
    svg: &'static [u8],
    /// Units to move the drawing right and down so most of its edges land on
    /// whole pixels; `icons/measure.py` measures both.
    shift: [u16; 2],
    /// Where the drawing's ink is, in units: left, top, right, bottom.
    ink: [u16; 4],
}

impl PhosphorIcon {
    const fn new(lucide: &'static str, svg: &'static [u8], shift: [u16; 2], ink: [u16; 4]) -> Self {
        Self {
            lucide,
            svg,
            shift,
            ink,
        }
    }
}

const PHOSPHOR: &[PhosphorIcon] = &[
    PhosphorIcon::new(
        "a-large-small",
        include_bytes!("../icons/text-aa.svg"),
        [0, 12],
        [8, 48, 240, 201],
    ),
    PhosphorIcon::new(
        "activity",
        include_bytes!("../icons/pulse.svg"),
        [8, 8],
        [16, 32, 240, 216],
    ),
    PhosphorIcon::new(
        "arrow-down",
        include_bytes!("../icons/arrow-down.svg"),
        [8, 4],
        [48, 32, 208, 224],
    ),
    PhosphorIcon::new(
        "arrow-left",
        include_bytes!("../icons/arrow-left.svg"),
        [12, 8],
        [32, 48, 224, 208],
    ),
    PhosphorIcon::new(
        "arrow-right",
        include_bytes!("../icons/arrow-right.svg"),
        [12, 8],
        [32, 48, 224, 208],
    ),
    PhosphorIcon::new(
        "arrow-up",
        include_bytes!("../icons/arrow-up.svg"),
        [8, 4],
        [48, 32, 208, 224],
    ),
    PhosphorIcon::new(
        "asterisk",
        include_bytes!("../icons/asterisk.svg"),
        [8, 8],
        [39, 32, 217, 224],
    ),
    PhosphorIcon::new(
        "ban",
        include_bytes!("../icons/prohibit.svg"),
        [12, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "battery",
        include_bytes!("../icons/battery-empty.svg"),
        [0, 8],
        [8, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "battery-charging",
        include_bytes!("../icons/battery-charging.svg"),
        [0, 8],
        [8, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "battery-full",
        include_bytes!("../icons/battery-full.svg"),
        [0, 8],
        [8, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "battery-low",
        include_bytes!("../icons/battery-low.svg"),
        [0, 8],
        [8, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "battery-medium",
        include_bytes!("../icons/battery-medium.svg"),
        [0, 8],
        [8, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "battery-warning",
        include_bytes!("../icons/battery-warning.svg"),
        [0, 8],
        [8, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "bell",
        include_bytes!("../icons/bell.svg"),
        [0, 8],
        [32, 24, 224, 232],
    ),
    PhosphorIcon::new(
        "book-open",
        include_bytes!("../icons/book-open.svg"),
        [0, 0],
        [16, 48, 240, 240],
    ),
    PhosphorIcon::new(
        "bookmark",
        include_bytes!("../icons/bookmark-simple.svg"),
        [8, 0],
        [56, 32, 200, 232],
    ),
    PhosphorIcon::new(
        "bot",
        include_bytes!("../icons/robot.svg"),
        [8, 0],
        [24, 8, 232, 224],
    ),
    PhosphorIcon::new(
        "building-2",
        include_bytes!("../icons/buildings.svg"),
        [0, 0],
        [8, 16, 248, 224],
    ),
    PhosphorIcon::new(
        "calendar",
        include_bytes!("../icons/calendar-blank.svg"),
        [0, 0],
        [32, 16, 224, 224],
    ),
    PhosphorIcon::new(
        "case-sensitive",
        include_bytes!("../icons/text-aa.svg"),
        [0, 12],
        [8, 48, 240, 201],
    ),
    PhosphorIcon::new(
        "chart-pie",
        include_bytes!("../icons/chart-pie.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "check",
        include_bytes!("../icons/check.svg"),
        [12, 8],
        [32, 64, 232, 208],
    ),
    PhosphorIcon::new(
        "chevron-down",
        include_bytes!("../icons/caret-down.svg"),
        [12, 0],
        [40, 88, 216, 184],
    ),
    PhosphorIcon::new(
        "chevron-left",
        include_bytes!("../icons/caret-left.svg"),
        [12, 0],
        [72, 40, 168, 216],
    ),
    PhosphorIcon::new(
        "chevron-right",
        include_bytes!("../icons/caret-right.svg"),
        [12, 0],
        [88, 40, 184, 216],
    ),
    PhosphorIcon::new(
        "chevron-up",
        include_bytes!("../icons/caret-up.svg"),
        [12, 0],
        [40, 72, 216, 168],
    ),
    PhosphorIcon::new(
        "chevrons-up-down",
        include_bytes!("../icons/caret-up-down.svg"),
        [12, 0],
        [72, 24, 184, 232],
    ),
    PhosphorIcon::new(
        "circle-alert",
        include_bytes!("../icons/warning-circle.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "circle-check",
        include_bytes!("../icons/check-circle.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "circle-user",
        include_bytes!("../icons/user-circle.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "circle-x",
        include_bytes!("../icons/x-circle.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "clock",
        include_bytes!("../icons/clock.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "close",
        include_bytes!("../icons/x.svg"),
        [4, 8],
        [48, 48, 208, 208],
    ),
    PhosphorIcon::new(
        "copy",
        include_bytes!("../icons/copy.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "cpu",
        include_bytes!("../icons/cpu.svg"),
        [8, 8],
        [16, 16, 240, 240],
    ),
    PhosphorIcon::new(
        "crosshair",
        include_bytes!("../icons/crosshair.svg"),
        [8, 8],
        [16, 16, 240, 240],
    ),
    PhosphorIcon::new(
        "dash",
        include_bytes!("../icons/minus.svg"),
        [0, 8],
        [32, 120, 224, 136],
    ),
    PhosphorIcon::new(
        "delete",
        include_bytes!("../icons/backspace.svg"),
        [8, 8],
        [8, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "ellipsis",
        include_bytes!("../icons/dots-three.svg"),
        [0, 8],
        [48, 116, 208, 140],
    ),
    PhosphorIcon::new(
        "ellipsis-vertical",
        include_bytes!("../icons/dots-three-vertical.svg"),
        [8, 0],
        [116, 48, 140, 208],
    ),
    PhosphorIcon::new(
        "external-link",
        include_bytes!("../icons/arrow-square-out.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "eye",
        include_bytes!("../icons/eye.svg"),
        [0, 0],
        [8, 48, 248, 208],
    ),
    PhosphorIcon::new(
        "eye-off",
        include_bytes!("../icons/eye-slash.svg"),
        [0, 0],
        [8, 31, 248, 225],
    ),
    PhosphorIcon::new(
        "file",
        include_bytes!("../icons/file.svg"),
        [8, 8],
        [40, 24, 216, 232],
    ),
    PhosphorIcon::new(
        "file-text",
        include_bytes!("../icons/file-text.svg"),
        [8, 8],
        [40, 24, 216, 232],
    ),
    PhosphorIcon::new(
        "film",
        include_bytes!("../icons/film-strip.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "flag",
        include_bytes!("../icons/flag.svg"),
        [8, 0],
        [40, 32, 233, 232],
    ),
    PhosphorIcon::new(
        "focus",
        include_bytes!("../icons/crosshair-simple.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "folder",
        include_bytes!("../icons/folder.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "folder-closed",
        include_bytes!("../icons/folder.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "folder-open",
        include_bytes!("../icons/folder-open.svg"),
        [8, 8],
        [24, 48, 248, 216],
    ),
    PhosphorIcon::new(
        "folder-plus",
        include_bytes!("../icons/folder-plus.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "frame",
        include_bytes!("../icons/frame-corners.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "gallery-vertical-end",
        include_bytes!("../icons/cards.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "gamepad-2",
        include_bytes!("../icons/game-controller.svg"),
        [12, 8],
        [8, 40, 248, 216],
    ),
    PhosphorIcon::new(
        "github",
        include_bytes!("../icons/github-logo.svg"),
        [0, 8],
        [0, 24, 216, 240],
    ),
    PhosphorIcon::new(
        "globe",
        include_bytes!("../icons/globe.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "goal",
        include_bytes!("../icons/target.svg"),
        [8, 4],
        [23, 23, 233, 233],
    ),
    PhosphorIcon::new(
        "hard-drive",
        include_bytes!("../icons/hard-drive.svg"),
        [0, 0],
        [16, 64, 240, 192],
    ),
    PhosphorIcon::new(
        "heart",
        include_bytes!("../icons/heart.svg"),
        [0, 8],
        [16, 40, 240, 232],
    ),
    PhosphorIcon::new(
        "heart-off",
        include_bytes!("../icons/heart-break.svg"),
        [0, 8],
        [16, 40, 240, 232],
    ),
    PhosphorIcon::new(
        "inbox",
        include_bytes!("../icons/tray.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "info",
        include_bytes!("../icons/info.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "inspector",
        include_bytes!("../icons/cursor-click.svg"),
        [0, 4],
        [8, 8, 224, 224],
    ),
    PhosphorIcon::new(
        "keyboard",
        include_bytes!("../icons/keyboard.svg"),
        [0, 8],
        [16, 48, 240, 208],
    ),
    PhosphorIcon::new(
        "layout-dashboard",
        include_bytes!("../icons/squares-four.svg"),
        [8, 8],
        [40, 40, 216, 216],
    ),
    PhosphorIcon::new(
        "library",
        include_bytes!("../icons/books.svg"),
        [8, 0],
        [40, 24, 232, 224],
    ),
    PhosphorIcon::new(
        "list",
        include_bytes!("../icons/list-bullets.svg"),
        [4, 8],
        [32, 52, 224, 204],
    ),
    PhosphorIcon::new(
        "loader",
        include_bytes!("../icons/spinner.svg"),
        [8, 8],
        [24, 24, 232, 232],
    ),
    PhosphorIcon::new(
        "loader-circle",
        include_bytes!("../icons/circle-notch.svg"),
        [8, 12],
        [24, 32, 232, 232],
    ),
    PhosphorIcon::new(
        "map",
        include_bytes!("../icons/map-trifold.svg"),
        [8, 8],
        [24, 32, 232, 224],
    ),
    PhosphorIcon::new(
        "maximize",
        include_bytes!("../icons/corners-out.svg"),
        [8, 8],
        [40, 40, 216, 216],
    ),
    PhosphorIcon::new(
        "memory-stick",
        include_bytes!("../icons/memory.svg"),
        [8, 8],
        [8, 56, 248, 208],
    ),
    PhosphorIcon::new(
        "menu",
        include_bytes!("../icons/list.svg"),
        [0, 8],
        [32, 56, 224, 200],
    ),
    PhosphorIcon::new(
        "mic",
        include_bytes!("../icons/microphone.svg"),
        [0, 0],
        [48, 16, 208, 248],
    ),
    PhosphorIcon::new(
        "minimize",
        include_bytes!("../icons/corners-in.svg"),
        [8, 8],
        [40, 40, 216, 216],
    ),
    PhosphorIcon::new(
        "minus",
        include_bytes!("../icons/minus.svg"),
        [0, 8],
        [32, 120, 224, 136],
    ),
    PhosphorIcon::new(
        "moon",
        include_bytes!("../icons/moon.svg"),
        [0, 0],
        [31, 20, 236, 224],
    ),
    PhosphorIcon::new(
        "network",
        include_bytes!("../icons/tree-structure.svg"),
        [0, 0],
        [8, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "notebook-pen",
        include_bytes!("../icons/note-pencil.svg"),
        [0, 0],
        [32, 24, 232, 224],
    ),
    PhosphorIcon::new(
        "palette",
        include_bytes!("../icons/palette.svg"),
        [8, 8],
        [24, 24, 232, 224],
    ),
    PhosphorIcon::new(
        "panel-bottom",
        include_bytes!("../icons/square-split-vertical.svg"),
        [8, 8],
        [40, 40, 216, 216],
    ),
    PhosphorIcon::new(
        "panel-bottom-open",
        include_bytes!("../icons/square-split-vertical.svg"),
        [8, 8],
        [40, 40, 216, 216],
    ),
    PhosphorIcon::new(
        "panel-left",
        include_bytes!("../icons/sidebar-simple.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "panel-left-close",
        include_bytes!("../icons/sidebar-simple.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "panel-left-open",
        include_bytes!("../icons/sidebar-simple.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "panel-right",
        include_bytes!("../icons/sidebar-simple.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "panel-right-close",
        include_bytes!("../icons/sidebar-simple.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "panel-right-open",
        include_bytes!("../icons/sidebar-simple.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "pause",
        include_bytes!("../icons/pause.svg"),
        [0, 0],
        [40, 32, 216, 224],
    ),
    PhosphorIcon::new(
        "play",
        include_bytes!("../icons/play.svg"),
        [0, 4],
        [64, 24, 240, 232],
    ),
    PhosphorIcon::new(
        "plus",
        include_bytes!("../icons/plus.svg"),
        [8, 8],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "redo",
        include_bytes!("../icons/arrow-clockwise.svg"),
        [0, 0],
        [31, 32, 240, 224],
    ),
    PhosphorIcon::new(
        "redo-2",
        include_bytes!("../icons/arrow-u-up-right.svg"),
        [8, 0],
        [24, 32, 232, 208],
    ),
    PhosphorIcon::new(
        "refresh-cw",
        include_bytes!("../icons/arrows-clockwise.svg"),
        [0, 8],
        [32, 33, 224, 223],
    ),
    PhosphorIcon::new(
        "replace",
        include_bytes!("../icons/swap.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "resize-corner",
        include_bytes!("../icons/arrows-out-simple.svg"),
        [8, 8],
        [40, 40, 216, 216],
    ),
    PhosphorIcon::new(
        "rewind",
        include_bytes!("../icons/rewind.svg"),
        [8, 8],
        [8, 56, 232, 200],
    ),
    PhosphorIcon::new(
        "rotate-ccw",
        include_bytes!("../icons/arrow-counter-clockwise.svg"),
        [0, 0],
        [16, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "rotate-cw",
        include_bytes!("../icons/arrow-clockwise.svg"),
        [0, 0],
        [31, 32, 240, 224],
    ),
    PhosphorIcon::new(
        "search",
        include_bytes!("../icons/magnifying-glass.svg"),
        [8, 8],
        [23, 23, 232, 232],
    ),
    PhosphorIcon::new(
        "settings",
        include_bytes!("../icons/gear.svg"),
        [4, 8],
        [23, 23, 233, 233],
    ),
    PhosphorIcon::new(
        "settings-2",
        include_bytes!("../icons/sliders-horizontal.svg"),
        [4, 8],
        [32, 47, 224, 209],
    ),
    PhosphorIcon::new(
        "skip-back",
        include_bytes!("../icons/skip-back.svg"),
        [0, 0],
        [48, 32, 208, 224],
    ),
    PhosphorIcon::new(
        "skip-forward",
        include_bytes!("../icons/skip-forward.svg"),
        [0, 8],
        [48, 32, 208, 224],
    ),
    PhosphorIcon::new(
        "sort-ascending",
        include_bytes!("../icons/sort-ascending.svg"),
        [0, 8],
        [40, 56, 232, 216],
    ),
    PhosphorIcon::new(
        "sort-descending",
        include_bytes!("../icons/sort-descending.svg"),
        [0, 8],
        [40, 40, 232, 200],
    ),
    PhosphorIcon::new(
        "square",
        include_bytes!("../icons/square.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "square-terminal",
        include_bytes!("../icons/terminal-window.svg"),
        [8, 8],
        [24, 40, 232, 216],
    ),
    PhosphorIcon::new(
        "star",
        include_bytes!("../icons/star.svg"),
        [0, 12],
        [16, 16, 240, 232],
    ),
    PhosphorIcon::new(
        "star-fill",
        include_bytes!("../icons/star-fill.svg"),
        [0, 12],
        [16, 16, 240, 232],
    ),
    PhosphorIcon::new(
        "star-off",
        include_bytes!("../icons/star.svg"),
        [0, 12],
        [16, 16, 240, 232],
    ),
    PhosphorIcon::new(
        "step-back",
        include_bytes!("../icons/skip-back.svg"),
        [0, 0],
        [48, 32, 208, 224],
    ),
    PhosphorIcon::new(
        "step-forward",
        include_bytes!("../icons/skip-forward.svg"),
        [0, 8],
        [48, 32, 208, 224],
    ),
    PhosphorIcon::new(
        "sun",
        include_bytes!("../icons/sun.svg"),
        [8, 8],
        [8, 8, 248, 248],
    ),
    PhosphorIcon::new(
        "table",
        include_bytes!("../icons/table.svg"),
        [8, 0],
        [24, 48, 232, 208],
    ),
    PhosphorIcon::new(
        "thumbs-down",
        include_bytes!("../icons/thumbs-down.svg"),
        [8, 8],
        [16, 40, 240, 240],
    ),
    PhosphorIcon::new(
        "thumbs-up",
        include_bytes!("../icons/thumbs-up.svg"),
        [8, 8],
        [16, 16, 240, 216],
    ),
    PhosphorIcon::new(
        "trash",
        include_bytes!("../icons/trash.svg"),
        [0, 0],
        [32, 16, 224, 224],
    ),
    PhosphorIcon::new(
        "triangle-alert",
        include_bytes!("../icons/warning.svg"),
        [8, 0],
        [16, 24, 240, 224],
    ),
    PhosphorIcon::new(
        "undo",
        include_bytes!("../icons/arrow-counter-clockwise.svg"),
        [0, 0],
        [16, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "undo-2",
        include_bytes!("../icons/arrow-u-up-left.svg"),
        [8, 0],
        [24, 32, 232, 208],
    ),
    PhosphorIcon::new(
        "upload",
        include_bytes!("../icons/upload-simple.svg"),
        [0, 8],
        [32, 24, 224, 216],
    ),
    PhosphorIcon::new(
        "user",
        include_bytes!("../icons/user.svg"),
        [12, 8],
        [23, 24, 233, 225],
    ),
    PhosphorIcon::new(
        "users",
        include_bytes!("../icons/users.svg"),
        [8, 4],
        [2, 48, 254, 209],
    ),
    PhosphorIcon::new(
        "video",
        include_bytes!("../icons/video-camera.svg"),
        [0, 8],
        [16, 56, 256, 200],
    ),
    PhosphorIcon::new(
        "whole-word",
        include_bytes!("../icons/text-t.svg"),
        [8, 0],
        [48, 48, 208, 208],
    ),
    PhosphorIcon::new(
        "window-close",
        include_bytes!("../icons/x.svg"),
        [4, 8],
        [48, 48, 208, 208],
    ),
    PhosphorIcon::new(
        "window-maximize",
        include_bytes!("../icons/square.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "window-minimize",
        include_bytes!("../icons/minus.svg"),
        [0, 8],
        [32, 120, 224, 136],
    ),
    PhosphorIcon::new(
        "window-restore",
        include_bytes!("../icons/copy.svg"),
        [0, 0],
        [32, 32, 224, 224],
    ),
    PhosphorIcon::new(
        "x",
        include_bytes!("../icons/x.svg"),
        [4, 8],
        [48, 48, 208, 208],
    ),
];

/// The path that draws `name` sharp in a box `box_px` pixels square.
pub(crate) fn icon_path(name: Ic, box_px: u16) -> SharedString {
    let path = name.path();
    let lucide = path.strip_prefix(ICON_FOLDER).unwrap_or(path.as_ref());
    format!("{ICON_FOLDER}{box_px}/{lucide}").into()
}

pub(crate) struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let Some(asked) = IconAsk::parse(path) else {
            return AllAssets.load(path);
        };
        if let Some(icon) = phosphor(path) {
            return Ok(Some(fit(icon, asked.box_px)));
        }
        let lucide = AllAssets.load(&format!("{ICON_FOLDER}{}{SVG}", asked.lucide))?;
        Ok(lucide.map(thin_strokes))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

fn phosphor(path: &str) -> Option<&'static PhosphorIcon> {
    let asked = IconAsk::parse(path)?;
    PHOSPHOR.iter().find(|icon| icon.lucide == asked.lucide)
}

struct IconAsk<'a> {
    lucide: &'a str,
    box_px: u16,
}

impl<'a> IconAsk<'a> {
    fn parse(path: &'a str) -> Option<Self> {
        let rest = path.strip_prefix(ICON_FOLDER)?.strip_suffix(SVG)?;
        let sized = rest
            .split_once('/')
            .and_then(|(size, lucide)| Some((size.parse().ok()?, lucide)));
        let (box_px, lucide) = sized.unwrap_or((KIT_ICON_BOX, rest));
        Some(Self { lucide, box_px })
    }
}

/// Phosphor's square cropped to `box_px` pixels at 16 units a pixel. A box
/// of 32 px or more, where every Phosphor edge already falls on a pixel,
/// gets the whole square scaled. A box the drawing does not fit in gets the
/// smallest whole-pixel crop it does fit in, scaled down to the box: softer,
/// but far less shrunk than the whole square would be.
fn fit(icon: &PhosphorIcon, box_px: u16) -> Cow<'static, [u8]> {
    let asked = i32::from(box_px) * UNITS_PER_PIXEL;
    if asked >= 2 * PHOSPHOR_SIDE {
        return Cow::Borrowed(icon.svg);
    }
    let [left, top, right, bottom] = icon.ink.map(i32::from);
    let [shift_x, shift_y] = icon.shift.map(i32::from);
    let ink = (right - left).max(bottom - top);
    let shortest = i32::from(box_px).max((ink + UNITS_PER_PIXEL - 1) / UNITS_PER_PIXEL);
    // A crop one pixel longer than the ink may be needed to keep the shift.
    let crop = (shortest..=shortest + 1)
        .map(|pixels| pixels * UNITS_PER_PIXEL)
        .find_map(|side| {
            let x = view_start(left, right, shift_x, side)?;
            Some((x, view_start(top, bottom, shift_y, side)?, side))
        });
    let (Some((x, y, side)), Ok(text)) = (crop, std::str::from_utf8(icon.svg)) else {
        return Cow::Borrowed(icon.svg);
    };
    let view = format!("viewBox=\"{x} {y} {side} {side}\"");
    Cow::Owned(text.replacen(PHOSPHOR_VIEW, &view, 1).into_bytes())
}

/// Where a crop `side` units long starts so the ink from `low` to `high`
/// sits in its middle with the measured shift, or with none, or `None` when
/// the ink is longer than the crop.
fn view_start(low: i32, high: i32, shift: i32, side: i32) -> Option<i32> {
    [shift, 0].into_iter().find_map(|shift| {
        let centred = (low + high - side) / 2;
        let step = (centred + shift).div_euclid(UNITS_PER_PIXEL);
        [step, step + 1, step - 1]
            .into_iter()
            .map(|step| step * UNITS_PER_PIXEL - shift)
            .find(|start| *start <= low && start + side >= high)
    })
}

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

    fn view_box(path: &str) -> Vec<i32> {
        let text = loaded(path);
        let start = text.find("viewBox=\"").expect("an SVG has a view box") + 9;
        let end = start + text[start..].find('"').expect("the view box is closed");
        text[start..end]
            .split(' ')
            .map(|number| number.parse().expect("a whole number"))
            .collect()
    }

    #[test]
    fn a_kit_icon_is_drawn_from_phosphor() {
        // Lucide draws with strokes; Phosphor with filled shapes.
        assert!(
            loaded("icons/search.svg").contains("fill=\"currentColor\""),
            "the Kit's search icon is Phosphor's filled shape"
        );
    }

    #[test]
    fn an_icon_is_drawn_at_16_units_a_pixel_whatever_its_box() {
        for box_px in [12, 13, 14, 16, 20] {
            let path = icon_path(Ic::ChevronRight, box_px);
            assert_eq!(
                view_box(&path)[2],
                i32::from(box_px) * UNITS_PER_PIXEL,
                "{path}"
            );
        }
    }

    #[test]
    fn an_icon_moves_by_its_measured_shift_and_keeps_its_ink_in_the_box() {
        for icon in PHOSPHOR {
            for box_px in [12_u16, 13, 14, 16, 20] {
                let path = format!("{ICON_FOLDER}{box_px}/{}{SVG}", icon.lucide);
                let [x, y, side, _] = view_box(&path)[..] else {
                    panic!("{path} has four numbers in its view box");
                };
                if side != i32::from(box_px) * UNITS_PER_PIXEL {
                    continue;
                }
                let [left, top, right, bottom] = icon.ink.map(i32::from);
                assert!(x <= left && x + side >= right, "{path} cuts its ink across");
                assert!(y <= top && y + side >= bottom, "{path} cuts its ink down");
                let on_grid = |start: i32, shift: u16| {
                    [shift, 0].contains(
                        &u16::try_from((-start).rem_euclid(UNITS_PER_PIXEL)).unwrap_or(u16::MAX),
                    )
                };
                assert!(
                    on_grid(x, icon.shift[0]) && on_grid(y, icon.shift[1]),
                    "{path}"
                );
            }
        }
    }

    #[test]
    fn an_icon_twice_its_own_size_is_scaled_whole() {
        assert_eq!(
            view_box(&icon_path(Ic::Upload, LARGE_ICON_BOX)),
            [0, 0, 256, 256],
            "the large icon's view box is its whole 16-unit drawing"
        );
    }

    #[test]
    fn the_kit_sizes_its_button_icons_by_the_theme_type() {
        // BUTTON_ICON_BOX and KIT_ICON_BOX are 1 rem and 0.875 rem of this
        // size; a new size needs new boxes.
        for theme in [
            include_str!("../themes/csmango-warm-cream.json"),
            include_str!("../themes/csmango-warm-night.json"),
        ] {
            assert!(
                theme.contains("\"font.size\": 14,"),
                "each theme sets the 14-pixel type the icon boxes are sized for"
            );
        }
    }

    #[test]
    fn every_icon_the_kit_draws_its_widgets_with_has_a_phosphor_icon() {
        let kit = Assets.list(ICON_FOLDER).expect("the Kit lists its icons");
        let missing: Vec<_> = kit.iter().filter(|path| phosphor(path).is_none()).collect();
        assert!(missing.is_empty(), "no Phosphor icon for {missing:?}");
    }

    const APP_ICONS: [Ic; 50] = [
        Ic::Activity,
        Ic::ArrowDown,
        Ic::ArrowUp,
        Ic::Bookmark,
        Ic::ChartPie,
        Ic::Check,
        Ic::ChevronRight,
        Ic::CircleCheck,
        Ic::CircleUser,
        Ic::Clock,
        Ic::Cpu,
        Ic::Crosshair,
        Ic::ExternalLink,
        Ic::Film,
        Ic::Flag,
        Ic::Focus,
        Ic::Folder,
        Ic::FolderPlus,
        Ic::Gamepad2,
        Ic::Goal,
        Ic::Inbox,
        Ic::LayoutDashboard,
        Ic::Library,
        Ic::List,
        Ic::Loader,
        Ic::Maximize,
        Ic::Minimize,
        Ic::NotebookPen,
        Ic::Palette,
        Ic::Pause,
        Ic::Play,
        Ic::Rewind,
        Ic::RotateCcw,
        Ic::RotateCw,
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
        Ic::Undo2,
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
