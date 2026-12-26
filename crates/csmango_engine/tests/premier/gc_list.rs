//! Writes a `CMsgGCCStrike15_v2_MatchList` as the game coordinator does,
//! with the fields the app reads and one it does not, for the reader to
//! pass over.

pub(crate) struct GcListed {
    pub(crate) match_id: u64,
    pub(crate) played_s: u64,
    pub(crate) reservation_id: u64,
    pub(crate) address: Option<String>,
    /// Account ids, with zero for an empty seat.
    pub(crate) players: Vec<u32>,
    /// Whether the ids are sent packed, as proto3 writes them, or one
    /// field each.
    pub(crate) packed: bool,
}

pub(crate) fn match_list(matches: &[GcListed]) -> Vec<u8> {
    let mut list = Vec::new();
    number_field(&mut list, 1, 7);
    for listed in matches {
        bytes_field(&mut list, 4, &match_info(listed));
    }
    list
}

fn match_info(listed: &GcListed) -> Vec<u8> {
    let mut info = Vec::new();
    number_field(&mut info, 1, listed.match_id);
    number_field(&mut info, 2, listed.played_s);
    bytes_field(&mut info, 3, b"watchable match info, passed over");
    // An earlier round, then the last: only the last names the demo.
    bytes_field(&mut info, 5, &round_stats(listed, None));
    bytes_field(
        &mut info,
        5,
        &round_stats(listed, listed.address.as_deref()),
    );
    info
}

fn round_stats(listed: &GcListed, address: Option<&str>) -> Vec<u8> {
    let mut round = Vec::new();
    number_field(&mut round, 1, listed.reservation_id);
    bytes_field(&mut round, 2, &reservation(listed));
    if let Some(address) = address {
        bytes_field(&mut round, 3, address.as_bytes());
    }
    number_field(&mut round, 4, 24);
    round
}

fn reservation(listed: &GcListed) -> Vec<u8> {
    let mut reservation = Vec::new();
    if listed.packed {
        let mut ids = Vec::new();
        for id in &listed.players {
            varint(&mut ids, u64::from(*id));
        }
        bytes_field(&mut reservation, 1, &ids);
    } else {
        for id in &listed.players {
            number_field(&mut reservation, 1, u64::from(*id));
        }
    }
    number_field(&mut reservation, 2, 8);
    reservation
}

fn number_field(out: &mut Vec<u8>, number: u64, value: u64) {
    varint(out, number << 3);
    varint(out, value);
}

fn bytes_field(out: &mut Vec<u8>, number: u64, bytes: &[u8]) {
    varint(out, (number << 3) | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}
