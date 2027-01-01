use super::*;
use crate::model::expenses::BillInput;
use crate::model::household::{household, partly_paid_in, with_paid_in};
use crate::model::{AccountCategory, Balance};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("valid date"))
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn snap(d: &Data, y: i32, m: u32) -> SnapshotId {
    d.snapshot_on(on(y, m, 1)).map(|s| s.id).unwrap_or_else(|| panic!("snapshot {y}-{m}"))
}

fn acct(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("account {name}"))
}

fn assert_reconciles(b: &ChangeBreakdown) {
    let parts_sum: Money = b.parts().iter().map(|p| p.total).sum();
    assert_eq!(b.end - b.start, b.change, "end - start == change");
    assert_eq!(parts_sum, b.change, "parts sum == change");
    assert_eq!(b.start + parts_sum, b.end, "start + parts == end");
    assert_eq!(b.deposits_total() + b.debt_payments_total(), b.net_paid, "deposits + debt_payments == net_paid");
    assert_eq!(b.net_paid + b.growth_total, b.explained_total, "net_paid + growth == explained");
    assert_eq!(b.explained_total + b.unexplained_total, b.change, "explained + unexplained == change");
    assert_eq!(b.investment_growth + b.other_asset_growth + b.debt_growth, b.growth_total, "growth subtotals == growth_total");
    for p in b.parts() {
        let item_sum: Money = p.items.iter().map(|c| c.amount).sum();
        assert_eq!(item_sum, p.total, "items sum to part total for {:?}", p.kind);
    }
}

#[test]
fn october_sample_matches_issue_28_figures_to_the_cent() {
    let d = with_paid_in(household());
    let (oct, nov) = (snap(&d, 2026, 10), snap(&d, 2026, 11));
    let b = d.change_breakdown(oct, nov).unwrap_or_else(|| panic!("breakdown"));

    assert_reconciles(&b);
    assert_eq!(b.from_date, on(2026, 10, 1));
    assert_eq!(b.to_date, on(2026, 11, 1));
    assert!(b.adjacent);
    assert_eq!(b.pair_count, 1);

    // Exact figures specified in issue #28:
    assert_eq!(b.start, cents(46_539_331), "start $465,393.31");
    assert_eq!(b.net_paid, cents(428_313), "net payments and contributions $4,283.13");
    assert_eq!(b.growth_total, cents(-780_044), "growth and costs -$7,800.44");
    assert_eq!(b.change, cents(-351_731), "change -$3,517.31");
    assert_eq!(b.end, cents(46_187_600), "end $461,876.00");

    // Split between asset deposits/withdrawals and debt payments:
    assert_eq!(b.deposits_total(), cents(4_097), "net deposits +$40.97");
    assert_eq!(b.debt_payments_total(), cents(424_216), "debt payments +$4,242.16");
    assert_eq!(b.explained_count, 11);
    assert_eq!(b.unexplained_count, 0);
    assert!(b.unexplained.is_none());

    // Growth subtotals match the breakdown:
    assert_eq!(b.investment_growth, cents(-545_692));
    assert_eq!(b.other_asset_growth, cents(-16_869));
    assert_eq!(b.debt_growth, cents(-217_483));

    // Linked bills counted once:
    assert_eq!(b.linked_bill_count, 3);
    assert_eq!(b.linked_bill_total, cents(347_000));
    assert_eq!(b.debt_balance_change, cents(206_733));

    let debt_part = b.debt_payments.as_ref().unwrap_or_else(|| panic!("debt_payments"));
    let mortgage = debt_part.items.iter().find(|c| c.name == "Mortgage").unwrap_or_else(|| panic!("mortgage"));
    assert_eq!(mortgage.amount, cents(264_000));
    assert_eq!(mortgage.change, cents(58_057));
    assert_eq!(mortgage.linked_bills.len(), 1);
    assert_eq!(mortgage.linked_bills[0].payee, "Cedar Mortgage");
    assert_eq!(mortgage.linked_bills[0].amount, cents(264_000));
    assert_eq!(mortgage.adjustments, None);
    assert_eq!(mortgage.entered, None);

    let visa = debt_part.items.iter().find(|c| c.name == "Visa Signature").unwrap_or_else(|| panic!("visa"));
    assert_eq!(visa.amount, cents(77_216));
    assert!(visa.linked_bills.is_empty());
    assert_eq!(visa.entered, Some(cents(77_216)));

    // Home and Subaru Outback have recorded $0.00 (not missing):
    let dep_part = b.deposits.as_ref().unwrap_or_else(|| panic!("deposits"));
    let home = dep_part.items.iter().find(|c| c.name == "Home").unwrap_or_else(|| panic!("home"));
    assert_eq!(home.amount, Money::ZERO);
    assert!(home.recorded_zero);
}

#[test]
fn partial_and_empty_inputs_separate_missing_from_explained_and_reconcile() {
    // Partial: 3 entered investments + 3 linked loans = 6 explained, 5 missing entries.
    let d = partly_paid_in(household());
    let (oct, nov) = (snap(&d, 2026, 10), snap(&d, 2026, 11));
    let b = d.change_breakdown(oct, nov).unwrap_or_else(|| panic!("partial"));
    assert_reconciles(&b);
    assert_eq!(b.explained_count, 6);
    assert_eq!(b.unexplained_count, 5);
    assert_eq!(b.missing_entry_count, 5);
    assert_eq!(b.missing_balance_count, 0);
    let missing = b.unexplained.as_ref().unwrap_or_else(|| panic!("unexplained"));
    assert_eq!(missing.items.len(), 5);
    assert!(missing.items.iter().all(|c| c.gap == Some(GapReason::NoPaidIn { missing_pairs: 1 })));

    // Completely unentered (unlink October bills too): 0 explained, 11 missing entries.
    let mut empty = household();
    for bill in empty.bills.iter_mut().filter(|x| x.date >= on(2026, 10, 1) && x.date < on(2026, 11, 1)) {
        bill.debt = None;
    }
    let b2 = empty.change_breakdown(oct, nov).unwrap_or_else(|| panic!("empty"));
    assert_reconciles(&b2);
    assert_eq!(b2.explained_count, 0);
    assert_eq!(b2.unexplained_count, 11);
    assert!(b2.deposits.is_none());
    assert!(b2.debt_payments.is_none());
    assert!(b2.growth.is_none());
    assert_eq!(b2.unexplained_total, b2.change);
}

#[test]
fn unknown_contribution_stays_distinct_from_recorded_zero() {
    let mut d = Data::new_file();
    let known_zero = d.add_account("Savings Zero", AccountCategory::Cash);
    let unknown_flat = d.add_account("Checking Unknown", AccountCategory::Cash);
    let s1 = d.upsert_snapshot(
        on(2026, 10, 1),
        "",
        vec![
            Balance { account: known_zero, amount: cents(100_000), by: Default::default() },
            Balance { account: unknown_flat, amount: cents(50_000), by: Default::default() },
        ],
    );
    let s2 = d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: known_zero, amount: cents(100_500), by: Default::default() },
            Balance { account: unknown_flat, amount: cents(50_000), by: Default::default() },
        ],
    );
    // Explicitly record $0.00 for Savings Zero; leave Checking Unknown blank (unknown).
    d.set_paid_in(known_zero, s1, s2, Some(Money::ZERO), None);

    let b = d.change_breakdown(s1, s2).unwrap_or_else(|| panic!("breakdown"));
    assert_reconciles(&b);
    assert_eq!(b.explained_count, 1);
    assert_eq!(b.unexplained_count, 1);
    assert_eq!(b.missing_entry_count, 1);
    let dep = b.deposits.as_ref().unwrap_or_else(|| panic!("deposits"));
    assert_eq!(dep.items.len(), 1);
    assert_eq!(dep.items[0].account, known_zero);
    assert!(dep.items[0].recorded_zero);
    assert_eq!(b.growth_total, cents(500));

    // Checking Unknown has $0.00 balance change, yet STILL sits in Missing inputs.
    let miss = b.unexplained.as_ref().unwrap_or_else(|| panic!("unexplained"));
    assert_eq!(miss.items.len(), 1);
    assert_eq!(miss.items[0].account, unknown_flat);
    assert_eq!(miss.items[0].amount, Money::ZERO);
    assert_eq!(miss.items[0].gap, Some(GapReason::NoPaidIn { missing_pairs: 1 }));
}

#[test]
fn linked_debt_payment_counts_once_with_adjustment_and_credit_balance() {
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let loan = d.add_account("Car Loan", AccountCategory::Loan);
    let card = d.add_account("Card", AccountCategory::CreditCard);
    let s1 = d.upsert_snapshot(
        on(2026, 10, 1),
        "",
        vec![
            Balance { account: checking, amount: cents(500_000), by: Default::default() },
            Balance { account: loan, amount: cents(1_000_000), by: Default::default() },
            Balance { account: card, amount: cents(20_000), by: Default::default() },
        ],
    );
    // Card overpaid into $120.00 credit (-12_000); loan paid down by $400 (with $500 bill - $100 new borrow adjustment).
    let s2 = d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: checking, amount: cents(418_000), by: Default::default() },
            Balance { account: loan, amount: cents(965_000), by: Default::default() },
            Balance { account: card, amount: cents(-12_000), by: Default::default() },
        ],
    );
    let cat = d.categories[0].id;
    d.add_bill(BillInput {
        date: on(2026, 10, 10),
        category: cat,
        amount: cents(50_000),
        payee: "Auto Lender".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: Some(loan), splits: Vec::new()
    });
    // Stale entered amount on loan must be ignored while a linked bill exists; adjustment applies once.
    d.set_paid_in(loan, s1, s2, Some(cents(99_999)), Some(cents(-10_000)));
    d.set_paid_in(checking, s1, s2, Some(cents(-82_000)), None);
    d.set_paid_in(card, s1, s2, Some(cents(32_000)), None);

    let b = d.change_breakdown(s1, s2).unwrap_or_else(|| panic!("breakdown"));
    assert_reconciles(&b);
    // Loan: paid = 50_000 - 10_000 = 40_000; change = 1_000_000 - 965_000 = +35_000; growth = -5_000.
    // Card: paid = 32_000; change = 20_000 - (-12_000) = +32_000; growth = 0.
    assert_eq!(b.debt_payments_total(), cents(72_000));
    assert_eq!(b.deposits_total(), cents(-82_000));
    assert_eq!(b.net_paid, cents(-10_000));
    assert_eq!(b.growth_total, cents(-5_000));
    assert_eq!(b.change, cents(-15_000));

    let debt = b.debt_payments.as_ref().unwrap_or_else(|| panic!("debt"));
    let loan_item = debt.items.iter().find(|c| c.account == loan).unwrap_or_else(|| panic!("loan"));
    assert_eq!(loan_item.linked_bills.len(), 1);
    assert_eq!(loan_item.adjustments, Some(cents(-10_000)));
    assert_eq!(loan_item.entered, None);
    assert_eq!(loan_item.amount, cents(40_000));
}

#[test]
fn missing_balances_in_earlier_later_and_intermediate_snapshots_reconcile() {
    let mut d = Data::new_file();
    let keep = d.add_account("Checking", AccountCategory::Cash);
    let closed = d.add_account("Old Savings", AccountCategory::Cash);
    let opened = d.add_account("New Brokerage", AccountCategory::Investment);
    let gapped = d.add_account("Gap Account", AccountCategory::Cash);

    let s1 = d.upsert_snapshot(
        on(2026, 9, 1),
        "",
        vec![
            Balance { account: keep, amount: cents(100_000), by: Default::default() },
            Balance { account: closed, amount: cents(40_000), by: Default::default() },
            Balance { account: gapped, amount: cents(20_000), by: Default::default() },
        ],
    );
    let s2 = d.upsert_snapshot(
        on(2026, 10, 1),
        "",
        vec![
            Balance { account: keep, amount: cents(110_000), by: Default::default() },
            // gapped intentionally omitted from middle snapshot
        ],
    );
    let s3 = d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: keep, amount: cents(125_000), by: Default::default() },
            Balance { account: opened, amount: cents(30_000), by: Default::default() },
            Balance { account: gapped, amount: cents(22_000), by: Default::default() },
        ],
    );
    d.set_paid_in(keep, s1, s2, Some(cents(10_000)), None);
    d.set_paid_in(keep, s2, s3, Some(cents(10_000)), None);

    let b = d.change_breakdown(s1, s3).unwrap_or_else(|| panic!("span"));
    assert_reconciles(&b);
    assert!(!b.adjacent);
    assert_eq!(b.pair_count, 2);
    assert_eq!(b.explained_count, 1);
    assert_eq!(b.unexplained_count, 3);
    assert_eq!(b.missing_balance_count, 3);
    assert_eq!(b.missing_between_balance_count, 1);
    assert_eq!(b.missing_entry_count, 0);

    let miss = b.unexplained.as_ref().unwrap_or_else(|| panic!("unexplained"));
    let reason_of = |id| miss.items.iter().find(|c| c.account == id).and_then(|c| c.gap);
    assert_eq!(reason_of(closed), Some(GapReason::MissingLaterBalance));
    assert_eq!(reason_of(opened), Some(GapReason::MissingEarlierBalance));
    assert_eq!(reason_of(gapped), Some(GapReason::MissingBetweenBalance));
    // Closed (-40_000) + Opened (+30_000) + Gapped (+2_000) = -8_000
    assert_eq!(b.unexplained_total, cents(-8_000));
    // Keep: +20_000 paid, +5_000 growth = +25_000. Total change = +17_000 (177_000 - 160_000).
    assert_eq!(b.change, cents(17_000));
}

#[test]
fn reversed_order_same_snapshot_and_multi_pair_mixed_debt_reconcile() {
    let mut d = with_paid_in(household());
    let (sep, oct, nov) = (snap(&d, 2026, 9), snap(&d, 2026, 10), snap(&d, 2026, 11));

    // Reversed picks normalize to earlier -> later.
    let fwd = d.change_breakdown(oct, nov).unwrap_or_else(|| panic!("fwd"));
    let rev = d.change_breakdown(nov, oct).unwrap_or_else(|| panic!("rev"));
    assert_eq!(fwd, rev);

    // Same snapshot twice.
    let same = d.change_breakdown(nov, nov).unwrap_or_else(|| panic!("same"));
    assert!(same.same_snapshot);
    assert_eq!(same.change, Money::ZERO);
    assert!(same.parts().is_empty());

    // Multi-pair debt with linked bill in Sep-Oct and entered amount in Oct-Nov (unlink Oct bill).
    let mortgage = acct(&d, "Mortgage");
    for bill in d.bills.iter_mut().filter(|x| x.debt == Some(mortgage) && x.date == on(2026, 10, 5)) {
        bill.debt = None;
    }
    d.set_paid_in(mortgage, oct, nov, Some(cents(264_000)), None);
    let span = d.change_breakdown(sep, nov).unwrap_or_else(|| panic!("span"));
    assert_reconciles(&span);
    let m = span
        .debt_payments
        .as_ref()
        .and_then(|p| p.items.iter().find(|c| c.account == mortgage))
        .unwrap_or_else(|| panic!("mortgage"));
    assert_eq!(m.linked_bills.len(), 1, "only September's bill is linked");
    assert_eq!(m.entered, Some(cents(264_000)), "October's amount was entered");
    assert_eq!(m.amount, cents(528_000), "linked + entered == paid");
}

#[test]
fn asset_only_debt_only_negative_net_worth_and_future_snapshot() {
    let mut d = Data::new_file();
    let loan = d.add_account("Student Loan", AccountCategory::Loan);
    let s1 = d.upsert_snapshot(on(2026, 11, 1), "", vec![Balance { account: loan, amount: cents(2_000_000), by: Default::default() }]);
    let s2 = d.upsert_snapshot(on(2027, 6, 1), "", vec![Balance { account: loan, amount: cents(1_850_000), by: Default::default() }]);
    d.set_paid_in(loan, s1, s2, Some(cents(200_000)), None);

    let b = d.change_breakdown(s1, s2).unwrap_or_else(|| panic!("debt only"));
    assert_reconciles(&b);
    assert!(b.deposits.is_none(), "no assets -> deposits omitted");
    assert_eq!(b.start, cents(-2_000_000));
    assert_eq!(b.end, cents(-1_850_000));
    assert_eq!(b.change, cents(150_000));
    assert_eq!(b.debt_payments_total(), cents(200_000));
    assert_eq!(b.growth_total, cents(-50_000));
}

#[test]
fn offsetting_multi_interval_entries_are_not_marked_recorded_zero() {
    let mut d = Data::new_file();
    let cash = d.add_account("Checking", AccountCategory::Cash);
    let zero_cash = d.add_account("Zero Cash", AccountCategory::Cash);
    let card = d.add_account("Card", AccountCategory::CreditCard);
    let zero_card = d.add_account("Zero Card", AccountCategory::CreditCard);

    let s1 = d.upsert_snapshot(
        on(2026, 9, 1),
        "",
        vec![
            Balance { account: cash, amount: cents(100_000), by: Default::default() },
            Balance { account: zero_cash, amount: cents(50_000), by: Default::default() },
            Balance { account: card, amount: cents(20_000), by: Default::default() },
            Balance { account: zero_card, amount: cents(10_000), by: Default::default() },
        ],
    );
    let s2 = d.upsert_snapshot(
        on(2026, 10, 1),
        "",
        vec![
            Balance { account: cash, amount: cents(150_000), by: Default::default() },
            Balance { account: zero_cash, amount: cents(50_000), by: Default::default() },
            Balance { account: card, amount: cents(10_000), by: Default::default() },
            Balance { account: zero_card, amount: cents(10_000), by: Default::default() },
        ],
    );
    let s3 = d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: cash, amount: cents(105_000), by: Default::default() },
            Balance { account: zero_cash, amount: cents(50_000), by: Default::default() },
            Balance { account: card, amount: cents(20_000), by: Default::default() },
            Balance { account: zero_card, amount: cents(10_000), by: Default::default() },
        ],
    );
    // +$500 then -$500 cancels to $0.00 net, NOT explicitly recorded $0.00.
    d.set_paid_in(cash, s1, s2, Some(cents(50_000)), None);
    d.set_paid_in(cash, s2, s3, Some(cents(-50_000)), None);
    d.set_paid_in(card, s1, s2, Some(cents(10_000)), None);
    d.set_paid_in(card, s2, s3, Some(cents(-10_000)), None);
    // Explicitly recorded $0.00 in every interval stays recorded_zero.
    d.set_paid_in(zero_cash, s1, s2, Some(Money::ZERO), None);
    d.set_paid_in(zero_cash, s2, s3, Some(Money::ZERO), None);
    d.set_paid_in(zero_card, s1, s2, Some(Money::ZERO), None);
    d.set_paid_in(zero_card, s2, s3, Some(Money::ZERO), None);

    let b = d.change_breakdown(s1, s3).unwrap_or_else(|| panic!("breakdown"));
    assert_reconciles(&b);
    let dep = b.deposits.as_ref().unwrap_or_else(|| panic!("deposits"));
    let cash_row = dep.items.iter().find(|c| c.account == cash).unwrap_or_else(|| panic!("cash"));
    let zero_cash_row = dep.items.iter().find(|c| c.account == zero_cash).unwrap_or_else(|| panic!("zero_cash"));
    assert_eq!(cash_row.amount, Money::ZERO);
    assert!(!cash_row.recorded_zero, "offsetting asset entries must not read as recorded $0");
    assert!(zero_cash_row.recorded_zero, "explicit $0 in every interval stays recorded_zero");

    let debt = b.debt_payments.as_ref().unwrap_or_else(|| panic!("debt"));
    let card_row = debt.items.iter().find(|c| c.account == card).unwrap_or_else(|| panic!("card"));
    let zero_card_row = debt.items.iter().find(|c| c.account == zero_card).unwrap_or_else(|| panic!("zero_card"));
    assert_eq!(card_row.amount, Money::ZERO);
    assert!(!card_row.recorded_zero, "offsetting debt entries must not read as recorded $0");
    assert!(zero_card_row.recorded_zero, "explicit $0 in every interval stays recorded_zero");
}
