mod common;

use common::duel::{DEATH, FIRST_SHOT, SEEN_FROM, duel_demo};
use common::{close, facts_of};
use csmango_engine::{
    Aim, Body, GameBuild, Hit, MatchModel, PlayerSlot, RULES, Spot, Tick, UNTUNED, WEAPONS_STAMP,
    WeaponClass, angle_off, angle_off_body, eye, match_joins, rule_stamps, weapon_file_version,
    weapon_table,
};

const ORIGIN: Spot = Spot {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};

fn at(x: f32, y: f32, z: f32) -> Spot {
    Spot { x, y, z }
}

fn looking(pitch: f32, yaw: f32) -> Aim {
    Aim { pitch, yaw }
}

#[test]
fn the_angle_to_a_target_is_measured_from_where_the_aim_points() {
    let ahead = at(100.0, 0.0, 0.0);
    let straight = angle_off(looking(0.0, 0.0), ORIGIN, ahead);
    assert!(close(straight, 0.0), "straight at it, got {straight}");
    let turned = angle_off(looking(0.0, 90.0), ORIGIN, ahead);
    assert!(
        close(turned, 90.0),
        "a quarter turn to the left, got {turned}"
    );
    let below = at(100.0, 0.0, -100.0);
    let down = angle_off(looking(45.0, 0.0), ORIGIN, below);
    assert!(
        close(down, 0.0),
        "pitch is positive looking down, got {down}"
    );
    let nowhere = angle_off(looking(0.0, 0.0), ORIGIN, ORIGIN);
    assert!(close(nowhere, 0.0), "a target at the eye is on it");
}

#[test]
fn a_crouched_player_has_lower_eyes() {
    let standing = eye(ORIGIN, 0);
    let crouched = eye(ORIGIN, 255);
    assert!(close(standing.z, 64.06), "standing, got {}", standing.z);
    assert!(close(crouched.z, 46.04), "crouched, got {}", crouched.z);
}

#[test]
fn the_angle_to_a_body_is_to_the_nearest_point_between_knees_and_head() {
    let enemy = Body {
        feet: at(500.0, 0.0, 0.0),
        duck: 0,
    };
    let from = eye(ORIGIN, 0);
    let at_the_chest = angle_off_body(looking(3.0, 0.0), from, enemy);
    assert!(close(at_the_chest, 0.0), "the chest, got {at_the_chest}");
    let over_the_head = angle_off_body(looking(-5.0, 0.0), from, enemy);
    assert!(close(over_the_head, 5.0), "above, got {over_the_head}");
    let beside = angle_off_body(looking(3.0, 4.0), from, enemy);
    assert!(close(beside, 4.0), "to the side, got {beside}");
}

#[test]
fn a_weapon_files_version_follows_what_it_says_and_not_its_comments() {
    let file = "[[builds]]\nsince = 0\n[builds.guns]\nak47 = { class = \"rifle\", speed = 215 }\n";
    let version = weapon_file_version(file).expect("this is a weapon file");
    assert_eq!(
        weapon_file_version(&format!("# A note.\n{file}")),
        Some(version),
        "a comment says nothing"
    );
    assert_ne!(
        weapon_file_version(&file.replace("215", "214")),
        Some(version),
        "another speed is another table"
    );
    assert_eq!(weapon_file_version("not a table"), None);
}

#[test]
fn stored_flags_are_stamped_with_the_weapon_table_of_this_build() {
    let stamps = rule_stamps(RULES, &UNTUNED);
    let weapons = stamps.iter().find(|stamp| stamp.key == WEAPONS_STAMP);
    assert_eq!(
        weapons.map(|stamp| stamp.version),
        weapon_file_version(include_str!("../data/weapons.toml")),
        "a change to the table makes every stored match's flags again"
    );
}

#[test]
fn the_weapon_table_gives_each_gun_its_class_and_speeds_and_knows_no_knife() {
    let guns = weapon_table(GameBuild(14169));
    let ak = guns.gun("weapon_ak47").expect("the AK is a gun");
    assert_eq!(ak.class, WeaponClass::Rifle, "the AK is a rifle");
    assert!(close(ak.top_speed(false), 215.0), "the AK runs at 215");
    let awp = guns.gun("awp").expect("a name without its prefix is known");
    assert!(close(awp.top_speed(false), 200.0), "the AWP runs at 200");
    assert!(close(awp.top_speed(true), 100.0), "and at 100 scoped");
    assert!(
        close(ak.top_speed(true), 215.0),
        "a gun with no scope keeps its speed"
    );
    assert!(guns.gun("weapon_knife").is_none(), "a knife is no gun");
    assert!(guns.gun("weapon_hegrenade").is_none(), "nor is a grenade");
}

fn model() -> MatchModel {
    let facts = facts_of(duel_demo()).expect("the duel passes the gate");
    match_joins(&facts)
}

#[test]
fn every_bullet_knows_its_speed_its_spray_its_target_and_whether_it_landed() {
    let shots = model().shots;
    let sprays: Vec<(u8, u8)> = shots
        .iter()
        .map(|shot| (shot.shooter.0, shot.spray))
        .collect();
    assert_eq!(
        sprays,
        [(0, 0), (0, 1), (0, 2), (2, 0)],
        "three bullets of one spray, then the answer"
    );
    let first = shots[0];
    assert_eq!(
        first.target,
        Some(PlayerSlot(2)),
        "meant for the enemy ahead"
    );
    assert!(first.off.is_some_and(|off| close(off, 0.0)), "and on them");
    assert_eq!(first.hit, None, "though nothing says it landed");
    assert!(close(first.speed, 100.0), "fired on the run");
    assert!(first.moving(0.34), "faster than a third of the AK's 215");
    assert!(!shots[2].moving(0.34), "the third was fired standing still");
    let landed = Hit {
        victim: PlayerSlot(2),
        head: false,
        damage: 27,
    };
    assert_eq!(shots[1].hit, Some(landed), "the second landed");
    assert!(
        shots[2].off.is_some_and(|off| close(off, 2.0)),
        "the third left 2 degrees wide, as its bullet says: {:?}",
        shots[2].off
    );
    assert!(
        close(shots[3].top_speed, 100.0),
        "the AWP was scoped until the tick of its shot"
    );
}

#[test]
fn a_fight_runs_from_its_first_bullet_to_the_death_that_ends_it() {
    let model = model();
    let [fight] = model.engagements.as_slice() else {
        panic!("one fight, got {:?}", model.engagements);
    };
    assert_eq!(
        (fight.first, fight.last),
        (Tick(FIRST_SHOT), Tick(DEATH)),
        "from the first bullet to the death"
    );
    assert!(fight.lost_by(PlayerSlot(0)), "the one who sprayed lost it");
    assert_eq!(fight.begins(), Tick(SEEN_FROM), "it began at first sight");
    let (own, other) = fight.sides(PlayerSlot(0)).expect("slot 0 fought");
    assert_eq!(
        (own.shots, own.hits, own.damage, own.first_shot),
        (3, 1, 27, Some(Tick(FIRST_SHOT))),
        "three bullets, one landed"
    );
    assert_eq!(own.seen, Some(Tick(SEEN_FROM)), "on the radar since");
    assert!(
        own.crosshair_off.is_some_and(|off| close(off, 30.0)),
        "half a second before the first bullet the crosshair was 30 degrees off"
    );
    assert_eq!((other.shots, other.hits), (1, 1), "one bullet back");
    assert_eq!(other.seen, None, "the radar never showed the loser");
    assert!(
        other.crosshair_off.is_some_and(|off| close(off, 0.0)),
        "the winner was already looking at them"
    );
    let lost: Vec<_> = model.lost_duels().collect();
    assert_eq!(lost.len(), 1, "one lost duel");
    assert_eq!(lost[0].death.tick, Tick(DEATH), "joined to its death");
    let at_winner = model.bullets_at(fight, PlayerSlot(0)).count();
    assert_eq!(at_winner, 3, "the loser's bullets at the winner");
}

#[test]
fn a_lost_duel_is_joined_to_the_death_that_ended_it_not_an_earlier_one() {
    let mut model = model();
    let earlier = csmango_engine::Death {
        tick: Tick(SEEN_FROM - 30),
        order: 0,
        ..model.deaths[0].clone()
    };
    model.deaths.insert(0, earlier);
    let lost: Vec<_> = model.lost_duels().collect();
    assert_eq!(
        lost.iter().map(|duel| duel.death.tick).collect::<Vec<_>>(),
        [Tick(DEATH)],
        "the death inside the fight, though the loser died before it too"
    );
}
