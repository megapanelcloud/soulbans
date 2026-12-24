//! Points in time as milliseconds since 1970, written in UTC.

const DAY: i64 = 86_400;

/// Year, month and day of a day number since 1970 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// The day number since 1970 of a date (`days_from_civil`).
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A point in time as a calendar and a clock in UTC show it.
pub struct Moment {
    pub year: i64,
    /// 1 to 12.
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
}

pub fn moment(millis: u64) -> Moment {
    let seconds = i64::try_from(millis / 1000).unwrap_or(0);
    let (year, month, day) = civil(seconds.div_euclid(DAY));
    let rest = seconds.rem_euclid(DAY);
    Moment {
        year,
        month,
        day,
        hour: rest / 3600,
        minute: rest % 3600 / 60,
    }
}

/// `2026-12-30 14:05 UTC`.
pub fn date(millis: u64) -> String {
    let Moment {
        year,
        month,
        day,
        hour,
        minute,
    } = moment(millis);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// The date format of `banned-players.json` (`2026-12-30 14:05:00 +0100`); `None` for other
/// text, `forever` among it.
pub fn parse_list_date(text: &str) -> Option<u64> {
    let mut parts = text.split_whitespace();
    let (date, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    let mut date = date.split('-').map(|n| n.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.split(':').map(|n| n.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let zone: i64 = zone.get(1..)?.parse().ok()?;
    let offset = sign * (zone / 100 * 3600 + zone % 100 * 60);
    let in_range = (1970..=9999).contains(&year) && (1..=12).contains(&month);
    if !in_range || !(1..=31).contains(&day) || !(0..24).contains(&hour) {
        return None;
    }
    let seconds = days(year, month, day) * DAY + hour * 3600 + minute * 60 + second - offset;
    u64::try_from(seconds).ok().map(|s| s * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_utc_dates() {
        assert_eq!(date(0), "1970-01-01 00:00 UTC");
        assert_eq!(date(1_798_675_500_000), "2026-12-31 00:05 UTC");
        assert_eq!(date(951_782_400_000), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn reads_the_ban_list_format() {
        assert_eq!(parse_list_date("1970-01-01 00:00:00 +0000"), Some(0));
        assert_eq!(
            parse_list_date("2026-12-31 00:25:00 +0100"),
            Some(1_798_673_100_000)
        );
        assert_eq!(
            parse_list_date("2000-02-29 00:00:00 +0000"),
            Some(951_782_400_000)
        );
        assert_eq!(parse_list_date("forever"), None);
        assert_eq!(parse_list_date("2026-13-01 00:00:00 +0000"), None);
    }
}
