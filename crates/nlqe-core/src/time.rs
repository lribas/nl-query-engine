//! Minimal calendar types (proleptic Gregorian, UTC instants).

use std::fmt;

/// A civil date in the proleptic Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

impl Date {
    /// Returns `None` for dates that do not exist (e.g. 2026-02-30).
    pub fn new(year: i32, month: u8, day: u8) -> Option<Date> {
        (day >= 1 && day <= days_in_month(year, month)).then_some(Date { year, month, day })
    }

    /// Parses exactly `YYYY-MM-DD`.
    pub fn parse_iso(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let digits = |r: std::ops::Range<usize>| {
            b[r.clone()].iter().all(u8::is_ascii_digit).then(|| s[r].parse::<u32>().ok()).flatten()
        };
        let (y, m, d) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
        Date::new(y as i32, m as u8, d as u8)
    }

    pub fn year(&self) -> i32 {
        self.year
    }

    pub fn month(&self) -> u8 {
        self.month
    }

    pub fn day(&self) -> u8 {
        self.day
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    pub fn days_since_epoch(&self) -> i64 {
        let m = i64::from(self.month);
        let y = i64::from(self.year) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Inverse of [`Date::days_since_epoch`] (Hinnant's `civil_from_days`).
    pub fn from_days_since_epoch(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Date { year, month, day }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// An instant in UTC, in whole seconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    unix_seconds: i64,
}

impl DateTime {
    pub fn from_unix_seconds(unix_seconds: i64) -> DateTime {
        DateTime { unix_seconds }
    }

    pub fn unix_seconds(&self) -> i64 {
        self.unix_seconds
    }

    /// Local midnight of `date` at `utc_offset_minutes`, as a UTC instant.
    pub fn start_of_day(date: Date, utc_offset_minutes: i32) -> DateTime {
        DateTime { unix_seconds: date.days_since_epoch() * 86_400 - i64::from(utc_offset_minutes) * 60 }
    }

    pub fn date_utc(&self) -> Date {
        Date::from_days_since_epoch(self.unix_seconds.div_euclid(86_400))
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secs = self.unix_seconds.rem_euclid(86_400);
        write!(f, "{}T{:02}:{:02}:{:02}Z", self.date_utc(), secs / 3600, secs / 60 % 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_impossible_dates() {
        assert!(Date::new(2026, 2, 30).is_none());
        assert!(Date::new(2026, 13, 1).is_none());
        assert!(Date::new(2026, 0, 1).is_none());
        assert!(Date::new(2026, 1, 0).is_none());
        assert!(Date::new(2100, 2, 29).is_none());
        assert!(Date::new(2028, 2, 29).is_some());
        assert!(Date::new(2000, 2, 29).is_some());
    }

    #[test]
    fn epoch_round_trip() {
        let d = Date::new(2026, 12, 11).unwrap();
        assert_eq!(Date::new(1970, 1, 1).unwrap().days_since_epoch(), 0);
        assert_eq!(d.days_since_epoch(), 20_798);
        assert_eq!(Date::from_days_since_epoch(20_798), d);
        assert_eq!(Date::from_days_since_epoch(-1), Date::new(1969, 12, 31).unwrap());
    }

    #[test]
    fn parse_and_display() {
        assert_eq!(Date::parse_iso("2026-01-31").unwrap().to_string(), "2026-01-31");
        assert!(Date::parse_iso("2026-1-31").is_none());
        assert!(Date::parse_iso("2026-02-30").is_none());
        assert!(Date::parse_iso("2026-01-31x").is_none());
    }

    #[test]
    fn local_midnight_to_utc() {
        let d = Date::new(2026, 12, 11).unwrap();
        assert_eq!(DateTime::start_of_day(d, 0).to_string(), "2026-12-11T00:00:00Z");
        assert_eq!(DateTime::start_of_day(d, -180).to_string(), "2026-12-11T03:00:00Z");
        assert_eq!(DateTime::from_unix_seconds(-1).to_string(), "1969-12-31T23:59:59Z");
        assert_eq!(DateTime::start_of_day(d, -180).date_utc(), d);
    }
}
