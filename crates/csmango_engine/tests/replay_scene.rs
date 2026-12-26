mod common;

use common::{UNMOVED, facts_of, two_round_demo};
use csmango_engine::{
    DecodedDemo, DrawList, MapProjection, Presence, RadarPos, ReplayScene, RoundTicks, ScreenPos,
    Side, SteamId, Tick, fill_replay_draw_list, lower_level_top, map_projection,
    projection_fitting, radar_pos,
};

/// One world unit is one pixel, and world y 200 is the image's top edge.
const PLAIN: MapProjection = MapProjection {
    left: 0.0,
    top: 200.0,
    units_per_pixel: 1.0,
};

fn round_one(change: impl FnOnce(&mut DecodedDemo)) -> RoundTicks {
    let mut demo = two_round_demo();
    change(&mut demo);
    let facts = facts_of(demo).expect("the demo is sound");
    facts.ticks[0].clone()
}

fn drawn(ticks: &RoundTicks, tick: f64) -> DrawList {
    drawn_with_floors(ticks, tick, None)
}

fn drawn_with_floors(ticks: &RoundTicks, tick: f64, lower_level_top: Option<f32>) -> DrawList {
    let scene = ReplayScene {
        ticks,
        tick,
        projection: &PLAIN,
        view: &UNMOVED,
        lower_level_top,
    };
    let mut list = DrawList::default();
    fill_replay_draw_list(&scene, &mut list);
    list
}

fn for_rows_of(demo: &mut DecodedDemo, steam_id: u64, change: impl Fn(&mut DecodedDemo, usize)) {
    for row in 0..demo.samples.tick.len() {
        let theirs = demo.samples.steam_id[row] == SteamId(steam_id);
        if theirs && demo.samples.tick[row] >= Tick(115) {
            change(demo, row);
        }
    }
}

#[test]
fn a_map_position_lands_on_its_radar_image_by_the_games_own_numbers() {
    let mirage = map_projection("de_mirage").expect("Mirage is in the table");
    assert_eq!(
        radar_pos(-3230.0, 1713.0, &mirage),
        RadarPos { x: 0.0, y: 0.0 },
        "the overview's corner is the image's top left"
    );
    assert_eq!(
        radar_pos(-3230.0 + 5120.0, 1713.0 - 5120.0, &mirage),
        RadarPos {
            x: 1024.0,
            y: 1024.0
        },
        "1024 pixels of 5 units each further east and south is the bottom right"
    );
    assert_eq!(map_projection("de_not_a_map"), None, "an unknown map");
}

#[test]
fn a_map_without_numbers_is_fitted_around_where_the_players_stood() {
    let ticks = round_one(|_| {});
    let fitted = projection_fitting(&ticks).expect("players stood somewhere");
    // x runs from 1 to 4 and y from 100 to 149 in round 1.
    let center = radar_pos(2.5, 124.5, &fitted);
    assert!(
        (center.x - 512.0).abs() < 0.01 && (center.y - 512.0).abs() < 0.01,
        "the middle of where they stood is the middle of the image, got {center:?}"
    );
    let north_edge = radar_pos(2.5, 149.0, &fitted);
    assert!(
        (north_edge.y - 1024.0 * 0.08).abs() < 0.01,
        "the furthest point sits one margin inside the image, got {north_edge:?}"
    );
}

#[test]
fn between_two_ticks_a_player_stands_part_of_the_way() {
    let list = drawn(&round_one(|_| {}), 120.5);
    assert_eq!(list.dots.len(), 4, "four players are in the round");
    let first = list.dots[0];
    assert_eq!(
        first.center,
        ScreenPos { x: 1.0, y: 79.5 },
        "x is the Steam ID, and y 120.5 lies 79.5 below the top edge at 200"
    );
    assert_eq!(first.side, Side::T, "slot 0 plays T");
    assert!(
        first.facing.x.abs() < 1e-6 && first.facing.y == -1.0,
        "a yaw of 90 degrees looks north, which is up, got {:?}",
        first.facing
    );
}

#[test]
fn on_a_map_with_two_floors_a_player_below_the_split_is_drawn_as_on_the_lower_one() {
    let nuke = lower_level_top("de_nuke").expect("Nuke has a lower floor");
    let ticks = round_one(|demo| {
        for_rows_of(demo, 1, |demo, row| demo.samples.z[row] = nuke - 281.0);
        for_rows_of(demo, 2, |demo, row| demo.samples.z[row] = nuke + 79.0);
    });
    let lower_slots = |list: &DrawList| -> Vec<u8> {
        let lower = list.dots.iter().filter(|dot| dot.lower);
        lower.map(|dot| dot.slot.0).collect()
    };
    let on_nuke = drawn_with_floors(&ticks, 120.0, Some(nuke));
    assert_eq!(
        on_nuke.dots.iter().filter(|dot| dot.lower).count(),
        1,
        "B site under A on Nuke is the lower floor, and only the player there is on it: {:?}",
        lower_slots(&on_nuke)
    );
    assert_eq!(
        lower_slots(&drawn(&ticks, 120.0)),
        Vec::<u8>::new(),
        "a map of one floor draws everyone on it"
    );
    assert_eq!(lower_level_top("de_mirage"), None, "Mirage has one floor");
}

#[test]
fn the_dead_are_drawn_first_and_do_not_slide_and_the_absent_are_not_drawn() {
    let ticks = round_one(|demo| {
        for_rows_of(demo, 1, |demo, row| demo.samples.alive[row] = false);
        for_rows_of(demo, 4, |demo, row| {
            demo.samples.presence[row] = Presence::Absent;
        });
    });
    let list = drawn(&ticks, 114.5);
    assert_eq!(list.dots.len(), 4, "everyone is there before tick 115");
    assert_eq!(
        list.dots[0].center.y,
        200.0 - 114.0,
        "a player who is dead on the next tick stays where the last tick had them"
    );
    let later = drawn(&ticks, 120.0);
    let alive: Vec<bool> = later.dots.iter().map(|dot| dot.alive).collect();
    assert_eq!(
        alive,
        [false, true, true],
        "the dead player first, then the two living, and the absent one not at all"
    );
}

#[test]
fn a_moment_outside_the_round_draws_nobody() {
    let list = drawn(&round_one(|_| {}), 5000.0);
    assert_eq!(list.dots, [], "tick 5000 is not in round 1");
}
