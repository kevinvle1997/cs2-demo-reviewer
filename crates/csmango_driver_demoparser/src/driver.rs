use ahash::AHashMap;
use csmango_engine::{
    DemoDriver, DemoHeader, DemoOutline, DemoPlayer, DriverBuild, DriverError, GameBuild, Reason,
    SteamId,
};
use parser::first_pass::parser_settings::FirstPassParser;
use parser::parse_demo::{DemoOutput, Parser, ParsingMode};
use parser::second_pass::game_events::GameEvent;
use parser::second_pass::parser_settings::{PlayerEndMetaData, create_huffman_lookup_table};
use parser::second_pass::variants::Variant;

use crate::failure::{contained, failure, unclaimed};
use crate::request::{ROUND_END_EVENT, ROUNDS_PLAYED_FIELD, header_request, outline_request};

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
}

/// demoparser2 reads a cut-off demo up to the cut and reports success, so the
/// cut is caught here: a whole demo's trailer lies inside the file.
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
    let rounds = last_round_end.and_then(rounds_played_at).unwrap_or(0);
    u16::try_from(rounds).unwrap_or(0)
}

fn rounds_played_at(round_end: &GameEvent) -> Option<i32> {
    round_end
        .fields
        .iter()
        .filter(|field| field.name == ROUNDS_PLAYED_FIELD)
        .find_map(|field| whole_number(field.data.as_ref()))
}

fn whole_number(data: Option<&Variant>) -> Option<i32> {
    if let Some(Variant::I32(number)) = data {
        return Some(*number);
    }
    None
}

/// The end-of-match scoreboard when the demo has one, else the roster the
/// parser gathered from the player entities.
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
