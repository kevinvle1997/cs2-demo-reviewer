use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::driver::{DriverError, LibraryDriver};
use crate::index::MatchRow;
use crate::log::UnixMillis;
use crate::types::MatchId;

/// What is known of a stored demo that the demo does not hold. A bundle is
/// made again from the demo, the decode and the rules. This is written once,
/// beside the demo, and never made again: an index that was emptied reads
/// from it the day each match arrived.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemoRecord {
    /// When the library took the demo in.
    pub arrived: UnixMillis,
    /// The name of the file it was read from, without its folder. `None`
    /// for a demo stored before records were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    /// When that file last changed. For a demo nobody edited, that is when
    /// the game or a download wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_changed: Option<UnixMillis>,
}

pub fn demo_record_json(record: &DemoRecord) -> String {
    serde_json::to_string(record).expect("a demo record holds only numbers and a name")
}

/// The record beside a stored demo. `None` for a demo that has none, and
/// for a record this build cannot read: its match is then listed as new.
pub fn demo_record(
    match_id: MatchId,
    library: &dyn LibraryDriver,
) -> Result<Option<DemoRecord>, DriverError> {
    let kept = library.demo_record(match_id)?;
    Ok(kept.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Gives each stored demo that has no record one that holds what the index
/// still knows of it, the day its match was added. A build from before
/// records were kept stored its demos without one. Returns how many it
/// wrote.
pub fn keep_missing_demo_records(
    rows: &[MatchRow],
    now: UnixMillis,
    library: &dyn LibraryDriver,
) -> Result<usize, DriverError> {
    let without = library.demos_without_a_record()?;
    let added: HashMap<MatchId, UnixMillis> =
        rows.iter().map(|row| (row.match_id, row.added)).collect();
    for match_id in &without {
        let record = DemoRecord {
            arrived: added.get(match_id).copied().unwrap_or(now),
            file_name: None,
            file_changed: None,
        };
        library.keep_demo_record(*match_id, &demo_record_json(&record))?;
    }
    Ok(without.len())
}
