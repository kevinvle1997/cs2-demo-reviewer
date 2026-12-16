//! The scoreboard counted from scripted kills and hits: who gets a kill,
//! what a hit is worth, and which rounds count for KAST.

use csmango_engine::{
    DamageFact, KillFact, PlayerFact, PlayerSlot, RoundFact, ScoreFacts, ScoreLine, Side, SteamId,
    Team, Tick, scoreboard,
};

/// Slots 0 and 1 are team A, slots 2 and 3 team B.
fn players() -> Vec<PlayerFact> {
    (0..4u8)
        .map(|slot| PlayerFact {
            slot: PlayerSlot(slot),
            steam_id: SteamId(u64::from(slot) + 1),
            name: format!("player {slot}"),
            team: if slot < 2 { Team::A } else { Team::B },
        })
        .collect()
}

/// Round `number` runs for a thousand ticks from `number` thousand.
fn round(number: u16, lineup: u16) -> RoundFact {
    let start = i32::from(number) * 1000;
    RoundFact {
        number,
        start: Tick(start),
        freeze_end: Tick(start + 100),
        end: Tick(start + 900),
        last: Tick(start + 999),
        winner: Side::T,
        t_team: Team::A,
        lineup,
        reason: "t_killed".to_owned(),
    }
}

fn kill(tick: i32, attacker: u8, victim: u8) -> KillFact {
    KillFact {
        round: u16::try_from(tick / 1000).expect("a small tick"),
        tick: Tick(tick),
        victim: PlayerSlot(victim),
        attacker: Some(PlayerSlot(attacker)),
        assister: None,
        weapon: "ak47".to_owned(),
        headshot: false,
        flash_assist: false,
    }
}

/// A hit for `health_damage` that leaves the victim on `health_left`.
fn hit(tick: i32, pair: (u8, u8), health: (u16, u8)) -> DamageFact {
    DamageFact {
        round: u16::try_from(tick / 1000).expect("a small tick"),
        tick: Tick(tick),
        victim: PlayerSlot(pair.1),
        attacker: Some(PlayerSlot(pair.0)),
        weapon: "ak47".to_owned(),
        health_damage: health.0,
        armor_damage: 0,
        hit_group: "chest".to_owned(),
        health_left: health.1,
    }
}

struct Script {
    rounds: Vec<RoundFact>,
    kills: Vec<KillFact>,
    damages: Vec<DamageFact>,
}

fn lines(script: &Script) -> Vec<ScoreLine> {
    let players = players();
    scoreboard(ScoreFacts {
        players: &players,
        rounds: &script.rounds,
        kills: &script.kills,
        damages: &script.damages,
    })
}

fn one_round(kills: Vec<KillFact>) -> Script {
    Script {
        rounds: vec![round(1, 0b1111)],
        kills,
        damages: Vec::new(),
    }
}

#[test]
fn a_kill_counts_for_the_killer_and_a_death_for_the_victim() {
    let mut headshot = kill(1200, 0, 2);
    headshot.headshot = true;
    let lines = lines(&one_round(vec![headshot, kill(1300, 0, 3)]));
    assert_eq!(lines[0].kills, 2, "slot 0 killed both enemies");
    assert_eq!(lines[0].headshots, 1, "one of the two was a headshot");
    assert_eq!(lines[0].multi_kill_rounds, 1, "two kills in one round");
    assert!(
        (lines[0].headshot_share() - 0.5).abs() < 0.001,
        "half the kills were headshots"
    );
    assert_eq!(lines[2].deaths, 1, "slot 2 died once");
    assert_eq!(lines[3].deaths, 1, "slot 3 died once");
    assert_eq!(lines[1].kills, 0, "slot 1 did nothing");
}

#[test]
fn killing_a_teammate_or_oneself_is_a_death_and_no_kill() {
    let lines = lines(&one_round(vec![kill(1200, 0, 1), kill(1300, 2, 2)]));
    assert_eq!(lines[0].kills, 0, "a teammate killed is no kill");
    assert_eq!(lines[1].deaths, 1, "the teammate still died");
    assert_eq!(lines[2].kills, 0, "a fall is no kill");
    assert_eq!(lines[2].deaths, 1, "the fall is a death");
}

#[test]
fn a_flash_assist_is_counted_apart_from_an_assist() {
    let mut helped = kill(1200, 0, 2);
    helped.assister = Some(PlayerSlot(1));
    let mut flashed = kill(1300, 0, 3);
    flashed.assister = Some(PlayerSlot(1));
    flashed.flash_assist = true;
    let lines = lines(&one_round(vec![helped, flashed]));
    assert_eq!(lines[1].assists, 1, "one kill was helped by damage");
    assert_eq!(lines[1].flash_assists, 1, "the other by a flash");
}

#[test]
fn a_hit_counts_for_no_more_than_the_victim_had_left() {
    let script = Script {
        rounds: vec![round(1, 0b1111), round(2, 0b1111)],
        kills: Vec::new(),
        damages: vec![
            hit(1200, (0, 2), (60, 40)),
            hit(1300, (0, 2), (110, 0)),
            hit(1400, (0, 1), (50, 50)),
            hit(2200, (0, 2), (450, 0)),
        ],
    };
    let lines = lines(&script);
    assert_eq!(
        lines[0].damage, 200,
        "60 and the 40 left in round one, a full 100 in round two, and nothing for the teammate"
    );
    assert!(
        (lines[0].adr() - 100.0).abs() < 0.001,
        "200 damage over two rounds"
    );
}

#[test]
fn a_death_is_traded_when_the_killer_dies_to_the_team_inside_five_seconds() {
    let traded = one_round(vec![kill(1200, 2, 0), kill(1200 + 320, 1, 2)]);
    assert_eq!(
        lines(&traded)[0].kast_rounds,
        1,
        "slot 0 died and was traded five seconds later"
    );
    let late = one_round(vec![kill(1200, 2, 0), kill(1200 + 321, 1, 2)]);
    assert_eq!(
        lines(&late)[0].kast_rounds,
        0,
        "one tick past five seconds is no trade"
    );
}

#[test]
fn a_round_counts_for_kast_with_a_kill_an_assist_a_survival_or_a_trade() {
    let mut assisted = kill(1200, 0, 2);
    assisted.assister = Some(PlayerSlot(1));
    let mut flashed = kill(2200, 0, 2);
    flashed.assister = Some(PlayerSlot(1));
    flashed.flash_assist = true;
    let script = Script {
        rounds: vec![round(1, 0b1111), round(2, 0b1111)],
        kills: vec![assisted, kill(1300, 3, 1), flashed, kill(2300, 3, 1)],
        damages: Vec::new(),
    };
    let lines = lines(&script);
    assert_eq!(lines[0].kast_rounds, 2, "slot 0 killed in both rounds");
    assert_eq!(
        lines[1].kast_rounds, 1,
        "slot 1 died in both: the assist counts, the flash assist alone does not"
    );
    assert_eq!(lines[3].kast_rounds, 2, "slot 3 survived both rounds");
    assert_eq!(lines[2].kast_rounds, 0, "slot 2 died untraded in both");
    assert!(
        (lines[1].kast_share() - 0.5).abs() < 0.001,
        "one round of two"
    );
}

#[test]
fn a_round_a_player_was_not_in_is_not_counted_for_them() {
    let script = Script {
        rounds: vec![round(1, 0b1111), round(2, 0b0111)],
        kills: Vec::new(),
        damages: Vec::new(),
    };
    let lines = lines(&script);
    assert_eq!(lines[0].rounds, 2, "slot 0 played both rounds");
    assert_eq!(lines[3].rounds, 1, "slot 3 left before round two");
    assert_eq!(lines[3].kast_rounds, 1, "and survived the one it played");
}
