use csmango_engine::{UnixMillis, UtcOffset};
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// How far the PC's clock is from UTC at a moment, by the rules of the time
/// zone the PC is set to, so summer and winter days each read right.
pub fn utc_offset_at(at: UnixMillis) -> UtcOffset {
    // A zone the PC does not name reads as UTC, which is what jiff gives.
    let zone = TimeZone::system();
    let moment = i64::try_from(at.0)
        .ok()
        .and_then(|millis| Timestamp::from_millisecond(millis).ok());
    // A moment past the year 9999 is not one a clock gave: it reads as UTC.
    moment.map_or(UtcOffset::default(), |moment| {
        UtcOffset(zone.to_offset(moment).seconds())
    })
}
