//! `Date`: a calendar date in local time, no time of day, saved as `YYYY-MM-DD`.

use std::fmt;
use std::str::FromStr;

// chrono: std has no calendar maths or system time zone, and "today" must be the user's local
// date; chrono is the standard, well-tested answer. Wrapped so nothing else depends on it.
use chrono::{Datelike, Local, Months, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_LONG: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];

/// A calendar date. Ordered chronologically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(NaiveDate);

impl Date {
    /// The date, or `None` if it does not exist (`2025-02-29`).
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        NaiveDate::from_ymd_opt(year, month, day).map(Date)
    }

    /// Today in the computer's local time zone. Views and handlers use `App::today` instead, so
    /// scenes and tests stay deterministic; only `App`'s constructor calls this.
    pub fn today() -> Date {
        Date(Local::now().date_naive())
    }

    /// The calendar date as chrono has it (for the backups' clock and retention rules).
    pub fn naive(self) -> NaiveDate {
        self.0
    }

    pub fn from_naive(d: NaiveDate) -> Date {
        Date(d)
    }

    pub fn year(self) -> i32 {
        self.0.year()
    }

    /// 1 to 12.
    pub fn month(self) -> u32 {
        self.0.month()
    }

    /// 1 to 31.
    pub fn day(self) -> u32 {
        self.0.day()
    }

    /// `n` months later (earlier if negative), the day clamped to the month's last day
    /// (Jan 31 + 1 month = Feb 28 or 29). Saturates at chrono's supported range.
    pub fn add_months(self, n: i32) -> Date {
        let shifted = if n >= 0 {
            self.0.checked_add_months(Months::new(n.unsigned_abs()))
        } else {
            self.0.checked_sub_months(Months::new(n.unsigned_abs()))
        };
        Date(shifted.unwrap_or(if n >= 0 { NaiveDate::MAX } else { NaiveDate::MIN }))
    }

    /// `n` days later (earlier if negative).
    pub fn add_days(self, n: i64) -> Date {
        let shifted = chrono::Duration::try_days(n).and_then(|d| self.0.checked_add_signed(d));
        Date(shifted.unwrap_or(if n >= 0 { NaiveDate::MAX } else { NaiveDate::MIN }))
    }

    /// Days from `self` to `other` (negative if `other` is earlier).
    pub fn days_until(self, other: Date) -> i64 {
        (other.0 - self.0).num_days()
    }

    /// Whole calendar months from `self`'s month to `other`'s (Jan 31 to Feb 1 is 1).
    pub fn months_until(self, other: Date) -> i32 {
        (other.year() - self.year()) * 12 + other.month() as i32 - self.month() as i32
    }

    pub fn first_of_month(self) -> Date {
        Date(self.0.with_day(1).unwrap_or(self.0))
    }

    /// The last day of this date's month.
    pub fn last_of_month(self) -> Date {
        self.first_of_month().add_months(1).add_days(-1)
    }

    /// January 1st of this year.
    pub fn first_of_year(self) -> Date {
        Date::new(self.year(), 1, 1).unwrap_or(self)
    }

    /// The same month and day in another year, Feb 29 becoming Feb 28 ("last year to the same
    /// date").
    pub fn with_year(self, year: i32) -> Date {
        Date::new(year, self.month(), self.day())
            .or_else(|| Date::new(year, self.month(), 28))
            .unwrap_or(self)
    }

    /// Parses `YYYY-MM-DD`.
    pub fn parse_iso(s: &str) -> Option<Date> {
        NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok().map(Date)
    }

    /// `2026-03-04`: the saved form.
    pub fn iso(self) -> String {
        self.0.format("%Y-%m-%d").to_string()
    }

    /// `Mar 4, 2026`: dates in lists and headings.
    pub fn short(self) -> String {
        format!("{} {}, {}", self.month_short(), self.day(), self.year())
    }

    /// `Mar 2026`: chart labels and monthly headings.
    pub fn month_year(self) -> String {
        format!("{} {}", self.month_short(), self.year())
    }

    /// `Mar`.
    pub fn month_short(self) -> &'static str {
        month_short(self.month())
    }

    /// `March`.
    pub fn month_long(self) -> &'static str {
        MONTHS_LONG[(self.month() as usize).saturating_sub(1) % 12]
    }
}

/// `Jan` for 1 to `Dec` for 12 (wrapping out-of-range months).
pub fn month_short(month: u32) -> &'static str {
    MONTHS[(month as usize).saturating_sub(1) % 12]
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.iso())
    }
}

impl FromStr for Date {
    type Err = String;
    fn from_str(s: &str) -> Result<Date, String> {
        Date::parse_iso(s).ok_or_else(|| format!("not a YYYY-MM-DD date: {s:?}"))
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.iso())
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Date, D::Error> {
        let s = String::deserialize(d)?;
        Date::parse_iso(&s).ok_or_else(|| serde::de::Error::custom(format!("not a YYYY-MM-DD date: {s:?}")))
    }
}

#[cfg(test)]
#[path = "date_tests.rs"]
mod tests;
