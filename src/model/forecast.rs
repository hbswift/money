//! Next 12 months forecast: scheduled income month by month against one monthly spending
//! figure, and one comparison line against Projections' Expected scenario.
//!
//! Arithmetic (integer cents with `i128` intermediates, never float sums):
//! - **Horizon**: the next 12 complete calendar months, starting the first day of the month
//!   after `today` (`first_month` through `first_month + 11 months`). The rest of `today`'s
//!   month is excluded.
//! - **Trailing spending average**: all signed bills dated in the 12 complete calendar months
//!   immediately before `today`'s month (`[first_of_month - 12m, first_of_month - 1d]`).
//!   Every category, full linked loan bills once, refunds as negatives. A month with at least
//!   one bill is observed (even if its net is $0.00); blank months are omitted from the divisor.
//!   `average = round(sum / observed_count)` to nearest cent, halves away from zero. If
//!   `observed_count == 0`, there is no default (blank). If `average < 0`, refunds exceeded
//!   bills and there is no default.
//! - **Monthly rows**: for each target month `m`, `I_m` = sum of effective amounts of remaining
//!   unskipped occurrences with effective date in `m`. `S` = entered or default monthly
//!   spending. `K_m = I_m - S`. Annual `I = sum(I_m)`, `12 * S`, `K = sum(K_m) = I - 12 * S`.
//!   `months_short = count(K_m < 0)` (exact 0 is covered). Monthly average kept = `round(K / 12)`
//!   halves away from zero.
//! - **Projections comparison**: first scenario named `"Expected"` (trimmed, case-insensitive),
//!   else the unique scenario with `preset == Some(ScenarioPreset::Expected)` (naming it
//!   explicitly). Sums `scenario.assumption(account).monthly` across all active asset accounts
//!   (excluding archived accounts and liabilities).
//!
//! Worked example (Home on 2026-11-20):
//! - History Nov 2025 – Oct 2026: 253 bills, $64,717.91 across 12 months -> $5,393.16/mo
//!   ($64,717.92/yr).
//! - Base schedules (Alex $2,686.67 biweekly from Nov 20; Sam $3,974.94 monthly Last day from
//!   Nov 30): Dec 2026 – Nov 2027 = 26 Alex + 12 Sam = 38 payments = $117,552.70.
//!   At $5,000.00/mo ($60,000.00/yr): kept $57,552.70 ($4,796.06/mo avg), 0 months short.
//! - After Dec 18->17 ($2,250), Dec 31 skip, Sam ends Jun 30: 32 payments = $93,266.39.
//!   At $5,000.00/mo: kept $33,266.39 ($2,772.20/mo avg), 1 month short (December 2026, −$63.33).
//! - Expected active asset monthly contributions: $0 + $450 + $500 + $1,650 + $550 + $0 + $0
//!   = $3,150.00/mo.

use std::collections::BTreeSet;

use super::expenses::Period;
use super::schedules::{MovedOutRef, Occurrence};
use super::{AccountKind, Data, Date, IncomeScheduleId, MAX_CENTS, Money, ScenarioId, ScenarioPreset};

/// Rounds `n / d` to the nearest cent, exact halves away from zero. Returns `None` if `d <= 0`
/// or the result falls outside `[-MAX_CENTS, MAX_CENTS]`.
pub fn round_div_half_away(n: i128, d: i128) -> Option<Money> {
    if d <= 0 {
        return None;
    }
    let sign = n.signum();
    let abs = n.unsigned_abs();
    let du = d as u128;
    let q = abs / du;
    let r = abs % du;
    let rounded = q + u128::from(r * 2 >= du);
    let signed = if sign < 0 { -(rounded as i128) } else { rounded as i128 };
    checked_money(signed)
}

/// Converts an `i128` cent total into [`Money`], rejecting overflow past `MAX_CENTS`.
pub fn checked_money(cents: i128) -> Option<Money> {
    if cents.abs() > i128::from(MAX_CENTS) {
        None
    } else {
        Some(Money::from_cents(cents as i64))
    }
}

/// The trailing 12-full-months spending history before `today`'s month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpendingHistory {
    /// The 12-month window examined (or `None` if `today` is in year 1 before month 2).
    pub window: Option<Period>,
    /// Number of distinct months in the window that had at least one bill (0..=12).
    pub observed_months: usize,
    /// First and last observed months if they form one contiguous run (`Some((first, last))`).
    pub contiguous: Option<(Date, Date)>,
    /// Whether B2 detects a missing loan payment inside the historical window.
    pub has_loan_gap: bool,
    /// Newest observed month with a missing loan payment inside the historical window.
    pub loan_gap_month: Option<Date>,
    pub outcome: AverageOutcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AverageOutcome {
    /// At least one observed month and average >= $0.00.
    Available(Money),
    /// No bills in the last 12 full months.
    NoBills,
    /// Refunds exceeded bills; holds the positive monthly net refund magnitude.
    NegativeRefunds(Money),
    /// Aggregate exceeded representable range.
    Overflow,
}

impl SpendingHistory {
    pub fn default_spending(&self) -> Option<Money> {
        match self.outcome {
            AverageOutcome::Available(m) => Some(m),
            _ => None,
        }
    }
}

/// Which Projections scenario to compare against, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedComparison {
    /// Found a unique Expected scenario and a snapshot exists.
    Ready {
        scenario: ScenarioId,
        name: String,
        /// Signed sum of active asset accounts' monthly contributions.
        monthly: Money,
    },
    /// No snapshot in the book yet.
    NoSnapshot,
    /// No scenario named "Expected" and not a single Expected-preset scenario.
    NoExpectedScenario,
    /// Sum exceeded representable range.
    Overflow,
}

/// A schedule ending within one of the 12 forecast months.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndingInMonth {
    pub schedule: IncomeScheduleId,
    pub source: String,
    pub end_date: Date,
}

/// One month of the 12-month forecast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForecastMonth {
    /// First day of this calendar month.
    pub month: Date,
    /// Active (unskipped) occurrences in this month.
    pub payments: usize,
    pub changed: usize,
    pub skipped: usize,
    /// Nominal slots from this month moved out to another month (excluded from income/count).
    pub moved_out: Vec<MovedOutRef>,
    /// Schedules whose inclusive end date falls in this month.
    pub endings: Vec<EndingInMonth>,
    /// Sum of unskipped occurrences' effective amounts in this month.
    pub income: Money,
    /// `income - spending`, when spending is known.
    pub kept: Option<Money>,
    /// All occurrences in this month (including skipped, for hover/accessible detail).
    pub occurrences: Vec<Occurrence>,
}

/// Complete Next 12 months forecast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forecast {
    /// Inclusive 12-month range (`first_month` through last day of month 12).
    pub range: Period,
    pub months: Vec<ForecastMonth>,
    pub total_payments: usize,
    pub total_income: Money,
    pub spending: Option<Money>,
    pub total_spending: Option<Money>,
    pub total_kept: Option<Money>,
    pub monthly_kept: Option<Money>,
    pub months_short: Option<usize>,
    /// When exactly 1 month is short, its first day (`December 2026`).
    pub single_short_month: Option<Date>,
    /// Whether any valid schedule exists in the book.
    pub has_schedules: bool,
    /// Whether any occurrence (unskipped or skipped) falls inside the 12-month horizon.
    pub has_horizon_activity: bool,
    /// When there are schedules but zero horizon activity: earliest future payment after the
    /// horizon, or latest date before the horizon.
    pub next_after_horizon: Option<Date>,
    pub last_before_horizon: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForecastError {
    /// Fewer than 12 full months remain before year 9999 ends.
    OutOfSupportedRange,
    /// A monthly or annual sum exceeded `MAX_CENTS`.
    Overflow,
}

impl Data {
    /// Computes the trailing 12-full-months spending history before `today`'s month.
    pub fn spending_history(&self, today: Date) -> SpendingHistory {
        let this_month = today.first_of_month();
        let Some(hist_end) = this_month.checked_add_days(-1) else {
            return SpendingHistory {
                window: None,
                observed_months: 0,
                contiguous: None,
                has_loan_gap: false,
                loan_gap_month: None,
                outcome: AverageOutcome::NoBills,
            };
        };
        let hist_start = this_month
            .checked_shift_months(-12, 1, false)
            .unwrap_or_else(|| Date::new(1, 1, 1).unwrap());
        let window = Period { from: hist_start, to: hist_end };

        let mut observed: BTreeSet<Date> = BTreeSet::new();
        let mut sum: i128 = 0;
        for b in &self.bills {
            if window.contains(b.date) {
                observed.insert(b.date.first_of_month());
                sum += i128::from(b.amount.cents());
            }
        }
        let observed_months = observed.len();
        let contiguous = if observed_months == 0 {
            None
        } else {
            let first = *observed.iter().next().unwrap();
            let last = *observed.iter().next_back().unwrap();
            let span_months = (first.months_until(last) + 1) as usize;
            (span_months == observed_months).then_some((first, last))
        };
        // Only flag missing loan payments in months that actually contribute bills to the average.
        let loan_gap_month = if observed.is_empty() {
            None
        } else {
            self.loan_gaps(window, today)
                .into_iter()
                .filter(|g| observed.contains(&g.month))
                .map(|g| g.month)
                .max()
        };
        let has_loan_gap = loan_gap_month.is_some();
        let outcome = if observed_months == 0 {
            AverageOutcome::NoBills
        } else if sum.abs() > i128::from(MAX_CENTS) {
            AverageOutcome::Overflow
        } else {
            match round_div_half_away(sum, observed_months as i128) {
                None => AverageOutcome::Overflow,
                Some(avg) if avg.is_negative() => AverageOutcome::NegativeRefunds(avg.abs()),
                Some(avg) => AverageOutcome::Available(avg),
            }
        };

        SpendingHistory { window: Some(window), observed_months, contiguous, has_loan_gap, loan_gap_month, outcome }
    }

    /// Finds Projections' Expected scenario and sums monthly contributions across active assets.
    pub fn expected_comparison(&self) -> ExpectedComparison {
        if self.latest_snapshot().is_none() {
            return ExpectedComparison::NoSnapshot;
        }
        let scenario = self
            .scenarios
            .iter()
            .find(|sc| sc.name.trim().eq_ignore_ascii_case("expected"))
            .or_else(|| {
                let matches: Vec<_> = self.scenarios.iter().filter(|sc| sc.preset == Some(ScenarioPreset::Expected)).collect();
                (matches.len() == 1).then(|| matches[0])
            });
        let Some(sc) = scenario else {
            return ExpectedComparison::NoExpectedScenario;
        };
        let mut sum: i128 = 0;
        for a in self.accounts.iter().filter(|a| !a.archived && a.category.kind() == AccountKind::Asset) {
            sum += i128::from(sc.assumption(a).monthly.cents());
        }
        let Some(monthly) = checked_money(sum) else {
            return ExpectedComparison::Overflow;
        };
        ExpectedComparison::Ready { scenario: sc.id, name: sc.name.trim().to_owned(), monthly }
    }

    /// Builds the Next 12 months forecast starting the first day of the month after `today`.
    pub fn forecast_next_12_months(&self, today: Date, spending: Option<Money>) -> Result<Forecast, ForecastError> {
        let this_month = today.first_of_month();
        let first_month = this_month.checked_shift_months(1, 1, false).ok_or(ForecastError::OutOfSupportedRange)?;
        let last_month = first_month.checked_shift_months(11, 1, false).ok_or(ForecastError::OutOfSupportedRange)?;
        let range = Period { from: first_month, to: last_month.last_of_month() };

        let dup_ids = self.duplicate_schedule_ids();
        let all_upcoming = self.upcoming_payments(today, range.from, range.to);
        let mut months = Vec::with_capacity(12);
        let mut total_income_i128: i128 = 0;
        let mut total_payments: usize = 0;
        let mut has_horizon_activity = false;

        for offset in 0..12 {
            let m_start = first_month.checked_shift_months(offset, 1, false).ok_or(ForecastError::OutOfSupportedRange)?;
            let m_end = m_start.last_of_month();
            let occs: Vec<Occurrence> = all_upcoming
                .iter()
                .filter(|o| o.date >= m_start && o.date <= m_end)
                .cloned()
                .collect();
            let moved_out = self.moved_out_of(today, m_start, m_end);
            if !occs.is_empty() || !moved_out.is_empty() {
                has_horizon_activity = true;
            }
            let mut m_income: i128 = 0;
            let mut payments = 0usize;
            let mut changed = 0usize;
            let mut skipped = 0usize;
            for o in &occs {
                if o.skipped {
                    skipped += 1;
                } else {
                    payments += 1;
                    if o.changed {
                        changed += 1;
                    }
                    m_income += i128::from(o.amount.cents());
                }
            }
            let income = checked_money(m_income).ok_or(ForecastError::Overflow)?;
            total_income_i128 += m_income;
            total_payments += payments;

            let kept = match spending {
                Some(s) => Some(checked_money(m_income - i128::from(s.cents())).ok_or(ForecastError::Overflow)?),
                None => None,
            };

            let endings: Vec<EndingInMonth> = self
                .income_schedules
                .iter()
                .filter(|sc| sc.is_valid() && !dup_ids.contains(&sc.id))
                .filter_map(|sc| {
                    let end = sc.end_date?;
                    (end >= m_start && end <= m_end).then(|| EndingInMonth {
                        schedule: sc.id,
                        source: sc.source.clone(),
                        end_date: end,
                    })
                })
                .collect();

            months.push(ForecastMonth {
                month: m_start,
                payments,
                changed,
                skipped,
                moved_out,
                endings,
                income,
                kept,
                occurrences: occs,
            });
        }

        let total_income = checked_money(total_income_i128).ok_or(ForecastError::Overflow)?;
        let (total_spending, total_kept, monthly_kept, months_short, single_short_month) = match spending {
            Some(s) => {
                let ts_i128 = i128::from(s.cents()) * 12;
                let ts = checked_money(ts_i128).ok_or(ForecastError::Overflow)?;
                let tk_i128 = total_income_i128 - ts_i128;
                let tk = checked_money(tk_i128).ok_or(ForecastError::Overflow)?;
                let mk = round_div_half_away(tk_i128, 12).ok_or(ForecastError::Overflow)?;
                let short_months: Vec<Date> = months
                    .iter()
                    .filter(|m| m.kept.is_some_and(Money::is_negative))
                    .map(|m| m.month)
                    .collect();
                let single = (short_months.len() == 1).then(|| short_months[0]);
                (Some(ts), Some(tk), Some(mk), Some(short_months.len()), single)
            }
            None => (None, None, None, None, None),
        };

        let has_schedules = !self.income_schedules.is_empty();
        let (next_after_horizon, last_before_horizon) = if has_schedules && !has_horizon_activity {
            let after = range.to.checked_add_days(1).and_then(|start| {
                self.income_schedules
                    .iter()
                    .filter(|sc| sc.is_valid() && !dup_ids.contains(&sc.id))
                    .filter_map(|sc| sc.preview_dates(start, 1).into_iter().next())
                    .min()
            });
            let before = if after.is_none() {
                today.checked_add_days(1).and_then(|tomorrow| {
                    let this_month_end = range.from.checked_add_days(-1)?;
                    self.upcoming_payments(today, tomorrow, this_month_end)
                        .into_iter()
                        .filter(|o| !o.skipped)
                        .map(|o| o.date)
                        .max()
                })
            } else {
                None
            };
            (after, before)
        } else {
            (None, None)
        };

        Ok(Forecast {
            range,
            months,
            total_payments,
            total_income,
            spending,
            total_spending,
            total_kept,
            monthly_kept,
            months_short,
            single_short_month,
            has_schedules,
            has_horizon_activity,
            next_after_horizon,
            last_before_horizon,
        })
    }
}

#[cfg(test)]
#[path = "forecast_tests.rs"]
mod tests;
