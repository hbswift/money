//! Single-pass rollup of all Expenses › Spending figures, chart buckets, YoY categories and
//! filter metadata. Keeps `spending.rs` small while giving views one pass over `Data::bills`.

use std::collections::HashMap;
use std::collections::HashSet;

use super::expenses;
use super::expenses::Period;
use super::expenses::Scope;
use super::periods;
use super::periods::Choice;
use super::spending::BillSelection;
use super::spending::CategoryRow;
use super::spending::Figure;
use super::spending::Month;
use super::spending::Window;
use super::tags::TagFilter;
use super::BillId;
use super::CategoryId;
use super::Data;
use super::Date;
use super::Money;

/// All Spending figures, chart buckets, YoY rows and filter metadata computed in one pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpendingBundle {
    pub window: Window,
    pub first_bill: Option<Date>,
    pub count: usize,
    pub has_bills: bool,
    pub has_future_bills: bool,
    pub has_tags_in_period: bool,
    pub latest_bill_date: Option<Date>,
    pub figure_all: Figure,
    pub has_all: bool,
    pub figure_util: Figure,
    pub has_util: bool,
    pub avg_scope: (Money, i64),
    pub avg_util: (Money, i64),
    pub tracked_since: Option<Date>,
    pub months: Vec<Month>,
    pub month_largest: Vec<Option<BillId>>,
    pub categories: Vec<CategoryRow>,
    pub categories_has_last: bool,
    pub used_categories: Vec<CategoryId>,
}

impl Data {
    /// Computes every figure, chart bucket, category YoY row, and filter metadata for Spending
    /// in a single pass over `self.bills`.
    pub fn spending_bundle(&self, choice: Choice, today: Date, scope: Scope) -> SpendingBundle {
        self.spending_bundle_for(choice, today, &BillSelection::new(scope, TagFilter::default()))
    }

    /// Computes [`SpendingBundle`] under `selection` (utility scope and active tag filter)
    /// without cloning the book, sharing `Data::window_for` and `BillSelection` with What changed?.
    pub fn spending_bundle_for(&self, choice: Choice, today: Date, selection: &BillSelection) -> SpendingBundle {
        let scope = selection.scope;
        let first_bill = self.first_bill_date_for(&selection.tags);
        let w = self.window_for(choice, today, &selection.tags);
        let utilities = self.utility_id_set();
        let buckets = periods::buckets(w.full);
        let n_buckets = buckets.len();
        let (y0, m0) = buckets.first().map_or((0, 0), |b| (b.from.year(), b.from.month() as i32));
        let bucket_idx = |d: Date| -> Option<usize> {
            let i = (d.year() - y0) * 12 + (d.month() as i32 - m0);
            usize::try_from(i).ok().filter(|&k| k < n_buckets)
        };
        let mut months: Vec<Month> = buckets
            .iter()
            .map(|b| Month { from: b.from, to: b.to, total: Money::ZERO, utilities: Money::ZERO, prior: None })
            .collect();
        let mut month_largest: Vec<Option<(Money, BillId)>> = vec![None; n_buckets];
        let mut prior_year_months = [Money::ZERO; 12];
        let mut prior_year_has = false;
        let prior_cuts: Vec<Option<Period>> = if w.year().is_some() {
            Vec::new()
        } else if let Some(last) = w.last {
            buckets
                .iter()
                .map(|b| {
                    let before = b.year_before();
                    let cut = Period { from: before.from.max(last.from), to: before.to.min(last.to) };
                    (cut.from <= cut.to).then_some(cut)
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut prior_bucket_sums = vec![Money::ZERO; prior_cuts.len()];

        let cal_year = w.year();
        let prior_cal_period = cal_year.map(|y| Period::year(y - 1));
        let shown_cat_period = if cal_year.is_some() { w.this } else { w.full };
        let avg_cal_this = cal_year.map(|y| expenses::comparison(y, today).this);

        let (mut count, mut has_future, mut has_tags) = (0usize, false, false);
        let mut latest_bill_date: Option<Date> = None;
        let (mut all_full, mut all_this, mut all_last, mut all_has_full, mut all_has_last) =
            (Money::ZERO, Money::ZERO, Money::ZERO, false, false);
        let (mut util_full, mut util_this, mut util_last, mut util_has_full, mut util_has_last) =
            (Money::ZERO, Money::ZERO, Money::ZERO, false, false);
        let (mut avg_cal_all, mut avg_cal_util) = (Money::ZERO, Money::ZERO);
        let mut cat_sums: HashMap<CategoryId, (Money, Money, Money)> = HashMap::new();
        let mut used_cats: HashSet<CategoryId> = HashSet::new();
        let mut scope_has_last = false;

        for b in &self.bills {
            if !selection.matches_tags(b) {
                continue;
            }
            let util_opt = b.utility_amount_opt(&utilities);
            let is_util = util_opt.is_some();
            let util_amt = util_opt.unwrap_or(Money::ZERO);
            let in_scope = scope == Scope::All || is_util;
            let scope_amt = if scope == Scope::All { b.amount } else { util_amt };
            let in_full = w.full.contains(b.date);
            let in_this = w.this.contains(b.date);
            let in_last = w.last.is_some_and(|p| p.contains(b.date));

            if in_full {
                all_full += b.amount;
                all_has_full = true;
                if is_util {
                    util_full += util_amt;
                    util_has_full = true;
                }
            }
            if in_this {
                all_this += b.amount;
                if is_util {
                    util_this += util_amt;
                }
            }
            if in_last {
                all_last += b.amount;
                all_has_last = true;
                if is_util {
                    util_last += util_amt;
                    util_has_last = true;
                }
            }
            if let Some(p) = avg_cal_this
                && p.contains(b.date)
            {
                avg_cal_all += b.amount;
                if is_util {
                    avg_cal_util += util_amt;
                }
            }
            if !in_scope {
                continue;
            }
            if in_full {
                count += 1;
                if b.date > today {
                    has_future = true;
                }
                if !b.tags.is_empty() {
                    has_tags = true;
                }
                latest_bill_date = Some(latest_bill_date.map_or(b.date, |d| d.max(b.date)));
                for (cat, _) in b.parts() {
                    if scope == Scope::All || utilities.contains(&cat) {
                        used_cats.insert(cat);
                    }
                }
                if let Some(i) = bucket_idx(b.date) {
                    months[i].total += scope_amt;
                    if is_util {
                        months[i].utilities += util_amt;
                    }
                    if month_largest[i].is_none_or(|(amt, _)| scope_amt >= amt) {
                        month_largest[i] = Some((scope_amt, b.id));
                    }
                }
            }
            if shown_cat_period.contains(b.date) {
                for (cat, amt) in b.parts() {
                    if scope == Scope::All || utilities.contains(&cat) {
                        cat_sums.entry(cat).or_default().0 += amt;
                    }
                }
            }
            if in_this {
                for (cat, amt) in b.parts() {
                    if scope == Scope::All || utilities.contains(&cat) {
                        cat_sums.entry(cat).or_default().1 += amt;
                    }
                }
            }
            if in_last {
                scope_has_last = true;
                for (cat, amt) in b.parts() {
                    if scope == Scope::All || utilities.contains(&cat) {
                        cat_sums.entry(cat).or_default().2 += amt;
                    }
                }
            }
            if let Some(pp) = prior_cal_period {
                if pp.contains(b.date) {
                    prior_year_has = true;
                    let mi = (b.date.month() as usize).clamp(1, 12) - 1;
                    prior_year_months[mi] += scope_amt;
                }
            } else if in_last {
                let shifted = (b.date.year() + 1 - y0) * 12 + (b.date.month() as i32 - m0);
                if let Ok(i) = usize::try_from(shifted)
                    && let Some(Some(cut)) = prior_cuts.get(i)
                    && cut.contains(b.date)
                {
                    prior_bucket_sums[i] += scope_amt;
                }
            }
        }

        if let Some(year) = cal_year {
            if prior_year_has {
                let first_m = first_bill.filter(|d| d.year() == year - 1).map_or(1, |d| d.month() as usize);
                for (i, m) in months.iter_mut().enumerate() {
                    if i + 1 >= first_m {
                        m.prior = Some(prior_year_months[i]);
                    }
                }
            }
        } else if scope_has_last {
            for (i, m) in months.iter_mut().enumerate() {
                if prior_cuts.get(i).is_some_and(Option::is_some) {
                    m.prior = Some(prior_bucket_sums[i]);
                }
            }
        }

        let figure_all = Figure { total: all_full, this: all_this, last: all_has_last.then_some(all_last) };
        let figure_util = Figure { total: util_full, this: util_this, last: util_has_last.then_some(util_last) };
        let (avg_scope, avg_util) = if let Some(year) = cal_year {
            let cmp = expenses::comparison(year, today);
            let first_m = first_bill.filter(|d| d.year() == year).map_or(1, |d| d.month());
            let n = i64::from((cmp.this.to.month() + 1).saturating_sub(first_m).max(1));
            let s_tot = if scope == Scope::Utilities { avg_cal_util } else { avg_cal_all };
            ((periods::average(s_tot, n), n), (periods::average(avg_cal_util, n), n))
        } else {
            let n = periods::average_months(w.choice, w.full, first_bill);
            let s_tot = if scope == Scope::Utilities { util_full } else { all_full };
            ((periods::average(s_tot, n), n), (periods::average(util_full, n), n))
        };
        let tracked_since = first_bill.map(Date::first_of_month).filter(|&f| f > w.full.from);
        let categories = self
            .category_order(cat_sums.keys().copied())
            .into_iter()
            .map(|category| {
                let (full, this, last) = cat_sums.get(&category).copied().unwrap_or_default();
                CategoryRow { category, full, this, last }
            })
            .collect();
        let mut used_categories: Vec<CategoryId> = used_cats.into_iter().collect();
        used_categories.sort_unstable();

        SpendingBundle {
            window: w,
            first_bill,
            count,
            has_bills: count > 0,
            has_future_bills: has_future,
            has_tags_in_period: has_tags,
            latest_bill_date,
            figure_all,
            has_all: all_has_full,
            figure_util,
            has_util: util_has_full,
            avg_scope,
            avg_util,
            tracked_since,
            months,
            month_largest: month_largest.into_iter().map(|x| x.map(|(_, id)| id)).collect(),
            categories,
            categories_has_last: scope_has_last,
            used_categories,
        }
    }
}
