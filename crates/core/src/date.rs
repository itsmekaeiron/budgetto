use crate::{Error, Result};
use std::fmt;

/// A calendar day with no time and no time zone. Entries belong to the day the
/// person chose, so changing time zone never moves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Date {
    pub fn new(year: i32, month: u8, day: u8) -> Result<Date> {
        if !(1900..=9999).contains(&year) || !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month)
        {
            return Err(Error::BadDate);
        }
        Ok(Date { year, month, day })
    }

    /// Reads only "YYYY-MM-DD".
    pub fn parse(s: &str) -> Result<Date> {
        let b = s.as_bytes();
        let shape = b.len() == 10
            && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
        if !shape {
            return Err(Error::BadDate);
        }
        let n = |r: std::ops::Range<usize>| s[r].parse::<i32>().map_err(|_| Error::BadDate);
        Date::new(n(0..4)?, n(5..7)? as u8, n(8..10)? as u8)
    }

    pub fn year(self) -> i32 {
        self.year
    }
    pub fn month(self) -> u8 {
        self.month
    }
    pub fn day(self) -> u8 {
        self.day
    }

    /// The given day of a month, or the month's last day if it is shorter.
    pub(crate) fn clamped(year: i32, month: u8, day: u8) -> Date {
        Date { year, month, day: day.min(days_in_month(year, month)) }
    }

    pub(crate) fn next_month(year: i32, month: u8) -> (i32, u8) {
        if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        }
    }

    /// Days since 1970-01-01 (Howard Hinnant's civil calendar method).
    pub fn number(self) -> i64 {
        let y = self.year as i64 - (self.month <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    fn from_number(n: i64) -> Date {
        let z = n + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Date {
            year: (yoe + era * 400 + (month <= 2) as i64) as i32,
            month: month as u8,
            day: (doy - (153 * mp + 2) / 5 + 1) as u8,
        }
    }

    pub fn plus_days(self, days: i64) -> Date {
        Date::from_number(self.number() + days)
    }

    /// Whole days from `self` to `other`; negative if `other` is earlier.
    pub fn days_until(self, other: Date) -> i64 {
        other.number() - self.number()
    }

    pub fn weekday(self) -> Weekday {
        use Weekday::*;
        // 1970-01-01 was a Thursday.
        [Thu, Fri, Sat, Sun, Mon, Tue, Wed][self.number().rem_euclid(7) as usize]
    }
}

pub(crate) fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl rusqlite::types::FromSql for Date {
    fn column_result(v: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        Date::parse(v.as_str()?).map_err(|_| rusqlite::types::FromSqlError::InvalidType)
    }
}
impl rusqlite::ToSql for Date {
    fn to_sql(&self, a: rusqlite::types::Assign) -> rusqlite::Result<()> {
        self.to_string().to_sql(a)
    }
}
