use csmango_engine::{DecodedKill, RoundEvent, RoundEventKind, Side, SteamId, Tick};
use parser::second_pass::game_events::GameEvent;
use parser::second_pass::variants::Variant;

use crate::request::{
    FREEZE_END_EVENT, KILL_EVENT, ROUND_END_EVENT, ROUND_OFFICIALLY_ENDED_EVENT, ROUND_START_EVENT,
    ROUNDS_PLAYED_FIELD,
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
    }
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

/// demoparser2 writes the Steam IDs of an event's players as text.
fn steam_id(event: &GameEvent, name: &str) -> Option<SteamId> {
    if let Some(Variant::U64(id)) = field(event, name) {
        return Some(SteamId(*id));
    }
    text(event, name)?.parse().ok().map(SteamId)
}
