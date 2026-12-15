//! What the replay's panels read from one round: timeline marks, the
//! roster, the kill feed, and the grenade and bomb marks of one moment.

mod common;

use common::{eventful_demo, facts_of, kill};
use csmango_engine::{
    BombMoment, BombShown, DecodedBombEvent, DecodedDemo, DecodedGrenadeEvent, DrawList,
    EventScene, GrenadeKind, GrenadeMoment, MapProjection, MarkerKind, MatchFacts, PlayerSlot,
    RosterAt, RosterLine, RoundMarker, ScreenPos, Side, SteamId, Tick, ViewTransform, bomb_carrier,
    fill_event_marks, fill_roster, kill_feed, round_events, round_markers,
};

/// One world unit is one pixel, and world y 200 is the image's top edge.
const PLAIN: MapProjection = MapProjection {
    left: 0.0,
    top: 200.0,
    units_per_pixel: 1.0,
};

const UNMOVED: ViewTransform = ViewTransform {
    scale: 1.0,
    shift: ScreenPos { x: 0.0, y: 0.0 },
};

fn facts(change: impl FnOnce(&mut DecodedDemo)) -> MatchFacts {
    let mut demo = eventful_demo();
    change(&mut demo);
    facts_of(demo).0.expect("the demo is sound")
}

fn bomb(tick: i32, moment: BombMoment, player: u64) -> DecodedBombEvent {
    DecodedBombEvent {
        tick: Tick(tick),
        moment,
        player: Some(SteamId(player)),
    }
}

fn marks_at(facts: &MatchFacts, tick: f64) -> DrawList {
    let scene = EventScene {
        events: round_events(&facts.kills, &facts.events, 1),
        tick,
        projection: &PLAIN,
        view: &UNMOVED,
    };
    let mut list = DrawList::default();
    fill_event_marks(&scene, &mut list);
    list
}

#[test]
fn a_round_has_only_its_own_events() {
    let facts = facts(|_| {});
    let first = round_events(&facts.kills, &facts.events, 1);
    let second = round_events(&facts.kills, &facts.events, 2);
    let ticks = |kills: &[csmango_engine::KillFact]| -> Vec<i32> {
        kills.iter().map(|kill| kill.tick.0).collect()
    };
    assert_eq!(ticks(first.kills), [120], "round one has its one kill");
    assert_eq!(ticks(second.kills), [170], "round two has the other");
    assert_eq!(first.grenades.len(), 1, "the flash was thrown in round one");
    assert_eq!(second.grenades.len(), 0, "round two has no grenade");
    assert_eq!(first.bomb.len(), 1, "the bomb was planted in round one");
    assert_eq!(second.bomb.len(), 0, "nothing happened to it in round two");
}

#[test]
fn the_timeline_marks_a_round_going_live_its_kills_its_bomb_and_its_end() {
    let facts = facts(|_| {});
    let round = &facts.rounds[0];
    let events = round_events(&facts.kills, &facts.events, 1);
    let marks = round_markers(round, &events, &facts.players);
    let kinds: Vec<MarkerKind> = marks.iter().map(|mark| mark.kind).collect();
    assert_eq!(
        kinds,
        [
            MarkerKind::Live,
            MarkerKind::Kill(Side::Ct),
            MarkerKind::BombPlanted,
            MarkerKind::End
        ],
        "in the order they happened, and the kill names the side that lost a player"
    );
    let span = (round.last.0 - round.start.0) as f32;
    let kill_share = (120 - round.start.0) as f32 / span;
    let close = |mark: &RoundMarker, share: f32| (mark.share - share).abs() < 0.001;
    assert!(
        close(&marks[1], kill_share),
        "a mark is as far along the bar as its tick is along the round"
    );
    assert!(
        marks.windows(2).all(|pair| pair[0].share <= pair[1].share),
        "the marks run from left to right"
    );
}

#[test]
fn the_kill_feed_shows_the_latest_five_kills_up_to_the_moment() {
    let facts = facts(|demo| {
        demo.kills = (0..7).map(|nth| kill(110 + nth, 3)).collect();
    });
    let kills = round_events(&facts.kills, &facts.events, 1).kills;
    let shown = |tick: i32| -> Vec<i32> {
        kill_feed(kills, Tick(tick))
            .iter()
            .map(|kill| kill.tick.0)
            .collect()
    };
    assert_eq!(shown(109), [0; 0], "nothing before the first kill");
    assert_eq!(shown(111), [110, 111], "the kills so far, oldest first");
    assert_eq!(
        shown(140),
        [112, 113, 114, 115, 116],
        "five at most, the latest"
    );
}

fn roster(facts: &MatchFacts, tick: i32) -> Vec<RosterLine> {
    let at = RosterAt {
        ticks: &facts.ticks[0],
        tick: Tick(tick),
        bomb: round_events(&facts.kills, &facts.events, 1).bomb,
    };
    let mut lines = Vec::new();
    fill_roster(&at, &mut lines);
    lines
}

#[test]
fn the_roster_shows_everyone_in_the_round_at_the_moment() {
    let facts = facts(|demo| {
        demo.events.bomb = vec![
            bomb(105, BombMoment::PickedUp, 1),
            bomb(125, BombMoment::Dropped, 1),
        ];
    });
    let lines = roster(&facts, 110);
    let sides: Vec<Side> = lines.iter().map(|line| line.side).collect();
    assert_eq!(
        sides,
        [Side::T, Side::T, Side::Ct, Side::Ct],
        "four players in slot order"
    );
    assert!(
        lines.iter().all(|line| line.alive && line.health == 100),
        "everyone is alive on full health"
    );
    assert!(lines[0].bomb, "slot 0 picked the bomb up");
    assert!(!lines[1].bomb, "and nobody else has it");
    assert!(
        !roster(&facts, 126)[0].bomb,
        "a dropped bomb is in nobody's hand"
    );
}

#[test]
fn the_bomb_is_carried_from_a_pick_up_until_it_is_dropped_or_planted() {
    let facts = facts(|demo| {
        demo.events.bomb = vec![
            bomb(105, BombMoment::PickedUp, 1),
            bomb(120, BombMoment::PlantStarted, 1),
            bomb(130, BombMoment::Planted, 1),
        ];
    });
    let bomb = round_events(&facts.kills, &facts.events, 1).bomb;
    let carrier = |tick: i32| bomb_carrier(bomb, Tick(tick));
    assert_eq!(carrier(104), None, "nobody before the pick-up");
    assert_eq!(
        carrier(105),
        Some(PlayerSlot(0)),
        "the one who picked it up"
    );
    assert_eq!(carrier(125), Some(PlayerSlot(0)), "still, while planting");
    assert_eq!(carrier(130), None, "nobody once it is planted");
}

#[test]
fn a_grenade_flies_along_its_rows_then_marks_where_it_went_off() {
    let facts = facts(|demo| {
        // The flash of the demo moves two units east at every tick.
        for (nth, x) in demo.projectiles.x.iter_mut().enumerate() {
            *x = 10.0 + 2.0 * nth as f32;
        }
    });
    assert!(
        marks_at(&facts, 111.0).grenades.is_empty(),
        "not thrown yet"
    );
    let flying = marks_at(&facts, 112.5).grenades;
    assert_eq!(flying.len(), 1, "one grenade in the air");
    assert!(flying[0].flying, "on its way");
    assert_eq!(flying[0].kind, GrenadeKind::Flash, "a flash");
    assert!(
        (flying[0].center.x - 11.0).abs() < 0.001,
        "half way between its rows at 10 and 12, got {}",
        flying[0].center.x
    );
    let burst = marks_at(&facts, 115.0).grenades;
    assert!(!burst[0].flying, "it went off at tick 115");
    assert_eq!(
        (burst[0].center.x, burst[0].center.y),
        (10.0, 180.0),
        "the mark is where the demo says it went off"
    );
    assert!(
        marks_at(&facts, 147.0).grenades.is_empty(),
        "a flash is over half a second later"
    );
}

#[test]
fn a_smoke_stands_until_the_demo_says_it_ended() {
    let facts = facts(|demo| {
        demo.projectiles.kind.fill(GrenadeKind::Smoke);
        let event = demo.events.grenades[0].clone();
        demo.events.grenades = vec![
            DecodedGrenadeEvent {
                kind: GrenadeKind::Smoke,
                ..event.clone()
            },
            DecodedGrenadeEvent {
                kind: GrenadeKind::Smoke,
                moment: GrenadeMoment::Ended,
                tick: Tick(140),
                ..event
            },
        ];
    });
    let standing = marks_at(&facts, 139.0).grenades;
    assert_eq!(standing.len(), 1, "the smoke stands at tick 139");
    assert!(
        (standing[0].radius - 144.0).abs() < 0.001,
        "a smoke reaches 144 units"
    );
    assert!(
        marks_at(&facts, 140.0).grenades.is_empty(),
        "and is gone when it ended"
    );
}

#[test]
fn a_bomb_on_the_ground_is_marked_and_a_carried_one_is_not() {
    let facts = facts(|demo| {
        demo.events.bomb = vec![
            bomb(105, BombMoment::PickedUp, 1),
            bomb(110, BombMoment::Dropped, 1),
            bomb(112, BombMoment::PickedUp, 2),
            bomb(130, BombMoment::Planted, 2),
            bomb(140, BombMoment::Exploded, 2),
        ];
    });
    let shown = |tick: f64| marks_at(&facts, tick).bomb.map(|mark| mark.shown);
    assert_eq!(shown(106.0), None, "carried");
    assert_eq!(shown(110.5), Some(BombShown::Dropped), "dropped");
    assert_eq!(shown(113.0), None, "picked up again");
    assert_eq!(shown(131.0), Some(BombShown::Planted), "planted");
    assert_eq!(shown(140.0), Some(BombShown::Exploded), "exploded");
    let planted = marks_at(&facts, 131.0).bomb.expect("a planted bomb");
    assert_eq!(
        (planted.center.x, planted.center.y),
        (2.0, 70.0),
        "where the planter stood at tick 130"
    );
}
