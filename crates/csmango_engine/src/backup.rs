use serde::{Deserialize, Serialize};

use crate::log::UnixMillis;

/// How many daily copies of the user's files are kept, set in Settings >
/// Data. A week was the one choice before there was a setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupDays {
    #[default]
    Seven,
    Fourteen,
    Thirty,
}

pub const BACKUP_DAYS: [BackupDays; 3] =
    [BackupDays::Seven, BackupDays::Fourteen, BackupDays::Thirty];

impl BackupDays {
    pub fn days(self) -> usize {
        match self {
            BackupDays::Seven => 7,
            BackupDays::Fourteen => 14,
            BackupDays::Thirty => 30,
        }
    }
}

const MILLIS_A_SECOND: i64 = 1000;
const MILLIS_A_DAY: i64 = 24 * 60 * 60 * MILLIS_A_SECOND;

/// How many seconds the user's clock is ahead of UTC at one moment. The
/// engine has no time zone: the OS driver reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UtcOffset(pub i32);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupPlan {
    pub make: Option<String>,
    pub remove: Vec<String>,
}

pub fn day_name(at: UnixMillis, offset: UtcOffset) -> String {
    let (year, month, day) = civil_from_days(local_days(at, offset));
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn short_day(at: UnixMillis, offset: UtcOffset) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (_, month, day) = civil_from_days(local_days(at, offset));
    let name = MONTHS[usize::try_from(month - 1).expect("a month is 1 to 12")];
    format!("{name} {day}")
}

/// Whether two moments fall in the same week, Monday to Sunday, on the
/// user's own calendar.
pub fn same_week(a: UnixMillis, b: UnixMillis, offset: UtcOffset) -> bool {
    week_of(local_days(a, offset)) == week_of(local_days(b, offset))
}

/// 1970-01-01 was a Thursday, so a week's Monday is three days later in
/// the count than a whole number of weeks.
fn week_of(days: i64) -> i64 {
    (days + 3).div_euclid(7)
}

/// Whole days since 1970-01-01 on the user's own calendar.
fn local_days(at: UnixMillis, offset: UtcOffset) -> i64 {
    let millis = i64::try_from(at.0).unwrap_or(i64::MAX);
    let local = millis.saturating_add(i64::from(offset.0) * MILLIS_A_SECOND);
    local.div_euclid(MILLIS_A_DAY)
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

pub fn backup_plan(existing: &[String], today: &str, kept: BackupDays) -> BackupPlan {
    let make = (!existing.iter().any(|day| day == today)).then(|| today.to_owned());
    let mut days: Vec<&String> = existing.iter().chain(make.iter()).collect();
    days.sort_unstable();
    let surplus = days.len().saturating_sub(kept.days());
    let remove = days[..surplus].iter().map(|day| (*day).clone()).collect();
    BackupPlan { make, remove }
}
