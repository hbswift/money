//! Net worth arithmetic: comparison, per-account change, history, the balances form.

use super::*;
use crate::model::{Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap_or_else(|| panic!("{y}-{m}-{day}"))
}

fn units(n: i64) -> Money {
    Money::from_units(n)
}

fn bal(account: AccountId, n: i64) -> Balance {
    Balance { account, amount: units(n), by: Default::default() }
}

struct Fixture {
    data: Data,
    cash: AccountId,
    brokerage: AccountId,
    card: AccountId,
    mortgage: AccountId,
}

/// Checking, brokerage, a credit card and a mortgage, with two monthly snapshots.
fn fixture() -> Fixture {
    let mut data = Data::new_file();
    let cash = data.add_account("Checking", AccountCategory::Cash);
    let brokerage = data.add_account("Brokerage", AccountCategory::Investment);
    let card = data.add_account("Card", AccountCategory::CreditCard);
    let mortgage = data.add_account("Mortgage", AccountCategory::Mortgage);
    data.upsert_snapshot(d(2026, 1, 1), "Jan", vec![bal(cash, 1_000), bal(brokerage, 10_000), bal(card, 500), bal(mortgage, 200_000)]);
    data.upsert_snapshot(d(2026, 2, 1), "", vec![bal(cash, 1_500), bal(brokerage, 9_000), bal(card, 300), bal(mortgage, 199_000)]);
    Fixture { data, cash, brokerage, card, mortgage }
}

fn ids(data: &Data) -> Vec<SnapshotId> {
    data.snapshots.iter().map(|s| s.id).collect()
}

#[test]
fn totals_since() {
    let a = Totals { assets: units(100), liabilities: units(40), net_worth: units(60) };
    let b = Totals { assets: units(90), liabilities: units(50), net_worth: units(40) };
    assert_eq!(a.since(b), Totals { assets: units(10), liabilities: units(-10), net_worth: units(20) });
    assert_eq!(a.since(a), Totals::default());
}

#[test]
fn compare_two_snapshots() {
    let f = fixture();
    let [jan, feb] = ids(&f.data)[..] else { panic!() };
    let c = f.data.compare(jan, feb).unwrap_or_else(|| panic!("both exist"));
    assert_eq!((c.from_date, c.to_date), (d(2026, 1, 1), d(2026, 2, 1)));
    let names = |rows: &[CompareRow]| rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&c.assets), ["Checking", "Brokerage"]);
    assert_eq!(names(&c.liabilities), ["Card", "Mortgage"]);

    let cash = c.row(f.cash).unwrap_or_else(|| panic!());
    assert_eq!((cash.from, cash.to, cash.change()), (Some(units(1_000)), Some(units(1_500)), units(500)));
    assert_eq!(cash.ratio(), Some(0.5));
    let brokerage = c.row(f.brokerage).unwrap_or_else(|| panic!());
    assert_eq!((brokerage.change(), brokerage.ratio()), (units(-1_000), Some(-0.1)));
    let mortgage = c.row(f.mortgage).unwrap_or_else(|| panic!());
    assert_eq!(mortgage.change(), units(-1_000), "a liability going down is a negative change (good)");
    assert!(mortgage.is_liability());

    // Subtotals match each snapshot's own totals.
    assert_eq!(c.totals_from(), f.data.snapshots[0].totals(&f.data.accounts));
    assert_eq!(c.totals_to(), f.data.snapshots[1].totals(&f.data.accounts));
    assert_eq!(c.totals_to(), Totals { assets: units(10_500), liabilities: units(199_300), net_worth: units(-188_800) });
    assert_eq!(c.change(), Totals { assets: units(-500), liabilities: units(-1_200), net_worth: units(700) });

    // Reversed, every change flips.
    let r = f.data.compare(feb, jan).unwrap_or_else(|| panic!());
    assert_eq!(r.change().net_worth, units(-700));
    // The same snapshot on both sides changes nothing.
    assert_eq!(f.data.compare(feb, feb).map(|c| c.change()), Some(Totals::default()));
    // A missing snapshot gives no comparison.
    assert!(f.data.compare(jan, SnapshotId(9_999)).is_none());
}

#[test]
fn compare_accounts_in_only_one_snapshot() {
    let mut f = fixture();
    let car = f.data.add_account("Car", AccountCategory::Vehicle);
    // March: the card is paid off and closed (absent), a car appears.
    f.data.upsert_snapshot(d(2026, 3, 1), "", vec![bal(f.cash, 2_000), bal(f.brokerage, 9_500), bal(f.mortgage, 198_000), bal(car, 20_000)]);
    let [_, feb, mar] = ids(&f.data)[..] else { panic!() };
    let c = f.data.compare(feb, mar).unwrap_or_else(|| panic!());
    let car_row = c.row(car).unwrap_or_else(|| panic!("a new account is listed"));
    assert_eq!((car_row.from, car_row.to, car_row.change(), car_row.ratio()), (None, Some(units(20_000)), units(20_000), None));
    let card = c.row(f.card).unwrap_or_else(|| panic!("a dropped account is listed"));
    assert_eq!((card.from, card.to, card.change(), card.ratio()), (Some(units(300)), None, units(-300), None));
    // Totals treat the missing side as zero, matching the snapshots' own totals.
    assert_eq!(c.totals_from(), f.data.snapshots[1].totals(&f.data.accounts));
    assert_eq!(c.totals_to(), f.data.snapshots[2].totals(&f.data.accounts));
    assert_eq!(c.change().assets, units(500 + 500 + 20_000));
    assert_eq!(c.change().liabilities, units(-300 - 1_000));

    // An account in neither snapshot isn't listed.
    let unused = f.data.add_account("Unused", AccountCategory::Cash);
    assert!(f.data.compare(feb, mar).is_some_and(|c| c.row(unused).is_none()));
}

#[test]
fn zero_and_negative_balances() {
    let mut data = Data::new_file();
    let cash = data.add_account("Checking", AccountCategory::Cash);
    let card = data.add_account("Card", AccountCategory::CreditCard);
    data.upsert_snapshot(d(2026, 1, 1), "", vec![bal(cash, 0), bal(card, -50)]);
    data.upsert_snapshot(d(2026, 2, 1), "", vec![bal(cash, 400), bal(card, -25)]);
    let c = data.latest_comparison().unwrap_or_else(|| panic!());
    let cash_row = c.row(cash).unwrap_or_else(|| panic!());
    assert_eq!((cash_row.change(), cash_row.ratio()), (units(400), None), "no percent from zero");
    let card_row = c.row(card).unwrap_or_else(|| panic!());
    // A credit balance of $50 shrinking to $25: up $25, half the old magnitude.
    assert_eq!((card_row.change(), card_row.ratio()), (units(25), Some(0.5)));
    assert_eq!(c.totals_from(), Totals { assets: units(0), liabilities: units(-50), net_worth: units(50) });
    assert_eq!(c.totals_to().net_worth, units(425));

    // To zero is −100%.
    data.upsert_snapshot(d(2026, 3, 1), "", vec![bal(cash, 0), bal(card, -25)]);
    let s = data.account_status(cash);
    assert_eq!((s.change, s.ratio), (Some(units(-400)), Some(-1.0)));
}

#[test]
fn latest_comparison_needs_two_snapshots() {
    let mut data = Data::new_file();
    assert!(data.latest_comparison().is_none());
    let cash = data.add_account("Checking", AccountCategory::Cash);
    data.upsert_snapshot(d(2026, 1, 1), "", vec![bal(cash, 100)]);
    assert!(data.latest_comparison().is_none(), "one snapshot: nothing to compare");
    data.upsert_snapshot(d(2026, 2, 1), "", vec![bal(cash, 150)]);
    let c = data.latest_comparison().unwrap_or_else(|| panic!());
    assert_eq!((c.from_date, c.to_date), (d(2026, 1, 1), d(2026, 2, 1)));
}

#[test]
fn account_status_per_account() {
    let mut f = fixture();
    let s = f.data.account_status(f.card);
    assert_eq!((s.balance, s.as_of, s.change, s.ratio, s.is_new), (Some(units(300)), Some(d(2026, 2, 1)), Some(units(-200)), Some(-0.4), false));

    // No balance anywhere yet.
    let savings = f.data.add_account("Savings", AccountCategory::Cash);
    assert_eq!(f.data.account_status(savings), AccountStatus::default());

    // New in the latest snapshot.
    f.data.upsert_snapshot(d(2026, 3, 1), "", vec![bal(f.cash, 1_600), bal(savings, 5_000)]);
    let s = f.data.account_status(savings);
    assert_eq!((s.balance, s.change, s.is_new), (Some(units(5_000)), None, true));

    // Not in the latest snapshot: its last balance, dated, with no change.
    let s = f.data.account_status(f.brokerage);
    assert_eq!((s.balance, s.as_of, s.change, s.is_new), (Some(units(9_000)), Some(d(2026, 2, 1)), None, false));
}

#[test]
fn account_status_with_one_snapshot() {
    let mut data = Data::new_file();
    let cash = data.add_account("Checking", AccountCategory::Cash);
    data.upsert_snapshot(d(2026, 1, 1), "", vec![bal(cash, 100)]);
    let s = data.account_status(cash);
    assert_eq!((s.balance, s.change, s.ratio, s.is_new), (Some(units(100)), None, None, false));
}

#[test]
fn history_entries_and_changes() {
    let mut data = Data::new_file();
    assert!(data.history().is_empty());
    let f = fixture();
    let h = f.data.history();
    assert_eq!(h.len(), 2);
    assert_eq!((h[0].date, h[0].note.as_str(), h[0].change), (d(2026, 1, 1), "Jan", None));
    assert_eq!(h[0].totals.net_worth, units(11_000 - 200_500));
    assert_eq!(h[1].change.map(|c| c.net_worth), Some(units(700)));
    assert_eq!(h[1].change.map(|c| c.liabilities), Some(units(-1_200)));

    let cash = data.add_account("Checking", AccountCategory::Cash);
    data.upsert_snapshot(d(2026, 1, 1), "", vec![bal(cash, 100)]);
    let h = data.history();
    assert_eq!((h.len(), h[0].change), (1, None), "one snapshot: no change");
}

#[test]
fn balance_form_for_a_new_snapshot_lists_active_accounts_assets_first() {
    let mut f = fixture();
    // Added after the last snapshot, a liability: listed after the assets, empty.
    let loan = f.data.add_account("Loan", AccountCategory::Loan);
    let savings = f.data.add_account("Savings", AccountCategory::Cash);
    f.data.set_archived(f.brokerage, true);
    let rows = f.data.balance_form(None);
    assert_eq!(
        rows,
        [
            (f.cash, Some(units(1_500))),
            (savings, None),
            (f.card, Some(units(300))),
            (f.mortgage, Some(units(199_000))),
            (loan, None),
        ]
    );
}

#[test]
fn balance_form_for_an_existing_snapshot() {
    let mut f = fixture();
    let jan = f.data.snapshots[0].id;
    f.data.set_archived(f.brokerage, true);
    let savings = f.data.add_account("Savings", AccountCategory::Cash);
    let rows = f.data.balance_form(Some(jan));
    // The archived brokerage is in January, so it's listed; the new savings is active, so it's
    // listed empty.
    assert_eq!(
        rows,
        [
            (f.cash, Some(units(1_000))),
            (f.brokerage, Some(units(10_000))),
            (savings, None),
            (f.card, Some(units(500))),
            (f.mortgage, Some(units(200_000))),
        ]
    );
}

#[test]
fn saving_on_a_date_with_a_snapshot_replaces_it() {
    let mut f = fixture();
    let feb = f.data.snapshots[1].id;
    assert_eq!(f.data.snapshot_replaced(None, d(2026, 2, 1)).map(|s| s.id), Some(feb));
    assert!(f.data.snapshot_replaced(None, d(2026, 2, 2)).is_none());
    assert!(f.data.snapshot_replaced(Some(feb), d(2026, 2, 1)).is_none(), "editing it doesn't replace another");

    let id = f.data.save_snapshot(None, d(2026, 2, 1), " again ", vec![bal(f.cash, 7)]);
    assert_eq!(id, feb, "same date keeps the id");
    assert_eq!(f.data.snapshots.len(), 2);
    assert_eq!(f.data.snapshots[1].note, "again");
    assert_eq!(f.data.snapshots[1].balances, [bal(f.cash, 7)]);
}

#[test]
fn editing_a_snapshots_date_moves_it() {
    let mut f = fixture();
    let [jan, feb] = ids(&f.data)[..] else { panic!() };
    // Feb 1 → Mar 1: moved, not copied, keeping its id (a free date).
    let id = f.data.save_snapshot(Some(feb), d(2026, 3, 1), "", vec![bal(f.cash, 9)]);
    assert_eq!(f.data.snapshots.iter().map(|s| s.date).collect::<Vec<_>>(), [d(2026, 1, 1), d(2026, 3, 1)]);
    assert_eq!(id, feb);
    assert_eq!(f.data.snapshot(feb).map(|s| s.date), Some(d(2026, 3, 1)));
    // Mar 1 → Jan 1, onto January: January is replaced, one snapshot left.
    assert_eq!(f.data.snapshot_replaced(Some(id), d(2026, 1, 1)).map(|s| s.id), Some(jan));
    f.data.save_snapshot(Some(id), d(2026, 1, 1), "", vec![bal(f.cash, 3)]);
    assert_eq!(f.data.snapshots.len(), 1);
    assert_eq!(f.data.snapshots[0].balances, [bal(f.cash, 3)]);
}

#[test]
fn delete_snapshot_and_neighbours() {
    let mut f = fixture();
    let [jan, feb] = ids(&f.data)[..] else { panic!() };
    assert_eq!(f.data.snapshot_before(feb).map(|s| s.id), Some(jan));
    assert!(f.data.snapshot_before(jan).is_none());
    assert_eq!(f.data.snapshot_on(d(2026, 1, 1)).map(|s| s.id), Some(jan));
    assert!(f.data.delete_snapshot(jan));
    assert!(!f.data.delete_snapshot(jan), "already gone");
    assert_eq!(ids(&f.data), [feb]);
    assert!(f.data.latest_comparison().is_none());
}

#[test]
fn edit_archive_and_names() {
    let mut f = fixture();
    assert!(f.data.name_taken(" checking ", None));
    assert!(!f.data.name_taken("Checking", Some(f.cash)), "its own name is fine");
    assert!(f.data.update_account(f.cash, "  Joint Checking ", AccountCategory::Investment));
    let a = f.data.account(f.cash).cloned().unwrap_or_else(|| panic!());
    assert_eq!((a.name.as_str(), a.category), ("Joint Checking", AccountCategory::Investment));
    assert!(!f.data.update_account(AccountId(9_999), "x", AccountCategory::Cash));

    f.data.set_archived(f.card, true);
    assert!(!f.data.name_taken("Card", None), "archived names can be reused");
    assert_eq!(f.data.active_accounts().count(), 3);
    f.data.set_archived(f.card, false);
    assert_eq!(f.data.active_accounts().count(), 4);
}

#[test]
fn history_at_matches_history() {
    let f = fixture();
    let h = f.data.history();
    assert_eq!(f.data.history_at(1).as_ref(), h.get(1));
    assert_eq!(f.data.history_at(0).as_ref(), h.first());
    assert!(f.data.history_at(2).is_none());
}

/// Astra 9, Gemini 2: archiving a debt pauses its reminders and keeps its bills' links;
/// deleting one with no history unlinks its bills and pauses (and unlinks) its reminders.
#[test]
fn a_debt_archived_or_deleted_takes_its_links_with_it_as_designed() {
    let mut d = crate::model::household::household();
    let mortgage = d.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let linked = d.bills.iter().filter(|b| b.debt == Some(mortgage)).count();
    assert!(linked > 0);
    d.set_archived(mortgage, true);
    assert!(d.reminders.iter().filter(|r| r.debt == Some(mortgage)).all(|r| r.paused));
    assert_eq!(d.bills.iter().filter(|b| b.debt == Some(mortgage)).count(), linked, "history keeps its links");
    // A loan with no balances: delete it.
    let loan = d.add_account("Car loan", AccountCategory::Loan);
    let cat = d.categories[0].id;
    let bill = d.add_bill(crate::model::expenses::BillInput { date: d.snapshots[0].date, category: cat, amount: crate::model::Money::from_cents(100), payee: "Lender".into(), note: String::new(), tags: Vec::new(), debt: Some(loan), splits: Vec::new() });
    let rid = crate::model::ReminderId(d.new_id());
    d.reminders.push(crate::model::reminders::Reminder { id: rid, payee: "Lender".into(), category: cat, debt: Some(loan), seed: None, every: 1, anchor: d.snapshots[0].date, paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() });
    assert!(!d.delete_account(loan), "removed, not archived");
    assert_eq!(d.bill(bill).and_then(|b| b.debt), None);
    assert!(d.reminder(rid).is_some_and(|r| r.paused && r.debt.is_none()));
}

/// Astra round 2, 9: a mortgage made into cash is no longer a debt bills pay: its bills lose
/// the link (keeping their spending), its reminders pause and lose it, its adjustments go;
/// typed amounts stay. A loan made into another kind of debt bills pay keeps everything.
#[test]
fn a_debt_made_into_an_asset_lets_go_of_its_payments() {
    let mut d = crate::model::household::with_paid_in(crate::model::household::household());
    let mortgage = d.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let linked = d.bills.iter().filter(|b| b.debt == Some(mortgage)).count();
    assert!(linked > 0);
    let pair = (d.snapshots[d.snapshots.len() - 3].id, d.snapshots[d.snapshots.len() - 2].id);
    d.set_paid_in(mortgage, pair.0, pair.1, None, Some(Money::from_cents(-10_000)));
    assert_eq!(d.unpayable_links(mortgage, AccountCategory::Loan), None);
    let (bills, reminders, adjustments) = d.unpayable_links(mortgage, AccountCategory::Cash).unwrap_or_else(|| panic!("links"));
    assert_eq!((bills, adjustments), (linked, 1));
    assert!(reminders > 0);
    let spent: Money = d.bills.iter().map(|b| b.amount).sum();
    d.update_account(mortgage, "Mortgage", AccountCategory::Cash);
    assert!(d.bills.iter().all(|b| b.debt != Some(mortgage)));
    assert_eq!(d.bills.iter().map(|b| b.amount).sum::<Money>(), spent, "every bill still counts");
    assert!(d.reminders.iter().filter(|r| r.payee == "Cedar Mortgage").all(|r| r.paused && r.debt.is_none()));
    assert!(d.paid_in.iter().all(|p| p.account != mortgage || p.adjustment.is_none()));
    assert_eq!(d.unpayable_links(mortgage, AccountCategory::Cash), None);
}
