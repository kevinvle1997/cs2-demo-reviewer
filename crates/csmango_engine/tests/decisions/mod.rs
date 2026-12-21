use csmango_engine::{
    DecodedBlind, DecodedDemo, DecodedGrenadeEvent, DecodedPurchase, Flag, GrenadeKind,
    GrenadeMoment, SteamId, Tick,
};

use super::common::two_round_demo;
use super::{Scenario, death, scenario};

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

fn bought(items: &[&str]) -> DecodedDemo {
    let mut demo = two_round_demo();
    buys_at(&mut demo, (105, items));
    demo
}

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
    all.extend(off_guard_scenarios());
    all
}
