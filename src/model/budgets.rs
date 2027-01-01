//! Budgets (B1): an optional target per category, monthly or yearly, set for a calendar year
//! and carried forward until changed. Earlier years stay as they were; unused money never
//! rolls into another period.
//!
//! - **Storage.** One choice per category and year ([`Target`]); a year without one carries
//!   the latest earlier choice, an explicit removal included (`amount` none).
//! - **A month** has its whole monthly limit on day one (never prorated). **The year so far**
//!   for a monthly target is one full limit per covered month, the current month included;
//!   covered months start at the month of the book's first bill in the year it was first
//!   tracked. A yearly target is always its full limit against the year's bills to date.
//! - **Spent** sums the signed bills of the category's actual identity (a loan bill linked to
//!   a debt counts once, in its own category). **R = target − spent**: negative is over,
//!   zero at target, positive left (or under, in a closed month).
//!
//! Worked example (the household, November 2026): Housing $2,925.00 of $3,000, Transport
//! $631.13 of $670, Groceries $447.20 of $600, Electricity $96.41 of $120, Gas $93.16 of $80;
//! monthly actuals $4,192.90 against $4,470.00, $277.10 left. Jan–Nov: $48,023.58 against
//! 11 × $4,470 = $49,170.00, $1,146.42 left.

use serde::{Deserialize, Serialize};

use super::expenses::Period;
use super::{CategoryId, Data, Date, Money};

/// How often a target renews.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cadence {
    #[default]
    Monthly,
    Yearly,
}

/// A category's target from January 1 of `year` until a later year's choice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub category: CategoryId,
    pub year: i32,
    /// The limit, positive; `None`: no limit from this year on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Money>,
    #[serde(default)]
    pub cadence: Cadence,
}

/// One row of a budget table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub category: CategoryId,
    pub cadence: Cadence,
    /// The target that applies to the period (monthly: once per covered month).
    pub target: Money,
    pub spent: Money,
    /// The monthly or yearly limit as set.
    pub limit: Money,
}

impl Line {
    pub fn remaining(&self) -> Money {
        self.target - self.spent
    }
}

impl Data {
    /// The target for `category` in `year` (carried from the latest earlier choice).
    pub fn target(&self, category: CategoryId, year: i32) -> Option<(Money, Cadence)> {
        self.budgets
            .iter()
            .filter(|t| t.category == category && t.year <= year)
            .max_by_key(|t| t.year)
            .and_then(|t| t.amount.map(|a| (a, t.cadence)))
    }

    /// Whether any category has a target in `year`.
    pub fn has_targets(&self, year: i32) -> bool {
        self.categories.iter().any(|c| self.target(c.id, year).is_some())
    }

    /// Sets the targets of `year` for the categories given (a removal is `None`), as the
    /// budget editor saves them: only what differs from what `year` already carries is
    /// stored.
    pub fn set_targets(&mut self, year: i32, choices: &[(CategoryId, Option<(Money, Cadence)>)]) {
        for (category, choice) in choices {
            if self.target(*category, year) == *choice {
                continue;
            }
            self.budgets.retain(|t| !(t.category == *category && t.year == year));
            // Still differs once this year's own entry is gone? Store it.
            if self.target(*category, year) != *choice {
                self.budgets.push(Target { category: *category, year, amount: choice.map(|c| c.0), cadence: choice.map(|c| c.1).unwrap_or_default() });
            }
        }
        self.budgets.sort_by_key(|t| (t.year, t.category));
    }

    /// The signed spending of `category` in `period` (counting each split bill's portion for `category`).
    pub fn category_spent(&self, category: CategoryId, period: Period) -> Money {
        self.bills.iter().filter(|b| period.contains(b.date)).map(|b| b.amount_for_category(category)).sum()
    }

    /// What a budget counts of `category` in `period`: its bills' signed sum, `None` with no
    /// bill. A period that hasn't begun (its first day after `today`) counts none: future
    /// months are kept out (B1), even a bill already logged on their first day.
    pub fn budget_spent(&self, category: CategoryId, period: Period, today: Date) -> Option<Money> {
        if period.from > today {
            return None;
        }
        let mut bills = self.bills.iter().filter(|b| period.contains(b.date) && b.has_category(category)).peekable();
        bills.peek()?;
        Some(bills.map(|b| b.amount_for_category(category)).sum())
    }

    /// The first bill dated on or before `today` (a bill dated ahead hasn't started anything).
    pub fn first_elapsed_bill(&self, today: Date) -> Option<Date> {
        self.bills.iter().map(|b| b.date).filter(|d| *d <= today).min()
    }

    /// The first month counted in `year`: January, or the month of the book's first bill (on
    /// or before `today`) when tracking began that year. `None` when tracking began later.
    /// With no bill yet, January: targets start with the year.
    pub fn first_budget_month(&self, year: i32, today: Date) -> Option<u32> {
        match self.first_elapsed_bill(today) {
            Some(d) if d.year() == year => Some(d.month()),
            Some(d) if d.year() > year => None,
            _ => Some(1),
        }
    }

    /// The categories with a target in `year`, in the order the editor lists them.
    fn targeted(&self, year: i32, cadence: Cadence) -> Vec<(CategoryId, Money)> {
        self.categories.iter().filter_map(|c| self.target(c.id, year).filter(|t| t.1 == cadence).map(|t| (c.id, t.0))).collect()
    }

    /// Monthly targets for `month` of `year`, cut at `today`.
    pub fn budget_month(&self, year: i32, month: u32, today: Date) -> Vec<Line> {
        let Some(from) = Date::new(year, month, 1) else { return Vec::new() };
        let to = from.last_of_month().min(today.max(from));
        let period = Period { from, to };
        let mut lines: Vec<Line> = self
            .targeted(year, Cadence::Monthly)
            .into_iter()
            .map(|(category, limit)| Line { category, cadence: Cadence::Monthly, target: limit, spent: self.budget_spent(category, period, today).unwrap_or_default(), limit })
            .collect();
        sort_by_year_spend(self, year, &mut lines);
        lines
    }

    /// Monthly targets over the year so far (one limit per covered month through `month`),
    /// and yearly targets against the year's bills to `today`.
    pub fn budget_year(&self, year: i32, month: u32, today: Date) -> (Vec<Line>, Vec<Line>) {
        let first = self.first_budget_month(year, today).unwrap_or(13);
        let covered = i64::from((month + 1).saturating_sub(first));
        let from = Date::new(year, first.min(12), 1).unwrap_or(today);
        let end = Date::new(year, month, 1).map_or(today, |d| d.last_of_month().min(today.max(d)));
        let period = Period { from, to: end };
        let mut monthly: Vec<Line> = self
            .targeted(year, Cadence::Monthly)
            .into_iter()
            .map(|(category, limit)| Line { category, cadence: Cadence::Monthly, target: Money::from_cents(limit.cents() * covered), spent: self.budget_spent(category, period, today).unwrap_or_default(), limit })
            .collect();
        let year_to = Date::new(year, 12, 31).map_or(today, |d| d.min(today.max(Date::new(year, 1, 1).unwrap_or(today))));
        let year_period = Period { from: Date::new(year, 1, 1).unwrap_or(today), to: year_to };
        let mut yearly: Vec<Line> = self
            .targeted(year, Cadence::Yearly)
            .into_iter()
            .map(|(category, limit)| Line { category, cadence: Cadence::Yearly, target: limit, spent: self.budget_spent(category, year_period, today).unwrap_or_default(), limit })
            .collect();
        sort_by_year_spend(self, year, &mut monthly);
        sort_by_year_spend(self, year, &mut yearly);
        (monthly, yearly)
    }

    /// The previous year's monthly average for `category`: its spending over the months it
    /// covers, rounded to the cent (half away from zero), or `None` with no bill of it then.
    /// A finished year is the calendar year's sum over its covered months (from the book's
    /// first tracked month when tracking began that year). When the previous year is the
    /// current one (editing next year's budgets) only bills dated through `today` count, over
    /// the months elapsed: from the first tracked month through today's month, counted whole.
    /// $1,200 in January and $1,200 in February is $1,200 a month on Feb 15, never $200.
    pub fn previous_monthly(&self, category: CategoryId, year: i32, today: Date) -> Option<Money> {
        let p = previous_period(year, today)?;
        if !self.bills.iter().any(|b| b.has_category(category) && p.contains(b.date)) {
            return None;
        }
        let first = self.first_budget_month(year - 1, p.to)?;
        let months = i64::from((p.to.month() + 1).saturating_sub(first).max(1));
        let total = self.category_spent(category, p).cents();
        Some(Money::from_cents((total + total.signum() * (months / 2)) / months))
    }

    /// The previous year's spending on `category` (through `today` when that year is the
    /// current one), or `None` with no bill of it then.
    pub fn previous_yearly(&self, category: CategoryId, year: i32, today: Date) -> Option<Money> {
        let p = previous_period(year, today)?;
        self.bills.iter().any(|b| b.has_category(category) && p.contains(b.date)).then(|| self.category_spent(category, p))
    }

    /// The categories the budget editor lists for `year`: active ones, and archived ones with
    /// a target or a bill that year; by the year's signed spending, largest first, then name.
    pub fn budget_categories(&self, year: i32) -> Vec<CategoryId> {
        let p = Period::year(year);
        let mut v: Vec<(CategoryId, Money, String)> = self
            .categories
            .iter()
            .filter(|c| !c.archived || self.target(c.id, year).is_some() || self.bills.iter().any(|b| b.has_category(c.id) && p.contains(b.date)))
            .map(|c| (c.id, self.category_spent(c.id, p), c.name.to_lowercase()))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
        v.into_iter().map(|x| x.0).collect()
    }
}

/// The year before `year`, cut at `today` when it is the current year; `None` when it hasn't
/// begun.
fn previous_period(year: i32, today: Date) -> Option<Period> {
    let p = Period::year_to_date(year - 1, today);
    (p.from <= p.to).then_some(p)
}

/// The editor's order: the year's signed spending, largest first, then name.
fn sort_by_year_spend(d: &Data, year: i32, lines: &mut [Line]) {
    let order = d.budget_categories(year);
    lines.sort_by_key(|l| order.iter().position(|c| *c == l.category).unwrap_or(usize::MAX));
}

/// A remaining amount's words: `$75.00 left`, `$13.16 over`, `At target`, `$75.00 under`.
pub fn remaining_words(r: Money, fmt: super::MoneyFmt<'_>, closed: bool) -> String {
    if fmt.is_hidden() {
        return super::MASK.to_owned();
    }
    if r < Money::ZERO {
        format!("{} over", (-r).format(fmt))
    } else if r == Money::ZERO {
        "At target".to_owned()
    } else if closed {
        format!("{} under", r.format(fmt))
    } else {
        format!("{} left", r.format(fmt))
    }
}

/// A target as set: whole units when its cents are zero (`$3,000`), else `$84.99`.
pub fn limit_words(m: Money, fmt: super::MoneyFmt<'_>) -> String {
    if m.cents() % 100 == 0 { m.format_whole(fmt) } else { m.format(fmt) }
}

#[cfg(test)]
#[path = "budgets_tests.rs"]
mod tests;
