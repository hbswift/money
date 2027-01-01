use super::*;
use crate::model::budgets::{Cadence, Target};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::flow::FlowKind;
use crate::model::periods::Choice;
use crate::model::reminders::Reminder;
use crate::model::spending::BillSelection;
use crate::model::spending_change::ChangeGroup;
use crate::model::spending_trend::{TrendCategory, TrendSubject};
use crate::model::tags::TagFilter;
use crate::model::{Data, Date, Money, ReminderId, payees};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn make_book() -> (Data, CategoryId, CategoryId, CategoryId, CategoryId, CategoryId) {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat_id(&data, "Groceries");
    let water = cat_id(&data, "Water");
    let elec = cat_id(&data, "Electricity");
    let health = cat_id(&data, "Health");
    (data, groceries, household, water, elec, health)
}

#[test]
fn issue_35_worked_example_120_split_85_and_35() {
    let (mut data, groceries, household, _, _, _) = make_book();
    let id = data.add_bill(BillInput {
        date: d(2026, 11, 16),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Costco".into(),
        note: "Receipt #42".into(),
        tags: vec!["weekly".into()],
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ],
    });
    let b = data.bill(id).unwrap();
    assert!(b.is_split());
    assert_eq!(b.category, groceries);
    assert_eq!(b.amount, Money::from_units(120));
    assert_eq!(b.parts().collect::<Vec<_>>(), vec![(groceries, Money::from_units(85)), (household, Money::from_units(35))]);

    // Overall spending, cash flow, payees, tags, and bill count all see 1 bill for $120.
    let y2026 = Period::year(2026);
    assert_eq!(data.total(y2026, Scope::All), Money::from_units(120));
    assert_eq!(data.bills_in(y2026, Scope::All).count(), 1);
    let flow = data.flow(y2026);
    assert_eq!(flow.bills, 1);
    assert_eq!(flow.spent, Money::from_units(120));
    let pr = payees::rank(data.bills.iter(), None, |b| b.amount);
    assert_eq!(pr.bills, 1);
    assert_eq!(pr.total, Money::from_units(120));
    assert_eq!(pr.rows[0].spent, Money::from_units(120));
    let ti = data.tag_total("weekly", Scope::All);
    assert_eq!(ti.bills, 1);
    assert_eq!(ti.total, Money::from_units(120));

    // Category views and budgets see $85 and $35.
    let bundle = data.spending_bundle(Choice::Year(2026), d(2026, 11, 20), Scope::All);
    assert_eq!(bundle.count, 1);
    assert_eq!(bundle.figure_all.total, Money::from_units(120));
    assert_eq!(bundle.categories.iter().find(|r| r.category == groceries).unwrap().full, Money::from_units(85));
    assert_eq!(bundle.categories.iter().find(|r| r.category == household).unwrap().full, Money::from_units(35));
    assert_eq!(data.category_spent(groceries, y2026), Money::from_units(85));
    assert_eq!(data.category_spent(household, y2026), Money::from_units(35));
}

#[test]
fn validate_splits_enforces_all_invariants() {
    let g = CategoryId(1);
    let h = CategoryId(2);
    assert_eq!(validate_splits(Money::from_units(120), &[]), Ok(vec![]));
    assert_eq!(
        validate_splits(Money::from_units(120), &[SplitLine { category: g, amount: Money::from_units(120) }]),
        Err(SplitError::TooFewLines)
    );
    assert_eq!(
        validate_splits(Money::from_units(120), &[
            SplitLine { category: g, amount: Money::from_units(80) },
            SplitLine { category: h, amount: Money::from_units(30) },
        ]),
        Err(SplitError::Mismatch { remaining: Money::from_units(10) })
    );
    assert_eq!(
        validate_splits(Money::from_units(120), &[
            SplitLine { category: g, amount: Money::from_units(80) },
            SplitLine { category: h, amount: Money::from_units(50) },
        ]),
        Err(SplitError::Mismatch { remaining: Money::from_units(-10) })
    );
    assert_eq!(
        validate_splits(Money::from_units(120), &[
            SplitLine { category: g, amount: Money::from_units(60) },
            SplitLine { category: g, amount: Money::from_units(60) },
        ]),
        Err(SplitError::DuplicateCategory(g))
    );
    assert_eq!(
        validate_splits(Money::from_units(120), &[
            SplitLine { category: g, amount: Money::from_units(130) },
            SplitLine { category: h, amount: Money::from_units(-10) },
        ]),
        Err(SplitError::WrongSign)
    );
    assert_eq!(
        validate_splits(Money::from_units(120), &[
            SplitLine { category: g, amount: Money::from_units(120) },
            SplitLine { category: h, amount: Money::ZERO },
        ]),
        Err(SplitError::ZeroLine)
    );
    // Refund split (negative amounts) is accepted.
    assert!(validate_splits(Money::from_units(-120), &[
        SplitLine { category: g, amount: Money::from_units(-85) },
        SplitLine { category: h, amount: Money::from_units(-35) },
    ]).is_ok());
    // Positive line on a refund is refused.
    assert_eq!(
        validate_splits(Money::from_units(-120), &[
            SplitLine { category: g, amount: Money::from_units(-130) },
            SplitLine { category: h, amount: Money::from_units(10) },
        ]),
        Err(SplitError::WrongSign)
    );
}

#[test]
fn utility_and_non_utility_split_counts_correctly_in_every_view() {
    let (mut data, groceries, _, water, elec, _) = make_book();
    let today = d(2026, 11, 20);
    // $120 bill split $85 Groceries (non-utility) + $35 Water (utility).
    data.add_bill(BillInput {
        date: d(2026, 11, 10),
        category: groceries,
        amount: Money::from_units(120),
        payee: "City Combo".into(),
        note: String::new(),
        tags: vec!["shared".into()],
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: water, amount: Money::from_units(35) },
        ],
    });
    // Refund split -$40 = -$25 Groceries + -$15 Electricity (utility).
    data.add_bill(BillInput {
        date: d(2026, 11, 12),
        category: groceries,
        amount: Money::from_units(-40),
        payee: "City Combo".into(),
        note: String::new(),
        tags: vec!["shared".into()],
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(-25) },
            SplitLine { category: elec, amount: Money::from_units(-15) },
        ],
    });
    let y2026 = Period::year(2026);
    // Totals: All = $80, Utilities = $20 ($35 - $15).
    assert_eq!(data.total(y2026, Scope::All), Money::from_units(80));
    assert_eq!(data.total(y2026, Scope::Utilities), Money::from_units(20));

    // SpendingBundle
    let b_all = data.spending_bundle(Choice::Year(2026), today, Scope::All);
    assert_eq!(b_all.figure_all.total, Money::from_units(80));
    assert_eq!(b_all.figure_util.total, Money::from_units(20));
    assert_eq!(b_all.months[10].total, Money::from_units(80));
    assert_eq!(b_all.months[10].utilities, Money::from_units(20));
    assert_eq!(b_all.categories.iter().map(|r| r.full).sum::<Money>(), Money::from_units(80));

    let b_util = data.spending_bundle(Choice::Year(2026), today, Scope::Utilities);
    assert_eq!(b_util.figure_util.total, Money::from_units(20));
    assert_eq!(b_util.months[10].total, Money::from_units(20));
    assert_eq!(b_util.categories.iter().map(|r| r.full).sum::<Money>(), Money::from_units(20));

    // Month by category grid
    let g_all = data.grid_in(&b_all.window, Scope::All);
    assert_eq!(g_all.total, Money::from_units(80));
    let g_util = data.grid_in(&b_util.window, Scope::Utilities);
    assert_eq!(g_util.total, Money::from_units(20));

    // Flow
    let f_all = data.spending_flow(y2026, Scope::All, 9);
    assert_eq!(f_all.net_total, Money::from_units(80));
    assert_eq!(f_all.items.iter().find(|i| i.kind == FlowKind::Category(groceries)).unwrap().amount, Money::from_units(60));
    assert_eq!(f_all.items.iter().find(|i| i.kind == FlowKind::Utilities).unwrap().amount, Money::from_units(20));
    let f_util = data.spending_flow(y2026, Scope::Utilities, 9);
    assert_eq!(f_util.net_total, Money::from_units(20));
    assert_eq!(f_util.items.iter().find(|i| i.kind == FlowKind::Category(water)).unwrap().amount, Money::from_units(35));
    assert_eq!(f_util.refunds.iter().find(|i| i.kind == FlowKind::Category(elec)).unwrap().amount, Money::from_units(-15));

    // Budgets & Overview month signal
    data.budgets.push(Target { category: water, year: 2026, amount: Some(Money::from_units(30)), cadence: Cadence::Monthly });
    let bm = data.budget_month(2026, 11, today);
    assert_eq!(bm[0].spent, Money::from_units(35));
    assert_eq!(bm[0].remaining(), Money::from_units(-5));

    // What changed?
    let wc_all = data.spending_changes(Choice::Year(2026), today, &BillSelection::default());
    assert_eq!(wc_all.current, Money::from_units(80));
    assert_eq!(wc_all.categories.iter().map(|c| c.current).sum::<Money>(), Money::from_units(80));
    assert_eq!(wc_all.category(ChangeGroup::Utilities).unwrap().current, Money::from_units(20));
    let wc_util = data.spending_changes(Choice::Year(2026), today, &BillSelection::new(Scope::Utilities, TagFilter::default()));
    assert_eq!(wc_util.current, Money::from_units(20));
    assert_eq!(wc_util.categories.iter().map(|c| c.current).sum::<Money>(), Money::from_units(20));

    // Trends
    let sel_all = BillSelection::default();
    let tr_groc = data.spending_trend(Choice::Year(2026), today, &sel_all, TrendSubject::Category(TrendCategory::Category(groceries)));
    assert_eq!(tr_groc.full_total, Money::from_units(60));
    assert_eq!(tr_groc.months[10].bills.iter().map(|b| b.amount).sum::<Money>(), Money::from_units(60));
    let tr_util = data.spending_trend(Choice::Year(2026), today, &sel_all, TrendSubject::Category(TrendCategory::Utilities));
    assert_eq!(tr_util.full_total, Money::from_units(20));
    let tr_payee = data.spending_trend(Choice::Year(2026), today, &sel_all, TrendSubject::Payee("city combo".into()));
    assert_eq!(tr_payee.full_total, Money::from_units(80));
    assert_eq!(tr_payee.breakdown.iter().map(|r| r.full_total).sum::<Money>(), Money::from_units(80));

    // Search & filter
    assert_eq!(data.matching_in(y2026, Scope::All, Some(water), "").len(), 1);
    assert_eq!(data.matching_in(y2026, Scope::All, None, "water").len(), 1);
    assert_eq!(data.matching_in(y2026, Scope::Utilities, None, "").len(), 2);

    // Tags
    assert_eq!(data.tag_total("shared", Scope::All).total, Money::from_units(80));
    assert_eq!(data.tag_total("shared", Scope::Utilities).total, Money::from_units(20));
}

#[test]
fn reminders_and_calendar_match_split_bill_by_any_line() {
    let (mut data, groceries, _, water, _, _) = make_book();
    let today = d(2026, 11, 20);
    let bill_id = data.add_bill(BillInput {
        date: d(2026, 11, 5),
        category: groceries,
        amount: Money::from_units(120),
        payee: "City Utility".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: water, amount: Money::from_units(35) },
        ],
    });
    let rem = Reminder {
        id: ReminderId(data.new_id()),
        payee: "City Utility".into(),
        category: water,
        debt: None,
        seed: None,
        every: 1,
        anchor: d(2026, 11, 10),
        paused: false,
        fill_amount: true,
        resolved: Vec::new(),
        earlier: Vec::new(),
    };
    data.reminders.push(rem.clone());
    let matches = data.reminder_matches(&rem, 0);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].id, bill_id);
    let cal = data.cashflow_calendar(2026, 11, today);
    assert_eq!(cal.entries[0].possible_match_date, Some(d(2026, 11, 5)));
}

#[test]
fn category_delete_refuses_split_line() {
    let (mut data, groceries, household, _, _, health) = make_book();
    data.add_bill(BillInput {
        date: d(2026, 11, 16),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ],
    });
    data.add_bill(BillInput {
        date: d(2026, 11, 17),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Target".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(80) },
            SplitLine { category: household, amount: Money::from_units(25) },
            SplitLine { category: health, amount: Money::from_units(15) },
        ],
    });
    // Categories used only in non-first split lines cannot be deleted.
    assert!(data.category_in_use(household));
    assert!(!data.delete_category(household));
    assert!(data.category_in_use(health));
    assert!(!data.delete_category(health));
}

#[test]
fn hand_edited_malformed_splits_normalize_safely_without_corrupting_totals() {
    let (mut data, groceries, household, water, _, _) = make_book();
    // 1. Lines don't add up -> falls back to ordinary bill.
    let bad_sum = data.add_bill(BillInput {
        date: d(2026, 11, 1), category: groceries, amount: Money::from_units(100),
        payee: "BadSum".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
    });
    data.bills.last_mut().unwrap().splits = vec![
        SplitLine { category: groceries, amount: Money::from_units(60) },
        SplitLine { category: household, amount: Money::from_units(30) },
    ];
    // Even before normalize, parts() safely falls back so totals are never wrong.
    assert_eq!(data.bill(bad_sum).unwrap().parts().collect::<Vec<_>>(), vec![(groceries, Money::from_units(100))]);

    // 2. Duplicate categories that do add up -> combined; wrong bill.category fixed to first line.
    let dup_ok = data.add_bill(BillInput {
        date: d(2026, 11, 2), category: water, amount: Money::from_units(100),
        payee: "DupOk".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
    });
    data.bills.last_mut().unwrap().splits = vec![
        SplitLine { category: groceries, amount: Money::from_units(40) },
        SplitLine { category: household, amount: Money::from_units(30) },
        SplitLine { category: groceries, amount: Money::from_units(30) },
    ];

    // 3. All-zero hand-edited split lines must fall back cleanly without panicking.
    let all_zero = data.add_bill(BillInput {
        date: d(2026, 11, 3), category: groceries, amount: Money::from_units(120),
        payee: "AllZero".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
    });
    data.bills.last_mut().unwrap().splits = vec![
        SplitLine { category: groceries, amount: Money::ZERO },
        SplitLine { category: household, amount: Money::ZERO },
    ];

    data.normalize();
    let b_bad = data.bill(bad_sum).unwrap();
    assert!(b_bad.splits.is_empty());
    assert_eq!(b_bad.category, groceries);
    assert_eq!(b_bad.amount, Money::from_units(100));

    let b_dup = data.bill(dup_ok).unwrap();
    assert_eq!(b_dup.category, groceries);
    assert_eq!(b_dup.splits, vec![
        SplitLine { category: groceries, amount: Money::from_units(70) },
        SplitLine { category: household, amount: Money::from_units(30) },
    ]);

    let b_zero = data.bill(all_zero).unwrap();
    assert!(b_zero.splits.is_empty());
    assert_eq!(b_zero.category, groceries);
    assert_eq!(b_zero.amount, Money::from_units(120));

    // 4. Extreme i64::MIN cents on a hand-edited negative split must not panic on abs().
    let min_id = data.add_bill(BillInput {
        date: d(2026, 11, 4), category: groceries, amount: Money::from_units(-100),
        payee: "MinI64".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
    });
    data.bills.last_mut().unwrap().splits = vec![
        SplitLine { category: groceries, amount: Money::from_cents(i64::MIN) },
        SplitLine { category: household, amount: Money::from_units(-10) },
    ];
    assert_eq!(
        check_splits(Money::from_units(-100), &data.bill(min_id).unwrap().splits),
        Err(SplitError::Overflow)
    );
    data.normalize();
    assert!(data.bill(min_id).unwrap().splits.is_empty());
}

#[test]
fn flow_overflow_counts_split_bill_across_two_folded_categories_once() {
    let (mut data, groceries, household, _, _, health) = make_book();
    let extra1 = data.add_category("Extra 1", false);
    let extra2 = data.add_category("Extra 2", false);
    for (cat, amt) in [(groceries, 100), (household, 90), (health, 80)] {
        data.add_bill(BillInput {
            date: d(2026, 11, 10), category: cat, amount: Money::from_units(amt),
            payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
        });
    }
    // One $30 bill split across two categories that both fold into "More categories" at limit = 3.
    data.add_bill(BillInput {
        date: d(2026, 11, 12), category: extra1, amount: Money::from_units(30),
        payee: "Combo".into(), note: String::new(), tags: Vec::new(), debt: None,
        splits: vec![
            SplitLine { category: extra1, amount: Money::from_units(20) },
            SplitLine { category: extra2, amount: Money::from_units(10) },
        ],
    });
    let flow = data.spending_flow(Period::year(2026), Scope::All, 4);
    let more = flow.items.iter().find(|i| i.kind == FlowKind::More).expect("overflow row");
    assert_eq!(more.amount, Money::from_units(30));
    assert_eq!(more.bills, 1, "split bill spanning two overflow categories must count once");
}
