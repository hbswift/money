//! Projections in today's money (B5): the inflation rate Projections uses, and the arithmetic
//! that turns a future amount into today's purchasing power.
//!
//! - The rate follows Retirement's inflation assumption (`Retirement::inflation_bp`, 3.00% to
//!   start) unless the book holds its own override (hundredths of a percent, 0–20%).
//! - At month t a nominal amount N is shown as N ÷ (1 + p)^(t/12), rounded to the cent; the
//!   projection itself runs as ever (rates and payments stay as entered).
//!
//! Worked example: Expected's $1,551,563.21 at month 120 at 3% is $1,551,563.21 ÷ 1.03¹⁰ =
//! $1,154,508.74.

use serde::{Deserialize, Serialize};

use super::projection::Projection;
use super::{Data, Money, Totals};

/// What a book keeps: its own rate, when it doesn't follow Retirement's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inflation {
    /// Hundredths of a percent (`250` is 2.5%); `None` follows Retirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_bp: Option<u32>,
}

impl Inflation {
    pub fn is_default(&self) -> bool {
        *self == Inflation::default()
    }
}

/// The highest rate Projections takes (20%).
pub const MAX_BP: u32 = 2_000;

impl Data {
    /// Projections' inflation rate in hundredths of a percent.
    pub fn inflation_bp(&self) -> u32 {
        self.inflation.custom_bp.unwrap_or_else(|| self.retire.inflation_bp.clamp(0, MAX_BP as i32) as u32)
    }
}

/// `nominal` at month `t` in today's money at `bp` hundredths of a percent a year.
pub fn real(nominal: Money, t: u32, bp: u32) -> Money {
    if bp == 0 || t == 0 {
        return nominal;
    }
    let d = (1.0 + f64::from(bp) / 10_000.0).powf(f64::from(t) / 12.0);
    Money::from_units_f64(nominal.to_units_f64() / d)
}

/// `amount` in the money of `years` later (earlier if negative) at `bp` hundredths of a percent
/// a year: what a past amount would have to be to buy the same.
pub fn restated(amount: Money, years: f64, bp: u32) -> Money {
    Money::from_units_f64(amount.to_units_f64() * (1.0 + f64::from(bp) / 10_000.0).powf(years))
}

impl Projection {
    /// The same projection in today's money at `bp`: every month's assets, liabilities and
    /// net worth each converted once, and each account's end balance at the horizon. The
    /// start (month zero) and the payoff dates are unchanged.
    pub fn in_todays_money(&self, bp: u32) -> Projection {
        let last = self.points.len().saturating_sub(1) as u32;
        let points = self.points.iter().enumerate().map(|(t, x)| {
            let t = t as u32;
            Totals { assets: real(x.assets, t, bp), liabilities: real(x.liabilities, t, bp), net_worth: real(x.net_worth, t, bp) }
        }).collect();
        let accounts = self.accounts.iter().map(|a| {
            let mut a = *a;
            a.end = real(a.end, last, bp);
            a
        }).collect();
        Projection { scenario: self.scenario, points, accounts }
    }
}

/// `3% a year`, `2.5% a year`: the rate with no needless zeros.
pub fn rate_words(bp: u32) -> String {
    let whole = bp / 100;
    let frac = bp % 100;
    let n = if frac == 0 { whole.to_string() } else if frac.is_multiple_of(10) { format!("{whole}.{}", frac / 10) } else { format!("{whole}.{frac:02}") };
    format!("{n}% a year")
}

/// Reads a typed rate: 0–20, at most two decimals, an optional `%`.
pub fn parse_rate(text: &str) -> Result<u32, &'static str> {
    let t = text.trim().trim_end_matches('%').trim();
    if t.is_empty() || t.starts_with('-') || t.starts_with('\u{2212}') {
        return Err("Enter a percentage, like 6.2.");
    }
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    if whole.is_empty() && frac.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err("Enter a percentage, like 6.2.");
    }
    if frac.len() > 2 {
        return Err("Use at most two decimal places.");
    }
    let w: u64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| "Enter a percentage from 0 to 100.")? };
    let f: u64 = format!("{frac:0<2}").parse().unwrap_or(0);
    let bp = w.saturating_mul(100).saturating_add(f);
    if bp > 10_000 {
        return Err("Enter a percentage from 0 to 100.");
    }
    if bp > u64::from(MAX_BP) {
        return Err("Enter a rate from 0 to 20.");
    }
    Ok(bp as u32)
}

#[cfg(test)]
#[path = "inflation_tests.rs"]
mod tests;
