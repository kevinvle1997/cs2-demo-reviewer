mod common;

use common::{add_a_flash, bomb, facts_of, two_round_demo};
use csmango_engine::{
    BombMoment, DecodedBlind, DecodedDamage, DecodedDemo, DecodedGrenadeEvent, DecodedPurchase,
    DecodedShot, EventFacts, GrenadeFact, GrenadeKind, GrenadeMoment, PlayerSlot, Site, SteamId,
    Tick,
};

fn damage(tick: i32, victim: u64) -> DecodedDamage {
    DecodedDamage {
        tick: Tick(tick),
        victim: SteamId(victim),
        attacker: Some(SteamId(2)),
        weapon: "ak47".to_owned(),
        health_damage: 27,
        armor_damage: 5,
        hit_group: "chest".to_owned(),
        health_left: 73,
    }
}

fn seen(demo: &mut DecodedDemo, tick: i32, grenade: (i32, GrenadeKind, u64)) {
    let (entity, kind, thrower) = grenade;
    let rows = &mut demo.projectiles;
    rows.tick.push(Tick(tick));
    rows.entity.push(entity);
    rows.kind.push(kind);
    rows.thrower.push(SteamId(thrower));
    rows.x
        .push(f32::from(i16::try_from(tick).expect("a small tick")));
    rows.y.push(0.0);
    rows.z.push(0.0);
}

fn grenade_event(
    tick: i32,
    grenade: (i32, GrenadeKind, u64),
    moment: GrenadeMoment,
) -> DecodedGrenadeEvent {
    let (entity, kind, thrower) = grenade;
    DecodedGrenadeEvent {
        tick: Tick(tick),
        kind,
        moment,
        entity,
        thrower: Some(SteamId(thrower)),
        x: 500.0,
        y: 600.0,
        z: 700.0,
    }
}

fn events_of(demo: DecodedDemo) -> EventFacts {
    facts_of(demo).expect("the demo is sound").events
}

fn grenades_of(demo: DecodedDemo) -> (Vec<GrenadeFact>, Vec<i32>) {
    let events = events_of(demo);
    let path_ticks = events.paths.tick.iter().map(|tick| tick.0).collect();
    (events.grenades, path_ticks)
}

#[test]
fn what_happens_in_a_round_gets_its_round_and_its_players_slots() {
    let mut demo = two_round_demo();
    demo.events.damages = vec![damage(120, 3), damage(175, 4)];
    let events = events_of(demo);
    let hits: Vec<(u16, PlayerSlot, Option<PlayerSlot>)> = events
        .damages
        .iter()
        .map(|hit| (hit.round, hit.victim, hit.attacker))
        .collect();
    assert_eq!(
        hits,
        [
            (1, PlayerSlot(2), Some(PlayerSlot(1))),
            (2, PlayerSlot(3), Some(PlayerSlot(1)))
        ],
        "each hit in its round, with slots for Steam IDs"
    );
    assert_eq!(
        events.damages[0].health_left, 73,
        "the hit's own numbers are kept"
    );
}

#[test]
fn shots_blinds_and_purchases_get_their_rounds_and_slots_too() {
    let mut demo = two_round_demo();
    demo.events.shots = vec![DecodedShot {
        tick: Tick(119),
        shooter: SteamId(2),
        weapon: "weapon_ak47".to_owned(),
        bullet: None,
    }];
    demo.events.blinds = vec![DecodedBlind {
        tick: Tick(125),
        victim: SteamId(3),
        attacker: Some(SteamId(1)),
        seconds: 2.5,
    }];
    demo.events.purchases = vec![DecodedPurchase {
        tick: Tick(155),
        buyer: SteamId(1),
        item: "AK-47".to_owned(),
        cost: 2700,
        sold: false,
    }];
    let events = events_of(demo);
    assert_eq!(events.shots[0].shooter, PlayerSlot(1), "the shooter's slot");
    assert_eq!(
        events.blinds[0].attacker,
        Some(PlayerSlot(0)),
        "who threw the flash"
    );
    assert_eq!(
        events.purchases[0].round, 2,
        "bought in round 2's freeze time"
    );
}

struct Flashed {
    steam_id: usize,
    from: i32,
    seconds: f32,
}

/// Flash time from `from` to round 1's end, in the two-round demo, whose
/// samples run four players to a tick from 1.
fn flashed(demo: &mut DecodedDemo, flashed: &Flashed) {
    let players = 4;
    for tick in flashed.from..=140 {
        let first_of_tick = usize::try_from((tick - 1) * players).expect("a tick from 1");
        demo.samples.flash_seconds[first_of_tick + flashed.steam_id - 1] = flashed.seconds;
    }
}

#[test]
fn a_demo_with_no_blind_events_tells_its_blinds_by_flash_time_rising_as_a_flash_goes_off() {
    let mut demo = two_round_demo();
    add_a_flash(&mut demo);
    // The flash of Steam ID 1 goes off at tick 115. Steam ID 4 is flashed
    // by it, and Steam ID 3 already was and stays as blind.
    let by_the_flash = Flashed {
        steam_id: 4,
        from: 115,
        seconds: 2.5,
    };
    let before_it = Flashed {
        steam_id: 3,
        from: 105,
        seconds: 1.5,
    };
    flashed(&mut demo, &by_the_flash);
    flashed(&mut demo, &before_it);
    let events = events_of(demo);
    let blinds: Vec<(i32, u8, Option<u8>, f32)> = events
        .blinds
        .iter()
        .map(|blind| {
            let attacker = blind.attacker.map(|slot| slot.0);
            (blind.tick.0, blind.victim.0, attacker, blind.seconds)
        })
        .collect();
    assert_eq!(
        blinds,
        [(115, 3, Some(0), 2.5)],
        "slot 3 was blinded by slot 0's flash, and slot 2's flash time began with no flash"
    );
}

#[test]
fn what_happens_outside_every_round_or_to_a_stranger_is_left_out() {
    let mut demo = two_round_demo();
    demo.events.damages = vec![damage(50, 3), damage(120, 77), damage(121, 3)];
    demo.events.damages[2].attacker = Some(SteamId(77));
    let events = events_of(demo);
    assert_eq!(
        events.damages.len(),
        1,
        "warm-up and a victim nobody knows are dropped"
    );
    assert_eq!(
        events.damages[0].attacker, None,
        "an attacker nobody knows is the world"
    );
}

#[test]
fn a_grenade_is_its_rows_up_to_the_tick_it_went_off() {
    let mut demo = two_round_demo();
    let flash = (7, GrenadeKind::Flash, 2);
    for tick in 112..=118 {
        seen(&mut demo, tick, flash);
    }
    demo.events.grenades = vec![grenade_event(115, flash, GrenadeMoment::Effect)];
    let (grenades, path_ticks) = grenades_of(demo);
    assert_eq!(grenades.len(), 1, "one grenade");
    let grenade = &grenades[0];
    assert_eq!(
        (grenade.round, grenade.kind, grenade.thrower),
        (1, GrenadeKind::Flash, Some(PlayerSlot(1))),
        "its round, kind and thrower"
    );
    assert_eq!(
        (grenade.thrown, grenade.effect, grenade.ended),
        (Tick(112), Some(Tick(115)), None),
        "thrown when first seen, and it went off when the demo says"
    );
    assert_eq!(
        (grenade.x, grenade.y, grenade.z),
        (500.0, 600.0, 700.0),
        "it went off where the event says"
    );
    assert_eq!(
        path_ticks,
        [112, 113, 114, 115],
        "what lay still afterwards is not kept"
    );
    assert_eq!(
        (grenade.path_start, grenade.path_rows),
        (0, 4),
        "the grenade names its rows"
    );
}

#[test]
fn an_entity_number_used_again_is_another_grenade() {
    let mut demo = two_round_demo();
    let flash = (7, GrenadeKind::Flash, 2);
    let smoke = (7, GrenadeKind::Smoke, 3);
    for tick in 112..=114 {
        seen(&mut demo, tick, flash);
    }
    for tick in 160..=170 {
        seen(&mut demo, tick, smoke);
    }
    demo.events.grenades = vec![
        grenade_event(165, smoke, GrenadeMoment::Effect),
        grenade_event(200, smoke, GrenadeMoment::Ended),
    ];
    let (grenades, _) = grenades_of(demo);
    let kinds: Vec<(u16, GrenadeKind)> = grenades
        .iter()
        .map(|grenade| (grenade.round, grenade.kind))
        .collect();
    assert_eq!(
        kinds,
        [(1, GrenadeKind::Flash), (2, GrenadeKind::Smoke)],
        "two grenades, in the order they were thrown"
    );
    assert_eq!(grenades[0].effect, None, "the first never went off");
    assert_eq!(grenades[0].x, 114.0, "so it is where it was last seen");
    assert_eq!(
        (grenades[1].effect, grenades[1].ended),
        (Some(Tick(165)), Some(Tick(200))),
        "the smoke's events belong to the second"
    );
    assert_eq!(
        (grenades[1].path_start, grenades[1].path_rows),
        (3, 6),
        "its rows follow the first grenade's"
    );
}

#[test]
fn a_fire_belongs_to_the_grenade_its_thrower_just_threw() {
    let mut demo = two_round_demo();
    let molotov = (9, GrenadeKind::Fire, 1);
    let fire = (30, GrenadeKind::Fire, 1);
    for tick in 120..=124 {
        seen(&mut demo, tick, molotov);
    }
    demo.events.grenades = vec![
        grenade_event(126, fire, GrenadeMoment::Effect),
        grenade_event(139, fire, GrenadeMoment::Ended),
    ];
    let (grenades, path_ticks) = grenades_of(demo);
    assert_eq!(grenades.len(), 1, "the grenade and its fire are one thing");
    assert_eq!(
        (grenades[0].thrown, grenades[0].effect, grenades[0].ended),
        (Tick(120), Some(Tick(126)), Some(Tick(139))),
        "thrown, lit and burnt out"
    );
    assert_eq!(path_ticks.len(), 5, "its whole flight is kept");
}

#[test]
fn a_fire_number_used_again_ends_the_fire_that_still_burns() {
    let mut demo = two_round_demo();
    let (first, second) = ((9, GrenadeKind::Fire, 1), (11, GrenadeKind::Fire, 2));
    let fire = |thrower| (30, GrenadeKind::Fire, thrower);
    for tick in 110..=112 {
        seen(&mut demo, tick, first);
    }
    for tick in 125..=127 {
        seen(&mut demo, tick, second);
    }
    demo.events.grenades = vec![
        grenade_event(113, fire(1), GrenadeMoment::Effect),
        grenade_event(120, fire(1), GrenadeMoment::Ended),
        grenade_event(128, fire(2), GrenadeMoment::Effect),
        grenade_event(140, fire(2), GrenadeMoment::Ended),
    ];
    let (grenades, _) = grenades_of(demo);
    let lives: Vec<(Option<Tick>, Option<Tick>)> = grenades
        .iter()
        .map(|grenade| (grenade.effect, grenade.ended))
        .collect();
    assert_eq!(
        lives,
        [
            (Some(Tick(113)), Some(Tick(120))),
            (Some(Tick(128)), Some(Tick(140)))
        ],
        "each fire ends once, at its own end"
    );
}

#[test]
fn a_grenade_never_seen_in_the_air_still_went_off() {
    let mut demo = two_round_demo();
    let he = (44, GrenadeKind::He, 4);
    demo.events.grenades = vec![
        grenade_event(180, he, GrenadeMoment::Effect),
        grenade_event(50, he, GrenadeMoment::Effect),
    ];
    let (grenades, path_ticks) = grenades_of(demo);
    assert_eq!(
        grenades.len(),
        1,
        "the one in a round, not the one in warm-up"
    );
    assert_eq!(
        (grenades[0].thrown, grenades[0].effect, grenades[0].thrower),
        (Tick(180), Some(Tick(180)), Some(PlayerSlot(3))),
        "it is known from the moment it went off"
    );
    assert_eq!(path_ticks, [180], "with one point for a path");
}

fn stand_on_site_b(demo: &mut DecodedDemo, steam_id: u64, from: i32) {
    let site_b = demo.samples.name_index("BombsiteB");
    for row in 0..demo.samples.tick.len() {
        let there =
            demo.samples.steam_id[row] == SteamId(steam_id) && demo.samples.tick[row].0 >= from;
        if there {
            demo.samples.place[row] = site_b;
        }
    }
}

#[test]
fn the_bomb_is_where_its_carrier_stands_and_its_site_is_where_it_is_planted() {
    let mut demo = two_round_demo();
    stand_on_site_b(&mut demo, 1, 125);
    demo.events.bomb = vec![
        bomb(100, BombMoment::PickedUp, 1),
        bomb(125, BombMoment::PlantStarted, 1),
        bomb(130, BombMoment::Planted, 1),
        bomb(138, BombMoment::Defused, 3),
        bomb(160, BombMoment::PickedUp, 2),
    ];
    let events = events_of(demo);
    let sites: Vec<(u16, BombMoment, Option<Site>)> = events
        .bomb
        .iter()
        .map(|event| (event.round, event.moment, event.site))
        .collect();
    assert_eq!(
        sites,
        [
            (1, BombMoment::PickedUp, None),
            (1, BombMoment::PlantStarted, Some(Site::B)),
            (1, BombMoment::Planted, Some(Site::B)),
            (1, BombMoment::Defused, Some(Site::B)),
            (2, BombMoment::PickedUp, None),
        ],
        "the site is known from the plant on, and a new round starts without one"
    );
    assert_eq!(
        (events.bomb[2].x, events.bomb[2].y),
        (1.0, 130.0),
        "the planted bomb is where the planter stood"
    );
    assert_eq!(
        (events.bomb[3].x, events.bomb[3].y),
        (1.0, 130.0),
        "a planted bomb stays where it is, whoever defuses it"
    );
}

#[test]
fn a_round_knows_who_was_in_it_when_it_went_live() {
    let mut demo = two_round_demo();
    for row in 0..demo.samples.tick.len() {
        let gone = demo.samples.steam_id[row] == SteamId(4) && demo.samples.tick[row].0 >= 150;
        if gone {
            demo.samples.presence[row] = csmango_engine::Presence::Absent;
        }
    }
    let facts = facts_of(demo).expect("the demo is sound");
    assert_eq!(facts.rounds[0].lineup, 0b1111, "all four play round 1");
    assert_eq!(
        facts.rounds[1].lineup, 0b0111,
        "slot 3 has left before round 2"
    );
    assert!(
        facts.rounds[1].played(PlayerSlot(2)) && !facts.rounds[1].played(PlayerSlot(3)),
        "asked player by player"
    );
}
