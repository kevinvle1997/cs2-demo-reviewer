use ahash::AHashMap;
use csmango_engine::DriverError;
use parser::first_pass::parser_settings::{ParserInputs, rm_user_friendly_names};

use crate::failure::contained;

pub(crate) const ROUND_START_EVENT: &str = "round_start";
pub(crate) const FREEZE_END_EVENT: &str = "round_freeze_end";
pub(crate) const ROUND_END_EVENT: &str = "round_end";
pub(crate) const ROUND_OFFICIALLY_ENDED_EVENT: &str = "round_officially_ended";
pub(crate) const KILL_EVENT: &str = "player_death";

/// demoparser2's friendly names for the per-tick player columns.
pub(crate) const X: &str = "X";
pub(crate) const Y: &str = "Y";
pub(crate) const Z: &str = "Z";
pub(crate) const YAW: &str = "yaw";
pub(crate) const HEALTH: &str = "health";
pub(crate) const ALIVE: &str = "is_alive";
pub(crate) const TEAM: &str = "team_num";
const TICK_COLUMNS: [&str; 7] = [X, Y, Z, YAW, HEALTH, ALIVE, TEAM];

/// The game's own count of scored rounds, read beside each round end. It
/// leaves out knife rounds and restarts, which the event alone does not.
pub(crate) const ROUNDS_PLAYED_FIELD: &str = "total_rounds_played";
const ROUNDS_PLAYED_PROP: &str = "CCSGameRulesProxy.CCSGameRules.m_totalRoundsPlayed";

pub(crate) fn header_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    request(huffman, Wanted::default())
}

pub(crate) fn outline_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    request(
        huffman,
        Wanted {
            events: vec![ROUND_END_EVENT.to_owned()],
            game_rules_props: vec![(ROUNDS_PLAYED_PROP, ROUNDS_PLAYED_FIELD)],
            player_props: Vec::new(),
        },
    )
}

/// Round markers and kills. Events and per-tick columns are asked for in
/// separate passes because the parser fills one or the other.
pub(crate) fn decode_events_request(huffman: &Vec<(u8, u8)>) -> ParserInputs<'_> {
    let events = [
        ROUND_START_EVENT,
        FREEZE_END_EVENT,
        ROUND_END_EVENT,
        ROUND_OFFICIALLY_ENDED_EVENT,
        KILL_EVENT,
    ];
    request(
        huffman,
        Wanted {
            events: events.map(str::to_owned).to_vec(),
            game_rules_props: vec![(ROUNDS_PLAYED_PROP, ROUNDS_PLAYED_FIELD)],
            player_props: Vec::new(),
        },
    )
}

pub(crate) fn decode_ticks_request(
    huffman: &Vec<(u8, u8)>,
) -> Result<ParserInputs<'_>, DriverError> {
    let friendly = TICK_COLUMNS.map(str::to_owned).to_vec();
    let parser_names = contained(|| rm_user_friendly_names(&friendly))?;
    let wanted = Wanted {
        events: Vec::new(),
        game_rules_props: Vec::new(),
        player_props: parser_names.into_iter().zip(friendly).collect(),
    };
    Ok(request(huffman, wanted))
}

#[derive(Default)]
struct Wanted {
    events: Vec<String>,
    /// The parser's name for a prop, and the field name it comes back under.
    game_rules_props: Vec<(&'static str, &'static str)>,
    /// The same pair for each per-tick player column.
    player_props: Vec<(String, String)>,
}

// `only_header: true` is what demoparser2's own bindings pass for an events
// parse: it skips per-tick player data, not the events.
fn request(huffman: &Vec<(u8, u8)>, wanted: Wanted) -> ParserInputs<'_> {
    let wants_entities = !wanted.game_rules_props.is_empty() || !wanted.player_props.is_empty();
    ParserInputs {
        real_name_to_og_name: field_names(&wanted),
        wanted_players: Vec::new(),
        wanted_player_props: player_parser_names(&wanted),
        wanted_other_props: parser_names(&wanted),
        wanted_prop_states: AHashMap::default(),
        wanted_ticks: Vec::new(),
        wanted_events: wanted.events,
        parse_ents: wants_entities,
        parse_projectiles: false,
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

fn parser_names(wanted: &Wanted) -> Vec<String> {
    wanted
        .game_rules_props
        .iter()
        .map(|(prop, _)| (*prop).to_owned())
        .collect()
}

fn player_parser_names(wanted: &Wanted) -> Vec<String> {
    wanted
        .player_props
        .iter()
        .map(|(prop, _)| prop.clone())
        .collect()
}

fn field_names(wanted: &Wanted) -> AHashMap<String, String> {
    let game_rules = wanted
        .game_rules_props
        .iter()
        .map(|(prop, field)| ((*prop).to_owned(), (*field).to_owned()));
    game_rules
        .chain(wanted.player_props.iter().cloned())
        .collect()
}
