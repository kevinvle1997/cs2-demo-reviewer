use std::thread;

use ahash::AHashMap;
use csmango_engine::{
    DecodedDemo, DecodedPlayer, DemoDriver, DemoHeader, DemoOutline, DemoPlayer, DriverBuild,
    DriverError, GameBuild, Reason, SteamId,
};
use parser::first_pass::parser_settings::FirstPassParser;
use parser::parse_demo::{DemoOutput, Parser, ParsingMode};
use parser::second_pass::game_events::GameEvent;
use parser::second_pass::parser_settings::{PlayerEndMetaData, create_huffman_lookup_table};

use crate::events::{kills, other_events, round_events, rounds_played_at};
use crate::failure::{contained, failure, unclaimed};
use crate::projectiles::projectiles;
use crate::request::{
    ROUND_END_EVENT, decode_events_request, decode_piecewise_ticks_request,
    decode_projectiles_request, decode_sequential_ticks_request, header_request, outline_request,
};
use crate::samples::{TickPasses, samples};

/// The demoparser2 commit vendored in `third_party/demoparser`.
const PARSER_COMMIT: &str = "2e83bd2b0308d7e04e45067b476441b2026ad3c4";

const CS2_DEMO_MAGIC: &[u8] = b"PBDEMS2\0";

/// Magic, then two 4-byte offsets. Bytes 12..16 say where the trailer starts.
const FILE_HEADER_BYTES: usize = 16;
const TRAILER_OFFSET_AT: usize = 12;

/// Team numbers the game gives the two playing sides. 0 and 1 are
/// unassigned and spectators.
const PLAYING_TEAMS: [i32; 2] = [2, 3];

pub fn open_demo_driver() -> Result<Box<dyn DemoDriver>, DriverError> {
    Ok(Box::new(Demoparser2Driver {
        huffman: create_huffman_lookup_table(),
    }))
}

struct Demoparser2Driver {
    huffman: Vec<(u8, u8)>,
}

impl DemoDriver for Demoparser2Driver {
    fn build(&self) -> DriverBuild {
        DriverBuild {
            driver_version: env!("CARGO_PKG_VERSION"),
            parser_commit: PARSER_COMMIT,
        }
    }

    fn header(&self, demo: &[u8]) -> Result<DemoHeader, DriverError> {
        check_file_header(demo)?;
        let request = header_request(&self.huffman);
        let fields = contained(|| FirstPassParser::new(&request).parse_header_only(demo))?;
        header_from(&fields)
    }

    fn outline(&self, demo: &[u8]) -> Result<DemoOutline, DriverError> {
        check_file_header(demo)?;
        let request = outline_request(&self.huffman);
        let output = contained(|| Parser::new(request, ParsingMode::Normal).parse_demo(demo))?;
        Ok(DemoOutline {
            rounds: rounds_played(&output.game_events),
            players: players_in(&output),
        })
    }

    fn decode(&self, demo: &[u8]) -> Result<DecodedDemo, DriverError> {
        let header = self.header(demo)?;
        let passes = parse_passes(&self.huffman, demo)?;
        let ticks = TickPasses {
            piecewise: &passes.piecewise_ticks,
            sequential: &passes.sequential_ticks,
        };
        Ok(DecodedDemo {
            header,
            players: named_players(&passes.events),
            round_events: round_events(&passes.events.game_events),
            kills: kills(&passes.events.game_events),
            samples: samples(&ticks)?,
            events: other_events(&passes.events.game_events),
            projectiles: projectiles(&passes.thrown)?,
        })
    }
}

/// What the four decode passes over one demo gave.
struct DecodePasses {
    events: DemoOutput,
    piecewise_ticks: DemoOutput,
    sequential_ticks: DemoOutput,
    thrown: DemoOutput,
}

/// The parser fills events, players or projectiles in one pass, never two
/// of them, so a demo is read four times. The passes run side by side: the
/// sequential tick pass holds one core for most of the decode, and the
/// others share what is left.
fn parse_passes(huffman: &Vec<(u8, u8)>, demo: &[u8]) -> Result<DecodePasses, DriverError> {
    let parse = |request| contained(|| Parser::new(request, ParsingMode::Normal).parse_demo(demo));
    let sequential_request = decode_sequential_ticks_request(huffman)?;
    let piecewise_request = decode_piecewise_ticks_request(huffman)?;
    thread::scope(|scope| {
        let sequential = scope.spawn(|| parse(sequential_request));
        let events = scope.spawn(|| parse(decode_events_request(huffman)));
        let thrown = scope.spawn(|| parse(decode_projectiles_request(huffman)));
        let piecewise = parse(piecewise_request);
        Ok(DecodePasses {
            events: joined(events)?,
            piecewise_ticks: piecewise?,
            sequential_ticks: joined(sequential)?,
            thrown: joined(thrown)?,
        })
    })
}

/// A pass's result once its thread ends. `contained` already turns a parser
/// panic into an error, so a thread that panicked anyway is reported, not
/// passed on.
fn joined(
    pass: thread::ScopedJoinHandle<'_, Result<DemoOutput, DriverError>>,
) -> Result<DemoOutput, DriverError> {
    pass.join()
        .unwrap_or_else(|_| Err(unclaimed("a demo decode pass stopped".to_owned())))
}

fn check_file_header(demo: &[u8]) -> Result<(), DriverError> {
    let has_magic = demo.starts_with(CS2_DEMO_MAGIC);
    if !has_magic {
        return Err(failure(Reason::NotADemo));
    }
    let truncated = failure(Reason::DemoTruncated {
        bytes_read: demo.len() as u64,
    });
    let Some(offset) = demo.get(TRAILER_OFFSET_AT..FILE_HEADER_BYTES) else {
        return Err(truncated);
    };
    let offset: [u8; 4] = offset.try_into().expect("the range is four bytes long");
    let trailer_at = u32::from_le_bytes(offset) as usize;
    let trailer_is_missing = trailer_at > demo.len();
    if trailer_is_missing {
        return Err(truncated);
    }
    Ok(())
}

fn header_from(fields: &AHashMap<String, String>) -> Result<DemoHeader, DriverError> {
    let map = fields
        .get("map_name")
        .ok_or_else(|| unclaimed("the demo header has no map_name".to_owned()))?;
    let game_build = fields
        .get("patch_version")
        .and_then(|build| build.parse().ok())
        .ok_or_else(|| unclaimed("the demo header has no numeric patch_version".to_owned()))?;
    Ok(DemoHeader {
        map: map.clone(),
        game_build: GameBuild(game_build),
    })
}

fn rounds_played(events: &[GameEvent]) -> u16 {
    let last_round_end = events.iter().rfind(|event| event.name == ROUND_END_EVENT);
    last_round_end.map_or(0, rounds_played_at)
}

fn players_in(output: &DemoOutput) -> Vec<DemoPlayer> {
    let listed = if output.player_md.is_empty() {
        &output.roster
    } else {
        &output.player_md
    };
    listed.iter().filter_map(human_player).collect()
}

fn human_player(listed: &PlayerEndMetaData) -> Option<DemoPlayer> {
    let on_a_playing_team = listed
        .team_number
        .is_some_and(|team| PLAYING_TEAMS.contains(&team));
    // Bots carry a Steam ID of zero.
    let steam_id = listed.steamid.filter(|id| *id != 0)?;
    if !on_a_playing_team {
        return None;
    }
    Some(DemoPlayer {
        name: listed.name.clone().unwrap_or_default(),
        steam_id: SteamId(steam_id),
    })
}

fn named_players(output: &DemoOutput) -> Vec<DecodedPlayer> {
    let listed = output.player_md.iter().chain(&output.roster);
    let mut players: Vec<DecodedPlayer> = Vec::new();
    for player in listed.filter_map(human_player) {
        let is_new = players
            .iter()
            .all(|known| known.steam_id != player.steam_id);
        if is_new {
            players.push(DecodedPlayer {
                steam_id: player.steam_id,
                name: player.name,
            });
        }
    }
    players
}
