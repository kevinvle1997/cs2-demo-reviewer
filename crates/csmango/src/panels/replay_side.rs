//! What stands around the replay's radar: the marks under the scrub bar,
//! and over the map's corners the count of players alive, the kill feed and,
//! while they are asked for, the rosters.

use csmango_engine::{KillFact, MarkerKind, PlayerSlot, RosterLine, RoundMarker, Side};
use csmango_feature_replay::Replay;
use gpui_kit::{App, Div, FontWeight, Hsla, ParentElement as _, Styled as _, div, px, relative};

use crate::style;

/// The strip of timeline marks, and each mark in it. A flag is a dot wider
/// than a kill's bar, so the flags are what the strip shows first.
const STRIP_HEIGHT: f32 = 10.0;
const MARK_HEIGHT: f32 = 8.0;
const MARK_WIDTH: f32 = 2.0;
const FLAG_SIZE: f32 = 8.0;
/// Kills and the bomb step back behind the flags.
const MARK_OPACITY: f32 = 0.7;
/// The dot of a side's colour before its count of players alive.
const ALIVE_DOT_SIZE: f32 = 9.0;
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

/// The round's kills, bomb and flags on one line, each where the scrub
/// bar above it has that moment.
pub(crate) fn timeline_strip(replay: &Replay, cx: &App) -> Div {
    let strip = div().relative().w_full().h(px(STRIP_HEIGHT)).flex_none();
    replay
        .markers()
        .iter()
        .fold(strip, |strip, mark| strip.child(timeline_mark(mark, cx)))
}

fn timeline_mark(mark: &RoundMarker, cx: &App) -> Div {
    let color = marker_color(mark.kind, cx);
    let placed = div().absolute().top_px().left(relative(mark.share));
    if is_dot(mark.kind) {
        return placed.size(px(FLAG_SIZE)).rounded_full().bg(color);
    }
    placed
        .w(px(MARK_WIDTH))
        .h(px(MARK_HEIGHT))
        .rounded_sm()
        .bg(color.opacity(MARK_OPACITY))
}

/// Flags and bookmarks are dots; what the game did is a tick.
fn is_dot(kind: MarkerKind) -> bool {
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

/// How many of each side still stand, over the map's top left corner.
pub(crate) fn alive_count(roster: &[RosterLine], cx: &App) -> Div {
    style::row()
        .absolute()
        .top_3()
        .left_3()
        .px_3()
        .py_1()
        .gap_3()
        .rounded_full()
        .bg(style::overlay_color(cx))
        .child(alive_on(Side::T, roster, cx))
        .child(alive_on(Side::Ct, roster, cx))
}

fn alive_on(side: Side, roster: &[RosterLine], cx: &App) -> Div {
    let alive = roster
        .iter()
        .filter(|line| line.side == side && line.alive)
        .count();
    style::row()
        .gap_1()
        .items_center()
        .child(
            div()
                .size(px(ALIVE_DOT_SIZE))
                .rounded_full()
                .bg(style::side_color(side, cx)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(alive.to_string()),
        )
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
        .rounded_lg()
        .bg(style::overlay_color(cx));
    let card = match side {
        Side::T => card.left_3(),
        Side::Ct => card.right_3(),
    };
    roster
        .iter()
        .filter(|line| line.side == side)
        .fold(card, |card, line| card.child(roster_line(line, replay, cx)))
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
    let color = style::side_color(line.side, cx);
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
    let weapon = style::note(weapon.unwrap_or_default(), cx)
        .flex_1()
        .min_w_0()
        .truncate()
        .text_right();
    let top = style::row()
        .w_full()
        .gap_2()
        .text_sm()
        .child(name)
        .child(style::note(carries, cx).flex_none())
        .child(weapon)
        .child(numbers(line, cx));
    let opacity = if line.alive { 1.0 } else { DEAD_LINE_OPACITY };
    style::column()
        .w_full()
        .opacity(opacity)
        .child(top)
        .child(health_bar(line, color, cx))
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
        .child(style::note(armor, cx))
        .child(style::note(format!("${}", line.money), cx))
        .child(
            div()
                .w(px(HEALTH_WIDTH))
                .text_right()
                .child(line.health.to_string()),
        )
}

fn health_bar(line: &RosterLine, color: Hsla, cx: &App) -> Div {
    let share = f32::from(line.health.min(100)) / 100.0;
    div()
        .w_full()
        .h(px(HEALTH_BAR_HEIGHT))
        .rounded_sm()
        .bg(style::line_color(cx))
        .child(div().h_full().w(relative(share)).rounded_sm().bg(color))
}

/// The round's latest kills, over the radar's top right corner.
pub(crate) fn kill_feed(replay: &Replay, cx: &App) -> Div {
    let feed = style::column()
        .absolute()
        .top_3()
        .right_3()
        .gap_1()
        .text_sm();
    replay
        .kill_feed()
        .iter()
        .fold(feed, |feed, kill| feed.child(feed_line(kill, replay, cx)))
}

/// Who killed whom with what. A fall or the bomb has no killer.
fn feed_line(kill: &KillFact, replay: &Replay, cx: &App) -> Div {
    let named = |slot: PlayerSlot| {
        let color = replay.side_of(slot).map_or_else(
            || style::quiet_color(cx),
            |side| style::side_color(side, cx),
        );
        div()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(player_name(replay, slot))
    };
    let killer = kill.attacker.filter(|attacker| *attacker != kill.victim);
    let how = if kill.headshot {
        format!("{} (headshot)", kill.weapon)
    } else {
        kill.weapon.clone()
    };
    style::row()
        .gap_2()
        .px_2()
        .rounded_md()
        .bg(style::overlay_color(cx))
        .children(killer.map(named))
        .child(style::note(how, cx))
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
                    .rounded_full()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .bg(style::tint_color(cx))
                    .text_color(style::text_color(cx))
                    .child(tag.clone()),
            )
        });
    let told = div()
        .text_sm()
        .text_color(style::quiet_color(cx))
        .child(story.sentences.join(" "));
    Some(style::column().w_full().gap_1().child(tags).child(told))
}
