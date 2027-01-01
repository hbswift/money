//! Expenses' figures for any period (B10): the full period's sums, the matched windows its
//! changes use, the month buckets, by category, the grid and the list. A calendar year keeps
//! `model::expenses`' year arithmetic exactly (its comparison, its average, its twelve months);
//! every other period follows `model::periods`.
//!
//! Every amount shown is the full period's ([`Window::full`]); only differences use the
//! matched windows ([`Window::this`] against [`Window::last`]).

use std::collections::HashMap;
use std::collections::HashSet;

use super::expenses;
use super::expenses::Bill;
use super::expenses::Period;
use super::expenses::Scope;
use super::periods;
use super::periods::Bucket;
use super::periods::Choice;
use super::tags::TagFilter;
use super::BillId;
use super::CategoryId;
use super::Data;
use super::Date;
use super::Money;

pub use super::spending_bundle::SpendingBundle;

/// Shared bill selection criteria used by Spending, What changed?, and spending trends:
/// the utility scope and active tag filter applied on top of a period.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BillSelection {
    pub scope: Scope,
    pub tags: TagFilter,
}

impl BillSelection {
    pub fn new(scope: Scope, tags: TagFilter) -> Self {
        Self { scope, tags }
    }

    /// Whether `b` passes the selection's active tag filter (ignoring utility scope).
    pub fn matches_tags(&self, b: &Bill) -> bool {
        !self.tags.is_active() || self.tags.matches(b)
    }

    /// Whether `b` passes both the utility scope and active tag filter.
    pub fn matches(&self, b: &Bill, utilities: &HashSet<CategoryId>) -> bool {
        (self.scope == Scope::All || b.has_utility(utilities)) && self.matches_tags(b)
    }
}

/// Resolves `choice` on `today` given the earliest bill date in the tag-filtered book.
/// Single source of truth shared by `Data::window`, `Data::window_for`, and `Data::spending_bundle`.
pub(crate) fn window_with_first(choice: Choice, today: Date, first_bill: Option<Date>) -> Window {
    if let Choice::Year(year) = choice {
        let mut cmp = expenses::comparison(year, today);
        if let Some(first) = first_bill
            && cmp.last.from < first.first_of_month()
            && first <= cmp.last.to
        {
            let from = first.first_of_month();
            cmp.last.from = from;
            cmp.this.from = from.with_year(year);
            cmp.since = Some(from);
        }
        return Window { choice, full: Period::year(year), this: cmp.this, last: Some(cmp.last), to_date: cmp.to_date, since: cmp.since };
    }
    let full = choice.resolve(today);
    let matched = if matches!(choice, Choice::All(_)) { None } else { periods::matched(full, first_bill) };
    match matched {
        Some(m) => Window { choice, full, this: m.current, last: Some(m.prior), to_date: false, since: m.clipped },
        None => Window { choice, full, this: full, last: None, to_date: false, since: None },
    }
}

/// What a period is compared over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub choice: Choice,
    /// Every bill dated in it counts in the figures.
    pub full: Period,
    /// The part of `full` compared.
    pub this: Period,
    /// The same dates a year earlier (from the first tracked month); `None` when nothing of it
    /// falls on or after the first bill.
    pub last: Option<Period>,
    /// A calendar year that is the current one: compared to today's date.
    pub to_date: bool,
    /// Tracking began inside the earlier window: the first tracked month.
    pub since: Option<Date>,
}

impl Window {
    /// The calendar year, when the period is one.
    pub fn year(&self) -> Option<i32> {
        match self.choice {
            Choice::Year(y) => Some(y),
            _ => None,
        }
    }

    /// `in 2026` or `from Nov 21, 2025 through Nov 20, 2026`, for sentences.
    pub fn in_words(&self) -> String {
        match self.choice {
            Choice::Year(y) => format!("in {y}"),
            _ if self.full.from == self.full.to => format!("on {}", self.full.from.short()),
            _ => format!("from {} through {}", self.full.from.short(), self.full.to.short()),
        }
    }
}

/// A headline figure: the full sum, and the matched sums its change compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    pub total: Money,
    pub this: Money,
    /// `None` when the earlier window has no bill in scope: nothing to compare.
    pub last: Option<Money>,
}

impl Figure {
    /// The change and its ratio (`None` when the earlier sum is zero).
    pub fn change(&self) -> Option<(Money, Option<f64>)> {
        self.last.map(|last| (self.this - last, last.change_ratio(self.this)))
    }
}

/// One month bucket of the chart: its dates, the total and the utilities in it, and the same
/// days a year earlier (cut to the earlier window), `None` before tracking or with nothing to
/// compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    pub from: Date,
    pub to: Date,
    pub total: Money,
    pub utilities: Money,
    pub prior: Option<Money>,
}

/// A category's line beside the chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CategoryRow {
    pub category: CategoryId,
    /// The full period's sum (what is shown).
    pub full: Money,
    /// The matched sums the change compares.
    pub this: Money,
    pub last: Money,
}

impl CategoryRow {
    pub fn diff(&self) -> Money {
        self.this - self.last
    }
}

/// One category's line of the month grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridRow {
    pub category: CategoryId,
    pub months: Vec<Money>,
    pub has_bills: Vec<bool>,
    pub total: Money,
}

/// Spending by category and month bucket, with row and column totals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub buckets: Vec<Bucket>,
    pub rows: Vec<GridRow>,
    pub months: Vec<Money>,
    pub months_has_bills: Vec<bool>,
    pub total: Money,
}

impl Data {
    /// Months (as first-of-month dates) that have bills, plus today's month, newest first.
    pub fn bill_months(&self, today: Date) -> Vec<Date> {
        let mut months: Vec<Date> = self.bills.iter().map(|b| b.date.first_of_month()).chain([today.first_of_month()]).collect();
        months.sort_unstable_by(|a, b| b.cmp(a));
        months.dedup();
        months
    }

    /// From the first bill to the last (today alone when there is none).
    pub fn all_years(&self, today: Date) -> Period {
        let dates = || self.bills.iter().map(|b| b.date);
        Period { from: dates().min().unwrap_or(today), to: dates().max().unwrap_or(today) }
    }

    /// The window `choice` stands for on `today`.
    pub fn window(&self, choice: Choice, today: Date) -> Window {
        window_with_first(choice, today, self.first_bill_date())
    }

    /// Earliest bill date matching `tags` (equivalent to `self.tagged(tags).first_bill_date()`
    /// without cloning the book).
    pub fn first_bill_date_for(&self, tags: &TagFilter) -> Option<Date> {
        if !tags.is_active() {
            return self.first_bill_date();
        }
        self.bills.iter().filter(|b| tags.matches(b)).map(|b| b.date).min()
    }

    /// The comparison window for `choice` on `today` under `tags` (matches Spending's
    /// `self.tagged(tags).window(choice, today)` without cloning the book).
    pub fn window_for(&self, choice: Choice, today: Date, tags: &TagFilter) -> Window {
        window_with_first(choice, today, self.first_bill_date_for(tags))
    }

    /// Bills in `period` matching `selection` (utility scope and active tag filter).
    /// Shared by Spending, What changed?, and future spending trends so they never disagree.
    pub fn selected_bills<'a>(&'a self, period: Period, selection: &'a BillSelection) -> impl Iterator<Item = &'a Bill> + 'a {
        let utilities = (selection.scope == Scope::Utilities).then(|| self.utility_id_set());
        self.bills.iter().filter(move |b| {
            period.contains(b.date)
                && utilities.as_ref().is_none_or(|u| b.has_utility(u))
                && selection.matches_tags(b)
        })
    }

    /// Whether any bill in `period` matches `selection`.
    pub fn has_selected_bills(&self, period: Period, selection: &BillSelection) -> bool {
        self.selected_bills(period, selection).next().is_some()
    }

    /// Total of bills in `period` matching `selection` (counting only in-scope parts for split bills).
    pub fn selected_total(&self, period: Period, selection: &BillSelection) -> Money {
        let utilities = (selection.scope == Scope::Utilities).then(|| self.utility_id_set());
        self.bills
            .iter()
            .filter(|b| period.contains(b.date) && selection.matches_tags(b))
            .map(|b| utilities.as_ref().map_or(b.amount, |u| b.utility_amount(u)))
            .sum()
    }

    /// Set of utility category ids for O(1) scope checks.
    pub(crate) fn utility_id_set(&self) -> HashSet<CategoryId> {
        self.categories.iter().filter(|c| c.utility).map(|c| c.id).collect()
    }

    /// The headline figure for `scope` over `w`.
    pub fn figure_in(&self, w: &Window, scope: Scope) -> Figure {
        let last = w.last.filter(|p| self.has_bills(*p, scope)).map(|p| self.total(p, scope));
        Figure { total: self.total(w.full, scope), this: self.total(w.this, scope), last }
    }

    /// The average per month and the months it divides by.
    pub fn average_in(&self, w: &Window, today: Date, scope: Scope) -> (Money, i64) {
        if let Some(year) = w.year() {
            let (avg, n) = self.monthly_average(year, today, scope);
            return (avg, i64::from(n));
        }
        let months = periods::average_months(w.choice, w.full, self.first_bill_date());
        (periods::average(self.total(w.full, scope), months), months)
    }

    /// The tracking began inside the period: the first tracked month, for "Since …".
    pub fn tracked_since(&self, w: &Window) -> Option<Date> {
        let first = self.first_bill_date()?.first_of_month();
        (first > w.full.from).then_some(first)
    }

    /// The chart's buckets: twelve months for a calendar year, else every month the period
    /// touches (partial ends included).
    pub fn months_in(&self, w: &Window, scope: Scope) -> Vec<Month> {
        let buckets = buckets_of(w);
        let mut months: Vec<Month> = buckets.iter().map(|b| Month { from: b.from, to: b.to, total: Money::ZERO, utilities: Money::ZERO, prior: None }).collect();
        let utilities = self.utility_id_set();
        for b in self.bills_in(w.full, scope) {
            if let Some(m) = months.iter_mut().find(|m| m.from <= b.date && b.date <= m.to) {
                let util = b.utility_amount(&utilities);
                m.total += if scope == Scope::Utilities { util } else { b.amount };
                m.utilities += util;
            }
        }
        if let Some(year) = w.year() {
            for (m, prior) in months.iter_mut().zip(self.prior_months(year, scope)) {
                m.prior = prior;
            }
            return months;
        }
        let Some(last) = w.last.filter(|p| self.has_bills(*p, scope)) else { return months };
        for (m, b) in months.iter_mut().zip(&buckets) {
            let before = b.year_before();
            let cut = Period { from: before.from.max(last.from), to: before.to.min(last.to) };
            if cut.from <= cut.to {
                m.prior = Some(self.total(cut, scope));
            }
        }
        months
    }

    /// By category: the full sum shown, and the matched sums the change compares. Categories
    /// with a bill in either, in category order (unknown ones last).
    pub fn categories_in(&self, w: &Window, scope: Scope) -> (Vec<CategoryRow>, bool) {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_id_set());
        let mut sums: HashMap<CategoryId, (Money, Money, Money)> = HashMap::new();
        // A calendar year shows what it compares (the year so far), as it always has.
        let shown = if w.year().is_some() { w.this } else { w.full };
        for b in self.bills_in(shown, scope) {
            for (cat, amt) in b.parts().filter(|(c, _)| utilities.as_ref().is_none_or(|u| u.contains(c))) {
                sums.entry(cat).or_default().0 += amt;
            }
        }
        for b in self.bills_in(w.this, scope) {
            for (cat, amt) in b.parts().filter(|(c, _)| utilities.as_ref().is_none_or(|u| u.contains(c))) {
                sums.entry(cat).or_default().1 += amt;
            }
        }
        let last = w.last.filter(|p| self.has_bills(*p, scope));
        if let Some(p) = last {
            for b in self.bills_in(p, scope) {
                for (cat, amt) in b.parts().filter(|(c, _)| utilities.as_ref().is_none_or(|u| u.contains(c))) {
                    sums.entry(cat).or_default().2 += amt;
                }
            }
        }
        let rows = self
            .category_order(sums.keys().copied())
            .into_iter()
            .map(|category| {
                let (full, this, last) = sums.get(&category).copied().unwrap_or_default();
                CategoryRow { category, full, this, last }
            })
            .collect();
        (rows, last.is_some())
    }

    /// Spending by category and month bucket over the full period.
    pub fn grid_in(&self, w: &Window, scope: Scope) -> Grid {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_id_set());
        let buckets = buckets_of(w);
        let n = buckets.len();
        let mut by: HashMap<CategoryId, Vec<Money>> = HashMap::new();
        let mut has: HashMap<CategoryId, Vec<bool>> = HashMap::new();
        for b in self.bills_in(w.full, scope) {
            if let Some(i) = buckets.iter().position(|m| m.from <= b.date && b.date <= m.to) {
                for (cat, amt) in b.parts().filter(|(c, _)| utilities.as_ref().is_none_or(|u| u.contains(c))) {
                    by.entry(cat).or_insert_with(|| vec![Money::ZERO; n])[i] += amt;
                    has.entry(cat).or_insert_with(|| vec![false; n])[i] = true;
                }
            }
        }
        let mut order: Vec<CategoryId> = self
            .categories
            .iter()
            .filter(|c| (!c.archived && (scope == Scope::All || c.utility)) || by.contains_key(&c.id))
            .map(|c| c.id)
            .collect();
        let mut unknown: Vec<CategoryId> = by.keys().filter(|id| self.category(**id).is_none()).copied().collect();
        unknown.sort_unstable();
        order.extend(unknown);
        let rows: Vec<GridRow> = order
            .into_iter()
            .map(|category| {
                let months = by.get(&category).cloned().unwrap_or_else(|| vec![Money::ZERO; n]);
                let has_bills = has.get(&category).cloned().unwrap_or_else(|| vec![false; n]);
                GridRow { category, total: months.iter().copied().sum(), months, has_bills }
            })
            .collect();
        let months: Vec<Money> = (0..n).map(|i| rows.iter().map(|r| r.months[i]).sum()).collect();
        let months_has_bills: Vec<bool> = (0..n).map(|i| rows.iter().any(|r| r.has_bills[i])).collect();
        Grid { total: months.iter().copied().sum(), months, months_has_bills, rows, buckets }
    }

    /// Bills dated in `p` in `scope` (and `category`), matching `search`, newest first; bills on
    /// one date newest-logged first.
    pub fn matching_in(&self, p: Period, scope: Scope, category: Option<CategoryId>, search: &str) -> Vec<BillId> {
        self.matching_bill_rows(p, scope, category, search, |_| true).into_iter().map(|b| b.id).collect()
    }

    /// Bills matching `p`, `scope`, `category`, `search`, and `keep`, returned as `(BillId, index)`
    /// newest first so virtual tables can index `Data::bills` directly in O(1).
    pub fn matching_bill_indices(
        &self,
        p: Period,
        scope: Scope,
        category: Option<CategoryId>,
        search: &str,
        keep: impl Fn(&Bill) -> bool,
    ) -> Vec<(BillId, usize)> {
        let query = search.trim().to_lowercase();
        let symbol = if query.is_empty() { String::new() } else { self.symbol().to_lowercase() };
        let utilities = (scope == Scope::Utilities).then(|| self.utility_id_set());
        if let Some(u) = &utilities
            && category.is_some_and(|c| !u.contains(&c))
        {
            return Vec::new();
        }
        let mut rows: Vec<(Date, BillId, usize)> = self
            .bills
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                p.contains(b.date)
                    && utilities.as_ref().is_none_or(|u| b.has_utility(u))
                    && category.is_none_or(|c| b.has_category(c))
                    && keep(b)
                    && (query.is_empty()
                        || b.payee.to_lowercase().contains(&query)
                        || b.note.to_lowercase().contains(&query)
                        || b.tags.iter().any(|t| t.to_lowercase().contains(&query))
                        || b.parts().any(|(c, a)| {
                            self.category(c).is_some_and(|cat| cat.name.to_lowercase().contains(&query))
                                || a.format_plain().contains(&query)
                                || a.format_unmasked(&symbol).contains(&query)
                        })
                        || utilities.as_ref().and_then(|u| b.utility_amount_opt(u)).is_some_and(|m| {
                            m.format_plain().contains(&query) || m.format_unmasked(&symbol).contains(&query)
                        })
                        || b.amount.format_plain().contains(&query)
                        || b.amount.format_unmasked(&symbol).contains(&query)
                        || b.date.short().to_lowercase().contains(&query))
            })
            .map(|(i, b)| (b.date, b.id, i))
            .collect();
        rows.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        rows.into_iter().map(|(_, id, i)| (id, i)).collect()
    }

    /// Keep the matching bills borrowed so a preview or export can use them directly.
    /// Apply any extra restrictions before sorting the rows.
    pub fn matching_bill_rows(&self, p: Period, scope: Scope, category: Option<CategoryId>, search: &str, keep: impl Fn(&Bill) -> bool) -> Vec<&Bill> {
        self.matching_bill_indices(p, scope, category, search, keep)
            .into_iter()
            .map(|(_, i)| &self.bills[i])
            .collect()
    }

    /// `ids` in category order, unknown categories last (by id).
    pub fn category_order(&self, ids: impl IntoIterator<Item = CategoryId>) -> Vec<CategoryId> {
        let ids: Vec<CategoryId> = ids.into_iter().collect();
        let mut order: Vec<CategoryId> = self.categories.iter().map(|c| c.id).filter(|id| ids.contains(id)).collect();
        let mut unknown: Vec<CategoryId> = ids.iter().filter(|id| self.category(**id).is_none()).copied().collect();
        unknown.sort_unstable();
        unknown.dedup();
        order.extend(unknown);
        order
    }
}

/// The chart's months: a calendar year's twelve, else the months the period touches.
fn buckets_of(w: &Window) -> Vec<Bucket> {
    periods::buckets(w.full)
}

#[cfg(test)]
#[path = "spending_tests.rs"]
mod tests;
