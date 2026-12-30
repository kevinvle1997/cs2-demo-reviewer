use csmango_engine::{PlayerFact, ScoreLine, Side, SteamId, Team, score};
use csmango_feature_replay::Replay;
use csmango_feature_review::peek_counts;
use gpui_kit::{App, Div, FontWeight, ParentElement as _, Styled as _, div, px};

use crate::space;
use crate::style;
use crate::style::TypeScale as _;

/// Wide enough for "100.0" and for the widest column title.
const NUMBER_WIDTH: f32 = 64.0;
const BAND_BAR: f32 = 3.0;

/// The last three count the player's peeks of each kind: jiggle peeks,
/// tight swings and wide swings.
const COLUMNS: [&str; 9] = [
    "K", "D", "A", "ADR", "HS %", "KAST %", "Jiggle", "Tight", "Wide",
];

pub(crate) fn scoreboard_table(replay: &Replay, me: Option<SteamId>, cx: &App) -> Div {
    let open = replay.open();
    let score = score(&open.rounds);
    let teams = [
        (Team::A, Side::T, score.team_a),
        (Team::B, Side::Ct, score.team_b),
    ];
    let table = style::column().w_full();
    teams.into_iter().fold(table, |table, (team, side, won)| {
        let table = table.child(team_band(side, won, cx)).child(title_row(cx));
        team_lines(replay, team)
            .into_iter()
            .fold(table, |table, (player, line)| {
                let mine = me == Some(player.steam_id);
                let peeks = peek_counts(open, player.slot);
                table.child(player_row(player, (line, peeks), mine, cx))
            })
    })
}

fn team_band(side: Side, won: u16, cx: &App) -> Div {
    let color = style::side_color(side, cx);
    let started = match side {
        Side::T => "Started as T",
        Side::Ct => "Started as CT",
    };
    style::row()
        .w_full()
        .items_stretch()
        .bg(color.opacity(style::TINT))
        .child(div().w(px(BAND_BAR)).flex_none().bg(color))
        .child(
            style::row()
                .flex_1()
                .px(space::S16)
                .py(space::S12)
                .gap(space::S12)
                .items_center()
                .child(style::group_label(started, cx).text_color(color))
                .child(
                    style::digits(won.to_string(), cx)
                        .heading_text()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(style::note("rounds won", cx)),
        )
}

fn team_lines(replay: &Replay, team: Team) -> Vec<(&PlayerFact, &ScoreLine)> {
    let players = replay.open().players.iter();
    let mut lines: Vec<_> = players
        .zip(replay.scoreboard())
        .filter(|(player, _)| player.team == team)
        .collect();
    lines.sort_by_key(|(_, line)| std::cmp::Reverse((line.kills, line.damage)));
    lines
}

fn number(text: String, cx: &App) -> Div {
    style::digits(text, cx)
        .w(px(NUMBER_WIDTH))
        .flex_none()
        .small_text()
        .text_right()
}

fn title_row(cx: &App) -> Div {
    let row = style::row()
        .w_full()
        .px(space::S16)
        .py(space::S8)
        .border_b_1()
        .border_color(style::line_color(cx))
        .child(div().flex_1().child(style::group_label("Player", cx)));
    COLUMNS.into_iter().fold(row, |row, title| {
        row.child(
            div()
                .w(px(NUMBER_WIDTH))
                .flex_none()
                .flex()
                .justify_end()
                .child(style::group_label(title, cx)),
        )
    })
}

fn player_row(
    player: &PlayerFact,
    (line, peeks): (&ScoreLine, [u32; 3]),
    mine: bool,
    cx: &App,
) -> Div {
    let you = mine.then(|| style::group_label("You", cx).text_color(style::text_color(cx)));
    let name = style::row()
        .flex_1()
        .min_w_0()
        .gap(space::S8)
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(player.name.clone()),
        )
        .children(you);
    let percent = |share: f32| format!("{:.0}", share * 100.0);
    let numbers = [
        line.kills.to_string(),
        line.deaths.to_string(),
        line.assists.to_string(),
        format!("{:.1}", line.adr()),
        percent(line.headshot_share()),
        percent(line.kast_share()),
        peeks[0].to_string(),
        peeks[1].to_string(),
        peeks[2].to_string(),
    ];
    let row = style::row()
        .w_full()
        .px(space::S16)
        .py(space::S8)
        .border_b_1()
        .border_color(style::line_color(cx))
        .child(name);
    let row = if mine {
        row.bg(style::tint_color(cx))
    } else {
        row
    };
    numbers
        .into_iter()
        .fold(row, |row, text| row.child(number(text, cx)))
}
