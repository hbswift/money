use super::*;
use crate::model::household::{household, with_paid_in};

fn acct(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no {name}"))
}

fn snap(d: &Data, y: i32, m: u32) -> SnapshotId {
    let date = Date::new(y, m, 1).unwrap_or_else(|| panic!("date"));
    d.snapshot_on(date).map(|s| s.id).unwrap_or_else(|| panic!("no snapshot"))
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

#[test]
fn october_splits_into_paid_in_and_growth_to_the_cent() {
    let d = with_paid_in(household());
    let s = d.split(snap(&d, 2026, 10), snap(&d, 2026, 11)).unwrap_or_else(|| panic!("split"));
    let row = |name: &str| *s.rows.iter().find(|r| r.account == acct(&d, name)).unwrap_or_else(|| panic!("{name}"));
    let m = row("Mortgage");
    assert_eq!((m.change, m.paid, m.growth, m.bills), (Some(cents(58_057)), Some(cents(264_000)), Some(cents(-205_943)), 1));
    let b = row("Brokerage");
    assert_eq!((b.change, b.paid, b.growth), (Some(cents(-129_429)), Some(cents(50_000)), Some(cents(-179_429))));
    assert_eq!(row("Visa Signature").growth, Some(Money::ZERO));
    assert_eq!((s.paid, s.growth, s.change), (cents(428_313), cents(-780_044), cents(-351_731)));
    assert_eq!((s.known, s.unknown), (11, 0));
}

#[test]
fn linked_bills_count_without_any_entry_and_an_adjustment_is_a_delta() {
    let mut d = household();
    let (e, l, mortgage) = (snap(&d, 2026, 10), snap(&d, 2026, 11), acct(&d, "Mortgage"));
    let s = d.split(e, l).unwrap_or_else(|| panic!("split"));
    // Nothing entered: the three loans come from their bills, the rest is unknown.
    assert_eq!((s.known, s.unknown), (3, 8));
    assert_eq!((s.paid, s.growth, s.change), (cents(347_000), cents(-217_483), cents(129_517)));
    d.set_paid_in(mortgage, e, l, None, Some(cents(-10_000)));
    let r = d.paid_pair(mortgage, e, l);
    assert_eq!((r.amount, r.bills), (Some(cents(254_000)), 1));
    let row = d.split(e, l).and_then(|s| s.rows.into_iter().find(|r| r.account == mortgage)).unwrap_or_else(|| panic!("row"));
    assert_eq!(row.growth, Some(cents(-195_943)));
}

#[test]
fn a_bill_on_the_later_snapshots_date_belongs_to_the_next_pair() {
    let mut d = household();
    let (e, l, mortgage) = (snap(&d, 2026, 10), snap(&d, 2026, 11), acct(&d, "Mortgage"));
    let housing = d.categories.iter().find(|c| c.name == "Housing").map(|c| c.id).unwrap_or_default();
    for (day, c) in [((2026, 10, 1), 2_500), ((2026, 11, 1), 1_000)] {
        let date = Date::new(day.0, day.1, day.2).unwrap_or_else(|| panic!("date"));
        d.add_bill(crate::model::expenses::BillInput { date, category: housing, amount: cents(c), payee: "Cedar Mortgage".into(), note: String::new(), tags: Vec::new(), debt: Some(mortgage), splits: Vec::new() });
    }
    assert_eq!(d.paid_pair(mortgage, e, l).amount, Some(cents(266_500)));
}

#[test]
fn a_snapshot_between_a_pair_breaks_its_entries() {
    let mut d = with_paid_in(household());
    assert_eq!(d.broken_paid_in(), 0);
    let mid = Date::new(2026, 10, 15).unwrap_or_else(|| panic!("date"));
    assert_eq!(d.paid_in_broken_by(mid, None, &[]), 8);
    let n = d.paid_in.len();
    d.snapshots.push(crate::model::Snapshot { id: SnapshotId(9_999_999), date: mid, note: String::new(), balances: Vec::new() });
    d.snapshots.sort_by_key(|s| s.date);
    d.prune_paid_in();
    assert_eq!(d.paid_in.len(), n - 8);
}

/// Astra 2: a snapshot moved to a free date between the same neighbours keeps its id, so its
/// pairs' entries stay; the count asked about first is the save's own.
#[test]
fn moving_a_snapshot_between_the_same_neighbours_keeps_what_was_entered() {
    let mut d = crate::model::household::with_paid_in(crate::model::household::household());
    let oct = d.snapshot_on(Date::new(2026, 10, 1).unwrap_or_else(|| panic!("date"))).map(|s| s.id).unwrap_or_else(|| panic!("Oct 1"));
    let before = d.paid_in.clone();
    assert!(before.iter().any(|p| p.from == oct || p.to == oct), "entries on Oct 1's pairs");
    let to = Date::new(2026, 10, 2).unwrap_or_else(|| panic!("date"));
    let balances = d.snapshot(oct).map(|s| s.balances.clone()).unwrap_or_default();
    assert_eq!(d.paid_in_broken_by(to, Some(oct), &balances), 0);
    let id = d.save_snapshot(Some(oct), to, "", balances);
    d.prune_paid_in();
    assert_eq!(id, oct, "the same snapshot, on its new date");
    assert_eq!(d.paid_in, before, "nothing entered for its pairs went");
    // Moved across a neighbour, its pairs break, and the count said so beforehand.
    let far = Date::new(2026, 11, 10).unwrap_or_else(|| panic!("date"));
    let balances = d.snapshot(oct).map(|s| s.balances.clone()).unwrap_or_default();
    let said = d.paid_in_broken_by(far, Some(oct), &balances);
    assert!(said > 0);
    d.save_snapshot(Some(oct), far, "", balances);
    let broken = d.broken_paid_in();
    assert_eq!(broken, said);
}

/// Astra round 2, 8: clearing one account's balance from a snapshot breaks that account's
/// entries on the snapshot's pairs (asked about first, then removed), and only those.
#[test]
fn clearing_a_balance_breaks_that_accounts_entries_only() {
    let mut d = with_paid_in(household());
    let nov = d.snapshot_on(Date::new(2026, 11, 1).unwrap_or_else(|| panic!("date"))).map(|s| s.id).unwrap_or_else(|| panic!("Nov 1"));
    let hys = d.accounts.iter().find(|a| a.name == "High-Yield Savings").map(|a| a.id).unwrap_or_else(|| panic!("hys"));
    let on_nov = |d: &Data, a: AccountId| d.paid_in.iter().filter(|p| p.account == a && (p.from == nov || p.to == nov)).count();
    let hys_entries = on_nov(&d, hys);
    assert!(hys_entries > 0, "the fixture enters High-Yield Savings around Nov 1");
    let date = d.snapshot(nov).map(|s| s.date).unwrap_or_else(|| panic!());
    let cleared: Vec<crate::model::Balance> = d.snapshot(nov).map(|s| s.balances.iter().filter(|b| b.account != hys).copied().collect()).unwrap_or_default();
    assert_eq!(d.paid_in_broken_by(date, Some(nov), &cleared), hys_entries);
    let n = d.paid_in.len();
    d.save_snapshot(Some(nov), date, "", cleared);
    d.prune_paid_in();
    assert_eq!(d.paid_in.len(), n - hys_entries);
    assert_eq!(on_nov(&d, hys), 0, "nothing left to come back when the balance is recorded again");
}
