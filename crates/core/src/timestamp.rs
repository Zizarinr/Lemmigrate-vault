//! Minimal RFC 3339 (UTC) formatting for `manifest.created_at`.
//!
//! SPEC.md §3 keeps the dependency list tight, so rather than pulling in a full
//! date-time crate we convert the Unix epoch ourselves. The calendar maths is
//! Howard Hinnant's `civil_from_days` algorithm, which is exact for the whole
//! proleptic Gregorian range.

use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: i64 = 86_400;

/// Current UTC time as an RFC 3339 string, e.g. `2026-12-08T10:00:00Z`.
#[must_use]
pub fn now_rfc3339() -> String {
    format_rfc3339(SystemTime::now())
}

/// Formats any [`SystemTime`] as an RFC 3339 string in UTC, second precision.
#[must_use]
pub fn format_rfc3339(time: SystemTime) -> String {
    format_unix_seconds(unix_seconds(time))
}

/// Formats a Unix timestamp (seconds since the epoch, may be negative) as RFC 3339.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::timestamp::format_unix_seconds;
///
/// assert_eq!(format_unix_seconds(0), "1970-01-01T00:00:00Z");
/// assert_eq!(format_unix_seconds(1_796_724_000), "2026-12-08T10:00:00Z");
/// ```
#[must_use]
pub fn format_unix_seconds(seconds: i64) -> String {
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let time_of_day = seconds.rem_euclid(SECONDS_PER_DAY);

    let (year, month, day) = civil_from_days(days);
    let (hour, minute, second) = (
        time_of_day / 3_600,
        (time_of_day % 3_600) / 60,
        time_of_day % 60,
    );

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn unix_seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX),
        // Clock is set before 1970; still produce a sane timestamp.
        Err(error) => {
            i64::try_from(error.duration().as_secs()).map_or(i64::MIN, i64::saturating_neg)
        }
    }
}

/// Converts a day count relative to 1970-01-01 into a `(year, month, day)` triple.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    // Shift the epoch to 0000-03-01 so leap days land at the end of the cycle.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097; // [0, 146096]

    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let year = year_of_era + era * 400;

    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_prime = (5 * day_of_year + 2) / 153; // [0, 11], March = 0

    let day = day_of_year - (153 * month_prime + 2) / 5 + 1; // [1, 31]
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    }; // [1, 12]

    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    #[test]
    fn formats_the_unix_epoch() {
        assert_eq!(format_unix_seconds(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn formats_known_timestamps() {
        // Values cross-checked against `date -u -d @<seconds>`.
        assert_eq!(format_unix_seconds(1_796_724_000), "2026-12-08T10:00:00Z");
        assert_eq!(format_unix_seconds(1_000_000_000), "2001-09-09T01:46:40Z");
        assert_eq!(format_unix_seconds(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_unix_seconds(2_147_483_647), "2038-01-19T03:14:07Z");
    }

    #[test]
    fn handles_timestamps_before_the_epoch() {
        assert_eq!(format_unix_seconds(-1), "1969-12-31T23:59:59Z");
        assert_eq!(
            format_unix_seconds(-SECONDS_PER_DAY),
            "1969-12-31T00:00:00Z"
        );
    }

    #[test]
    fn formats_system_time() {
        let time = UNIX_EPOCH + Duration::from_secs(1_796_724_000);

        assert_eq!(format_rfc3339(time), "2026-12-08T10:00:00Z");
    }

    #[test]
    fn now_has_rfc3339_shape() {
        let now = now_rfc3339();

        assert_eq!(now.len(), 20, "unexpected timestamp: {now}");
        assert!(now.ends_with('Z'), "unexpected timestamp: {now}");
        assert!(now.starts_with("20"), "unexpected timestamp: {now}");
    }
}
