//! What stands around the replay's radar: the marks under the scrub bar,
//! the roster and the kill feed.

use csmango_engine::{KillFact, MarkerKind, PlayerSlot, RosterLine, Side};
use csmango_feature_replay::Replay;
use gpui_kit::{App, Div, FontWeight, Hsla, ParentElement as _, Styled as _, div, px, relative};

use crate::style;

/// The strip of timeline marks, and each mark in it.
const STRIP_HEIGHT: f32 = 17.0;
const MARK_HEIGHT: f32 = 10.0;
const MARK_WIDTH: f32 = 3.0;
/// A flag is a square under the marks, so that a flagged kill shows both.
const FLAG_SIZE: f32 = 6.0;
const HEALTH_BAR_HEIGHT: f32 = 3.0;
/// A dead player's line stays readable and steps back.
const DEAD_LINE_OPACITY: f32 = 0.45;
/// A name longer than this is cut short, so a long one cannot push the
/// numbers off the line.
const NAME_WIDTH: f32 = 130.0;
/// Wide enough for "100" in the roster's type.
const HEALTH_WIDTH: f32 = 30.0;

/// The round's kills, bomb and turning points, each where the scrub bar
/// above it has that moment.
pub(crate) fn timeline_strip(replay: &Replay, cx: &App) -> Div {
    let strip = div().relative().w_full().h(px(STRIP_HEIGHT)).flex_none();
    replay.markers().iter().fold(strip, |strip, mark| {
        let is_flag = matches!(mark.kind, MarkerKind::Flag(_));
        let (top, width, height) = if is_flag {
            (STRIP_HEIGHT - FLAG_SIZE, FLAG_SIZE, FLAG_SIZE)
        } else {
            (0.0, MARK_WIDTH, MARK_HEIGHT)
        };
        strip.child(
            div()
                .absolute()
                .top(px(top))
                .left(relative(mark.share))
                .w(px(width))
                .h(px(height))
                .rounded_sm()
                .bg(marker_color(mark.kind, cx)),
        )
    })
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
    }
}

fn player_name(replay: &Replay, slot: PlayerSlot) -> String {
    let player = replay.open().players.get(usize::from(slot.0));
    player.map(|player| player.name.clone()).unwrap_or_default()
}

/// The T side on the left and the CT side on the right, as they are at
/// the moment on show.
pub(crate) fn roster_columns(replay: &Replay, roster: &[RosterLine], cx: &App) -> Div {
    let team = |side: Side| {
        let lines = roster.iter().filter(move |line| line.side == side);
        let column = style::column().flex_1().min_w_0().gap_1();
        lines.fold(column, |column, line| {
            column.child(roster_line(line, replay, cx))
        })
    };
    style::row()
        .w_full()
        .flex_none()
        .items_start()
        .gap_6()
        .child(team(Side::T))
        .child(team(Side::Ct))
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
        .top_2()
        .right_2()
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
