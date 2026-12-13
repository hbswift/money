//! How long the backups on this Mac are kept (TODO item 13, the owner's rules): one copy a
//! day for 30 days, then one a month for a year; a deleted book's copies stay, as they were
//! on the day it was deleted, for 60 days after it, then go.
//!
//! The arithmetic, on local calendar days (a day is a day, whatever the clocks did):
//!
//! - A copy's **age** is today minus the day it was made, in days. Ages 0 to 29 are the
//!   daily window: every copy there is kept, as `Daily` (the store makes at most one a day).
//! - The first day outside the window is today − 30 days. The month holding it, and the
//!   eleven months before, are the twelve **monthly buckets**. In each bucket the latest copy
//!   older than the daily window is kept, as `Monthly`; a bucket's days inside the window
//!   don't count for it. Everything else (a second copy in a bucket, anything older than the
//!   twelfth month) is removed.
//! - **The newest copy always stays**, whatever its age: a book left alone for more than a
//!   year (or a clock set far ahead) never loses its whole history; it keeps its latest copy,
//!   as `Monthly`, until a newer one is made.
//! - A **deleted book** is frozen: its copies keep the labels they had on the day it was
//!   deleted and nothing is removed, until the day 60 days after the delete, when all of them
//!   go.
//!
//! Worked example (the design's): on Nov 20, 2026 the window runs back to Oct 22; Nov 3 and
//! Oct 31 are `Daily`. The first day outside is Oct 21, so the buckets are Oct 2026 back to
//! Nov 2025: Sep 30 (the latest in September) and Aug 31 are `Monthly`. Cabin, deleted on
//! Nov 4, 2026, keeps its copies until Jan 3, 2027, and on that day they are removed.

use chrono::{Datelike, NaiveDate, NaiveDateTime};

/// The days of the daily window (ages 0 to 29).
pub const DAILY_DAYS: i64 = 30;
/// How many monthly buckets follow the daily window.
pub const MONTHS: i32 = 12;
/// How long a deleted book's copies are kept after the delete.
pub const DELETED_DAYS: i64 = 60;

/// What a kept copy is kept as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Daily,
    Monthly,
}

impl Kept {
    pub fn label(self) -> &'static str {
        match self {
            Kept::Daily => "Daily",
            Kept::Monthly => "Monthly",
        }
    }
}

fn month_index(d: NaiveDate) -> i32 {
    d.year() * 12 + d.month0() as i32
}

/// For each capture time in `at`, what it is kept as on `today`, or `None` when it is to be
/// removed. A copy from after `today` (the clock was set back) is kept as daily.
pub fn sort_out(at: &[NaiveDateTime], today: NaiveDate) -> Vec<Option<Kept>> {
    let first_out = today - chrono::Duration::days(DAILY_DAYS);
    let newest_bucket = month_index(first_out);
    let oldest_bucket = newest_bucket - (MONTHS - 1);
    // The latest copy older than the window, per bucket.
    let mut latest: Vec<(i32, NaiveDateTime)> = Vec::new();
    for t in at {
        let day = t.date();
        if day > first_out {
            continue;
        }
        let b = month_index(day);
        if !(oldest_bucket..=newest_bucket).contains(&b) {
            continue;
        }
        match latest.iter_mut().find(|(k, _)| *k == b) {
            Some((_, best)) if *t > *best => *best = *t,
            Some(_) => {}
            None => latest.push((b, *t)),
        }
    }
    let mut taken: Vec<i32> = Vec::new();
    let newest = at.iter().max().copied();
    let mut newest_seen = false;
    at.iter()
        .map(|t| {
            // The newest copy (the first of several made at the same instant) is never removed.
            let is_newest = !newest_seen && Some(*t) == newest;
            newest_seen |= is_newest;
            let day = t.date();
            if day > first_out {
                return Some(Kept::Daily);
            }
            let b = month_index(day);
            // The latest of its bucket, once (two copies made at the same instant: the first).
            let best = latest.iter().any(|(k, best)| *k == b && best == t) && !taken.contains(&b);
            (best || is_newest).then(|| {
                taken.push(b);
                Kept::Monthly
            })
        })
        .collect()
}

/// The day a book deleted on `deleted` loses its copies on this Mac: 60 days on.
pub fn deadline(deleted: NaiveDate) -> NaiveDate {
    deleted + chrono::Duration::days(DELETED_DAYS)
}

/// Whether a book deleted on `deleted` has lost its copies by `today` (the deadline day
/// included).
pub fn expired(deleted: NaiveDate, today: NaiveDate) -> bool {
    today >= deadline(deleted)
}

#[cfg(test)]
#[path = "retention_tests.rs"]
mod tests;
