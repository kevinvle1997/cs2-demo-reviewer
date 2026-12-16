//! Shapes the decoded events into the event fact tables: each gets its
//! round and its players' slots, and what happened outside every scored
//! round, or to someone who is not in the roster, is left out.

use std::collections::BTreeMap;

use crate::decoded::{
    BombMoment, DecodedBombEvent, DecodedDemo, DecodedEvents, DecodedGrenadeEvent, GrenadeKind,
    GrenadeMoment, ProjectileSamples,
};
use crate::event_facts::{
    BlindFact, BombFact, DamageFact, EventFacts, GrenadeFact, GrenadePaths, PurchaseFact, ShotFact,
    Site,
};
use crate::facts::{RoundFact, RoundTicks};
use crate::types::{PlayerSlot, SteamId, Tick};

/// A thrown grenade's rows stop for at most this many ticks while it is
/// one grenade. The game uses an entity number again for the next thing,
/// and never this soon.
const SAME_GRENADE_GAP: i32 = 8;

/// A grenade's own event can come this many ticks after its last row: the
/// thing leaves the world a moment before the demo says what it did.
const EVENT_SLACK: i32 = 64;

/// A fire starts within this many ticks of its grenade's last row.
const FIRE_START_WINDOW: i32 = 32;

/// What the shaping of every event needs to look things up.
pub(crate) struct Shaping<'a> {
    pub(crate) rounds: &'a [RoundFact],
    pub(crate) slots: &'a BTreeMap<SteamId, PlayerSlot>,
    pub(crate) ticks: &'a [RoundTicks],
    pub(crate) names: &'a [String],
}

impl Shaping<'_> {
    pub(crate) fn round_at(&self, tick: Tick) -> Option<&RoundFact> {
        let after = self.rounds.partition_point(|round| round.last < tick);
        self.rounds.get(after).filter(|round| round.start <= tick)
    }

    fn slot(&self, steam_id: SteamId) -> Option<PlayerSlot> {
        self.slots.get(&steam_id).copied()
    }

    fn slot_of(&self, steam_id: Option<SteamId>) -> Option<PlayerSlot> {
        steam_id.and_then(|id| self.slot(id))
    }

    /// The row of a player's sample at a tick, in the round it falls in.
    fn sample(&self, slot: PlayerSlot, tick: Tick) -> Option<(&RoundTicks, usize)> {
        let round = self.round_at(tick)?;
        let ticks = self.ticks.get(usize::from(round.number).checked_sub(1)?)?;
        Some((ticks, ticks.row(slot, tick)?))
    }
}

pub(crate) fn event_facts(decoded: &DecodedDemo, shaping: &Shaping<'_>) -> EventFacts {
    let events = &decoded.events;
    let (grenades, paths) = grenade_facts(&decoded.projectiles, &events.grenades, shaping);
    EventFacts {
        damages: damage_facts(events, shaping),
        shots: shot_facts(events, shaping),
        blinds: blind_facts(events, shaping),
        grenades,
        paths,
        bomb: bomb_facts(&events.bomb, shaping),
        purchases: purchase_facts(events, shaping),
    }
}

fn damage_facts(events: &DecodedEvents, shaping: &Shaping<'_>) -> Vec<DamageFact> {
    let fact = |damage: &crate::decoded::DecodedDamage| {
        Some(DamageFact {
            round: shaping.round_at(damage.tick)?.number,
            tick: damage.tick,
            victim: shaping.slot(damage.victim)?,
            attacker: shaping.slot_of(damage.attacker),
            weapon: damage.weapon.clone(),
            health_damage: damage.health_damage,
            armor_damage: damage.armor_damage,
            hit_group: damage.hit_group.clone(),
            health_left: damage.health_left,
        })
    };
    events.damages.iter().filter_map(fact).collect()
}

fn shot_facts(events: &DecodedEvents, shaping: &Shaping<'_>) -> Vec<ShotFact> {
    let fact = |shot: &crate::decoded::DecodedShot| {
        Some(ShotFact {
            round: shaping.round_at(shot.tick)?.number,
            tick: shot.tick,
            shooter: shaping.slot(shot.shooter)?,
            weapon: shot.weapon.clone(),
            bullet: shot.bullet,
        })
    };
    events.shots.iter().filter_map(fact).collect()
}

fn blind_facts(events: &DecodedEvents, shaping: &Shaping<'_>) -> Vec<BlindFact> {
    let fact = |blind: &crate::decoded::DecodedBlind| {
        Some(BlindFact {
            round: shaping.round_at(blind.tick)?.number,
            tick: blind.tick,
            victim: shaping.slot(blind.victim)?,
            attacker: shaping.slot_of(blind.attacker),
            seconds: blind.seconds,
        })
    };
    events.blinds.iter().filter_map(fact).collect()
}

fn purchase_facts(events: &DecodedEvents, shaping: &Shaping<'_>) -> Vec<PurchaseFact> {
    let fact = |purchase: &crate::decoded::DecodedPurchase| {
        Some(PurchaseFact {
            round: shaping.round_at(purchase.tick)?.number,
            tick: purchase.tick,
            buyer: shaping.slot(purchase.buyer)?,
            item: purchase.item.clone(),
            cost: purchase.cost,
            sold: purchase.sold,
        })
    };
    events.purchases.iter().filter_map(fact).collect()
}

/// Where the bomb last was, and at which site, within one round.
#[derive(Clone, Copy, Default)]
struct BombSpot {
    round: u16,
    site: Option<Site>,
    position: [f32; 3],
}

fn bomb_facts(events: &[DecodedBombEvent], shaping: &Shaping<'_>) -> Vec<BombFact> {
    let mut spot = BombSpot::default();
    let mut facts = Vec::new();
    for event in events {
        let Some(round) = shaping.round_at(event.tick) else {
            continue;
        };
        if spot.round != round.number {
            spot = BombSpot {
                round: round.number,
                ..BombSpot::default()
            };
        }
        let player = shaping.slot_of(event.player);
        move_spot(&mut spot, event, shaping);
        let [x, y, z] = spot.position;
        facts.push(BombFact {
            round: round.number,
            tick: event.tick,
            moment: event.moment,
            player,
            site: spot.site,
            x,
            y,
            z,
        });
    }
    facts
}

/// The bomb is where the player who picked it up, dropped it or planted it
/// stands, and a planted bomb stays where it is. The site is known from
/// where a planter stands, and forgotten when the bomb is picked up.
fn move_spot(spot: &mut BombSpot, event: &DecodedBombEvent, shaping: &Shaping<'_>) {
    let player = shaping.slot_of(event.player);
    let stands = player.and_then(|slot| shaping.sample(slot, event.tick));
    let moved = match event.moment {
        BombMoment::PickedUp
        | BombMoment::Dropped
        | BombMoment::PlantStarted
        | BombMoment::Planted => stands,
        BombMoment::DefuseStarted | BombMoment::Defused | BombMoment::Exploded => None,
    };
    if let Some((ticks, row)) = moved {
        spot.position = [ticks.x[row], ticks.y[row], ticks.z[row]];
    }
    match event.moment {
        BombMoment::PlantStarted | BombMoment::Planted => {
            let place =
                stands.and_then(|(ticks, row)| shaping.names.get(usize::from(ticks.place[row])));
            spot.site = place.and_then(|place| site_named(place)).or(spot.site);
        }
        BombMoment::PickedUp | BombMoment::Dropped => spot.site = None,
        BombMoment::DefuseStarted | BombMoment::Defused | BombMoment::Exploded => {}
    }
}

/// The game names the two bomb sites' places `BombsiteA` and `BombsiteB`.
fn site_named(place: &str) -> Option<Site> {
    match place {
        "BombsiteA" => Some(Site::A),
        "BombsiteB" => Some(Site::B),
        _ => None,
    }
}

/// One grenade while its rows are gathered.
struct Flight {
    round: u16,
    kind: GrenadeKind,
    entity: i32,
    thrower: SteamId,
    last: Tick,
    points: Vec<(Tick, [f32; 3])>,
    effect: Option<Tick>,
    ended: Option<Tick>,
    /// Where it went off, when an event said so.
    effect_at: Option<[f32; 3]>,
    /// A fire is another thing in the world than the grenade that lit it.
    fire_entity: Option<i32>,
}

fn grenade_facts(
    projectiles: &ProjectileSamples,
    events: &[DecodedGrenadeEvent],
    shaping: &Shaping<'_>,
) -> (Vec<GrenadeFact>, GrenadePaths) {
    let mut flights = flights(projectiles, shaping);
    for event in events {
        let Some(round) = shaping.round_at(event.tick) else {
            continue;
        };
        match flight_of(&mut flights, event, round.number) {
            Some(flight) => note_event(flight, event),
            None if event.moment == GrenadeMoment::Effect => {
                flights.push(unseen_flight(event, round.number));
            }
            None => {}
        }
    }
    flights.sort_by_key(|flight| flight.points.first().map(|point| point.0));
    let mut paths = GrenadePaths::default();
    let facts = flights
        .iter()
        .map(|flight| grenade_fact(flight, shaping, &mut paths))
        .collect();
    (facts, paths)
}

/// Splits the projectile rows into grenades: one entity's rows of one
/// kind, without a break, within one round.
fn flights(projectiles: &ProjectileSamples, shaping: &Shaping<'_>) -> Vec<Flight> {
    let mut open: BTreeMap<i32, Flight> = BTreeMap::new();
    let mut done = Vec::new();
    for row in 0..projectiles.tick.len() {
        let tick = projectiles.tick[row];
        let Some(round) = shaping.round_at(tick) else {
            continue;
        };
        let entity = projectiles.entity[row];
        let point = (
            tick,
            [projectiles.x[row], projectiles.y[row], projectiles.z[row]],
        );
        let continues = open.get(&entity).is_some_and(|flight| {
            flight.kind == projectiles.kind[row]
                && flight.round == round.number
                && tick.0 - flight.last.0 <= SAME_GRENADE_GAP
        });
        if !continues {
            let new = new_flight(projectiles, row, round.number);
            done.extend(open.insert(entity, new));
        }
        if let Some(flight) = open.get_mut(&entity) {
            flight.last = tick;
            flight.points.push(point);
        }
    }
    done.extend(open.into_values());
    done
}

fn new_flight(projectiles: &ProjectileSamples, row: usize, round: u16) -> Flight {
    Flight {
        round,
        kind: projectiles.kind[row],
        entity: projectiles.entity[row],
        thrower: projectiles.thrower[row],
        last: projectiles.tick[row],
        points: Vec::new(),
        effect: None,
        ended: None,
        effect_at: None,
        fire_entity: None,
    }
}

/// A grenade the demo reports going off without ever showing it in the air.
fn unseen_flight(event: &DecodedGrenadeEvent, round: u16) -> Flight {
    let position = [event.x, event.y, event.z];
    Flight {
        round,
        kind: event.kind,
        entity: event.entity,
        thrower: event.thrower.unwrap_or(SteamId(0)),
        last: event.tick,
        points: vec![(event.tick, position)],
        effect: Some(event.tick),
        ended: None,
        effect_at: Some(position),
        fire_entity: (event.kind == GrenadeKind::Fire).then_some(event.entity),
    }
}

/// The grenade an event is about. A fire's events name the fire, so its
/// start is matched to the fire grenade its thrower just threw, and its
/// end to the grenade that fire belongs to. The game uses a fire's number
/// again later, so the end belongs to the latest fire of that number in
/// the same round that still burns.
fn flight_of<'a>(
    flights: &'a mut [Flight],
    event: &DecodedGrenadeEvent,
    round: u16,
) -> Option<&'a mut Flight> {
    let of_kind = flights
        .iter_mut()
        .filter(|flight| flight.kind == event.kind);
    if event.kind != GrenadeKind::Fire {
        return of_kind.rev().find(|flight| {
            let seen = flight
                .points
                .first()
                .is_some_and(|first| first.0 <= event.tick);
            flight.entity == event.entity && seen && event.tick.0 <= flight.last.0 + EVENT_SLACK
        });
    }
    match event.moment {
        GrenadeMoment::Effect => of_kind.rev().find(|flight| {
            let just_landed = (event.tick.0 - flight.last.0).abs() <= FIRE_START_WINDOW;
            flight.effect.is_none() && Some(flight.thrower) == event.thrower && just_landed
        }),
        GrenadeMoment::Ended => of_kind
            .filter(|flight| {
                let burns = flight.ended.is_none()
                    && flight.effect.is_some_and(|effect| effect <= event.tick);
                flight.fire_entity == Some(event.entity) && flight.round == round && burns
            })
            .max_by_key(|flight| flight.effect),
    }
}

fn note_event(flight: &mut Flight, event: &DecodedGrenadeEvent) {
    match event.moment {
        GrenadeMoment::Effect => {
            flight.effect = Some(event.tick);
            flight.effect_at = Some([event.x, event.y, event.z]);
            if flight.kind == GrenadeKind::Fire {
                flight.fire_entity = Some(event.entity);
            }
        }
        GrenadeMoment::Ended => flight.ended = Some(event.tick),
    }
}

/// The grenade as a fact, with its flight added to the path table. The
/// flight ends when the grenade goes off: what lies still after that is
/// not kept.
fn grenade_fact(flight: &Flight, shaping: &Shaping<'_>, paths: &mut GrenadePaths) -> GrenadeFact {
    let in_flight =
        |point: &&(Tick, [f32; 3])| flight.effect.is_none_or(|effect| point.0 <= effect);
    let path_start = paths.tick.len();
    for (tick, [x, y, z]) in flight.points.iter().filter(in_flight) {
        paths.tick.push(*tick);
        paths.x.push(*x);
        paths.y.push(*y);
        paths.z.push(*z);
    }
    let last_seen = flight.points.last().map(|point| point.1);
    let [x, y, z] = flight.effect_at.or(last_seen).unwrap_or_default();
    GrenadeFact {
        round: flight.round,
        kind: flight.kind,
        thrower: shaping.slot(flight.thrower),
        thrown: flight.points.first().map_or(flight.last, |point| point.0),
        effect: flight.effect,
        ended: flight.ended,
        x,
        y,
        z,
        path_start: u32::try_from(path_start).unwrap_or(u32::MAX),
        path_rows: u32::try_from(paths.tick.len() - path_start).unwrap_or(0),
    }
}
