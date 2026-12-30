//! Every padding, margin and gap in the app, in screen pixels on a 4 px grid.
//!
//! GPUI's `p_4()`, `gap_3()` and the rest are counted in rems, and the
//! app's rem is its 14 px type size, so they land on 3.5 px steps: 10.5,
//! 17.5, 8.75. Those round to different pixels from one box to the next,
//! and two panels that both say `p_5` still sit a pixel apart. A value here
//! is the same number of pixels everywhere.
//!
//! The scale is 4, 8, 12, 16, 24, 32 and 48, and nothing else. The roles
//! below are the ones to reach for first; the steps are for spacing inside
//! a control.

use gpui_kit::{Pixels, px};

pub(crate) const S4: Pixels = px(4.);
pub(crate) const S8: Pixels = px(8.);
pub(crate) const S12: Pixels = px(12.);
pub(crate) const S16: Pixels = px(16.);
pub(crate) const S24: Pixels = px(24.);
pub(crate) const S32: Pixels = px(32.);
pub(crate) const S48: Pixels = px(48.);

/// From the edge of a card, a list or a side column to what is in it, on
/// every side. A row in a list starts its text this far in, so a card's
/// heading and the rows under it share one left edge.
pub(crate) const INSET: Pixels = S16;
/// Between cards or tiles that sit side by side or in a grid.
pub(crate) const GRID_GAP: Pixels = S16;
/// Between the blocks of a page: the title, a card, a list, the next card.
pub(crate) const SECTION_GAP: Pixels = S24;
/// Between a group's small label and the card it names.
pub(crate) const LABEL_GAP: Pixels = S8;
/// Between a name and the line under it that says more.
pub(crate) const LINE_GAP: Pixels = S4;
/// Between buttons, chips or facts on one line, and an icon and its label.
pub(crate) const ITEM_GAP: Pixels = S8;
/// How far a clickable row's hover fill reaches past the text on each
/// side. Its list moves out by as much, so the row's text still starts at
/// `INSET` from the column's edge, in line with the text above the list.
pub(crate) const ROW_BLEED: Pixels = S8;

/// A page's left and right margin, the space above its title, and below
/// its last block.
pub(crate) const PAGE_SIDE: Pixels = S32;
pub(crate) const PAGE_TOP: Pixels = S32;
pub(crate) const PAGE_BOTTOM: Pixels = S48;
/// One width for every page that reads top to bottom (Matches, Focus,
/// Activity, the scoreboard, Settings), so a title or a card's edge stays
/// put when you move between them.
pub(crate) const PAGE_WIDTH: Pixels = px(1040.);
/// Home is a grid of tiles with no side panel beside it, so it is wider.
pub(crate) const HOME_WIDTH: Pixels = px(1240.);

/// Heights of the things a pointer aims at, all on the 4 px grid: a small
/// control (chip, small button), a usual control, a
/// row that holds a usual control (a setting).
/// A one-line list row is its 20 px line and 8 px above and below: 36.
pub(crate) const SMALL_CONTROL: Pixels = px(24.);
pub(crate) const CONTROL: Pixels = px(32.);
pub(crate) const SETTING_ROW: Pixels = px(56.);

/// The scale, held by reading the crate's own source: GPUI's rem helpers
/// and the Kit's text sizes sit next to the right call in every editor's
/// completion list, so a rule in a document alone would be broken again.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    /// The steps, in pixels; 0 is no space at all.
    const SCALE: [f32; 8] = [0., 4., 8., 12., 16., 24., 32., 48.];
    const SPACING: [&str; 21] = [
        "p", "px", "py", "pt", "pb", "pl", "pr", "m", "mx", "my", "mt", "mb", "ml", "mr", "gap",
        "gap_x", "gap_y", "top", "bottom", "left", "right",
    ];
    const REM_SIZES: [&str; 7] = ["size", "w", "h", "min_w", "min_h", "max_w", "max_h"];
    const KIT_TEXT: [&str; 7] = [
        ".text_xs()",
        ".text_sm()",
        ".text_base()",
        ".text_lg()",
        ".text_xl()",
        ".text_2xl()",
        ".text_3xl()",
    ];
    const WEIGHTS: [&str; 6] = [
        "THIN",
        "LIGHT",
        "EXTRA_LIGHT",
        "BOLD",
        "EXTRA_BOLD",
        "BLACK",
    ];
    /// The file that turns the scales into calls.
    const SCALE_FILES: [&str; 1] = ["style.rs"];

    fn source_files(folder: &Path, found: &mut Vec<PathBuf>) {
        let entries = std::fs::read_dir(folder).expect("the crate's source folder reads");
        for entry in entries {
            let path = entry.expect("a folder entry reads").path();
            if path.is_dir() {
                source_files(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }

    /// Every `.name_<step>()` call in a line whose step is a number of rems.
    fn rem_helpers<'a>(line: &'a str, names: &[&str]) -> Vec<&'a str> {
        let mut found = Vec::new();
        for name in names {
            let call = format!(".{name}_");
            for (at, _) in line.match_indices(&call) {
                let rest = &line[at + call.len()..];
                let step = rest.split('(').next().unwrap_or_default();
                let is_rems = step.starts_with(|c: char| c.is_ascii_digit())
                    && step != "0"
                    && !step.contains('_');
                if is_rems && rest[step.len()..].starts_with("()") {
                    found.push(&line[at..at + call.len() + step.len() + 2]);
                }
            }
        }
        found
    }

    /// Every `.name(px(N))` call in a line whose N is written as a number.
    fn written_pixels(line: &str) -> Vec<(String, f32)> {
        let mut found = Vec::new();
        for name in SPACING {
            let call = format!(".{name}(px(");
            for (at, _) in line.match_indices(&call) {
                let rest = &line[at + call.len()..];
                let number = rest.split(')').next().unwrap_or_default();
                if let Ok(value) = number.trim_end_matches('.').parse::<f32>() {
                    found.push((format!(".{name}(px({number}))"), value.abs()));
                }
            }
        }
        found
    }

    /// What a line breaks of the spacing scale, in any file.
    fn off_scale_spacing(line: &str) -> Vec<String> {
        let rems = rem_helpers(line, &SPACING)
            .into_iter()
            .chain(rem_helpers(line, &REM_SIZES))
            .map(|call| format!("{call} is in rems; use space.rs"));
        let pixels = written_pixels(line)
            .into_iter()
            .filter(|(_, value)| !SCALE.contains(value))
            .map(|(call, _)| format!("{call} is off the 4/8 scale"));
        rems.chain(pixels).collect()
    }

    /// What a line sets that only style.rs may: a text size, a radius, a
    /// weight off the three.
    fn off_scale_style(line: &str) -> Vec<String> {
        let mut broken: Vec<String> = KIT_TEXT
            .iter()
            .filter(|call| line.contains(**call))
            .map(|call| format!("{call} is off the type scale; use TypeScale"))
            .collect();
        if line.contains(".text_size(") || line.contains(".line_height(") {
            broken.push("a text size outside the type scale".to_owned());
        }
        if line.contains(".rounded(px(") {
            broken.push("a radius outside RADIUS_SM/MD/LG".to_owned());
        }
        let weights = WEIGHTS
            .iter()
            .filter(|weight| line.contains(&format!("FontWeight::{weight}")));
        broken.extend(weights.map(|weight| format!("weight {weight}; the app sets 400, 500, 600")));
        broken
    }

    fn broken_rules(file: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(file).expect("a source file reads");
        let name = file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if name == "space.rs" {
            return Vec::new();
        }
        let lines = text.lines().enumerate();
        let code = lines.filter(|(_, line)| !line.trim_start().starts_with("//"));
        code.flat_map(|(number, line)| {
            let mut broken = off_scale_spacing(line);
            if !SCALE_FILES.contains(&name) {
                broken.extend(off_scale_style(line));
            }
            broken
                .into_iter()
                .map(move |what| format!("{name}:{}: {what}", number + 1))
        })
        .collect()
    }

    #[test]
    fn spacing_type_and_radii_stay_on_their_scales() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        source_files(&folder, &mut files);
        let broken: Vec<String> = files.iter().flat_map(|file| broken_rules(file)).collect();
        assert!(broken.is_empty(), "{}", broken.join("\n"));
    }

    #[test]
    fn the_reader_finds_what_it_is_for() {
        assert_eq!(
            rem_helpers("div().p_4().w_full().px_0()", &SPACING),
            [".p_4()"]
        );
        assert_eq!(rem_helpers("x.size_6().w_1_2()", &REM_SIZES), [".size_6()"]);
        assert_eq!(
            written_pixels(".pt(px(-8.)).gap(px(3.))"),
            [
                (".pt(px(-8.))".to_owned(), 8.),
                (".gap(px(3.))".to_owned(), 3.)
            ]
        );
    }
}
