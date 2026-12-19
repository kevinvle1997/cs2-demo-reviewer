//! Daily backups of what the user wrote: settings, thresholds,
//! judgments, notes and habits. One copy a day, the last few days kept.

use crate::log::UnixMillis;

/// How many daily copies are kept.
pub const KEPT_BACKUPS: usize = 7;

const MILLIS_A_DAY: u64 = 24 * 60 * 60 * 1000;

/// What to do with the backups: the copy to make today, if there is none
/// yet, and the old copies to remove.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupPlan {
    pub make: Option<String>,
    pub remove: Vec<String>,
}

/// The day a moment falls on, in UTC, as `YYYY-MM-DD`: a name that sorts
/// in the order of the days.
pub fn day_name(at: UnixMillis) -> String {
    let days = i64::try_from(at.0 / MILLIS_A_DAY).unwrap_or(i64::MAX);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The day a moment falls on, in UTC, as a list shows it: "Dec 19".
pub fn short_day(at: UnixMillis) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = i64::try_from(at.0 / MILLIS_A_DAY).unwrap_or(i64::MAX);
    let (_, month, day) = civil_from_days(days);
    let name = usize::try_from(month - 1)
        .ok()
        .and_then(|index| MONTHS.get(index))
        .copied()
        .unwrap_or_default();
    format!("{name} {day}")
}

/// Howard Hinnant's algorithm: days since 1970-01-01 to a calendar date.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Given the copies there are, named by their day, the plan for today.
pub fn backup_plan(existing: &[String], today: &str) -> BackupPlan {
    let make = (!existing.iter().any(|day| day == today)).then(|| today.to_owned());
    let mut days: Vec<&String> = existing.iter().chain(make.iter()).collect();
    days.sort_unstable();
    let surplus = days.len().saturating_sub(KEPT_BACKUPS);
    let remove = days[..surplus].iter().map(|day| (*day).clone()).collect();
    BackupPlan { make, remove }
}
