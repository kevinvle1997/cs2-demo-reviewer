//! What stands around the replay's radar: the marks across the scrub bar,
//! and over the map's corners the heads-up display, the kill feed and,
//! while they are asked for, the rosters.

use csmango_engine::{KillFact, MarkerKind, PlayerSlot, RosterLine, RoundMarker, Side};
use csmango_feature_replay::Replay;
use gpui_kit::{App, Div, FontWeight, Hsla, ParentElement as _, Styled as _, div, px, relative};

use crate::style;

/// The marks lie across the scrub bar itself, centred on its track: a flag
/// is a tall violet bar, what the game did a short tick. The Kit's slider
/// is 24 px high with its track in the middle. Both are whole pixels wide
/// with square ends: rounding a bar this thin only blurs it.
const SCRUB_MIDDLE: f32 = 12.0;
const FLAG_HEIGHT: f32 = 14.0;
const FLAG_WIDTH: f32 = 2.0;
const MARK_HEIGHT: f32 = 8.0;
const MARK_WIDTH: f32 = 1.0;
/// Kills and the bomb step back behind the flags.
const MARK_OPACITY: f32 = 0.7;
/// One square a player on the heads-up display, lit while they live.
const PIP_SIZE: f32 = 8.0;
const PIP_CORNER: f32 = 2.0;
/// Square ends, like the scrub bar's marks: a bar this thin blurs when rounded.
const HEALTH_BAR_HEIGHT: f32 = 3.0;
/// A dead player's line stays readable and steps back.
const DEAD_LINE_OPACITY: f32 = 0.45;
/// A name longer than this is cut short, so a long one cannot push the
/// numbers off the line.
const NAME_WIDTH: f32 = 110.0;
/// Wide enough for "100" in the roster's type.
const HEALTH_WIDTH: f32 = 30.0;
/// A roster over a corner of the map: room for a name, a weapon and the
/// numbers, and no more of the map covered than that.
const ROSTER_WIDTH: f32 = 340.0;
/// The corners of what lies over the map: small, like the map's own marks.
const OVER_MAP_CORNER: f32 = 4.0;

/// The round's kills, bomb and flags, each across the scrub bar where the
/// bar has that moment. The layer catches no clicks, so the bar under it
/// still scrubs.
pub(crate) fn timeline_strip(replay: &Replay, cx: &App) -> Div {
    let strip = div().absolute().top_0().left_0().size_full();
    replay
        .markers()
        .iter()
        .fold(strip, |strip, mark| strip.child(timeline_mark(mark, cx)))
}

fn timeline_mark(mark: &RoundMarker, cx: &App) -> Div {
    let color = marker_color(mark.kind, cx);
    let (width, height, color) = if is_flag(mark.kind) {
        (FLAG_WIDTH, FLAG_HEIGHT, color)
    } else {
        (MARK_WIDTH, MARK_HEIGHT, color.opacity(MARK_OPACITY))
    };
    div()
        .absolute()
        .top(px(SCRUB_MIDDLE - height / 2.0))
        .left(relative(mark.share))
        .w(px(width))
        .h(px(height))
        .bg(color)
}

/// Flags and bookmarks stand tall; what the game did is a short tick.
fn is_flag(kind: MarkerKind) -> bool {
    match kind {
        MarkerKind::Flag(_) | MarkerKind::Bookmark => true,
        MarkerKind::Kill(_)
        | MarkerKind::BombPlanted
        | MarkerKind::BombDefused
        | MarkerKind::BombExploded
        | MarkerKind::Live
        | MarkerKind::End => false,
    }
}

/// What the heads-up display over the map's top left corner says.
pub(crate) struct HudLine {
    pub(crate) round: u16,
    pub(crate) clock: String,
}

/// The round, its clock and a square for each player, lit while they
/// live: T on the left, CT on the right, as on the game's own HUD.
pub(crate) fn hud(line: HudLine, roster: &[RosterLine], cx: &App) -> Div {
    let round = style::row()
        .gap_2()
        .items_baseline()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(style::stage_quiet_color())
                .child("ROUND"),
        )
        .child(
            style::digits(line.round.to_string(), cx)
                .text_color(style::stage_text_color())
                .font_weight(FontWeight::MEDIUM),
        )
        .child(
            style::digits(line.clock, cx)
                .text_sm()
                .text_color(style::stage_quiet_color()),
        );
    let pips = style::row()
        .gap_1()
        .items_center()
        .child(side_tag(Side::T, cx))
        .child(pips_of(Side::T, roster))
        .child(div().w_3())
        .child(pips_of(Side::Ct, roster))
        .child(side_tag(Side::Ct, cx));
    style::column()
        .absolute()
        .top_3()
        .left_4()
        .gap_2()
        .child(round)
        .child(pips)
}

fn side_tag(side: Side, cx: &App) -> Div {
    let name = match side {
        Side::T => "T",
        Side::Ct => "CT",
    };
    style::digits(name, cx)
        .text_xs()
        .text_color(style::stage_side_color(side))
}

fn pips_of(side: Side, roster: &[RosterLine]) -> Div {
    let color = style::stage_side_color(side);
    let pips = style::row().gap_1();
    roster
        .iter()
        .filter(|line| line.side == side)
        .fold(pips, |pips, line| {
            let lit = if line.alive {
                color
            } else {
                style::stage_line_color()
            };
            pips.child(div().size(px(PIP_SIZE)).rounded(px(PIP_CORNER)).bg(lit))
        })
}

/// One side's players over a bottom corner of the map, the T side on the
/// left and the CT side on the right, as they are at the moment on show.
pub(crate) fn roster_overlay(replay: &Replay, roster: &[RosterLine], side: Side, cx: &App) -> Div {
    let card = style::column()
        .absolute()
        .bottom_3()
        .w(px(ROSTER_WIDTH))
        .p_3()
        .gap_1()
        .rounded(px(OVER_MAP_CORNER))
        .bg(style::stage_overlay_color());
    let card = match side {
        Side::T => card.left_3(),
        Side::Ct => card.right_3(),
    };
    roster
        .iter()
        .filter(|line| line.side == side)
        .fold(card, |card, line| card.child(roster_line(line, replay, cx)))
}

/// A quiet word over the stage.
fn stage_note(text: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .text_sm()
        .text_color(style::stage_quiet_color())
        .child(text.into())
}

/// A kill has the colour of the side that lost the player.
fn marker_color(kind: MarkerKind, cx: &App) -> Hsla {
    match kind {
        MarkerKind::Kill(side) => style::side_color(side, cx),
        MarkerKind::BombPlanted => style::bomb_color(),
        MarkerKind::BombDefused => style::good_color(cx),
        MarkerKind::BombExploded => style::warn_color(cx),
        MarkerKind::Live | MarkerKind::End => style::quiet_color(cx),
        MarkerKind::Flag(_) => style::flag_color(cx),
        MarkerKind::Bookmark => style::text_color(cx),
    }
}

fn player_name(replay: &Replay, slot: PlayerSlot) -> String {
    let player = replay.open().players.get(usize::from(slot.0));
    player.map(|player| player.name.clone()).unwrap_or_default()
}

fn roster_line(line: &RosterLine, replay: &Replay, cx: &App) -> Div {
    let color = style::stage_side_color(line.side);
    let name = div()
        .flex_none()
        .max_w(px(NAME_WIDTH))
        .truncate()
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(player_name(replay, line.slot));
    let carries = match (line.bomb, line.defuser) {
        (true, _) => "Bomb",
        (false, true) => "Kit",
        (false, false) => "",
    };
    let names = &replay.open().names;
    let weapon = names.get(usize::from(line.weapon)).cloned();
    // The weapon's name is the one part that gives way when the line is
    // too narrow for everything.
    let weapon = stage_note(weapon.unwrap_or_default())
        .flex_1()
        .min_w_0()
        .truncate()
        .text_right();
    let top = style::row()
        .w_full()
        .gap_2()
        .text_sm()
        .child(name)
        .child(stage_note(carries).flex_none())
        .child(weapon)
        .child(numbers(line, cx));
    let opacity = if line.alive { 1.0 } else { DEAD_LINE_OPACITY };
    style::column()
        .w_full()
        .opacity(opacity)
        .child(top)
        .child(health_bar(line, color))
}

/// The armor, the money and the health, right to the edge so the numbers
/// of a team line up.
fn numbers(line: &RosterLine, cx: &App) -> Div {
    let armor = match (line.armor > 0, line.helmet) {
        (true, true) => "Helmet",
        (true, false) => "Vest",
        (false, _) => "",
    };
    style::row()
        .flex_none()
        .gap_3()
        .child(stage_note(armor))
        .child(
            style::digits(format!("${}", line.money), cx)
                .text_sm()
                .text_color(style::stage_quiet_color()),
        )
        .child(
            style::digits(line.health.to_string(), cx)
                .w(px(HEALTH_WIDTH))
                .text_sm()
                .text_right()
                .text_color(style::stage_text_color()),
        )
}

fn health_bar(line: &RosterLine, color: Hsla) -> Div {
    let share = f32::from(line.health.min(100)) / 100.0;
    div()
        .w_full()
        .h(px(HEALTH_BAR_HEIGHT))
        .bg(style::stage_line_color())
        .child(div().h_full().w(relative(share)).bg(color))
}

/// The round's latest kills, over the radar's top right corner.
pub(crate) fn kill_feed(replay: &Replay) -> Div {
    let feed = style::column()
        .absolute()
        .top_3()
        .right_3()
        .items_end()
        .gap_1()
        .text_sm();
    replay
        .kill_feed()
        .iter()
        .fold(feed, |feed, kill| feed.child(feed_line(kill, replay)))
}

/// Who killed whom with what. A fall or the bomb has no killer.
fn feed_line(kill: &KillFact, replay: &Replay) -> Div {
    let named = |slot: PlayerSlot| {
        let color = replay
            .side_of(slot)
            .map_or_else(style::stage_quiet_color, style::stage_side_color);
        div()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(player_name(replay, slot))
    };
    let killer = kill.attacker.filter(|attacker| *attacker != kill.victim);
    let how = if kill.headshot {
        format!("{} · HS", kill.weapon)
    } else {
        kill.weapon.clone()
    };
    style::row()
        .gap_2()
        .px_2()
        .py_0p5()
        .items_center()
        .rounded(px(OVER_MAP_CORNER))
        .bg(style::stage_overlay_color())
        .children(killer.map(named))
        .child(
            div()
                .text_xs()
                .text_color(style::stage_quiet_color())
                .child(how),
        )
        .child(named(kill.victim))
}

/// What happened in the round on show: its tags, then its story in a few
/// quiet sentences. Nothing while the round's ticks are being read.
pub(crate) fn round_story(replay: &Replay, cx: &App) -> Option<Div> {
    let story = replay.story()?;
    let tags = story
        .tags
        .iter()
        .fold(style::row().gap_1().flex_wrap(), |row, tag| {
            row.child(
                div()
                    .px_2()
                    .rounded(px(OVER_MAP_CORNER))
                    .border_1()
                    .border_color(style::line_color(cx))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(style::text_color(cx))
                    .child(tag.clone()),
            )
        });
    let told = div()
        .text_sm()
        .text_color(style::quiet_color(cx))
        .child(story.sentences.join(" "));
    Some(
        style::row()
            .w_full()
            .gap_3()
            .items_center()
            .child(tags.flex_none())
            .child(told.flex_1().min_w_0().truncate()),
    )
}
