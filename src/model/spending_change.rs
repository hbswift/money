//! Explaining what changed spending (issue #24): compares Spending's matched current and
//! prior windows by category (with utility categories grouped under `Utilities` in
//! `Scope::All`, matching Spending's By category and Flow) and by payee within each category,
//! down to the individual bills behind every change.
//!
//! All bill selection and date comparison rules come straight from `model::spending`
//! (`BillSelection`, `Data::window_for`) so Spending and What changed? can never disagree.
//!
//! Exact reconciliation invariants (guaranteed to the cent for every book, scope, period,
//! tag filter, and refund combination):
//! - `sum(cat.current) == report.current`
//! - `sum(cat.prior) == report.prior`
//! - `sum(cat.diff) == report.diff`
//! - For every category: `sum(payee.current) == cat.current`, `sum(payee.prior) == cat.prior`,
//!   `sum(payee.diff) == cat.diff`.
//! - For every payee: `sum(current_bills) == payee.current`, `sum(prior_bills) == payee.prior`.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::HashSet;

use super::expenses::Bill;
use super::expenses::Scope;
use super::payees;
use super::periods::Choice;
use super::spending::BillSelection;
use super::spending::Window;
use super::BillId;
use super::CategoryId;
use super::Data;
use super::Date;
use super::Money;

/// Whether What changed? ranks and labels changes by currency amount or percentage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChangeUnit {
    #[default]
    Amount,
    Percent,
}

/// One row of the category breakdown: a single category, or all utility categories combined
/// when `Scope::All` is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChangeGroup {
    Category(CategoryId),
    Utilities,
}

/// Percentage change relative to prior spending, or the plain-language reason a percentage
/// is undefined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PercentChange {
    /// Defined ratio `(current - prior) / prior` where `prior > 0`, including `0.0` when unchanged.
    Finite(f64),
    /// Unchanged (`current == prior`) where prior spending was zero or a net refund.
    Unchanged,
    /// No prior bills (`prior == 0`, no prior bills) and positive current spending (`current > 0`).
    New,
    /// No prior bills (`prior == 0`, no prior bills) and negative current spending (`current < 0`).
    NewRefund,
    /// Prior bills existed and netted to zero (`prior == 0`), and spending changed.
    PriorZeroNet,
    /// Prior spending was a net refund (`prior < 0`) and current spending differs.
    PriorRefund,
}

impl PercentChange {
    pub fn from_totals(prior: Money, current: Money, prior_has_bills: bool) -> Self {
        let diff = current - prior;
        if diff.is_zero() {
            return if prior.is_positive() {
                PercentChange::Finite(0.0)
            } else {
                PercentChange::Unchanged
            };
        }
        if prior.is_positive() {
            let ratio = (i128::from(current.cents()) - i128::from(prior.cents())) as f64 / prior.cents() as f64;
            PercentChange::Finite(ratio)
        } else if prior.is_zero() {
            if prior_has_bills {
                PercentChange::PriorZeroNet
            } else if current.is_positive() {
                PercentChange::New
            } else {
                PercentChange::NewRefund
            }
        } else {
            PercentChange::PriorRefund
        }
    }

    pub fn finite(self) -> Option<f64> {
        match self {
            PercentChange::Finite(r) => Some(r),
            _ => None,
        }
    }

    /// Short signed percentage or plain-language label for tables and chart rows.
    /// Returns e.g. `"+101%"`, `"−24.3%"`, `"0.0%"`, `"+<0.1%"`, `"Unchanged"`, `"New"`,
    /// `"New refund"`, `"Zero prior"`, or `"Prior refund"`.
    pub fn short_label(self, diff: Money) -> String {
        match self {
            PercentChange::Unchanged => "Unchanged".to_owned(),
            PercentChange::New => "New".to_owned(),
            PercentChange::NewRefund => "New refund".to_owned(),
            PercentChange::PriorZeroNet => "Zero prior".to_owned(),
            PercentChange::PriorRefund => "Prior refund".to_owned(),
            PercentChange::Finite(_) if diff.is_zero() => "0.0%".to_owned(),
            PercentChange::Finite(ratio) => format_signed_percent(ratio, diff.is_positive()),
        }
    }

    /// Plain-language explanation for tooltips and accessibility when percentage is undefined.
    pub fn plain_reason(self) -> Option<&'static str> {
        match self {
            PercentChange::Finite(_) => None,
            PercentChange::Unchanged => Some("Unchanged from zero or net refund"),
            PercentChange::New => Some("No prior spending"),
            PercentChange::NewRefund => Some("Refund with no prior spending"),
            PercentChange::PriorZeroNet => Some("Prior period netted to zero"),
            PercentChange::PriorRefund => Some("Prior period was a net refund"),
        }
    }
}

/// Formats a non-zero signed ratio (`+101%`, `−12.5%`, `+<0.1%`, `−<0.1%`).
pub fn format_signed_percent(ratio: f64, positive: bool) -> String {
    let pct = ratio.abs() * 100.0;
    let sign = if positive { "+" } else { "\u{2212}" };
    if pct < 0.05 {
        return format!("{sign}<0.1%");
    }
    if pct >= 100.0 {
        format!("{sign}{pct:.0}%")
    } else {
        format!("{sign}{pct:.1}%")
    }
}

/// Unsigned percentage for sentences (`"0.9%"`, `"101%"`, `"<0.1%"`).
pub fn format_unsigned_percent(ratio: f64) -> String {
    let pct = ratio.abs() * 100.0;
    if pct > 0.0 && pct < 0.05 {
        return "<0.1%".to_owned();
    }
    if pct >= 100.0 {
        format!("{pct:.0}%")
    } else {
        format!("{pct:.1}%")
    }
}

/// One individual bill (or split portion) behind a payee's change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeBill {
    pub id: BillId,
    pub date: Date,
    pub amount: Money,
    pub category: CategoryId,
    /// Whole bill amount when `amount` is a split portion; `None` when the full bill counts.
    pub bill_total: Option<Money>,
}

/// One payee's contribution inside a category group.
#[derive(Clone, Debug, PartialEq)]
pub struct PayeeChange {
    pub key: String,
    pub label: String,
    pub current: Money,
    pub prior: Money,
    pub diff: Money,
    pub percent: PercentChange,
    /// Bills in `window.this`, newest first (then id descending).
    pub current_bills: Vec<ChangeBill>,
    /// Bills in `window.last`, newest first (then id descending).
    pub prior_bills: Vec<ChangeBill>,
}

/// One category (or the combined Utilities group) in What changed?.
#[derive(Clone, Debug, PartialEq)]
pub struct CategoryChange {
    pub group: ChangeGroup,
    /// Display name (archived/unknown marked for single categories, `"Utilities"` for the group).
    pub label: String,
    /// Raw category name for icon matching (`badges::category_icon`).
    pub match_name: String,
    pub current: Money,
    pub prior: Money,
    pub diff: Money,
    pub percent: PercentChange,
    /// Payees in Amount-ranked order (use [`CategoryChange::payee_order`] for Percent order).
    pub payees: Vec<PayeeChange>,
}

impl CategoryChange {
    /// Indices into `self.payees` ordered for `unit`.
    pub fn payee_order(&self, unit: ChangeUnit) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.payees.len()).collect();
        idx.sort_by(|&a, &b| cmp_change(unit, self.payees[a].rank_key(), self.payees[b].rank_key()));
        idx
    }

    /// Finds a payee by key.
    pub fn payee(&self, key: &str) -> Option<&PayeeChange> {
        self.payees.iter().find(|p| p.key == key)
    }

    fn rank_key(&self) -> RankKey<'_> {
        RankKey { diff: self.diff, percent: self.percent, mag: self.current.abs().max(self.prior.abs()), label: &self.label, id: group_rank_id(self.group) }
    }
}

impl PayeeChange {
    fn rank_key(&self) -> RankKey<'_> {
        RankKey { diff: self.diff, percent: self.percent, mag: self.current.abs().max(self.prior.abs()), label: &self.label, id: (2, 0, &self.key) }
    }
}

/// Complete pure derivation for Expenses › What changed?.
#[derive(Clone, Debug, PartialEq)]
pub struct SpendingChanges {
    pub window: Window,
    pub first_bill: Option<Date>,
    /// Bills in `window.full` matching `selection` (same count as Spending).
    pub full_count: usize,
    /// Bills in `window.this` matching `selection`.
    pub current_count: usize,
    /// Bills in `window.last` matching `selection`.
    pub prior_count: usize,
    /// Whether `window.last` exists and has at least one bill in `selection`.
    pub has_prior: bool,
    pub current: Money,
    pub prior: Money,
    pub diff: Money,
    pub percent: PercentChange,
    /// Categories in Amount-ranked order (use [`SpendingChanges::category_order`] for Percent).
    pub categories: Vec<CategoryChange>,
}

impl SpendingChanges {
    pub fn category(&self, group: ChangeGroup) -> Option<&CategoryChange> {
        self.categories.iter().find(|c| c.group == group)
    }

    pub fn has_group(&self, group: ChangeGroup) -> bool {
        self.categories.iter().any(|c| c.group == group)
    }

    /// Indices into `self.categories` ordered for `unit`.
    pub fn category_order(&self, unit: ChangeUnit) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.categories.len()).collect();
        idx.sort_by(|&a, &b| cmp_change(unit, self.categories[a].rank_key(), self.categories[b].rank_key()));
        idx
    }

    /// Maximum bar magnitude for `unit` across all categories (0.0 when no row draws a bar).
    pub fn bar_scale(&self, unit: ChangeUnit) -> f64 {
        match unit {
            ChangeUnit::Amount => self
                .categories
                .iter()
                .map(|c| c.diff.cents().unsigned_abs() as f64)
                .fold(0.0, f64::max),
            ChangeUnit::Percent => self
                .categories
                .iter()
                .filter(|c| !c.diff.is_zero())
                .filter_map(|c| c.percent.finite().map(f64::abs))
                .fold(0.0, f64::max),
        }
    }

    /// Fractional half-track width in `(0.0, 1.0]` for `cat` under `unit`, or `None` when no
    /// bar should be drawn (zero change, or undefined percentage in Percent mode).
    pub fn bar_fraction(&self, cat: &CategoryChange, unit: ChangeUnit, scale: f64) -> Option<f32> {
        if cat.diff.is_zero() || scale <= 0.0 {
            return None;
        }
        let mag = match unit {
            ChangeUnit::Amount => cat.diff.cents().unsigned_abs() as f64,
            ChangeUnit::Percent => cat.percent.finite()?.abs(),
        };
        if mag <= 0.0 {
            return None;
        }
        Some((mag / scale).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Clone, Copy)]
struct RankKey<'a> {
    diff: Money,
    percent: PercentChange,
    mag: Money,
    label: &'a str,
    id: (u8, u64, &'a str),
}

fn group_rank_id(g: ChangeGroup) -> (u8, u64, &'static str) {
    match g {
        ChangeGroup::Utilities => (0, 0, ""),
        ChangeGroup::Category(id) => (1, id.0, ""),
    }
}

fn cmp_change(unit: ChangeUnit, a: RankKey<'_>, b: RankKey<'_>) -> Ordering {
    let primary = match unit {
        ChangeUnit::Amount => b.diff.abs().cmp(&a.diff.abs()),
        ChangeUnit::Percent => {
            let bucket = |k: RankKey<'_>| -> u8 {
                if k.diff.is_zero() { 2 } else if k.percent.finite().is_some() { 0 } else { 1 }
            };
            bucket(a).cmp(&bucket(b)).then_with(|| match (a.percent.finite(), b.percent.finite()) {
                (Some(ra), Some(rb)) if !a.diff.is_zero() => {
                    rb.abs().total_cmp(&ra.abs()).then_with(|| b.diff.abs().cmp(&a.diff.abs()))
                }
                _ => b.diff.abs().cmp(&a.diff.abs()),
            })
        }
    };
    primary
        .then_with(|| b.mag.cmp(&a.mag))
        .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

#[derive(Default)]
struct PayeeAcc<'a> {
    latest: Option<(Date, BillId, &'a str)>,
    current: Money,
    prior: Money,
    current_bills: Vec<ChangeBill>,
    prior_bills: Vec<ChangeBill>,
}

#[derive(Default)]
struct GroupAcc<'a> {
    current: Money,
    prior: Money,
    prior_count: usize,
    payees: HashMap<String, PayeeAcc<'a>>,
    has_unnamed: bool,
}

fn push_part<'a>(groups: &mut HashMap<ChangeGroup, GroupAcc<'a>>, group: ChangeGroup, cat: CategoryId, amt: Money, b: &'a Bill, pkey: String, is_current: bool) {
    let acc = groups.entry(group).or_default();
    if pkey.is_empty() { acc.has_unnamed = true; }
    let p = acc.payees.entry(pkey).or_default();
    if p.latest.is_none_or(|(d, id, _)| (b.date, b.id) > (d, id)) { p.latest = Some((b.date, b.id, b.payee.as_str())); }
    let item = ChangeBill { id: b.id, date: b.date, amount: amt, category: cat, bill_total: (amt != b.amount).then_some(b.amount) };
    if is_current {
        acc.current += amt; p.current += amt; p.current_bills.push(item);
    } else {
        acc.prior += amt; acc.prior_count += 1; p.prior += amt; p.prior_bills.push(item);
    }
}

fn push_bill<'a>(groups: &mut HashMap<ChangeGroup, GroupAcc<'a>>, utilities: &HashSet<CategoryId>, scope: Scope, b: &'a Bill, is_current: bool) {
    let pkey = payees::key(&b.payee);
    if !b.is_split() {
        let is_u = utilities.contains(&b.category);
        if scope == Scope::Utilities && !is_u { return; }
        let g = if scope == Scope::All && is_u { ChangeGroup::Utilities } else { ChangeGroup::Category(b.category) };
        return push_part(groups, g, b.category, b.amount, b, pkey, is_current);
    }
    // Combine parts that land in the same ChangeGroup (possible only for `Utilities` under Scope::All).
    let mut per_group: Vec<(ChangeGroup, CategoryId, Money)> = Vec::new();
    for (cat, amt) in b.parts() {
        let is_u = utilities.contains(&cat);
        if scope == Scope::Utilities && !is_u { continue; }
        let g = if scope == Scope::All && is_u { ChangeGroup::Utilities } else { ChangeGroup::Category(cat) };
        if let Some(slot) = per_group.iter_mut().find(|(eg, _, _)| *eg == g) { slot.2 += amt; }
        else { per_group.push((g, cat, amt)); }
    }
    for (group, cat, amt) in per_group {
        push_part(groups, group, cat, amt, b, pkey.clone(), is_current);
    }
}

impl Data {
    /// Derives the complete What changed? breakdown for `choice` on `today` using `selection`.
    /// Reuses `Data::window_for` and `BillSelection::matches` in a single pass over `self.bills`.
    pub fn spending_changes(&self, choice: Choice, today: Date, selection: &BillSelection) -> SpendingChanges {
        let window = self.window_for(choice, today, &selection.tags);
        let first_bill = self.first_bill_date_for(&selection.tags);
        let utilities = self.utility_id_set();

        let mut full_count = 0usize;
        let mut current_count = 0usize;
        let mut prior_count = 0usize;
        let mut current_total = Money::ZERO;
        let mut prior_total = Money::ZERO;
        let mut groups: HashMap<ChangeGroup, GroupAcc<'_>> = HashMap::new();

        for b in &self.bills {
            if !selection.matches(b, &utilities) { continue; }
            let amt = b.scope_amount(selection.scope, &utilities);
            if window.full.contains(b.date) { full_count += 1; }
            if window.this.contains(b.date) {
                current_count += 1;
                current_total += amt;
                push_bill(&mut groups, &utilities, selection.scope, b, true);
            }
            if let Some(last) = window.last && last.contains(b.date) {
                prior_count += 1;
                prior_total += amt;
                push_bill(&mut groups, &utilities, selection.scope, b, false);
            }
        }

        let has_prior = window.last.is_some() && prior_count > 0;
        let effective_prior = if has_prior { prior_total } else { Money::ZERO };
        let diff = current_total - effective_prior;
        let percent = PercentChange::from_totals(effective_prior, current_total, has_prior);

        let mut categories: Vec<CategoryChange> = groups
            .into_iter()
            .map(|(group, acc)| {
                let (label, match_name) = match group {
                    ChangeGroup::Utilities => ("Utilities".to_owned(), "Utilities".to_owned()),
                    ChangeGroup::Category(id) => match self.category(id) {
                        Some(c) if c.archived => (format!("{} (archived)", c.name), c.name.clone()),
                        Some(c) => (c.name.clone(), c.name.clone()),
                        None => ("Unknown category".to_owned(), "Other".to_owned()),
                    },
                };
                let unnamed_too = acc.has_unnamed;
                let mut payee_rows: Vec<PayeeChange> = acc
                    .payees
                    .into_iter()
                    .map(|(key, mut pa)| {
                        let raw = pa.latest.map_or("", |(_, _, s)| s);
                        let label = payees::label(&payees::tidy(raw), &key, unnamed_too);
                        pa.current_bills.sort_unstable_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
                        pa.prior_bills.sort_unstable_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
                        let prior = if has_prior { pa.prior } else { Money::ZERO };
                        let p_has_prior = has_prior && !pa.prior_bills.is_empty();
                        let diff = pa.current - prior;
                        PayeeChange {
                            key,
                            label,
                            current: pa.current,
                            prior,
                            diff,
                            percent: PercentChange::from_totals(prior, pa.current, p_has_prior),
                            current_bills: pa.current_bills,
                            prior_bills: if has_prior { pa.prior_bills } else { Vec::new() },
                        }
                    })
                    .collect();
                payee_rows.sort_by(|a, b| cmp_change(ChangeUnit::Amount, a.rank_key(), b.rank_key()));
                let prior = if has_prior { acc.prior } else { Money::ZERO };
                let c_has_prior = has_prior && acc.prior_count > 0;
                let diff = acc.current - prior;
                CategoryChange {
                    group,
                    label,
                    match_name,
                    current: acc.current,
                    prior,
                    diff,
                    percent: PercentChange::from_totals(prior, acc.current, c_has_prior),
                    payees: payee_rows,
                }
            })
            .collect();

        categories.sort_by(|a, b| cmp_change(ChangeUnit::Amount, a.rank_key(), b.rank_key()));

        SpendingChanges {
            window,
            first_bill,
            full_count,
            current_count,
            prior_count,
            has_prior,
            current: current_total,
            prior: effective_prior,
            diff,
            percent,
            categories,
        }
    }
}

#[cfg(test)]
#[path = "spending_change_tests.rs"]
mod tests;
