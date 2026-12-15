//! What a regular investment grows to: an amount paid in at a steady cadence, at an annual
//! rate, for a number of years. Projections' second view; kept apart from the scenarios (whose
//! accounts' monthly amounts already describe that money).
//!
//! The arithmetic, in `f64`, rounded to cents at the edge:
//!
//! - A year holds `n` deposits: 52 weekly, 26 every two weeks, 12 monthly, 4 quarterly, 1
//!   yearly. `N = n × years` deposits in all.
//! - **Compounded yearly** (the default): the annual rate `r` is the growth over a full year,
//!   so one period grows by `i = (1 + r)^(1/n) − 1`.
//! - **Compounded monthly** (as the scenarios do): `r / 12` is added each month, so a year
//!   grows by `(1 + r/12)^12 − 1` and one period by `i = (1 + r/12)^(12/n) − 1`.
//! - Each deposit grows from the day it goes in. Paid at the **beginning** of each period the
//!   `N` deposits grow for `N, N−1, … 1` periods: `P × (1+i) × ((1+i)^N − 1) / i`. Paid at the
//!   **end** they grow for `N−1, … 0` periods: `P × ((1+i)^N − 1) / i`. With `i = 0` both are
//!   `P × N`.
//! - **A starting amount** `S` (the owner's call, 14 December 2026; zero unless typed) is
//!   invested at time zero and grows for the whole term by the compounding alone, whatever the
//!   cadence: `S × (1 + r)^years` compounded yearly, `S × (1 + r/12)^(12 × years)` monthly
//!   (which is `(1+i)^N`, worked out without going through a period's rate, so a starting
//!   amount comes to the same cent weekly or yearly), added to the deposits' value. What is paid in is `S + P × N`, so the
//!   growth is the value less both. In today's money `S` counts at its face value (it goes in
//!   today); the deposits as before.
//!
//! Worked example (the owner's): $1,500 at the beginning of each month at 10% for 20 years is
//! $1,085,980 compounded yearly and $1,148,545 compounded monthly; $360,000 is paid in.
//!
//! Worked example with a starting amount: $10,000 to start and $500 at the beginning of each
//! month at 7%, 10 years, compounded yearly: `i = 1.07^(1/12) − 1 = 0.565415%`, `N = 120`,
//! `(1+i)^120 = 1.07^10 = 1.967151`. The start grows to $19,671.51 and the deposits to
//! `500 × 1.00565415 × (1.967151 − 1) / 0.00565415 = $86,009.44`: $105,680.95 in all, $70,000
//! paid in, $35,680.95 of growth. (Compounded monthly: $107,143.85.)

use serde::{Deserialize, Serialize};

use super::Money;

/// The longest plan, in years.
pub const MAX_YEARS: u32 = 60;

/// How often a deposit goes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cadence {
    Weekly,
    EveryTwoWeeks,
    #[default]
    Monthly,
    Quarterly,
    Yearly,
}

impl Cadence {
    pub const ALL: [Cadence; 5] = [Cadence::Weekly, Cadence::EveryTwoWeeks, Cadence::Monthly, Cadence::Quarterly, Cadence::Yearly];

    /// Deposits in a year.
    pub fn per_year(self) -> u32 {
        match self {
            Cadence::Weekly => 52,
            Cadence::EveryTwoWeeks => 26,
            Cadence::Monthly => 12,
            Cadence::Quarterly => 4,
            Cadence::Yearly => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Cadence::Weekly => "Weekly",
            Cadence::EveryTwoWeeks => "Every two weeks",
            Cadence::Monthly => "Monthly",
            Cadence::Quarterly => "Quarterly",
            Cadence::Yearly => "Yearly",
        }
    }

    /// "of each …": `week`, `two weeks`, `month`, `quarter`, `year`.
    pub fn period(self) -> &'static str {
        match self {
            Cadence::Weekly => "week",
            Cadence::EveryTwoWeeks => "two weeks",
            Cadence::Monthly => "month",
            Cadence::Quarterly => "quarter",
            Cadence::Yearly => "year",
        }
    }
}

/// How the annual rate compounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compounding {
    /// The rate is the growth over a full year.
    #[default]
    Yearly,
    /// A twelfth of the rate is added each month (what the scenarios do).
    Monthly,
}

impl Compounding {
    pub fn other(self) -> Compounding {
        match self {
            Compounding::Yearly => Compounding::Monthly,
            Compounding::Monthly => Compounding::Yearly,
        }
    }

    /// `yearly`, `monthly`.
    pub fn word(self) -> &'static str {
        match self {
            Compounding::Yearly => "yearly",
            Compounding::Monthly => "monthly",
        }
    }
}

/// The calculator's inputs, saved with the book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InvestPlan {
    /// What is already invested at the start, growing for the whole term. Zero by default and
    /// left out of the file then (format level 5 added it).
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub start: Money,
    /// What goes in each time. Zero (with no starting amount either): nothing typed yet (the
    /// screen shows an example).
    pub amount: Money,
    pub cadence: Cadence,
    /// Paid at the beginning of each period (else at its end).
    pub at_beginning: bool,
    /// The annual rate in basis points (`1000` = 10%).
    pub annual_rate_bp: i32,
    pub years: u32,
    pub compounding: Compounding,
}

fn is_nothing(m: &Money) -> bool {
    m.is_zero()
}

impl Default for InvestPlan {
    fn default() -> InvestPlan {
        InvestPlan { start: Money::ZERO, amount: Money::ZERO, cadence: Cadence::Monthly, at_beginning: true, annual_rate_bp: 1_000, years: 20, compounding: Compounding::Yearly }
    }
}

/// What a plan comes to after some years.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub years: u32,
    pub deposits: u32,
    pub paid_in: Money,
    pub value: Money,
}

impl Outcome {
    pub fn growth(&self) -> Money {
        self.value - self.paid_in
    }
}

impl InvestPlan {
    /// Whether this is the untouched default (not written to the file).
    pub fn is_default(&self) -> bool {
        *self == InvestPlan::default()
    }

    /// Whether anything is typed to work out: a regular amount or a starting amount. With
    /// neither the screen shows an example; a starting amount alone is a real calculation.
    pub fn has_amounts(&self) -> bool {
        !self.amount.is_zero() || !self.start.is_zero()
    }

    /// The growth of one period, as a fraction, under `compounding` at `rate_bp`.
    pub fn period_rate(&self, rate_bp: i32, compounding: Compounding) -> f64 {
        let r = f64::from(rate_bp) / 10_000.0;
        let n = f64::from(self.cadence.per_year());
        match compounding {
            Compounding::Yearly => (1.0 + r).powf(1.0 / n) - 1.0,
            Compounding::Monthly => (1.0 + r / 12.0).powf(12.0 / n) - 1.0,
        }
    }

    /// What the annual rate comes to over one year and over one month, as fractions:
    /// `(year, month)`. Compounded yearly a year is the rate itself; compounded monthly a
    /// month is a twelfth of it.
    pub fn effective(&self) -> (f64, f64) {
        let r = f64::from(self.annual_rate_bp) / 10_000.0;
        match self.compounding {
            Compounding::Yearly => (r, (1.0 + r).powf(1.0 / 12.0) - 1.0),
            Compounding::Monthly => ((1.0 + r / 12.0).powi(12) - 1.0, r / 12.0),
        }
    }

    /// The plan after `years` at `rate_bp` under `compounding` (see the module docs).
    pub fn after(&self, years: u32, rate_bp: i32, compounding: Compounding) -> Outcome {
        let deposits = self.cadence.per_year() * years;
        let paid_in = self.start + Money::from_cents(self.amount.cents().saturating_mul(i64::from(deposits)));
        Outcome { years, deposits, paid_in, value: Money::from_units_f64(self.value_units(years, rate_bp, compounding)) }
    }

    /// The end value after `years`, unrounded, in units.
    fn value_units(&self, years: u32, rate_bp: i32, compounding: Compounding) -> f64 {
        let p = self.amount.to_units_f64();
        let i = self.period_rate(rate_bp, compounding);
        let n = f64::from(self.cadence.per_year() * years);
        let annuity = if i.abs() < 1e-12 { n } else { ((1.0 + i).powf(n) - 1.0) / i };
        self.start.to_units_f64() * start_growth(years, rate_bp, compounding) + p * annuity * if self.at_beginning { 1.0 + i } else { 1.0 }
    }

    /// [`InvestPlan::after`] in today's money at `bp` hundredths of a percent a year (B5): the
    /// unrounded end value ÷ (1 + p)^T, and each deposit counted at its value when it goes
    /// in, `Σ P ÷ (1 + p)^u` (u = j/f at the beginning, (j+1)/f at the end), and a starting
    /// amount at its face value (it goes in today), each rounded once. At 0% it is `after`
    /// exactly.
    pub fn after_real(&self, years: u32, rate_bp: i32, compounding: Compounding, bp: u32) -> Outcome {
        let nominal = self.after(years, rate_bp, compounding);
        if bp == 0 {
            return nominal;
        }
        let q = 1.0 + f64::from(bp) / 10_000.0;
        let f = f64::from(self.cadence.per_year());
        let n = f64::from(nominal.deposits);
        let value = self.value_units(years, rate_bp, compounding) / q.powf(f64::from(years));
        let v = q.powf(-1.0 / f);
        let first = if self.at_beginning { 1.0 } else { v };
        let paid = self.start.to_units_f64() + self.amount.to_units_f64() * first * (1.0 - v.powf(n)) / (1.0 - v);
        Outcome { years, deposits: nominal.deposits, paid_in: Money::from_units_f64(paid), value: Money::from_units_f64(value) }
    }

    /// The plan as set: its years, rate and compounding.
    pub fn outcome(&self) -> Outcome {
        self.after(self.years, self.annual_rate_bp, self.compounding)
    }

    /// The same plan compounded the other way.
    pub fn other_outcome(&self) -> Outcome {
        self.after(self.years, self.annual_rate_bp, self.compounding.other())
    }

    /// Now (zero) and the end of every year, for the chart.
    pub fn path(&self) -> Vec<Outcome> {
        (0..=self.years).map(|y| self.after(y, self.annual_rate_bp, self.compounding)).collect()
    }

    /// The years the table shows: up to three round ones along the way, then the last.
    pub fn milestone_years(&self) -> Vec<u32> {
        let mut along: Vec<u32> = [1, 2, 3, 5, 10, 15, 20, 25, 30, 40, 50].into_iter().filter(|y| *y < self.years).collect();
        let skip = along.len().saturating_sub(3);
        along.drain(..skip);
        along.push(self.years);
        along
    }

    /// The rates the table's last columns compare with: two points either side.
    pub fn nearby_rates(&self) -> (i32, i32) {
        (self.annual_rate_bp - 200, self.annual_rate_bp + 200)
    }
}

/// What a starting amount grows by over `years`: the compounding alone, never the deposit
/// period's rate, so the cadence can't change it by a cent.
fn start_growth(years: u32, rate_bp: i32, compounding: Compounding) -> f64 {
    let r = f64::from(rate_bp) / 10_000.0;
    let years = i32::try_from(years).unwrap_or(i32::MAX);
    match compounding {
        Compounding::Yearly => (1.0 + r).powi(years),
        Compounding::Monthly => (1.0 + r / 12.0).powi(years.saturating_mul(12)),
    }
}

/// Parses the "For … years" field: a whole number from 1 to [`MAX_YEARS`].
pub fn parse_years(text: &str) -> Result<u32, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("Enter a number of years.".to_owned());
    }
    match t.parse::<u32>() {
        Ok(y) if (1..=MAX_YEARS).contains(&y) => Ok(y),
        _ => Err(format!("Enter a whole number of years from 1 to {MAX_YEARS}.")),
    }
}

#[cfg(test)]
#[path = "invest_tests.rs"]
mod tests;
