//! Single-pass trend derivation for `Data::spending_trend`.

use std::collections::HashMap;
use std::collections::HashSet;

use super::super::expenses::Bill;
use super::super::expenses::Period;
use super::super::payees;
use super::super::periods;
use super::super::periods::Choice;
use super::super::spending::BillSelection;
use super::super::spending_change::PercentChange;
use super::super::BillId;
use super::super::CategoryId;
use super::super::Data;
use super::super::Date;
use super::super::Money;
use super::IncompleteKind;
use super::MonthStatus;
use super::SpendingTrend;
use super::TrendBill;
use super::TrendBreakdownRow;
use super::TrendCategory;
use super::TrendMonth;
use super::TrendSubject;
use super::category_display;
use super::utilities_label;

#[derive(Default)]
struct BreakAcc {
    full: Money,
    bills: usize,
    current: Money,
    prior: Money,
    prior_bills: usize,
    latest: Option<(Date, BillId, String, CategoryId)>,
}

fn median_money(amounts: &mut [Money]) -> Option<Money> {
    if amounts.is_empty() {
        return None;
    }
    amounts.sort_unstable();
    let mid = amounts.len() / 2;
    if amounts.len() % 2 == 1 {
        Some(amounts[mid])
    } else {
        Some(periods::average(amounts[mid - 1] + amounts[mid], 2))
    }
}

fn subject_amount(b: &Bill, subject: &TrendSubject, scope: super::super::expenses::Scope, utilities: &HashSet<CategoryId>) -> Option<Money> {
    match subject {
        TrendSubject::Category(TrendCategory::Category(id)) => b.visible_amount(scope, Some(*id), utilities),
        TrendSubject::Category(TrendCategory::Utilities) => b.utility_amount_opt(utilities),
        TrendSubject::Payee(pk) => (payees::key(&b.payee) == *pk).then(|| b.scope_amount_opt(scope, utilities)).flatten(),
    }
}

fn bill_cat_label_for_subject(d: &Data, b: &Bill, subject: &TrendSubject, scope: super::super::expenses::Scope, utilities: &HashSet<CategoryId>) -> (CategoryId, String) {
    let matching: Vec<CategoryId> = match subject {
        TrendSubject::Category(TrendCategory::Category(id)) => vec![*id],
        TrendSubject::Category(TrendCategory::Utilities) => b.parts().filter(|(c, _)| utilities.contains(c)).map(|(c, _)| c).collect(),
        TrendSubject::Payee(_) => b.parts().filter(|(c, _)| scope == super::super::expenses::Scope::All || utilities.contains(c)).map(|(c, _)| c).collect(),
    };
    let first = matching.first().copied().unwrap_or(b.category);
    match matching.as_slice() {
        [] | [_] => (first, category_display(d, first).0),
        [a, b] => (first, format!("{}, {}", category_display(d, *a).0, category_display(d, *b).0)),
        [a, b, rest @ ..] => (first, format!("{}, {} +{}", category_display(d, *a).0, category_display(d, *b).0, rest.len())),
    }
}

fn prev_ym((y, m): (i32, u32)) -> (i32, u32) {
    if m == 1 { (y - 1, 12) } else { (y, m - 1) }
}

fn is_complete_recorded_month(
    ym: (i32, u32),
    today: Date,
    first_book_month: Option<Date>,
    cal_book_counts: &HashMap<(i32, u32), usize>,
) -> bool {
    let Some(start) = Date::new(ym.0, ym.1, 1) else {
        return false;
    };
    let end = start.last_of_month();
    end <= today
        && first_book_month.is_some_and(|first| start >= first)
        && cal_book_counts.get(&ym).copied().unwrap_or(0) > 0
}

fn classify_bucket(
    from: Date,
    to: Date,
    today: Date,
    first_book_month: Option<Date>,
    book_count: usize,
) -> MonthStatus {
    let month_start = from.first_of_month();
    let month_end = from.last_of_month();
    if from > today {
        return MonthStatus::Incomplete(IncompleteKind::Future);
    }
    if today < month_end {
        return if to < today {
            MonthStatus::Incomplete(IncompleteKind::PartialRange)
        } else {
            MonthStatus::Incomplete(IncompleteKind::InProgress)
        };
    }
    if first_book_month.is_none_or(|first| month_end < first) {
        return MonthStatus::BeforeRecords;
    }
    if from > month_start || to < month_end {
        return MonthStatus::Incomplete(IncompleteKind::PartialRange);
    }
    if book_count == 0 {
        return MonthStatus::RecordGap;
    }
    MonthStatus::Complete
}

impl Data {
    /// Derives the complete spending trend for `subject` over `choice` on `today` under `selection`.
    pub fn spending_trend(
        &self,
        choice: Choice,
        today: Date,
        selection: &BillSelection,
        subject: TrendSubject,
    ) -> SpendingTrend {
        let window = self.window_for(choice, today, &selection.tags);
        let first_book_bill = self.first_bill_date();
        let first_tagged_bill = self.first_bill_date_for(&selection.tags);
        let utilities = self.utility_id_set();
        let buckets = periods::buckets(window.full);
        let bucket_n = buckets.len();

        let mut bucket_index: HashMap<(i32, u32), usize> = HashMap::with_capacity(bucket_n);
        for (i, b) in buckets.iter().enumerate() {
            bucket_index.insert((b.from.year(), b.from.month()), i);
        }
        // Full calendar-month range including 2 months before the first plotted bucket so the
        // 3-month rolling average can use earlier recorded calendar months when available.
        let lookback_range: Option<((i32, u32), (i32, u32))> = buckets.first().zip(buckets.last()).map(|(first, last)| {
            let start = prev_ym(prev_ym((first.from.year(), first.from.month())));
            let end = (last.from.year(), last.from.month());
            (start, end)
        });
        let mut cal_book_counts: HashMap<(i32, u32), usize> = HashMap::with_capacity(bucket_n + 2);
        let mut cal_subject_totals: HashMap<(i32, u32), Money> = HashMap::with_capacity(bucket_n + 2);

        let mut book_counts = vec![0usize; bucket_n];
        let mut month_totals = vec![Money::ZERO; bucket_n];
        let mut month_bills: Vec<Vec<TrendBill>> = vec![Vec::new(); bucket_n];
        let mut month_refunds = vec![0usize; bucket_n];
        let mut month_future = vec![false; bucket_n];
        let mut has_future_bills = false;
        let mut has_unnamed_in_selection = false;
        let mut has_unnamed_in_subject = false;
        let mut any_prior_in_selection = false;

        let (mut full_total, mut full_bills, mut full_refunds) = (Money::ZERO, 0usize, 0usize);
        let mut full_amounts: Vec<Money> = Vec::new();
        let (mut current_total, mut current_bills) = (Money::ZERO, 0usize);
        let (mut prior_total, mut prior_bills) = (Money::ZERO, 0usize);
        let mut subject_latest: Option<(Date, BillId, String, CategoryId)> = None;
        let mut breakdown_payees: HashMap<String, BreakAcc> = HashMap::new();
        let mut breakdown_cats: HashMap<CategoryId, BreakAcc> = HashMap::new();

        let prior_cuts: Vec<Option<Period>> = buckets
            .iter()
            .map(|b| {
                let last = window.last?;
                if window.year().is_some() {
                    let from = b.from.with_year(b.from.year() - 1);
                    let to = from.last_of_month().min(last.to);
                    let from = from.max(last.from);
                    (from <= to).then_some(Period { from, to })
                } else {
                    let before = b.year_before();
                    let cut = Period { from: before.from.max(last.from), to: before.to.min(last.to) };
                    (cut.from <= cut.to).then_some(cut)
                }
            })
            .collect();
        let mut prior_month_sums = vec![Money::ZERO; bucket_n];
        let mut prior_month_counts = vec![0usize; bucket_n];

        for b in &self.bills {
            let b_ym = (b.date.year(), b.date.month());
            let in_lookback = lookback_range.is_some_and(|(start, end)| b_ym >= start && b_ym <= end);
            if in_lookback {
                *cal_book_counts.entry(b_ym).or_insert(0) += 1;
            }
            if window.full.contains(b.date)
                && let Some(&idx) = bucket_index.get(&b_ym)
            {
                book_counts[idx] += 1;
            }
            if !selection.matches(b, &utilities) {
                continue;
            }
            let in_full = window.full.contains(b.date);
            let in_this = window.this.contains(b.date);
            let in_last = window.last.is_some_and(|p| p.contains(b.date));
            if in_last {
                any_prior_in_selection = true;
            }
            if (in_full || in_last) && b.payee.trim().is_empty() {
                has_unnamed_in_selection = true;
            }
            let Some(amt) = subject_amount(b, &subject, selection.scope, &utilities) else {
                continue;
            };
            if in_lookback {
                *cal_subject_totals.entry(b_ym).or_insert(Money::ZERO) += amt;
            }
            if !in_full && !in_this && !in_last {
                continue;
            }
            let pk = payees::key(&b.payee);
            if pk.is_empty() {
                has_unnamed_in_subject = true;
            }
            let tie = (b.date, b.id);
            if subject_latest.as_ref().is_none_or(|(d, id, ..)| tie > (*d, *id)) {
                subject_latest = Some((b.date, b.id, b.payee.clone(), b.category));
            }
            if in_full {
                full_total += amt;
                full_bills += 1;
                full_amounts.push(amt);
                if amt.is_negative() {
                    full_refunds += 1;
                }
                if b.date > today {
                    has_future_bills = true;
                }
                if let Some(&idx) = bucket_index.get(&(b.date.year(), b.date.month())) {
                    month_totals[idx] += amt;
                    if amt.is_negative() {
                        month_refunds[idx] += 1;
                    }
                    if b.date > today {
                        month_future[idx] = true;
                    }
                    let (cat_id, cat_label) =
                        bill_cat_label_for_subject(self, b, &subject, selection.scope, &utilities);
                    month_bills[idx].push(TrendBill {
                        id: b.id,
                        date: b.date,
                        amount: amt,
                        bill_total: (amt != b.amount).then_some(b.amount),
                        category: cat_id,
                        category_label: cat_label,
                        payee_key: pk.clone(),
                        payee_label: b.payee.clone(),
                        note: b.note.clone(),
                    });
                }
            }
            if in_this {
                current_total += amt;
                current_bills += 1;
            }
            if in_last {
                prior_total += amt;
                prior_bills += 1;
                if let Some(&i) = bucket_index.get(&(b.date.year() + 1, b.date.month()))
                    && prior_cuts[i].is_some_and(|p| p.contains(b.date))
                {
                    prior_month_sums[i] += amt;
                    prior_month_counts[i] += 1;
                }
            }
            match &subject {
                TrendSubject::Category(tc) => {
                    let acc = breakdown_payees.entry(pk).or_default();
                    if in_full { acc.full += amt; acc.bills += 1; }
                    if in_this { acc.current += amt; }
                    if in_last { acc.prior += amt; acc.prior_bills += 1; }
                    if acc.latest.as_ref().is_none_or(|(d, id, ..)| tie > (*d, *id)) {
                        let icon_cat = match tc {
                            TrendCategory::Category(id) => *id,
                            TrendCategory::Utilities => b.parts().find(|(c, _)| utilities.contains(c)).map(|(c, _)| c).unwrap_or(b.category),
                        };
                        acc.latest = Some((b.date, b.id, b.payee.clone(), icon_cat));
                    }
                }
                TrendSubject::Payee(_) => {
                    for (cat, part_amt) in b.parts() {
                        if selection.scope == super::super::expenses::Scope::Utilities && !utilities.contains(&cat) {
                            continue;
                        }
                        let acc = breakdown_cats.entry(cat).or_default();
                        if in_full { acc.full += part_amt; acc.bills += 1; }
                        if in_this { acc.current += part_amt; }
                        if in_last { acc.prior += part_amt; acc.prior_bills += 1; }
                    }
                }
            }
        }

        let has_prior = window.last.is_some() && any_prior_in_selection;
        let keep_len = buckets
            .iter()
            .enumerate()
            .rposition(|(i, b)| {
                b.from <= today
                    || !month_bills[i].is_empty()
                    || (has_prior && prior_cuts[i].is_some() && prior_month_counts[i] > 0)
            })
            .map_or(buckets.len(), |last| last + 1);

        let first_book_month = first_book_bill.map(Date::first_of_month);
        let mut months: Vec<TrendMonth> = Vec::with_capacity(keep_len);
        let mut complete_months = 0usize;
        let (mut has_incomplete, mut has_record_gaps, mut has_before_records) = (false, false, false);

        for i in 0..keep_len {
            let b = buckets[i];
            let status = classify_bucket(b.from, b.to, today, first_book_month, book_counts[i]);
            match status {
                MonthStatus::Complete => complete_months += 1,
                MonthStatus::Incomplete(_) => has_incomplete = true,
                MonthStatus::RecordGap => has_record_gaps = true,
                MonthStatus::BeforeRecords => has_before_records = true,
            }
            let mut bills = std::mem::take(&mut month_bills[i]);
            for bill in &mut bills {
                bill.payee_label = payees::label(&payees::tidy(&bill.payee_label), &bill.payee_key, has_unnamed_in_subject);
            }
            bills.sort_unstable_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
            let bill_count = bills.len();
            months.push(TrendMonth {
                year: b.from.year(),
                month: b.from.month(),
                from: b.from,
                to: b.to,
                status,
                total: month_totals[i],
                prior: (has_prior && prior_cuts[i].is_some()).then_some(prior_month_sums[i]),
                prior_span: has_prior.then_some(prior_cuts[i]).flatten(),
                has_future_bills: month_future[i],
                rolling_avg: None,
                bill_count,
                refund_count: month_refunds[i],
                average_bill: (bill_count > 0).then(|| periods::average(month_totals[i], bill_count as i64)),
                bills,
            });
        }

        let mut rolling_points = 0usize;
        let mut rolling_uses_earlier = false;
        for pt in &mut months {
            if pt.status != MonthStatus::Complete {
                continue;
            }
            let m0 = pt.ym();
            let m1 = prev_ym(m0);
            let m2 = prev_ym(m1);
            if is_complete_recorded_month(m2, today, first_book_month, &cal_book_counts)
                && is_complete_recorded_month(m1, today, first_book_month, &cal_book_counts)
                && is_complete_recorded_month(m0, today, first_book_month, &cal_book_counts)
            {
                let t2 = cal_subject_totals.get(&m2).copied().unwrap_or(Money::ZERO);
                let t1 = cal_subject_totals.get(&m1).copied().unwrap_or(Money::ZERO);
                let t0 = pt.total;
                pt.rolling_avg = Some(periods::average(t2 + t1 + t0, 3));
                rolling_points += 1;
                if Date::new(m2.0, m2.1, 1).is_some_and(|d| d < window.full.from) {
                    rolling_uses_earlier = true;
                }
            }
        }

        let effective_prior = if has_prior { prior_total } else { Money::ZERO };
        let effective_prior_bills = if has_prior { prior_bills } else { 0 };
        let diff = current_total - effective_prior;
        let percent = PercentChange::from_totals(effective_prior, current_total, has_prior && effective_prior_bills > 0);

        let (label, match_name) = match &subject {
            TrendSubject::Category(TrendCategory::Utilities) => (utilities_label(self), "Utilities".to_owned()),
            TrendSubject::Category(TrendCategory::Category(id)) => category_display(self, *id),
            TrendSubject::Payee(pk) => {
                let (raw, cat) = subject_latest.as_ref().map_or(("", CategoryId(0)), |(_, _, s, c)| (s.as_str(), *c));
                let lbl = payees::label(&payees::tidy(raw), pk, has_unnamed_in_selection);
                let (_, mname) = category_display(self, cat);
                (lbl, mname)
            }
        };

        let breakdown = build_breakdown(self, &subject, breakdown_payees, breakdown_cats, has_prior, has_unnamed_in_subject);

        SpendingTrend {
            window,
            subject,
            label,
            match_name,
            first_book_bill,
            first_tagged_bill,
            has_prior,
            full_total,
            full_bills,
            full_refunds,
            average_bill: (full_bills > 0).then(|| periods::average(full_total, full_bills as i64)),
            median_bill: median_money(&mut full_amounts),
            current_total,
            current_bills,
            current_average_bill: (current_bills > 0).then(|| periods::average(current_total, current_bills as i64)),
            prior_total: effective_prior,
            prior_bills: effective_prior_bills,
            prior_average_bill: (effective_prior_bills > 0).then(|| periods::average(effective_prior, effective_prior_bills as i64)),
            diff,
            percent,
            complete_months,
            rolling_points,
            rolling_uses_earlier,
            has_incomplete,
            has_future_bills,
            has_record_gaps,
            has_before_records,
            months,
            breakdown,
        }
    }
}

fn build_breakdown(
    data: &Data,
    subject: &TrendSubject,
    breakdown_payees: HashMap<String, BreakAcc>,
    breakdown_cats: HashMap<CategoryId, BreakAcc>,
    has_prior: bool,
    has_unnamed: bool,
) -> Vec<TrendBreakdownRow> {
    let mut rows: Vec<TrendBreakdownRow> = match subject {
        TrendSubject::Category(_) => breakdown_payees
            .into_iter()
            .filter(|(_, acc)| acc.bills > 0 || (has_prior && acc.prior_bills > 0))
            .map(|(pk, acc)| {
                let (raw, cat) = acc.latest.as_ref().map_or(("", CategoryId(0)), |(_, _, s, c)| (s.as_str(), *c));
                let lbl = payees::label(&payees::tidy(raw), &pk, has_unnamed);
                let (_, mname) = category_display(data, cat);
                make_breakdown_row(TrendSubject::Payee(pk), lbl, mname, acc, has_prior)
            })
            .collect(),
        TrendSubject::Payee(_) => breakdown_cats
            .into_iter()
            .filter(|(_, acc)| acc.bills > 0 || (has_prior && acc.prior_bills > 0))
            .map(|(cat_id, acc)| {
                let (lbl, mname) = category_display(data, cat_id);
                make_breakdown_row(TrendSubject::Category(TrendCategory::Category(cat_id)), lbl, mname, acc, has_prior)
            })
            .collect(),
    };
    rows.sort_by(|a, b| {
        let primary = if has_prior {
            b.diff.abs().cmp(&a.diff.abs()).then_with(|| b.full_total.abs().cmp(&a.full_total.abs()))
        } else {
            b.full_total.abs().cmp(&a.full_total.abs())
        };
        primary.then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    rows
}

fn make_breakdown_row(
    subject: TrendSubject,
    label: String,
    match_name: String,
    acc: BreakAcc,
    has_prior: bool,
) -> TrendBreakdownRow {
    let prior = if has_prior { acc.prior } else { Money::ZERO };
    let prior_bills = if has_prior { acc.prior_bills } else { 0 };
    let diff = acc.current - prior;
    TrendBreakdownRow {
        subject,
        label,
        match_name,
        bills: acc.bills,
        prior_bills,
        full_total: acc.full,
        average_bill: (acc.bills > 0).then(|| periods::average(acc.full, acc.bills as i64)),
        current: acc.current,
        prior,
        diff,
        percent: PercentChange::from_totals(prior, acc.current, has_prior && prior_bills > 0),
    }
}
