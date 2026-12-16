use csmango_engine::{
    BombMoment, Bullet, DecodedBlind, DecodedBombEvent, DecodedDamage, DecodedEvents,
    DecodedGrenadeEvent, DecodedKill, DecodedPurchase, DecodedShot, GrenadeKind, GrenadeMoment,
    RoundEvent, RoundEventKind, Side, SteamId, Tick,
};
use parser::second_pass::game_events::GameEvent;
use parser::second_pass::variants::Variant;

use crate::request::{
    BLIND_EVENT, BULLET_EVENT, DAMAGE_EVENT, FREEZE_END_EVENT, KILL_EVENT, PURCHASE_EVENT,
    ROUND_END_EVENT, ROUND_OFFICIALLY_ENDED_EVENT, ROUND_START_EVENT, ROUNDS_PLAYED_FIELD,
    SHOT_EVENT,
};

pub(crate) fn round_events(events: &[GameEvent]) -> Vec<RoundEvent> {
    events.iter().filter_map(round_event).collect()
}

pub(crate) fn kills(events: &[GameEvent]) -> Vec<DecodedKill> {
    events
        .iter()
        .filter(|event| event.name == KILL_EVENT)
        .map(kill)
        .collect()
}

/// The game's own count of scored rounds when the event fired, or 0 when the
/// event does not carry it.
pub(crate) fn rounds_played_at(event: &GameEvent) -> u16 {
    let rounds = whole_number(event, ROUNDS_PLAYED_FIELD).unwrap_or(0);
    u16::try_from(rounds).unwrap_or(0)
}

fn round_event(event: &GameEvent) -> Option<RoundEvent> {
    let kind = match event.name.as_str() {
        ROUND_START_EVENT => RoundEventKind::Start,
        FREEZE_END_EVENT => RoundEventKind::FreezeEnd,
        ROUND_END_EVENT => round_end(event),
        ROUND_OFFICIALLY_ENDED_EVENT => RoundEventKind::OfficiallyEnded,
        _ => return None,
    };
    Some(RoundEvent {
        tick: Tick(event.tick),
        rounds_played: rounds_played_at(event),
        kind,
    })
}

fn round_end(event: &GameEvent) -> RoundEventKind {
    RoundEventKind::End {
        winner: text(event, "winner").and_then(side_named),
        reason: text(event, "reason").unwrap_or_default().to_owned(),
    }
}

fn side_named(name: &str) -> Option<Side> {
    match name {
        "T" => Some(Side::T),
        "CT" => Some(Side::Ct),
        _ => None,
    }
}

fn kill(event: &GameEvent) -> DecodedKill {
    DecodedKill {
        tick: Tick(event.tick),
        // A victim the demo does not name is a bot, like a Steam ID of zero.
        victim: steam_id(event, "user_steamid").unwrap_or(SteamId(0)),
        attacker: steam_id(event, "attacker_steamid"),
        assister: steam_id(event, "assister_steamid"),
        weapon: text(event, "weapon").unwrap_or_default().to_owned(),
        headshot: flag(event, "headshot"),
        flash_assist: flag(event, "assistedflash"),
    }
}

/// Everything but rounds and kills, each list in the demo's order, which
/// is tick order.
pub(crate) fn other_events(events: &[GameEvent]) -> DecodedEvents {
    let mut decoded = DecodedEvents::default();
    let mut bullets = Vec::new();
    for event in events {
        match event.name.as_str() {
            DAMAGE_EVENT => decoded.damages.extend(damage(event)),
            SHOT_EVENT => decoded.shots.extend(shot(event)),
            BULLET_EVENT => bullets.extend(bullet(event)),
            BLIND_EVENT => decoded.blinds.extend(blind(event)),
            PURCHASE_EVENT => decoded.purchases.extend(purchase(event)),
            name => {
                decoded.grenades.extend(grenade_event(event, name));
                decoded.bomb.extend(bomb_event(event, name));
            }
        }
    }
    give_bullets(&mut decoded.shots, &bullets);
    decoded
}

/// A bullet with who fired it and when.
struct FiredBullet {
    tick: Tick,
    shooter: SteamId,
    bullet: Bullet,
}

fn bullet(event: &GameEvent) -> Option<FiredBullet> {
    Some(FiredBullet {
        tick: Tick(event.tick),
        shooter: steam_id(event, "user_steamid")?,
        bullet: Bullet {
            x: float(event, "origin_x")?,
            y: float(event, "origin_y")?,
            z: float(event, "origin_z")?,
            pitch: float(event, "angles_x")?,
            yaw: float(event, "angles_y")?,
            inaccuracy: float(event, "inaccuracy").unwrap_or(0.0),
            recoil_index: float(event, "recoil_index").unwrap_or(0.0),
        },
    })
}

/// Gives each shot the bullet its shooter fired in the same tick. Both
/// lists are in tick order. A shotgun's pellets are one bullet here.
fn give_bullets(shots: &mut [DecodedShot], bullets: &[FiredBullet]) {
    for shot in shots {
        let first = bullets.partition_point(|fired| fired.tick < shot.tick);
        let same_tick = bullets.get(first..).unwrap_or_default().iter();
        shot.bullet = same_tick
            .take_while(|fired| fired.tick == shot.tick)
            .find(|fired| fired.shooter == shot.shooter)
            .map(|fired| fired.bullet);
    }
}

/// A hit on nobody the demo names is a hit on a bot, and is left out.
fn damage(event: &GameEvent) -> Option<DecodedDamage> {
    Some(DecodedDamage {
        tick: Tick(event.tick),
        victim: steam_id(event, "user_steamid")?,
        attacker: steam_id(event, "attacker_steamid"),
        weapon: text(event, "weapon").unwrap_or_default().to_owned(),
        health_damage: small(event, "dmg_health"),
        armor_damage: small(event, "dmg_armor"),
        hit_group: text(event, "hitgroup").unwrap_or_default().to_owned(),
        health_left: u8::try_from(small(event, "health")).unwrap_or(u8::MAX),
    })
}

fn shot(event: &GameEvent) -> Option<DecodedShot> {
    Some(DecodedShot {
        tick: Tick(event.tick),
        shooter: steam_id(event, "user_steamid")?,
        weapon: text(event, "weapon").unwrap_or_default().to_owned(),
        bullet: None,
    })
}

fn blind(event: &GameEvent) -> Option<DecodedBlind> {
    Some(DecodedBlind {
        tick: Tick(event.tick),
        victim: steam_id(event, "user_steamid")?,
        attacker: steam_id(event, "attacker_steamid"),
        seconds: float(event, "blind_duration").unwrap_or(0.0),
    })
}

/// demoparser2 builds this event itself, with its own field names.
fn purchase(event: &GameEvent) -> Option<DecodedPurchase> {
    Some(DecodedPurchase {
        tick: Tick(event.tick),
        buyer: steam_id(event, "steamid")?,
        item: text(event, "item_name").unwrap_or_default().to_owned(),
        cost: small(event, "cost"),
        sold: flag(event, "was_sold"),
    })
}

fn grenade_event(event: &GameEvent, name: &str) -> Option<DecodedGrenadeEvent> {
    let (kind, moment) = match name {
        "flashbang_detonate" => (GrenadeKind::Flash, GrenadeMoment::Effect),
        "hegrenade_detonate" => (GrenadeKind::He, GrenadeMoment::Effect),
        "smokegrenade_detonate" => (GrenadeKind::Smoke, GrenadeMoment::Effect),
        "smokegrenade_expired" => (GrenadeKind::Smoke, GrenadeMoment::Ended),
        "inferno_startburn" => (GrenadeKind::Fire, GrenadeMoment::Effect),
        "inferno_expire" => (GrenadeKind::Fire, GrenadeMoment::Ended),
        "decoy_started" => (GrenadeKind::Decoy, GrenadeMoment::Effect),
        "decoy_detonate" => (GrenadeKind::Decoy, GrenadeMoment::Ended),
        _ => return None,
    };
    Some(DecodedGrenadeEvent {
        tick: Tick(event.tick),
        kind,
        moment,
        entity: whole_number(event, "entityid")?,
        thrower: steam_id(event, "user_steamid"),
        x: float(event, "x").unwrap_or(0.0),
        y: float(event, "y").unwrap_or(0.0),
        z: float(event, "z").unwrap_or(0.0),
    })
}

fn bomb_event(event: &GameEvent, name: &str) -> Option<DecodedBombEvent> {
    let moment = match name {
        "bomb_pickup" => BombMoment::PickedUp,
        "bomb_dropped" => BombMoment::Dropped,
        "bomb_beginplant" => BombMoment::PlantStarted,
        "bomb_planted" => BombMoment::Planted,
        "bomb_begindefuse" => BombMoment::DefuseStarted,
        "bomb_defused" => BombMoment::Defused,
        "bomb_exploded" => BombMoment::Exploded,
        _ => return None,
    };
    Some(DecodedBombEvent {
        tick: Tick(event.tick),
        moment,
        player: steam_id(event, "user_steamid"),
    })
}

/// A count the game never lets go below zero: damage, a price, health.
fn small(event: &GameEvent, name: &str) -> u16 {
    let number = whole_number(event, name).unwrap_or(0);
    u16::try_from(number.max(0)).unwrap_or(u16::MAX)
}

fn float(event: &GameEvent, name: &str) -> Option<f32> {
    if let Some(Variant::F32(number)) = field(event, name) {
        return Some(*number);
    }
    None
}

fn field<'a>(event: &'a GameEvent, name: &str) -> Option<&'a Variant> {
    event
        .fields
        .iter()
        .filter(|field| field.name == name)
        .find_map(|field| field.data.as_ref())
}

fn whole_number(event: &GameEvent, name: &str) -> Option<i32> {
    if let Some(Variant::I32(number)) = field(event, name) {
        return Some(*number);
    }
    None
}

fn text<'a>(event: &'a GameEvent, name: &str) -> Option<&'a str> {
    if let Some(Variant::String(text)) = field(event, name) {
        return Some(text);
    }
    None
}

fn flag(event: &GameEvent, name: &str) -> bool {
    matches!(field(event, name), Some(Variant::Bool(true)))
}

/// demoparser2 writes the Steam IDs of an event's players as text. A bot's
/// is zero, which names nobody.
fn steam_id(event: &GameEvent, name: &str) -> Option<SteamId> {
    let id = if let Some(Variant::U64(id)) = field(event, name) {
        *id
    } else {
        text(event, name)?.parse().ok()?
    };
    (id != 0).then_some(SteamId(id))
}
