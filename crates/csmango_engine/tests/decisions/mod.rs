//! The decision rules against rounds written out by hand: deaths while
//! blind or with grenades left, buys, the bomb's clock and what was in
//! hand at a death. Most of these read the demo's own events, so each
//! scenario brings the demo it needs.

use csmango_engine::{
    BombMoment, DecodedBlind, DecodedBombEvent, DecodedDemo, DecodedGrenadeEvent, DecodedPurchase,
    Flag, Gear, GrenadeKind, GrenadeMoment, PlayerSlot, RoundEventKind, Side, SteamId, Tick,
    WeaponClass,
};

use super::common::{event, samples, two_round_demo};
use super::{Scenario, death, scenario};

/// The two-round demo with slot 0 blinded at tick 112 for `seconds`.
fn blinded_for(seconds: f32, at: i32) -> DecodedDemo {
    let mut demo = two_round_demo();
    demo.events.blinds.push(DecodedBlind {
        tick: Tick(at),
        victim: SteamId(1),
        attacker: Some(SteamId(3)),
        seconds,
    });
    demo
}

fn died_flashed_scenarios() -> Vec<Scenario> {
    // The death is at tick 120: 8 ticks after the flash, an eighth of a second.
    let flashed = |what, demo| {
        scenario("died_flashed", what)
            .deaths(vec![death()])
            .demo(demo)
    };
    vec![
        flashed("half a second of the blind left", blinded_for(0.625, 112))
            .under("blind_left_seconds"),
        flashed("a little more of it left", blinded_for(0.65, 112))
            .flagged(Flag::DiedFlashed)
            .over("blind_left_seconds"),
        flashed("flashed after the death", blinded_for(3.0, 121)),
        scenario("died_flashed", "flashed, and nobody died").demo(blinded_for(3.0, 112)),
    ]
}

/// The two-round demo with slot 0 buying `items` before the death.
fn bought(items: &[&str]) -> DecodedDemo {
    let mut demo = two_round_demo();
    buys_at(&mut demo, (105, items));
    demo
}

/// Slot 0 buying `items` at one tick.
fn buys_at(demo: &mut DecodedDemo, (tick, items): (i32, &[&str])) {
    demo.events
        .purchases
        .extend(items.iter().map(|item| DecodedPurchase {
            tick: Tick(tick),
            buyer: SteamId(1),
            item: (*item).to_owned(),
            cost: 200,
            sold: false,
        }));
}

/// A flash slot 0 threw, seen from tick 112 and going off at 115.
fn throws_a_flash(demo: &mut DecodedDemo) {
    for tick in 112..=115 {
        demo.projectiles.tick.push(Tick(tick));
        demo.projectiles.entity.push(9);
        demo.projectiles.kind.push(GrenadeKind::Flash);
        demo.projectiles.thrower.push(SteamId(1));
        demo.projectiles.x.push(0.0);
        demo.projectiles.y.push(0.0);
        demo.projectiles.z.push(0.0);
    }
    demo.events.grenades.push(DecodedGrenadeEvent {
        tick: Tick(115),
        kind: GrenadeKind::Flash,
        moment: GrenadeMoment::Effect,
        entity: 9,
        thrower: Some(SteamId(1)),
        x: 0.0,
        y: 0.0,
        z: 0.0,
    });
}

fn unused_utility_scenarios() -> Vec<Scenario> {
    let unused = |what, demo| {
        scenario("unused_utility", what)
            .deaths(vec![death()])
            .demo(demo)
    };
    let mut one_thrown = bought(&["Flashbang", "Flashbang"]);
    throws_a_flash(&mut one_thrown);
    // The parser reports a player's buys again later in the round; the
    // flash already thrown must not come back as one still held.
    let mut told_again = bought(&["Flashbang", "Smoke Grenade"]);
    throws_a_flash(&mut told_again);
    buys_at(&mut told_again, (119, &["Flashbang", "Smoke Grenade"]));
    vec![
        unused(
            "two flashes bought, none thrown",
            bought(&["Flashbang", "Flashbang"]),
        )
        .flagged(Flag::DiedWithUtility)
        .over("unused_grenades"),
        unused("a smoke bought, not thrown", bought(&["Smoke Grenade"])).under("unused_grenades"),
        unused("two flashes bought, one thrown", one_thrown),
        unused("a flash thrown, a smoke kept, both told again", told_again),
        unused(
            "a rifle and armor bought",
            bought(&["AK-47", "Kevlar Vest"]),
        ),
    ]
}

/// One player's gear in round 2, the first round past the pistol round.
fn gear(slot: u8, best: Option<WeaponClass>, spent: i32) -> Gear {
    Gear {
        round: 2,
        slot: PlayerSlot(slot),
        side: Side::T,
        best,
        spent,
        armor: Some(100),
        rifle_bought: None,
    }
}

/// Slot 0's gear and four teammates holding `theirs`.
fn team(mine: Gear, theirs: Option<WeaponClass>) -> Vec<Gear> {
    let mut all = vec![mine];
    all.extend((1..=4).map(|slot| gear(slot, theirs, 0)));
    all
}

fn forced_alone_scenarios() -> Vec<Scenario> {
    let buys = |what, gear| scenario("bad_buy", what).gear(gear);
    let pistols = |spent| team(gear(0, Some(WeaponClass::Rifle), spent), None);
    let on_round = |round| Gear {
        round,
        ..gear(0, Some(WeaponClass::Rifle), 3000)
    };
    vec![
        buys("a rifle and armor while the team saves", pistols(2500))
            .flagged(Flag::ForcedAlone)
            .over("forced_spend"),
        buys("a dollar less", pistols(2499)).under("forced_spend"),
        buys(
            "the team forces too",
            team(
                gear(0, Some(WeaponClass::Rifle), 3000),
                Some(WeaponClass::Smg),
            ),
        ),
        buys("the pistol round", vec![on_round(1)]),
    ]
}

fn rifle_without_armor_scenarios() -> Vec<Scenario> {
    let buys = |what, gear| scenario("bad_buy", what).gear(gear);
    let rifle = |armor| Gear {
        armor,
        rifle_bought: Some("AK-47".to_owned()),
        ..gear(0, Some(WeaponClass::Rifle), 2700)
    };
    let full_buy = |mine| team(mine, Some(WeaponClass::Rifle));
    vec![
        buys("an AK and no armor", full_buy(rifle(Some(0)))).flagged(Flag::RifleWithoutArmor),
        buys("an AK and armor", full_buy(rifle(Some(100)))),
        buys("dead before buying ended", full_buy(rifle(None))),
    ]
}

/// A demo of one long round, from tick 100 to 2700, ended for `reason`.
fn long_round(reason: &str) -> DecodedDemo {
    let mut demo = two_round_demo();
    demo.round_events = vec![
        event(100, 0, RoundEventKind::Start),
        event(110, 0, RoundEventKind::FreezeEnd),
        event(
            2700,
            1,
            RoundEventKind::End {
                winner: Some(Side::Ct),
                reason: reason.to_owned(),
            },
        ),
        event(2710, 1, RoundEventKind::OfficiallyEnded),
    ];
    demo.kills.clear();
    demo.samples = samples(1..=2720);
    demo
}

fn bomb(tick: i32, moment: BombMoment, player: u64) -> DecodedBombEvent {
    DecodedBombEvent {
        tick: Tick(tick),
        moment,
        player: Some(SteamId(player)),
    }
}

/// The bomb planted at tick 120, and a defuse begun `seconds` later by
/// slot 2, with a kit or not.
fn defused_after(seconds: i32, kit: bool) -> DecodedDemo {
    let mut demo = long_round("bomb_exploded");
    let started = 120 + seconds * 64;
    demo.events.bomb = vec![
        bomb(120, BombMoment::Planted, 1),
        bomb(started, BombMoment::DefuseStarted, 3),
    ];
    let rows = demo.samples.steam_id.iter().enumerate();
    let defuser: Vec<usize> = rows
        .filter(|(_, steam_id)| **steam_id == SteamId(3))
        .map(|(row, _)| row)
        .collect();
    for row in defuser {
        if let Some(has) = demo.samples.defuser.get_mut(row) {
            *has = kit;
        }
    }
    demo
}

fn defuse_scenarios() -> Vec<Scenario> {
    let clock = |what, demo| scenario("bomb_clock", what).demo(demo);
    vec![
        clock(
            "a defuse with no kit and 9 seconds left",
            defused_after(31, false),
        )
        .flagged(Flag::DefuseTooLate),
        clock("with 11 seconds left", defused_after(29, false)),
        clock("with a kit and 9 seconds left", defused_after(31, true)),
    ]
}

fn lost_on_time_scenarios() -> Vec<Scenario> {
    let clock = |what, demo| scenario("bomb_clock", what).demo(demo);
    let mut planted = long_round("time_ran_out");
    planted.events.bomb = vec![bomb(120, BombMoment::Planted, 1)];
    vec![
        clock(
            "both terrorists alive when time ran out",
            long_round("time_ran_out"),
        )
        .flagged_each(vec![Flag::LostOnTime, Flag::LostOnTime])
        .over("alive_on_time"),
        clock("one of them alive", long_round("time_ran_out"))
            .deaths(vec![death()])
            .under("alive_on_time"),
        clock("the round ended on kills", long_round("t_killed")),
        clock("the bomb was down", planted),
    ]
}

/// The two-round demo with slot 0 holding `weapon` at every tick.
fn holding(weapon: &str) -> DecodedDemo {
    let mut demo = two_round_demo();
    let index = demo.samples.name_index(weapon);
    let rows = demo
        .samples
        .steam_id
        .iter()
        .zip(demo.samples.weapon.iter_mut());
    for (steam_id, held) in rows {
        if *steam_id == SteamId(1) {
            *held = index;
        }
    }
    demo
}

fn off_guard_scenarios() -> Vec<Scenario> {
    let held = |what, demo| scenario("off_guard", what).deaths(vec![death()]).demo(demo);
    vec![
        held("a flashbang in hand", holding("Flashbang")).flagged(Flag::DiedGrenadeOut),
        held("a rifle in hand", holding("AK-47")),
    ]
}

pub(crate) fn scenarios() -> Vec<Scenario> {
    let mut all = died_flashed_scenarios();
    all.extend(unused_utility_scenarios());
    all.extend(forced_alone_scenarios());
    all.extend(rifle_without_armor_scenarios());
    all.extend(defuse_scenarios());
    all.extend(lost_on_time_scenarios());
    all.extend(off_guard_scenarios());
    all
}
