//! Spending trends for a category or payee (issue #37): monthly totals over Expenses' chosen
//! period with a rolling average over complete months with records, incomplete-month and
//! record-gap marks, bill count and typical (average and median) bill amount, per-month bill
//! lists, and a breakdown by payee (for a category) or by category (for a payee).
//!
//! All bill selection and date comparison rules come straight from `model::spending`
//! (`BillSelection`, `Data::window_for`) and `model::payees` (`key`, `tidy`, `label`), so
//! Spending, What changed?, and Trends never disagree.
//!
//! Exact cent invariants (guaranteed for every book, scope, period, tag filter, and refund):
//! - For every month bucket: `sum(month.bills) == month.total`.
//! - Across plotted buckets: `sum(months.total) == trend.full_total`.
//! - Across breakdown rows: `sum(row.full) == trend.full_total`,
//!   `sum(row.current) == trend.current_total`, `sum(row.prior) == trend.prior_total`.

#[path = "spending_trend_calc.rs"]
mod calc;

use std::cmp::Ordering;
use std::collections::HashMap;

use super::expenses::{Period, Scope};
use super::payees;
use super::periods::Choice;
use super::spending::BillSelection;
use super::spending::Window;
use super::spending_change::PercentChange;
use super::BillId;
use super::CategoryId;
use super::Data;
use super::Date;
use super::Money;

/// Whether Trends follows a category (or combined Utilities) or a payee.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TrendMode {
    #[default]
    Category,
    Payee,
}

/// A category choice in Trends: one category, or all utility categories combined (`Scope::All`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrendCategory {
    Category(CategoryId),
    Utilities,
}

/// The category or payee Trends is plotting.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TrendSubject {
    Category(TrendCategory),
    Payee(String),
}

impl TrendSubject {
    pub fn mode(&self) -> TrendMode {
        match self {
            TrendSubject::Category(_) => TrendMode::Category,
            TrendSubject::Payee(_) => TrendMode::Payee,
        }
    }
}

/// One selectable entry in the Category or Payee picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrendOption {
    pub subject: TrendSubject,
    pub label: String,
    /// Raw category name for icon matching (or the payee's latest bill category name).
    pub match_name: String,
    pub full_total: Money,
    pub prior_total: Money,
    pub bill_count: usize,
}

/// Available subjects for a period, scope, and tag filter (computed once per filter change).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrendCatalog {
    pub window: Window,
    pub has_prior: bool,
    pub full_count: usize,
    /// Bills in `window.full` matching `scope` regardless of active tags (avoids rescanning on hover).
    pub scope_full_count: usize,
    pub categories: Vec<TrendOption>,
    pub payees: Vec<TrendOption>,
}

impl TrendCatalog {
    pub fn options(&self, mode: TrendMode) -> &[TrendOption] {
        match mode {
            TrendMode::Category => &self.categories,
            TrendMode::Payee => &self.payees,
        }
    }

    pub fn has_subject(&self, subject: &TrendSubject) -> bool {
        self.options(subject.mode()).iter().any(|o| o.subject == *subject)
    }
}

/// Why a month bucket is incomplete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IncompleteKind {
    /// Current calendar month still in progress as of `today`.
    InProgress,
    /// Partial month at the start or end of a rolling or custom date range.
    PartialRange,
    /// Future calendar month (starts after `today`, included because of a future-dated bill).
    Future,
}

/// Completeness and record coverage of one calendar month bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MonthStatus {
    /// Complete calendar month after records began with at least one bill in the book.
    Complete,
    /// Incomplete month (in progress, partial range boundary, or future).
    Incomplete(IncompleteKind),
    /// Strictly before the month of the book's earliest recorded bill.
    BeforeRecords,
    /// Complete month after records began with zero bills recorded anywhere in the book.
    RecordGap,
}

impl MonthStatus {
    pub fn is_complete(self) -> bool {
        self == MonthStatus::Complete
    }

    pub fn is_incomplete(self) -> bool {
        matches!(self, MonthStatus::Incomplete(_))
    }
}

/// One individual bill (or split portion) in a selected month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrendBill {
    pub id: BillId,
    pub date: Date,
    pub amount: Money,
    /// Whole bill amount when `amount` is a split portion; `None` when the full bill counts.
    pub bill_total: Option<Money>,
    pub category: CategoryId,
    pub category_label: String,
    pub payee_key: String,
    pub payee_label: String,
    pub note: String,
}

/// One calendar month point on the trend chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrendMonth {
    pub year: i32,
    pub month: u32,
    pub from: Date,
    pub to: Date,
    pub status: MonthStatus,
    pub total: Money,
    pub prior: Option<Money>,
    /// Exact prior-year date span compared for this bucket (differs from a whole month on partial/to-date buckets).
    pub prior_span: Option<Period>,
    /// True when at least one bill of this subject in this bucket is dated strictly after `today`.
    pub has_future_bills: bool,
    /// True 3-month rolling average over the 3 consecutive complete calendar months ending at
    /// this month (including earlier recorded months before the chosen period when available).
    pub rolling_avg: Option<Money>,
    pub bill_count: usize,
    pub refund_count: usize,
    pub average_bill: Option<Money>,
    /// Bills in this month for the selected subject, newest first (then id descending).
    pub bills: Vec<TrendBill>,
}

impl TrendMonth {
    pub fn ym(&self) -> (i32, u32) {
        (self.year, self.month)
    }
}

/// One row of the breakdown below the chart: payees in a category, or categories for a payee.
#[derive(Clone, Debug, PartialEq)]
pub struct TrendBreakdownRow {
    pub subject: TrendSubject,
    pub label: String,
    pub match_name: String,
    pub bills: usize,
    pub prior_bills: usize,
    pub full_total: Money,
    pub average_bill: Option<Money>,
    pub current: Money,
    pub prior: Money,
    pub diff: Money,
    pub percent: PercentChange,
}

/// Complete pure derivation for Expenses › Trends for one chosen category or payee.
#[derive(Clone, Debug, PartialEq)]
pub struct SpendingTrend {
    pub window: Window,
    pub subject: TrendSubject,
    pub label: String,
    pub match_name: String,
    /// Earliest bill date anywhere in the book (for honest record-start wording).
    pub first_book_bill: Option<Date>,
    /// Earliest bill date matching active tags (for matched comparison notes).
    pub first_tagged_bill: Option<Date>,
    pub has_prior: bool,
    /// Full-period totals (`window.full`, matching Spending).
    pub full_total: Money,
    pub full_bills: usize,
    pub full_refunds: usize,
    pub average_bill: Option<Money>,
    pub median_bill: Option<Money>,
    /// Matched-window totals (`window.this` vs `window.last`, matching What changed?).
    pub current_total: Money,
    pub current_bills: usize,
    pub current_average_bill: Option<Money>,
    pub prior_total: Money,
    pub prior_bills: usize,
    pub prior_average_bill: Option<Money>,
    pub diff: Money,
    pub percent: PercentChange,
    /// Complete-month summary for the 3-month rolling average & legend.
    pub complete_months: usize,
    /// Count of plotted months that have a 3-month rolling average point.
    pub rolling_points: usize,
    /// True when at least one plotted 3-month average drew on recorded months before `window.full.from`.
    pub rolling_uses_earlier: bool,
    pub has_incomplete: bool,
    pub has_future_bills: bool,
    pub has_record_gaps: bool,
    pub has_before_records: bool,
    /// Plotted monthly points in chronological order.
    pub months: Vec<TrendMonth>,
    /// Breakdown rows (payees in category, or categories for payee).
    pub breakdown: Vec<TrendBreakdownRow>,
}

impl SpendingTrend {
    /// Resolves the active month `(year, month)`: keeps `stored` if present in `self.months`,
    /// otherwise picks the latest complete month with bills, then the latest month with bills,
    /// then the latest month.
    pub fn resolve_month(&self, stored: Option<(i32, u32)>) -> Option<usize> {
        if let Some((y, m)) = stored
            && let Some(i) = self.months.iter().position(|pt| pt.year == y && pt.month == m)
        {
            return Some(i);
        }
        self.months
            .iter()
            .rposition(|pt| pt.status == MonthStatus::Complete && pt.bill_count > 0)
            .or_else(|| self.months.iter().rposition(|pt| pt.bill_count > 0))
            .or_else(|| self.months.len().checked_sub(1))
    }

    pub fn has_month(&self, ym: (i32, u32)) -> bool {
        self.months.iter().any(|pt| pt.ym() == ym)
    }
}

pub(super) fn category_display(d: &Data, id: CategoryId) -> (String, String) {
    match d.category(id) {
        Some(c) if c.archived => (format!("{} (archived)", c.name), c.name.clone()),
        Some(c) => (c.name.clone(), c.name.clone()),
        None => ("Unknown category".to_owned(), "Other".to_owned()),
    }
}

/// Label for the combined Utilities group under `Scope::All`. Disambiguates when the user also
/// has a category literally named "Utilities".
pub(super) fn utilities_label(d: &Data) -> String {
    if d.categories.iter().any(|c| c.name.eq_ignore_ascii_case("utilities")) {
        "All utilities".to_owned()
    } else {
        "Utilities".to_owned()
    }
}

fn cmp_option(a: &TrendOption, b: &TrendOption) -> Ordering {
    b.full_total
        .abs()
        .cmp(&a.full_total.abs())
        .then_with(|| b.full_total.cmp(&a.full_total))
        .then_with(|| b.prior_total.abs().cmp(&a.prior_total.abs()))
        .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
}

#[derive(Default)]
struct OptAcc {
    full: Money,
    prior: Money,
    count: usize,
    prior_count: usize,
    latest: Option<(Date, BillId, String, CategoryId)>,
}

impl Data {
    /// Lists every category and payee available to inspect in Trends for `choice`, `today`,
    /// and `selection`, using Spending's exact window and bill-selection rules in a single pass.
    pub fn trend_catalog(&self, choice: Choice, today: Date, selection: &BillSelection) -> TrendCatalog {
        let window = self.window_for(choice, today, &selection.tags);
        let utilities = self.utility_id_set();
        let mut full_count = 0usize;
        let mut scope_full_count = 0usize;
        let mut prior_count = 0usize;
        let mut cats: HashMap<CategoryId, OptAcc> = HashMap::new();
        let mut util_acc = OptAcc::default();
        let mut has_util = false;
        let mut payee_map: HashMap<String, OptAcc> = HashMap::new();
        let mut has_unnamed = false;

        for b in &self.bills {
            let in_full = window.full.contains(b.date);
            if in_full && (selection.scope == Scope::All || b.has_utility(&utilities)) {
                scope_full_count += 1;
            }
            if !selection.matches(b, &utilities) {
                continue;
            }
            let in_last = window.last.is_some_and(|p| p.contains(b.date));
            if in_full { full_count += 1; }
            if in_last { prior_count += 1; }
            if !in_full && !in_last {
                continue;
            }
            let mut bill_util = Money::ZERO;
            let mut bill_has_util = false;
            for (cat, amt) in b.parts() {
                let is_u = utilities.contains(&cat);
                if selection.scope == Scope::Utilities && !is_u { continue; }
                let ce = cats.entry(cat).or_default();
                if in_full { ce.full += amt; ce.count += 1; }
                if in_last { ce.prior += amt; ce.prior_count += 1; }
                if selection.scope == Scope::All && is_u {
                    bill_util += amt;
                    bill_has_util = true;
                }
            }
            if bill_has_util {
                has_util = true;
                if in_full { util_acc.full += bill_util; util_acc.count += 1; }
                if in_last { util_acc.prior += bill_util; util_acc.prior_count += 1; }
            }
            let scope_amt = b.scope_amount(selection.scope, &utilities);
            let pk = payees::key(&b.payee);
            if pk.is_empty() { has_unnamed = true; }
            let pe = payee_map.entry(pk).or_default();
            if in_full { pe.full += scope_amt; pe.count += 1; }
            if in_last { pe.prior += scope_amt; pe.prior_count += 1; }
            let tie = (b.date, b.id);
            if pe.latest.as_ref().is_none_or(|(d, id, ..)| tie > (*d, *id)) {
                pe.latest = Some((b.date, b.id, b.payee.clone(), b.category));
            }
        }

        let has_prior = window.last.is_some() && prior_count > 0;
        let mut categories: Vec<TrendOption> = cats
            .into_iter()
            .filter(|(_, acc)| acc.count > 0 || (has_prior && acc.prior_count > 0))
            .map(|(id, acc)| {
                let (label, match_name) = category_display(self, id);
                TrendOption {
                    subject: TrendSubject::Category(TrendCategory::Category(id)),
                    label,
                    match_name,
                    full_total: acc.full,
                    prior_total: if has_prior { acc.prior } else { Money::ZERO },
                    bill_count: acc.count,
                }
            })
            .collect();
        if selection.scope == Scope::All && has_util && (util_acc.count > 0 || (has_prior && util_acc.prior_count > 0)) {
            categories.push(TrendOption {
                subject: TrendSubject::Category(TrendCategory::Utilities),
                label: utilities_label(self),
                match_name: "Utilities".to_owned(),
                full_total: util_acc.full,
                prior_total: if has_prior { util_acc.prior } else { Money::ZERO },
                bill_count: util_acc.count,
            });
        }
        categories.sort_by(cmp_option);

        let mut payees: Vec<TrendOption> = payee_map
            .into_iter()
            .filter(|(_, acc)| acc.count > 0 || (has_prior && acc.prior_count > 0))
            .map(|(key, acc)| {
                let (raw, cat) = acc.latest.as_ref().map_or(("", CategoryId(0)), |(_, _, s, c)| (s.as_str(), *c));
                let label = payees::label(&payees::tidy(raw), &key, has_unnamed);
                let (_, match_name) = category_display(self, cat);
                TrendOption {
                    subject: TrendSubject::Payee(key),
                    label,
                    match_name,
                    full_total: acc.full,
                    prior_total: if has_prior { acc.prior } else { Money::ZERO },
                    bill_count: acc.count,
                }
            })
            .collect();
        payees.sort_by(cmp_option);

        TrendCatalog { window, has_prior, full_count, scope_full_count, categories, payees }
    }
}

#[cfg(test)]
#[path = "spending_trend_tests.rs"]
mod tests;
