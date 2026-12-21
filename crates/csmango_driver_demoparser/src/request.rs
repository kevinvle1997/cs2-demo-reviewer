use ahash::AHashMap;
use csmango_engine::DriverError;
use parser::first_pass::parser_settings::{ParserInputs, rm_user_friendly_names};

use crate::failure::contained;

pub(crate) const ROUND_START_EVENT: &str = "round_start";
pub(crate) const FREEZE_END_EVENT: &str = "round_freeze_end";
pub(crate) const ROUND_END_EVENT: &str = "round_end";
pub(crate) const ROUND_OFFICIALLY_ENDED_EVENT: &str = "round_officially_ended";
pub(crate) const KILL_EVENT: &str = "player_death";
pub(crate) const DAMAGE_EVENT: &str = "player_hurt";
pub(crate) const SHOT_EVENT: &str = "weapon_fire";
pub(crate) const BULLET_EVENT: &str = "fire_bullets";
pub(crate) const BLIND_EVENT: &str = "player_blind";
pub(crate) const PURCHASE_EVENT: &str = "item_purchase";
pub(crate) const GRENADE_EVENTS: [&str; 8] = [
    "flashbang_detonate",
    "hegrenade_detonate",
    "smokegrenade_detonate",
    "smokegrenade_expired",
    "inferno_startburn",
    "inferno_expire",
    "decoy_started",
    "decoy_detonate",
];
pub(crate) const BOMB_EVENTS: [&str; 7] = [
    "bomb_pickup",
    "bomb_dropped",
    "bomb_beginplant",
    "bomb_planted",
    "bomb_begindefuse",
    "bomb_defused",
    "bomb_exploded",
];

/// demoparser2's friendly names for the per-tick player columns.
pub(crate) const X: &str = "X";
pub(crate) const Y: &str = "Y";
pub(crate) const Z: &str = "Z";
pub(crate) const YAW: &str = "yaw";
pub(crate) const HEALTH: &str = "health";
pub(crate) const ALIVE: &str = "is_alive";
pub(crate) const TEAM: &str = "team_num";
pub(crate) const PITCH: &str = "pitch";
pub(crate) const VELOCITY_X: &str = "velocity_X";
pub(crate) const VELOCITY_Y: &str = "velocity_Y";
pub(crate) const VELOCITY_Z: &str = "velocity_Z";
pub(crate) const ARMOR: &str = "armor_value";
pub(crate) const HELMET: &str = "has_helmet";
pub(crate) const DEFUSER: &str = "has_defuser";
pub(crate) const MONEY: &str = "balance";
pub(crate) const WEAPON: &str = "active_weapon_name";
pub(crate) const FLASH_SECONDS: &str = "flash_duration";
pub(crate) const SCOPED: &str = "is_scoped";
pub(crate) const PLACE: &str = "last_place_name";
pub(crate) const DUCK: &str = "duck_amount";
pub(crate) const AIRBORNE: &str = "is_airborne";
pub(crate) const WALKING: &str = "is_walking";
pub(crate) const SPOTTED_BY: &str = "approximate_spotted_by";
pub(crate) const KEYS: [&str; 8] = [
    "FORWARD", "BACK", "LEFT", "RIGHT", "FIRE", "JUMP", "DUCK", "WALK",
];
/// The per-tick columns the parser can read in pieces, one thread per
/// piece of the demo.
const PIECEWISE_TICK_COLUMNS: [&str; 20] = [
    X,
    Y,
    Z,
    YAW,
    PITCH,
    HEALTH,
    ARMOR,
    HELMET,
    DEFUSER,
    MONEY,
    WEAPON,
    FLASH_SECONDS,
    SCOPED,
    PLACE,
    ALIVE,
    TEAM,
    DUCK,
    AIRBORNE,
    WALKING,
    SPOTTED_BY,
];
/// The per-tick columns that must be read from the start of the demo, on
/// one thread. Keys are deltas from the player's previous input, so any one
/// of them turns a whole pass single-threaded. Velocity reads as zero on the
/// first tick of each piece, so it goes here too.
const SEQUENTIAL_TICK_COLUMNS: [&str; 11] = [
    VELOCITY_X, VELOCITY_Y, VELOCITY_Z, KEYS[0], KEYS[1], KEYS[2], KEYS[3], KEYS[4], KEYS[5],
    KEYS[6], KEYS[7],
];

pub(crate) const ROUNDS_PLAYED_FIELD: &str = "total_rounds_played";
const ROUNDS_PLAYED_PROP: &str = "CCSGameRulesProxy.CCSGameRules.m_totalRoundsPlayed";

pub(crate) fn header_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    request(huffman, RequestedFields::default())
}

pub(crate) fn outline_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    request(
        huffman,
        RequestedFields {
            events: vec![ROUND_END_EVENT.to_owned()],
            game_rules_props: vec![(ROUNDS_PLAYED_PROP, ROUNDS_PLAYED_FIELD)],
            ..RequestedFields::default()
        },
    )
}

/// Every event the fact tables are built from. Events and per-tick columns
/// are asked for in separate passes because the parser fills one or the
/// other.
pub(crate) fn decode_events_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    let mut events = vec![
        ROUND_START_EVENT,
        FREEZE_END_EVENT,
        ROUND_END_EVENT,
        ROUND_OFFICIALLY_ENDED_EVENT,
        KILL_EVENT,
        DAMAGE_EVENT,
        SHOT_EVENT,
        BULLET_EVENT,
        BLIND_EVENT,
        PURCHASE_EVENT,
    ];
    events.extend(GRENADE_EVENTS);
    events.extend(BOMB_EVENTS);
    request(
        huffman,
        RequestedFields {
            events: events.into_iter().map(str::to_owned).collect(),
            game_rules_props: vec![(ROUNDS_PLAYED_PROP, ROUNDS_PLAYED_FIELD)],
            ..RequestedFields::default()
        },
    )
}

pub(crate) fn decode_projectiles_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    request(
        huffman,
        RequestedFields {
            projectiles: true,
            ..RequestedFields::default()
        },
    )
}

/// The per-tick columns are asked for in two passes that run side by side:
/// one the parser splits across threads, and one it reads in order.
pub(crate) fn decode_piecewise_ticks_request(
    huffman: &Vec<(u8, u8)>,
) -> Result<ParserInputs<'_>, DriverError> {
    ticks_request(huffman, &PIECEWISE_TICK_COLUMNS)
}

pub(crate) fn decode_sequential_ticks_request(
    huffman: &Vec<(u8, u8)>,
) -> Result<ParserInputs<'_>, DriverError> {
    ticks_request(huffman, &SEQUENTIAL_TICK_COLUMNS)
}

fn ticks_request<'h>(
    huffman: &'h Vec<(u8, u8)>,
    columns: &[&str],
) -> Result<ParserInputs<'h>, DriverError> {
    let friendly: Vec<String> = columns.iter().map(|&column| column.to_owned()).collect();
    let parser_names = contained(|| rm_user_friendly_names(&friendly))?;
    let wanted = RequestedFields {
        player_props: parser_names.into_iter().zip(friendly).collect(),
        ..RequestedFields::default()
    };
    Ok(request(huffman, wanted))
}

#[derive(Default)]
struct RequestedFields {
    events: Vec<String>,
    game_rules_props: Vec<(&'static str, &'static str)>,
    player_props: Vec<(String, String)>,
    projectiles: bool,
}

// `only_header: true` is what demoparser2's own bindings pass for an events
// parse: it skips per-tick player data, not the events.
fn request(huffman: &Vec<(u8, u8)>, wanted: RequestedFields) -> ParserInputs<'_> {
    let wants_entities = wanted.projectiles
        || !wanted.game_rules_props.is_empty()
        || !wanted.player_props.is_empty();
    ParserInputs {
        real_name_to_og_name: field_names(&wanted),
        wanted_players: Vec::new(),
        wanted_player_props: player_parser_names(&wanted),
        wanted_other_props: parser_names(&wanted),
        wanted_prop_states: AHashMap::default(),
        wanted_ticks: Vec::new(),
        wanted_events: wanted.events,
        parse_ents: wants_entities,
        parse_projectiles: wanted.projectiles,
        parse_grenades: false,
        parse_weapons: false,
        vector_props_as_lists: false,
        only_header: true,
        only_convars: false,
        huffman_lookup_table: huffman,
        order_by_steamid: false,
        list_props: false,
        fallback_bytes: None,
    }
}

fn parser_names(wanted: &RequestedFields) -> Vec<String> {
    wanted
        .game_rules_props
        .iter()
        .map(|(prop, _)| (*prop).to_owned())
        .collect()
}

fn player_parser_names(wanted: &RequestedFields) -> Vec<String> {
    wanted
        .player_props
        .iter()
        .map(|(prop, _)| prop.clone())
        .collect()
}

fn field_names(wanted: &RequestedFields) -> AHashMap<String, String> {
    let game_rules = wanted
        .game_rules_props
        .iter()
        .map(|(prop, field)| ((*prop).to_owned(), (*field).to_owned()));
    game_rules
        .chain(wanted.player_props.iter().cloned())
        .collect()
}
