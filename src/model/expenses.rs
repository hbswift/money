//! Expense data: user-editable categories and bills logged one by one, and the arithmetic the
//! Expenses screen (and the Overview) shows: year totals, utilities-only totals, the
//! month-by-category grid, monthly sums, and year over year to the same date.
//!
//! Everything here is pure: views call these and only format the results.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::splits::SplitLine;
use super::{BillId, CategoryId, Data, Date, Money};

/// The categories a new file starts with: name and whether it is a utility.
pub const DEFAULT_CATEGORIES: &[(&str, bool)] = &[
    ("Electricity", true),
    ("Gas", true),
    ("Water", true),
    ("Internet", true),
    ("Phone", true),
    ("Trash", true),
    ("Housing", false),
    ("Insurance", false),
    ("Groceries", false),
    ("Transport", false),
    ("Subscriptions", false),
    ("Health", false),
    ("Other", false),
];

/// A bill category. `utility` puts it in the utilities totals and filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpenseCategory {
    pub id: CategoryId,
    pub name: String,
    pub utility: bool,
    /// Hidden from pickers for new bills; bills that use it keep it. Archive a category that has
    /// bills instead of deleting it.
    #[serde(default)]
    pub archived: bool,
}

/// One bill paid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bill {
    pub id: BillId,
    pub date: Date,
    pub category: CategoryId,
    /// Positive amount paid (a refund may be negative).
    pub amount: Money,
    #[serde(default)]
    pub payee: String,
    #[serde(default)]
    pub note: String,
    /// Free-text tags ("vacation 2027", "reimbursable"); see `model::tags`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// "Pays debt": the liability this whole bill was paid toward (a mortgage, a loan), for
    /// reminders, Cash flow's gap checks and Saved vs grew. It never adds spending: the bill
    /// counts once, as any bill does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt: Option<super::AccountId>,
    /// Category breakdown when split across two or more categories (`model::splits`). Empty for an ordinary bill.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<SplitLine>,
    /// The receipts attached to it (`model::attachments`). Empty for most bills.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<super::Attachment>,
}

/// What a bill form produces: a bill without its id.
#[derive(Clone, Debug, PartialEq)]
pub struct BillInput {
    pub date: Date,
    pub category: CategoryId,
    pub amount: Money,
    pub payee: String,
    pub note: String,
    pub tags: Vec<String>,
    pub debt: Option<super::AccountId>,
    pub splits: Vec<SplitLine>,
}

/// Which bills count: every bill, or only those in utility categories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scope {
    #[default]
    All,
    Utilities,
}

/// An inclusive span of dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period {
    pub from: Date,
    pub to: Date,
}

impl Period {
    /// January 1 to December 31 of `year`.
    pub fn year(year: i32) -> Period {
        let from = Date::new(year, 1, 1);
        let to = Date::new(year, 12, 31);
        match (from, to) {
            (Some(from), Some(to)) => Period { from, to },
            // Outside chrono's range: an empty period.
            _ => Period { from: Date::new(1970, 1, 2).unwrap_or_else(Date::today), to: Date::new(1970, 1, 1).unwrap_or_else(Date::today) },
        }
    }

    /// `year` through `today`: the whole of a past year, January 1 to today in the current one
    /// (empty for a year that hasn't begun).
    pub fn year_to_date(year: i32, today: Date) -> Period {
        let whole = Period::year(year);
        Period { from: whole.from, to: whole.to.min(today) }
    }

    pub fn contains(self, d: Date) -> bool {
        self.from <= d && d <= self.to
    }

    /// Whether the period is a whole calendar year.
    pub fn is_whole_year(self) -> bool {
        self == Period::year(self.from.year())
    }
}

/// The two periods a year is compared over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub year: i32,
    /// The selected year, up to today if it is the current year.
    pub this: Period,
    /// The year before, cut at the same month and day when `to_date`.
    pub last: Period,
    /// The selected year is the current, incomplete year: both periods end on today's month
    /// and day, so a partial year isn't compared with a whole one.
    pub to_date: bool,
    /// Bills begin partway through the year before: both periods start at the month the first
    /// bill was logged in (see [`Data::comparison`]), so the months before it don't count as
    /// spending nothing.
    pub since: Option<Date>,
}

/// How `year` is compared with the year before, given `today`: to the same date for the current
/// year (Feb 29 compares with Feb 28), whole years otherwise.
pub fn comparison(year: i32, today: Date) -> Comparison {
    let (this, last) = (Period::year(year), Period::year(year - 1));
    if year == today.year() {
        Comparison {
            year,
            this: Period { from: this.from, to: today },
            last: Period { from: last.from, to: today.with_year(year - 1) },
            to_date: true,
            since: None,
        }
    } else {
        Comparison { year, this, last, to_date: false, since: None }
    }
}

/// One headline figure for a year: the year's total, and the comparison with the year before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    /// Every bill dated in the year.
    pub total: Money,
    /// Bills dated from January 1 through today: every bill of a past year, none dated ahead
    /// in the current one. What the Overview's headline says, so it and its comparison (to
    /// date against last year to date) describe the same thing.
    pub to_date: Money,
    /// Bills in [`Comparison::this`] (the same as `total` except for future-dated bills in the
    /// current year, and months before tracking began in a year compared from then).
    pub this: Money,
    /// Bills in [`Comparison::last`]; `None` when there are none (in scope), so there is
    /// nothing to compare with.
    pub last: Option<Money>,
}

impl Figure {
    /// The change against last year, and its ratio (`None` when last year's total is zero).
    pub fn change(&self) -> Option<(Money, Option<f64>)> {
        self.last.map(|last| (self.this - last, last.change_ratio(self.this)))
    }
}

/// One line of the year-over-year table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YoyRow {
    /// `None` for the totals line.
    pub category: Option<CategoryId>,
    pub this: Money,
    pub last: Money,
}

impl YoyRow {
    pub fn diff(&self) -> Money {
        self.this - self.last
    }

    /// The change as a fraction of last year (`None` when last year is zero).
    pub fn ratio(&self) -> Option<f64> {
        self.last.change_ratio(self.this)
    }
}

/// Per category: this year against last year over a [`Comparison`].
#[derive(Clone, Debug, PartialEq)]
pub struct YearOverYear {
    pub cmp: Comparison,
    /// Categories with a bill in either period, in category order.
    pub rows: Vec<YoyRow>,
    pub total: YoyRow,
    /// Whether [`Comparison::last`] has any bill in scope.
    pub has_last: bool,
}

/// One category's line of the month grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridRow {
    pub category: CategoryId,
    pub months: [Money; 12],
    pub total: Money,
}

/// Spending by category and month for one year, with row and column totals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthGrid {
    /// Every active category in scope, then any other category with bills in the year.
    pub rows: Vec<GridRow>,
    /// Column totals.
    pub months: [Money; 12],
    pub total: Money,
}

impl Data {
    pub fn category(&self, id: CategoryId) -> Option<&ExpenseCategory> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// Whether any part of `bill` belongs to a utility category (false for unknown categories).
    pub fn is_utility(&self, bill: &Bill) -> bool {
        bill.parts().any(|(c, _)| self.category(c).is_some_and(|cat| cat.utility))
    }

    /// Categories offered for new bills, in order.
    pub fn active_categories(&self) -> impl Iterator<Item = &ExpenseCategory> {
        self.categories.iter().filter(|c| !c.archived)
    }

    pub fn bill(&self, id: BillId) -> Option<&Bill> {
        self.bills.iter().find(|b| b.id == id)
    }

    /// Whether `bill` counts in `scope`.
    pub fn in_scope(&self, bill: &Bill, scope: Scope) -> bool {
        match scope {
            Scope::All => true,
            Scope::Utilities => self.is_utility(bill),
        }
    }

    /// Whether category `id` counts in `scope`.
    fn category_in_scope(&self, id: CategoryId, scope: Scope) -> bool {
        scope == Scope::All || self.category(id).is_some_and(|c| c.utility)
    }

    /// The set of utility category ids, for counting many bills without a lookup each.
    fn utility_ids(&self) -> HashSet<CategoryId> {
        self.categories.iter().filter(|c| c.utility).map(|c| c.id).collect()
    }

    /// Bills dated in `period` that count in `scope`.
    pub fn bills_in(&self, period: Period, scope: Scope) -> impl Iterator<Item = &Bill> {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_ids());
        self.bills.iter().filter(move |b| period.contains(b.date) && utilities.as_ref().is_none_or(|u| b.has_utility(u)))
    }

    /// The sum of bills in `period` and `scope` (refunds subtract; split bills add only their in-scope parts).
    pub fn total(&self, period: Period, scope: Scope) -> Money {
        let u = (scope == Scope::Utilities).then(|| self.utility_ids());
        self.bills.iter().filter(|b| period.contains(b.date)).map(|b| u.as_ref().map_or(b.amount, |u| b.utility_amount(u))).sum()
    }

    /// Whether any bill in `scope` is dated in `period`.
    pub fn has_bills(&self, period: Period, scope: Scope) -> bool {
        self.bills_in(period, scope).next().is_some()
    }

    /// The date of the first bill ever logged.
    pub fn first_bill_date(&self) -> Option<Date> {
        self.bills.iter().map(|b| b.date).min()
    }

    /// Years that have bills, plus today's year, newest first.
    pub fn bill_years(&self, today: Date) -> Vec<i32> {
        let mut years: Vec<i32> = self.bills.iter().map(|b| b.date.year()).chain([today.year()]).collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        years
    }

    /// [`comparison`], starting both periods at the month of the first bill ever logged when
    /// that falls inside last year's period: a year tracking began in December is compared
    /// December to December, not as eleven empty months against a full year.
    pub fn comparison(&self, year: i32, today: Date) -> Comparison {
        let mut cmp = comparison(year, today);
        if let Some(first) = self.first_bill_date()
            && cmp.last.from < first.first_of_month()
            && first <= cmp.last.to
        {
            let from = first.first_of_month();
            cmp.last.from = from;
            cmp.this.from = from.with_year(year);
            cmp.since = Some(from);
        }
        cmp
    }

    /// The headline figure for `year` in `scope`, compared with the year before over
    /// [`Data::comparison`]'s periods.
    pub fn figure(&self, year: i32, today: Date, scope: Scope) -> Figure {
        let cmp = self.comparison(year, today);
        let last = self.has_bills(cmp.last, scope).then(|| self.total(cmp.last, scope));
        let to_date = self.total(Period::year_to_date(year, today), scope);
        Figure { total: self.total(Period::year(year), scope), to_date, this: self.total(cmp.this, scope), last }
    }

    /// The average per month of `year` over the months of [`Comparison::this`]: every month of
    /// a past year, January to today's month (counted whole) of the current one, starting at
    /// the month of the first bill ever logged if that falls in `year` (a year tracking began
    /// in isn't averaged over months before it). Rounded to the cent. Returns the average and
    /// the number of months.
    pub fn monthly_average(&self, year: i32, today: Date, scope: Scope) -> (Money, u32) {
        let cmp = comparison(year, today);
        let first = self.first_bill_date().filter(|d| d.year() == year).map_or(1, |d| d.month());
        let months = (cmp.this.to.month() + 1).saturating_sub(first).max(1);
        let total = self.total(cmp.this, scope).cents();
        let n = i64::from(months);
        // Round half away from zero.
        let cents = (total + total.signum() * (n / 2)) / n;
        (Money::from_cents(cents), months)
    }

    /// [`Data::monthly_totals`] counting only bills dated on or before `today`.
    pub fn monthly_totals_to_date(&self, year: i32, today: Date, scope: Scope) -> [Money; 12] {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_ids());
        let mut months = [Money::ZERO; 12];
        for b in self.bills_in(Period::year_to_date(year, today), scope) {
            months[month_index(b.date)] += utilities.as_ref().map_or(b.amount, |u| b.utility_amount(u));
        }
        months
    }

    /// Totals for each month of `year` (January first).
    pub fn monthly_totals(&self, year: i32, scope: Scope) -> [Money; 12] {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_ids());
        let mut months = [Money::ZERO; 12];
        for b in self.bills_in(Period::year(year), scope) {
            months[month_index(b.date)] += utilities.as_ref().map_or(b.amount, |u| b.utility_amount(u));
        }
        months
    }

    /// Each prior-year comparison starts with the first tracked month.
    /// A tracked month without bills is a real zero, even after filtering.
    pub fn prior_months(&self, year: i32, scope: Scope) -> [Option<Money>; 12] {
        if !self.has_bills(Period::year(year - 1), scope) { return [None; 12]; }
        let first = self.first_bill_date().filter(|d| d.year() == year - 1).map_or(1, |d| d.month() as usize);
        let prior = self.monthly_totals(year - 1, scope);
        std::array::from_fn(|i| (i + 1 >= first).then_some(prior[i]))
    }

    /// Spending by category and month in `year`, with row and column totals.
    pub fn month_grid(&self, year: i32, scope: Scope) -> MonthGrid {
        let utilities = (scope == Scope::Utilities).then(|| self.utility_ids());
        let mut by_category: HashMap<CategoryId, [Money; 12]> = HashMap::new();
        for b in self.bills_in(Period::year(year), scope) {
            let mi = month_index(b.date);
            for (cat, amt) in b.parts().filter(|(c, _)| utilities.as_ref().is_none_or(|u| u.contains(c))) {
                by_category.entry(cat).or_insert([Money::ZERO; 12])[mi] += amt;
            }
        }
        // Active categories in scope, always; others (archived, unknown) only with bills.
        let mut order: Vec<CategoryId> = self
            .categories
            .iter()
            .filter(|c| (!c.archived && self.category_in_scope(c.id, scope)) || by_category.contains_key(&c.id))
            .map(|c| c.id)
            .collect();
        let mut unknown: Vec<CategoryId> = by_category.keys().filter(|id| self.category(**id).is_none()).copied().collect();
        unknown.sort_unstable();
        order.extend(unknown);
        let rows: Vec<GridRow> = order
            .into_iter()
            .map(|category| {
                let months = by_category.get(&category).copied().unwrap_or([Money::ZERO; 12]);
                GridRow { category, months, total: months.iter().sum() }
            })
            .collect();
        let mut months = [Money::ZERO; 12];
        for r in &rows {
            for (total, m) in months.iter_mut().zip(r.months) {
                *total += m;
            }
        }
        MonthGrid { total: months.iter().sum(), months, rows }
    }

    /// Per category, `year` against the year before over [`Data::comparison`]'s periods.
    pub fn year_over_year(&self, year: i32, today: Date, scope: Scope) -> YearOverYear {
        let cmp = self.comparison(year, today);
        let u = (scope == Scope::Utilities).then(|| self.utility_ids());
        let mut sums: HashMap<CategoryId, (Money, Money)> = HashMap::new();
        for (p, is_this) in [(cmp.this, true), (cmp.last, false)] {
            for b in self.bills_in(p, scope) {
                for (cat, amt) in b.parts().filter(|(c, _)| u.as_ref().is_none_or(|u| u.contains(c))) {
                    let e = sums.entry(cat).or_default();
                    if is_this { e.0 += amt; } else { e.1 += amt; }
                }
            }
        }
        let mut order: Vec<CategoryId> = self.categories.iter().map(|c| c.id).filter(|id| sums.contains_key(id)).collect();
        let mut unknown: Vec<CategoryId> = sums.keys().filter(|id| self.category(**id).is_none()).copied().collect();
        unknown.sort_unstable();
        order.extend(unknown);
        let rows: Vec<YoyRow> = order
            .into_iter()
            .map(|id| {
                let (this, last) = sums.get(&id).copied().unwrap_or_default();
                YoyRow { category: Some(id), this, last }
            })
            .collect();
        let total = YoyRow { category: None, this: rows.iter().map(|r| r.this).sum(), last: rows.iter().map(|r| r.last).sum() };
        YearOverYear { cmp, rows, total, has_last: self.has_bills(cmp.last, scope) }
    }

    /// Ids of the bills in `year` and `scope` (and `category`, if given), newest and newest-logged first.
    pub fn bill_list(&self, year: i32, scope: Scope, category: Option<CategoryId>) -> Vec<BillId> {
        self.matching_bills(year, scope, category, "")
    }

    /// Search only within the visible bill list: everything else still describes the whole year.
    pub fn matching_bills(&self, year: i32, scope: Scope, category: Option<CategoryId>, search: &str) -> Vec<BillId> {
        self.matching_in(Period::year(year), scope, category, search)
    }

    /// Logs a bill. Returns its id.
    pub fn add_bill(&mut self, input: BillInput) -> BillId {
        let id = BillId(self.new_id());
        let tags = self.tag_spellings(input.tags);
        let mut bill = Bill { id, date: input.date, category: input.category, amount: input.amount, payee: input.payee, note: input.note, tags, debt: input.debt, splits: input.splits, files: Vec::new() };
        bill.normalize_splits();
        self.bills.push(bill);
        id
    }

    /// Replaces bill `id`'s fields. False when there is no such bill.
    pub fn update_bill(&mut self, id: BillId, input: BillInput) -> bool {
        if self.bill(id).is_some_and(|b| b.payee != input.payee || b.debt != input.debt || b.amount.is_positive() != input.amount.is_positive()) { self.keep_subscription_bills(id, (input.debt.is_none() && input.amount.is_positive()).then_some(&*input.payee)); }
        self.unusual_bill_changing(id, Some(&input));
        let tags = self.tag_spellings(input.tags);
        let Some(b) = self.bills.iter_mut().find(|b| b.id == id) else { return false };
        *b = Bill { id, date: input.date, category: input.category, amount: input.amount, payee: input.payee, note: input.note, tags, debt: input.debt, splits: input.splits, files: std::mem::take(&mut b.files) };
        b.normalize_splits();
        true
    }

    /// Removes bill `id`. False when there is no such bill.
    pub fn delete_bill(&mut self, id: BillId) -> bool {
        self.keep_subscription_bills(id, None);
        self.unusual_bill_changing(id, None);
        self.bills.extract_if(.., |b| b.id == id).count() > 0
    }

    /// Whether another category (archived ones included) already has this name, ignoring case
    /// and surrounding spaces.
    pub fn category_name_taken(&self, name: &str, except: Option<CategoryId>) -> bool {
        let name = name.trim().to_lowercase();
        self.categories.iter().any(|c| Some(c.id) != except && c.name.trim().to_lowercase() == name)
    }

    /// Adds a category at the end of the list. Returns its id.
    pub fn add_category(&mut self, name: &str, utility: bool) -> CategoryId {
        let id = CategoryId(self.new_id());
        self.categories.push(ExpenseCategory { id, name: name.trim().to_owned(), utility, archived: false });
        id
    }

    /// Renames category `id` and sets its utility flag. False when there is no such category.
    pub fn update_category(&mut self, id: CategoryId, name: &str, utility: bool) -> bool {
        let Some(c) = self.categories.iter_mut().find(|c| c.id == id) else { return false };
        c.name = name.trim().to_owned();
        c.utility = utility;
        true
    }

    /// Archives (hides from new bills) or restores category `id`. Its bills keep it. False when
    /// there is no such category.
    pub fn set_category_archived(&mut self, id: CategoryId, archived: bool) -> bool {
        let Some(c) = self.categories.iter_mut().find(|c| c.id == id) else { return false };
        c.archived = archived;
        true
    }

    /// Whether a bill, a reminder or a budget target names category `id` (it is then archived,
    /// never deleted, so nothing points at a category that is gone).
    pub fn category_in_use(&self, id: CategoryId) -> bool {
        self.category_bill_count(id) > 0 || self.reminders.iter().any(|r| r.category == id) || self.budgets.iter().any(|t| t.category == id)
    }

    /// Deletes category `id` if nothing uses it ([`Data::category_in_use`]). False (and nothing
    /// changes) when something does or there is no such category: archive it instead.
    pub fn delete_category(&mut self, id: CategoryId) -> bool {
        if self.category_in_use(id) {
            return false;
        }
        let before = self.categories.len();
        self.categories.retain(|c| c.id != id);
        self.categories.len() != before
    }
}

/// 0 for January to 11 for December.
fn month_index(d: Date) -> usize {
    (d.month() as usize).clamp(1, 12) - 1
}

#[cfg(test)]
#[path = "expenses_tests.rs"]
mod tests;
