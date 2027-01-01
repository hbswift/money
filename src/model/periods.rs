//! Periods on Expenses (B10): a calendar year, the last 12 months, the last 12 full months, or
//! any dates; the one definition of "the selected bills" Payees, Budgets, Cash flow and CSV
//! export read too.
//!
//! - **Calendar year** keeps the year arithmetic `model::expenses` always had.
//! - **Last 12 months** is the day after the anniversary one calendar year before today
//!   through today (Feb 29 clamped, then a day added): on Nov 20, 2026, Nov 21, 2025 – Nov 20,
//!   2026. **Last 12 full months** runs from the first of this month less 12 months to the day
//!   before this month: Nov 1, 2025 – Oct 31, 2026. A fixed range never moves.
//! - **All years** is from the first bill to the last, carried in the choice and kept up as
//!   bills change (`App::edit`), so it resolves like a fixed range. It has nothing to compare.
//! - **The comparison** of a non-calendar period [a, b] is [a − 1 year, b − 1 year] (Feb 29
//!   clamped), its start moved up to the first of the month of the first bill when tracking
//!   began later, the current window's start moved by the same calendar boundary (never
//!   before a). Every amount shown is the full period's; only changes use the matched
//!   windows. None at all when no earlier bill falls in the prior window.
//! - **Buckets** are the calendar months the period touches, partial ends included (13 for
//!   the last 12 months). A bucket's prior tick is the same days a year earlier, cut to the
//!   prior window.
//! - **The monthly average** divides by 12 for complete rolling coverage (both partial
//!   Novembers included), by the tracked buckets (capped at 12) when tracking began inside a
//!   rolling period, and by the intersected months from the first tracked month for fixed
//!   dates; rounded to the cent, half away from zero.
//!
//! Worked example (the household on Nov 20, 2026, last 12 months): 253 bills $64,738.62 in
//! full. Tracking began Dec 1, 2024, so the prior window is Dec 1, 2024 – Nov 20, 2025
//! ($64,265.70) against Dec 1, 2025 – Nov 20, 2026 ($64,551.50): +$285.80. The ten days Nov
//! 21–30, 2025 ($187.12) stay in the total and out of the change. Average $64,738.62 ÷ 12 =
//! $5,394.89.

use super::expenses::Period;
use super::{Date, Money};

/// What the Expenses period picker (and Cash flow's) is set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    Year(i32),
    Last12,
    Last12Full,
    Dates(Period),
    /// Every bill there is: the dates of the first and the last.
    All(Period),
}

impl Default for Choice {
    fn default() -> Choice {
        Choice::Year(super::demo::today().year())
    }
}

/// Last 12 months on `today`.
pub fn last_12(today: Date) -> Period {
    Period { from: today.with_year(today.year() - 1).add_days(1), to: today }
}

/// Last 12 full months on `today`.
pub fn last_12_full(today: Date) -> Period {
    let first = today.first_of_month();
    Period { from: first.add_months(-12), to: first.add_days(-1) }
}

/// The whole calendar month containing `date`.
pub fn whole_month(date: Date) -> Period {
    let from = date.first_of_month();
    Period { from, to: from.last_of_month() }
}

/// Whether `p` is exactly one whole calendar month (`1..=last_of_month` of one month).
pub fn is_whole_month(p: Period) -> bool {
    p.from.day() == 1
        && p.from.year() == p.to.year()
        && p.from.month() == p.to.month()
        && p.to == p.from.last_of_month()
}

impl Choice {
    /// The dates it stands for on `today`.
    pub fn resolve(self, today: Date) -> Period {
        match self {
            Choice::Year(y) => Period::year(y),
            Choice::Last12 => last_12(today),
            Choice::Last12Full => last_12_full(today),
            Choice::Dates(p) | Choice::All(p) => p,
        }
    }

    pub fn is_calendar(self) -> bool {
        matches!(self, Choice::Year(_))
    }

    /// What the toolbar says: `2026`, `Last 12 months`, `Jan – Mar 2024`, `Sep 1 – Nov 20,
    /// 2026`, `Nov 20, 2026`.
    pub fn label(self) -> String {
        match self {
            Choice::Year(y) => y.to_string(),
            Choice::Last12 => "Last 12 months".into(),
            Choice::Last12Full => "Last 12 full months".into(),
            Choice::Dates(p) => range_label(p),
            Choice::All(_) => "All years".into(),
        }
    }

    /// The muted words after the dates: `Through today`, `Full months`, `Fixed dates`.
    pub fn kind_words(self) -> &'static str {
        match self {
            Choice::Year(_) => "",
            Choice::Last12 => "Through today",
            Choice::Last12Full => "Full months",
            Choice::Dates(_) => "Fixed dates",
            Choice::All(_) => "Every bill",
        }
    }
}

/// A range in the toolbar: whole months in one year `Jan – Mar 2024`, else as [`range_words`].
pub fn range_label(p: Period) -> String {
    let whole_months = p.from.day() == 1 && p.to == p.to.last_of_month();
    if whole_months && p.from.year() == p.to.year() {
        return if p.from.month() == p.to.month() {
            p.from.month_year()
        } else {
            format!("{} \u{2013} {} {}", p.from.month_short(), p.to.month_short(), p.to.year())
        };
    }
    range_words(p)
}

/// `Sep 1 – Nov 20, 2026`, `Nov 20, 2026`, or both dates with years.
pub fn range_words(p: Period) -> String {
    if p.from == p.to {
        return p.from.short();
    }
    if p.from.year() == p.to.year() {
        return format!("{} {} \u{2013} {}", p.from.month_short(), p.from.day(), p.to.short());
    }
    format!("{} \u{2013} {}", p.from.short(), p.to.short())
}

/// `Dec 1 – Nov 20` (no years: "in both years").
pub fn range_no_year(p: Period) -> String {
    format!("{} {} \u{2013} {} {}", p.from.month_short(), p.from.day(), p.to.month_short(), p.to.day())
}

/// A year earlier, Feb 29 becoming Feb 28.
fn year_before(d: Date) -> Date {
    d.with_year(d.year() - 1)
}

/// The matched comparison of a non-calendar period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matched {
    /// The part of the period compared.
    pub current: Period,
    /// The same dates a year earlier, from the first tracked month.
    pub prior: Period,
    /// Tracking began after the prior window started: the first tracked month.
    pub clipped: Option<Date>,
}

/// The comparison of `full` given the first bill (of the filtered book), or `None` when the
/// prior window holds no tracked day.
pub fn matched(full: Period, first_bill: Option<Date>) -> Option<Matched> {
    let first = first_bill?.first_of_month();
    let mut prior = Period { from: year_before(full.from), to: year_before(full.to) };
    let mut current = full;
    let mut clipped = None;
    if prior.from < first {
        if first > prior.to {
            return None;
        }
        prior.from = first;
        current.from = first.with_year(first.year() + 1).max(full.from);
        clipped = Some(first);
    }
    (prior.from <= prior.to && current.from <= current.to).then_some(Matched { current, prior, clipped })
}

/// One calendar month a period touches (cut to the period).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub from: Date,
    pub to: Date,
}

impl Bucket {
    pub fn period(self) -> Period {
        Period { from: self.from, to: self.to }
    }

    /// The same days a year earlier: a whole month stays a whole month (a 29-day February).
    pub fn year_before(self) -> Period {
        let whole = self.from.day() == 1 && self.to == self.to.last_of_month();
        let from = year_before(self.from);
        let to = if whole { from.last_of_month() } else { year_before(self.to) };
        Period { from, to }
    }
}

/// The calendar months `p` touches, in order.
pub fn buckets(p: Period) -> Vec<Bucket> {
    let mut out = Vec::new();
    let mut m = p.from.first_of_month();
    while m <= p.to && out.len() < 12_000 {
        out.push(Bucket { from: m.max(p.from), to: m.last_of_month().min(p.to) });
        m = m.add_months(1);
    }
    out
}

/// The months a non-calendar period's average divides by (at least 1 when it has bills).
pub fn average_months(choice: Choice, full: Period, first_bill: Option<Date>) -> i64 {
    let all = buckets(full);
    let first = first_bill.map(Date::first_of_month);
    let tracked = all.iter().filter(|b| first.is_none_or(|f| b.to >= f)).count() as i64;
    let n = match choice {
        Choice::Last12 | Choice::Last12Full if first.is_none_or(|f| f <= full.from.first_of_month()) => 12,
        Choice::Last12 | Choice::Last12Full => tracked.min(12),
        _ => tracked,
    };
    n.max(1)
}

/// `total ÷ months`, rounded to the cent, half away from zero.
pub fn average(total: Money, months: i64) -> Money {
    let (t, n) = (total.cents(), months.max(1));
    Money::from_cents((t + t.signum() * (n / 2)) / n)
}

#[cfg(test)]
#[path = "periods_tests.rs"]
mod tests;
