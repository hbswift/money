use super::*;
use crate::model::demo;
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::household;
use crate::model::periods;
use crate::model::periods::Choice;
use crate::model::spending::BillSelection;
use crate::model::tags::TagFilter;

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn cat_id(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).unwrap().id
}

#[test]
fn household_groceries_reconciles_with_spending_and_bills() {
    let d = household::household();
    let today = demo::today(); // 2026-11-20
    let sel = BillSelection::default();
    let groceries = cat_id(&d, "Groceries");

    let catalog = d.trend_catalog(Choice::Year(2026), today, &sel);
    assert!(catalog.has_prior);
    assert!(catalog.has_subject(&TrendSubject::Category(TrendCategory::Category(groceries))));
    assert!(catalog.has_subject(&TrendSubject::Category(TrendCategory::Utilities)));
    assert!(catalog.has_subject(&TrendSubject::Payee("costco".into())));

    let trend = d.spending_trend(
        Choice::Year(2026),
        today,
        &sel,
        TrendSubject::Category(TrendCategory::Category(groceries)),
    );

    // Trims empty future Dec 2026: Jan through Nov (11 months).
    assert_eq!(trend.months.len(), 11);
    assert_eq!(trend.months[0].ym(), (2026, 1));
    assert_eq!(trend.months[10].ym(), (2026, 11));
    assert_eq!(trend.months[9].status, MonthStatus::Complete);
    assert_eq!(trend.months[10].status, MonthStatus::Incomplete(IncompleteKind::InProgress));
    assert!(trend.has_incomplete);
    assert!(!trend.has_record_gaps);
    assert!(!trend.has_before_records);

    // Every month's bills add up to its plotted total to the cent, and all months sum to full_total.
    let mut sum_months = Money::ZERO;
    for m in &trend.months {
        let sum_bills: Money = m.bills.iter().map(|b| b.amount).sum();
        assert_eq!(sum_bills, m.total, "month {:?} bills must sum to total", m.ym());
        assert_eq!(m.bills.len(), m.bill_count);
        sum_months += m.total;
    }
    assert_eq!(sum_months, trend.full_total);

    // Exact match with SpendingBundle & What changed? for Groceries in 2026.
    let changes = d.spending_changes(Choice::Year(2026), today, &sel);
    let wc_groc = changes.category(crate::model::spending_change::ChangeGroup::Category(groceries)).unwrap();
    assert_eq!(trend.current_total, wc_groc.current);
    assert_eq!(trend.prior_total, wc_groc.prior);
    assert_eq!(trend.diff, wc_groc.diff);

    // Exact cent reconciliation across breakdown rows (Costco, Fresh Market, Corner Grocer).
    let bd_full: Money = trend.breakdown.iter().map(|r| r.full_total).sum();
    let bd_cur: Money = trend.breakdown.iter().map(|r| r.current).sum();
    let bd_pri: Money = trend.breakdown.iter().map(|r| r.prior).sum();
    assert_eq!(bd_full, trend.full_total);
    assert_eq!(bd_cur, trend.current_total);
    assert_eq!(bd_pri, trend.prior_total);

    // 3-month rolling average uses 3 consecutive complete calendar months, including Nov-Dec 2025
    // for Jan-Feb 2026; in-progress Nov 2026 is excluded.
    assert_eq!(trend.complete_months, 10);
    assert_eq!(trend.rolling_points, 10);
    assert!(trend.rolling_uses_earlier);
    let sum_ym = |y: i32, m: u32| -> Money {
        d.bills
            .iter()
            .filter(|b| b.category == groceries && b.date.year() == y && b.date.month() == m)
            .map(|b| b.amount)
            .sum()
    };
    let nov25 = sum_ym(2025, 11);
    let dec25 = sum_ym(2025, 12);
    assert_eq!(trend.months[0].rolling_avg, Some(periods::average(nov25 + dec25 + trend.months[0].total, 3)));
    assert_eq!(
        trend.months[1].rolling_avg,
        Some(periods::average(dec25 + trend.months[0].total + trend.months[1].total, 3))
    );
    for i in 2..10 {
        let expected = periods::average(trend.months[i - 2].total + trend.months[i - 1].total + trend.months[i].total, 3);
        assert_eq!(trend.months[i].rolling_avg, Some(expected));
    }
    assert!(trend.months[10].rolling_avg.is_none(), "in-progress Nov must not have a rolling average");
}

#[test]
fn payee_trend_and_utilities_group_reconcile_to_the_cent() {
    let d = household::household();
    let today = demo::today();
    let sel = BillSelection::default();

    // Costco payee trend
    let costco = d.spending_trend(Choice::Year(2026), today, &sel, TrendSubject::Payee("costco".into()));
    assert_eq!(costco.label, "Costco");
    assert_eq!(costco.months.iter().map(|m| m.total).sum::<Money>(), costco.full_total);
    assert_eq!(costco.breakdown.iter().map(|r| r.full_total).sum::<Money>(), costco.full_total);
    assert_eq!(costco.breakdown.iter().map(|r| r.prior).sum::<Money>(), costco.prior_total);

    // Combined Utilities trend matches SpendingBundle's utilities total
    let bundle = d.spending_bundle_for(Choice::Year(2026), today, &sel);
    let util_trend = d.spending_trend(
        Choice::Year(2026),
        today,
        &sel,
        TrendSubject::Category(TrendCategory::Utilities),
    );
    assert_eq!(util_trend.full_total, bundle.figure_util.total);
    assert_eq!(util_trend.current_total, bundle.figure_util.this);
    assert_eq!(util_trend.prior_total, bundle.figure_util.last.unwrap());
}

#[test]
fn incomplete_before_records_and_record_gaps_are_marked_and_excluded_from_rolling_avg() {
    let mut d = Data::new_file();
    let groc = cat_id(&d, "Groceries");
    let elec = cat_id(&d, "Electricity");

    // Records begin in March 2026; May has 0 bills anywhere in the book (RecordGap);
    // April has only an Electricity bill (real $0 month for Groceries, NOT a record gap!);
    // June, July, August give 3 consecutive complete months after the gap; Sept is in progress.
    d.add_bill(BillInput { date: on(2026, 3, 10), category: groc, amount: Money::from_units(300), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 4, 10), category: elec, amount: Money::from_units(90), payee: "Power Co".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    // May: no bills anywhere in the book -> RecordGap!
    d.add_bill(BillInput { date: on(2026, 6, 10), category: groc, amount: Money::from_units(600), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 7, 10), category: groc, amount: Money::from_units(450), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 8, 10), category: groc, amount: Money::from_units(750), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 9, 5), category: groc, amount: Money::from_units(50), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });

    let today = on(2026, 9, 15);
    let trend = d.spending_trend(
        Choice::Year(2026),
        today,
        &BillSelection::default(),
        TrendSubject::Category(TrendCategory::Category(groc)),
    );

    assert_eq!(trend.months.len(), 9); // Jan..Sep
    assert_eq!(trend.months[0].status, MonthStatus::BeforeRecords);
    assert_eq!(trend.months[1].status, MonthStatus::BeforeRecords);
    assert_eq!(trend.months[2].status, MonthStatus::Complete); // Mar: $300
    assert_eq!(trend.months[3].status, MonthStatus::Complete); // Apr: $0 (book has Electricity)
    assert_eq!(trend.months[4].status, MonthStatus::RecordGap); // May: 0 bills in book
    assert_eq!(trend.months[5].status, MonthStatus::Complete); // Jun: $600
    assert_eq!(trend.months[6].status, MonthStatus::Complete); // Jul: $450
    assert_eq!(trend.months[7].status, MonthStatus::Complete); // Aug: $750
    assert_eq!(trend.months[8].status, MonthStatus::Incomplete(IncompleteKind::InProgress)); // Sep: $50

    assert!(trend.has_before_records);
    assert!(trend.has_record_gaps);
    assert!(trend.has_incomplete);

    // No 3-month rolling average where fewer than 3 consecutive complete months exist:
    // Mar (1), Apr (2), May (gap), Jun (1 after gap), Jul (2 after gap) all have None!
    for i in 0..=6 {
        assert!(trend.months[i].rolling_avg.is_none(), "month index {i} must not have 3-month avg");
    }
    // Aug is the 3rd consecutive complete month after May's gap: (Jun $600 + Jul $450 + Aug $750) / 3 = $600!
    assert_eq!(trend.months[7].rolling_avg, Some(Money::from_units(600)));
    assert!(trend.months[8].rolling_avg.is_none());
    assert_eq!(trend.complete_months, 5);
    assert_eq!(trend.rolling_points, 1);
    assert!(!trend.rolling_uses_earlier);
}

#[test]
fn rolling_12_months_marks_partial_start_and_in_progress_end() {
    let d = household::household();
    let today = demo::today(); // 2026-11-20
    let groc = cat_id(&d, "Groceries");
    let trend = d.spending_trend(
        Choice::Last12,
        today,
        &BillSelection::default(),
        TrendSubject::Category(TrendCategory::Category(groc)),
    );

    // Nov 21, 2025 – Nov 20, 2026 -> 13 buckets.
    assert_eq!(trend.months.len(), 13);
    assert_eq!(trend.months[0].status, MonthStatus::Incomplete(IncompleteKind::PartialRange));
    assert_eq!(trend.months[12].status, MonthStatus::Incomplete(IncompleteKind::InProgress));
    for i in 1..12 {
        assert_eq!(trend.months[i].status, MonthStatus::Complete);
    }
    assert!(trend.months[0].rolling_avg.is_none());
    assert!(trend.months[12].rolling_avg.is_none());
    // Dec 2025 (bucket 1) averages 3 consecutive whole calendar months (Oct, full Nov, Dec 2025).
    let sum_ym = |y: i32, m: u32| -> Money {
        d.bills
            .iter()
            .filter(|b| b.category == groc && b.date.year() == y && b.date.month() == m)
            .map(|b| b.amount)
            .sum()
    };
    let expected_dec = periods::average(sum_ym(2025, 10) + sum_ym(2025, 11) + sum_ym(2025, 12), 3);
    assert_eq!(trend.months[1].rolling_avg, Some(expected_dec));
    assert!(trend.rolling_uses_earlier);
    assert_eq!(trend.complete_months, 11);
    assert_eq!(trend.months.iter().map(|m| m.total).sum::<Money>(), trend.full_total);
}

#[test]
fn future_bill_in_current_month_past_partial_range_prior_only_future_and_utilities_disambiguation() {
    let mut d = Data::new_file();
    let groc = cat_id(&d, "Groceries");
    let elec = cat_id(&d, "Electricity");
    // User-created category literally named "Utilities" disambiguates the combined group.
    let custom_util = d.add_category("Utilities", false);
    d.add_bill(BillInput { date: on(2026, 11, 25), category: groc, amount: Money::from_units(500), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 1, 10), category: groc, amount: Money::from_units(200), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 2, 10), category: elec, amount: Money::from_units(90), payee: "Power".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 2, 12), category: custom_util, amount: Money::from_units(40), payee: "Misc".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });

    let today = on(2026, 11, 20);
    let sel = BillSelection::default();

    // 1. Future-dated bill inside current calendar month marks both trend and month as has_future_bills.
    let cur = d.spending_trend(Choice::Year(2026), today, &sel, TrendSubject::Category(TrendCategory::Category(groc)));
    assert!(cur.has_future_bills);
    assert!(cur.months[10].has_future_bills);
    assert_eq!(cur.months[10].status, MonthStatus::Incomplete(IncompleteKind::InProgress));

    // 2. Past partial range inside current calendar month (Nov 5–10 on Nov 20) is PartialRange, not InProgress.
    let partial = d.spending_trend(
        Choice::Dates(Period { from: on(2026, 11, 5), to: on(2026, 11, 10) }),
        today,
        &sel,
        TrendSubject::Category(TrendCategory::Category(groc)),
    );
    assert_eq!(partial.months.len(), 1);
    assert_eq!(partial.months[0].status, MonthStatus::Incomplete(IncompleteKind::PartialRange));

    // 3. Prior-only future period (Jan–Mar 2027 with bills in Jan–Feb 2026) keeps buckets instead of empty months.
    let fut = d.spending_trend(
        Choice::Dates(Period { from: on(2027, 1, 1), to: on(2027, 3, 31) }),
        today,
        &sel,
        TrendSubject::Category(TrendCategory::Category(groc)),
    );
    assert!(!fut.months.is_empty(), "prior-only future period must keep months for prior-year ticks");
    assert_eq!(fut.months[0].prior, Some(Money::from_units(200)));
    assert_eq!(fut.months[0].status, MonthStatus::Incomplete(IncompleteKind::Future));

    // 4. Combined Utilities group disambiguates as "All utilities" when a category named "Utilities" exists.
    let catalog = d.trend_catalog(Choice::Year(2026), today, &sel);
    let combined = catalog
        .categories
        .iter()
        .find(|o| o.subject == TrendSubject::Category(TrendCategory::Utilities))
        .expect("combined utilities");
    assert_eq!(combined.label, "All utilities");
}

#[test]
fn single_bill_refunds_and_prior_only_category_work_honestly() {
    let mut d = Data::new_file();
    let groc = cat_id(&d, "Groceries");
    let other = cat_id(&d, "Other");
    let subs = cat_id(&d, "Subscriptions");

    // 1 bill only in Groceries (2026-04-12) -> only 1 complete month, no rolling average line.
    d.add_bill(BillInput { date: on(2026, 4, 12), category: groc, amount: Money::from_cents(4_250), payee: "Corner Grocer".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    // Refunds in Other: +$100 and -$160 in Apr 2026 -> net -$60.
    d.add_bill(BillInput { date: on(2026, 4, 5), category: other, amount: Money::from_units(100), payee: "Outdoor Co".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 4, 20), category: other, amount: Money::from_units(-160), payee: "Outdoor Co".into(), note: "Return".into(), tags: vec![], debt: None, splits: Vec::new() });
    // Prior-only category: Subscriptions had a bill in 2025, none in 2026.
    d.add_bill(BillInput { date: on(2025, 4, 1), category: subs, amount: Money::from_units(20), payee: "Stream".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });

    let today = on(2026, 5, 10);
    let sel = BillSelection::default();

    let single = d.spending_trend(Choice::Year(2026), today, &sel, TrendSubject::Category(TrendCategory::Category(groc)));
    assert_eq!(single.full_bills, 1);
    assert_eq!(single.average_bill, Some(Money::from_cents(4_250)));
    assert_eq!(single.median_bill, Some(Money::from_cents(4_250)));
    assert_eq!(single.complete_months, 1);
    assert_eq!(single.rolling_points, 0);
    assert!(single.months.iter().all(|m| m.rolling_avg.is_none()));

    let refund = d.spending_trend(Choice::Year(2026), today, &sel, TrendSubject::Category(TrendCategory::Category(other)));
    assert_eq!(refund.full_total, Money::from_units(-60));
    assert_eq!(refund.full_refunds, 1);
    assert_eq!(refund.average_bill, Some(Money::from_units(-30)));
    assert_eq!(refund.median_bill, Some(Money::from_units(-30)));

    let cat = d.trend_catalog(Choice::Year(2026), today, &sel);
    assert!(cat.has_subject(&TrendSubject::Category(TrendCategory::Category(subs))));
    let prior_only = d.spending_trend(Choice::Year(2026), today, &sel, TrendSubject::Category(TrendCategory::Category(subs)));
    assert_eq!(prior_only.full_total, Money::ZERO);
    assert_eq!(prior_only.prior_total, Money::from_units(20));
    assert_eq!(prior_only.diff, Money::from_units(-20));
}

#[test]
fn tags_scope_and_unnamed_vs_named_no_payee_match_selection_rules() {
    let mut d = Data::new_file();
    let groc = cat_id(&d, "Groceries");
    let elec = cat_id(&d, "Electricity");

    d.add_bill(BillInput { date: on(2026, 1, 10), category: groc, amount: Money::from_units(100), payee: "".into(), note: "".into(), tags: vec!["work".into()], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 2, 10), category: groc, amount: Money::from_units(200), payee: "No payee".into(), note: "".into(), tags: vec!["work".into()], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 3, 10), category: elec, amount: Money::from_units(80), payee: "Power".into(), note: "".into(), tags: vec!["work".into()], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 4, 10), category: groc, amount: Money::from_units(50), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });

    let today = on(2026, 5, 15);
    let mut tags = TagFilter::default();
    tags.toggle("work");
    let sel = BillSelection::new(Scope::All, tags.clone());

    let catalog = d.trend_catalog(Choice::Year(2026), today, &sel);
    assert!(catalog.payees.iter().any(|o| o.subject == TrendSubject::Payee(String::new()) && o.label == "No payee"));
    assert!(catalog.payees.iter().any(|o| o.subject == TrendSubject::Payee("no payee".into()) && o.label == "No payee (named)"));

    let groc_work = d.spending_trend(Choice::Year(2026), today, &sel, TrendSubject::Category(TrendCategory::Category(groc)));
    assert_eq!(groc_work.full_total, Money::from_units(300));
    // April has an untagged bill in the book, so April is Complete ($0 for work-tagged Groceries), NOT a RecordGap!
    assert_eq!(groc_work.months[3].status, MonthStatus::Complete);
    assert_eq!(groc_work.months[3].total, Money::ZERO);

    let util_sel = BillSelection::new(Scope::Utilities, tags);
    let util_cat = d.trend_catalog(Choice::Year(2026), today, &util_sel);
    assert_eq!(util_cat.categories.len(), 1);
    assert_eq!(util_cat.categories[0].subject, TrendSubject::Category(TrendCategory::Category(elec)));
}

#[test]
fn custom_36_month_history_keeps_every_bucket() {
    let mut d = Data::new_file();
    let groc = cat_id(&d, "Groceries");
    for y in 2024..=2026 {
        for m in 1..=12 {
            d.add_bill(BillInput { date: on(y, m, 15), category: groc, amount: Money::from_units(400 + i64::from(m) * 10), payee: "Costco".into(), note: "".into(), tags: vec![], debt: None, splits: Vec::new() });
        }
    }
    let span = Period { from: on(2024, 1, 1), to: on(2026, 12, 31) };
    let trend = d.spending_trend(
        Choice::Dates(span),
        on(2026, 12, 31),
        &BillSelection::default(),
        TrendSubject::Category(TrendCategory::Category(groc)),
    );
    assert_eq!(trend.months.len(), 36);
    assert_eq!(trend.complete_months, 36);
    assert_eq!(trend.months.iter().map(|m| m.total).sum::<Money>(), trend.full_total);
}
