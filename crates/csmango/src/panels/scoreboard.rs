//! The scoreboard of the open match: each team's players, best first.

use csmango_engine::{PlayerFact, ScoreLine, Team, score};
use csmango_feature_replay::Replay;
use gpui_kit::{App, Div, FontWeight, ParentElement as _, Styled as _, div, px};

use crate::style;

/// Wide enough for "100.0" and for the widest column title.
const NUMBER_WIDTH: f32 = 56.0;

const COLUMNS: [&str; 6] = ["K", "D", "A", "ADR", "HS %", "KAST %"];

pub(crate) fn scoreboard_table(replay: &Replay, cx: &App) -> Div {
    let open = replay.open();
    let score = score(&open.rounds);
    let teams = [
        (Team::A, "Started as T", score.team_a),
        (Team::B, "Started as CT", score.team_b),
    ];
    let table = style::column().w_full().gap_1();
    teams
        .into_iter()
        .fold(table, |table, (team, started, won)| {
            let title = format!("{started}   {won} rounds won");
            let table = table.child(style::heading(title, cx)).child(title_row(cx));
            team_lines(replay, team)
                .into_iter()
                .fold(table, |table, (player, line)| {
                    table.child(player_row(player, line, cx))
                })
        })
}

/// A team's players with their lines, the most kills first.
fn team_lines(replay: &Replay, team: Team) -> Vec<(&PlayerFact, &ScoreLine)> {
    let players = replay.open().players.iter();
    let mut lines: Vec<_> = players
        .zip(replay.scoreboard())
        .filter(|(player, _)| player.team == team)
        .collect();
    lines.sort_by_key(|(_, line)| std::cmp::Reverse((line.kills, line.damage)));
    lines
}

fn number(text: String) -> Div {
    div()
        .w(px(NUMBER_WIDTH))
        .flex_none()
        .text_right()
        .child(text)
}

fn title_row(cx: &App) -> Div {
    let row = style::row()
        .w_full()
        .text_sm()
        .text_color(style::quiet_color(cx))
        .child(div().flex_1().child("Player"));
    COLUMNS
        .into_iter()
        .fold(row, |row, title| row.child(number(title.to_owned())))
}

fn player_row(player: &PlayerFact, line: &ScoreLine, cx: &App) -> Div {
    let name = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_weight(FontWeight::MEDIUM)
        .child(player.name.clone());
    let percent = |share: f32| format!("{:.0}", share * 100.0);
    let numbers = [
        line.kills.to_string(),
        line.deaths.to_string(),
        line.assists.to_string(),
        format!("{:.1}", line.adr()),
        percent(line.headshot_share()),
        percent(line.kast_share()),
    ];
    let row = style::row()
        .w_full()
        .py_1()
        .border_b_1()
        .border_color(style::line_color(cx))
        .child(name);
    numbers
        .into_iter()
        .fold(row, |row, text| row.child(number(text)))
}
