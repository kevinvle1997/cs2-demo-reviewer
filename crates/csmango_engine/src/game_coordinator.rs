//! What CS2's game coordinator says of a player's matches: the
//! `CMsgGCCStrike15_v2_MatchList` message the Steam helper writes to a file,
//! read field by field. Only the fields named here are read; the rest of the
//! message is passed over, so a field Valve adds later breaks nothing.

/// The field numbers, from Valve's `cstrike15_gcmessages.proto`.
const MATCH_LIST_MATCHES: u32 = 4;
const MATCH_INFO_MATCH_ID: u32 = 1;
const MATCH_INFO_MATCH_TIME: u32 = 2;
const MATCH_INFO_ROUND_STATS_ALL: u32 = 5;
const ROUND_STATS_RESERVATION_ID: u32 = 1;
const ROUND_STATS_RESERVATION: u32 = 2;
const ROUND_STATS_DEMO_ADDRESS: u32 = 3;
const RESERVATION_ACCOUNT_IDS: u32 = 1;

const WIRE_VARINT: u64 = 0;
const WIRE_FIXED_64: u64 = 1;
const WIRE_LENGTH: u64 = 2;
const WIRE_FIXED_32: u64 = 5;
/// A varint is at most ten bytes of seven bits.
const VARINT_MOST_BYTES: usize = 10;

/// One match as the game coordinator lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GcMatch {
    pub match_id: u64,
    /// When it was played, in seconds since 1970.
    pub played_s: u64,
    pub reservation_id: u64,
    /// Where its demo can be downloaded, as the last round's stats say. A
    /// match whose demo is not up yet, or no longer, has none.
    pub demo_address: Option<String>,
    /// The accounts that played in it: ten in a 5v5, four in Wingman.
    pub players: usize,
}

/// The message did not read as protobuf where a field was expected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchListUnreadable;

pub fn gc_matches(list: &[u8]) -> Result<Vec<GcMatch>, MatchListUnreadable> {
    let mut matches = Vec::new();
    for field in fields(list) {
        if let (MATCH_LIST_MATCHES, Value::Bytes(info)) = field? {
            matches.push(gc_match(info)?);
        }
    }
    Ok(matches)
}

fn gc_match(info: &[u8]) -> Result<GcMatch, MatchListUnreadable> {
    let mut found = GcMatch {
        match_id: 0,
        played_s: 0,
        reservation_id: 0,
        demo_address: None,
        players: 0,
    };
    let mut last_round = None;
    for field in fields(info) {
        match field? {
            (MATCH_INFO_MATCH_ID, Value::Number(id)) => found.match_id = id,
            (MATCH_INFO_MATCH_TIME, Value::Number(time)) => found.played_s = time,
            (MATCH_INFO_ROUND_STATS_ALL, Value::Bytes(round)) => last_round = Some(round),
            (_, Value::Number(_) | Value::Bytes(_)) => {}
        }
    }
    if let Some(round) = last_round {
        read_round_stats(round, &mut found)?;
    }
    Ok(found)
}

/// The last round's stats name the demo: CS2 writes its address into the
/// `map` field once the match is over.
fn read_round_stats(round: &[u8], found: &mut GcMatch) -> Result<(), MatchListUnreadable> {
    for field in fields(round) {
        match field? {
            (ROUND_STATS_RESERVATION_ID, Value::Number(id)) => found.reservation_id = id,
            (ROUND_STATS_RESERVATION, Value::Bytes(reservation)) => {
                found.players = players_in(reservation)?;
            }
            (ROUND_STATS_DEMO_ADDRESS, Value::Bytes(address)) => {
                let address = String::from_utf8_lossy(address).trim().to_owned();
                found.demo_address = (!address.is_empty()).then_some(address);
            }
            (_, Value::Number(_) | Value::Bytes(_)) => {}
        }
    }
    Ok(())
}

/// The account ids are a repeated number, sent packed or one per field.
/// An empty seat is sent as zero.
fn players_in(reservation: &[u8]) -> Result<usize, MatchListUnreadable> {
    let mut ids = Vec::new();
    for field in fields(reservation) {
        match field? {
            (RESERVATION_ACCOUNT_IDS, Value::Number(id)) => ids.push(id),
            (RESERVATION_ACCOUNT_IDS, Value::Bytes(packed)) => ids.extend(packed_numbers(packed)?),
            (_, Value::Number(_) | Value::Bytes(_)) => {}
        }
    }
    Ok(ids.into_iter().filter(|id| *id != 0).count())
}

fn packed_numbers(mut packed: &[u8]) -> Result<Vec<u64>, MatchListUnreadable> {
    let mut numbers = Vec::new();
    while !packed.is_empty() {
        numbers.push(varint(&mut packed)?);
    }
    Ok(numbers)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

type Field<'a> = Result<(u32, Value<'a>), MatchListUnreadable>;

/// The fields of one message, in the order they are written. A field that
/// does not read ends the list with the error.
fn fields(message: &[u8]) -> impl Iterator<Item = Field<'_>> {
    let mut rest = message;
    let mut failed = false;
    std::iter::from_fn(move || {
        if rest.is_empty() || failed {
            return None;
        }
        let field = next_field(&mut rest);
        failed = field.is_err();
        Some(field)
    })
}

fn next_field<'a>(rest: &mut &'a [u8]) -> Field<'a> {
    let key = varint(rest)?;
    let number = u32::try_from(key >> 3).map_err(|_| MatchListUnreadable)?;
    let value = match key & 0b111 {
        WIRE_VARINT => Value::Number(varint(rest)?),
        WIRE_FIXED_64 => Value::Number(fixed(rest, 8)?),
        WIRE_FIXED_32 => Value::Number(fixed(rest, 4)?),
        WIRE_LENGTH => {
            let length = usize::try_from(varint(rest)?).map_err(|_| MatchListUnreadable)?;
            Value::Bytes(taken(rest, length)?)
        }
        // Groups (3 and 4) were retired before these messages were written.
        _ => return Err(MatchListUnreadable),
    };
    Ok((number, value))
}

fn varint(rest: &mut &[u8]) -> Result<u64, MatchListUnreadable> {
    let mut value = 0u64;
    for (place, byte) in rest.iter().copied().enumerate().take(VARINT_MOST_BYTES) {
        value |= u64::from(byte & 0x7f) << (7 * place);
        if byte & 0x80 == 0 {
            *rest = &rest[place + 1..];
            return Ok(value);
        }
    }
    Err(MatchListUnreadable)
}

fn fixed(rest: &mut &[u8], length: usize) -> Result<u64, MatchListUnreadable> {
    let bytes = taken(rest, length)?;
    Ok(bytes
        .iter()
        .rev()
        .fold(0, |value, byte| (value << 8) | u64::from(*byte)))
}

fn taken<'a>(rest: &mut &'a [u8], length: usize) -> Result<&'a [u8], MatchListUnreadable> {
    if rest.len() < length {
        return Err(MatchListUnreadable);
    }
    let (bytes, after) = rest.split_at(length);
    *rest = after;
    Ok(bytes)
}
