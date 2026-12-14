use super::*;
use crate::model::household::household;

fn acct(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no {name}"))
}

fn snap(d: &Data, m: u32) -> SnapshotId {
    let date = Date::new(2026, m, 1).unwrap_or_else(|| panic!("date"));
    d.snapshot_on(date).map(|s| s.id).unwrap_or_else(|| panic!("no snapshot"))
}

/// The household with the Oct 5 mortgage bill unlinked and $2,640 typed for October instead.
fn typed_mortgage() -> (Data, crate::model::BillId) {
    let mut d = household();
    let bill = d.bills.iter().find(|b| b.payee == "Cedar Mortgage" && b.date == Date::new(2026, 10, 5).unwrap_or(b.date)).map(|b| b.id).unwrap_or_else(|| panic!("bill"));
    if let Some(b) = d.bills.iter_mut().find(|b| b.id == bill) { b.debt = None; }
    let (m, oct, nov) = (acct(&d, "Mortgage"), snap(&d, 10), snap(&d, 11));
    d.set_paid_in(m, oct, nov, Some(Money::from_cents(264_000)), None);
    (d, bill)
}

#[test]
fn linking_a_bill_over_a_typed_amount_is_a_replacement_and_use_bills_keeps_the_figure() {
    let (before, bill) = typed_mortgage();
    let m = acct(&before, "Mortgage");
    let mut after = before.clone();
    if let Some(b) = after.bills.iter_mut().find(|b| b.id == bill) { b.debt = Some(m); }
    let c = link_changes(&before, &after);
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].kind, c[0].amount, c[0].through), (LinkKind::Replaced, Money::from_cents(264_000), Date::new(2026, 10, 31).unwrap_or_else(|| panic!())));
    // Without resolving, the typed amount would be kept but ignored; resolved, it goes and the
    // pair's figure is the bill's, exactly $2,640.
    after.resolve_link_changes(&c);
    assert!(after.paid_in.iter().all(|p| p.account != m));
    let (oct, nov) = (snap(&after, 10), snap(&after, 11));
    assert_eq!(after.paid_pair(m, oct, nov).amount, Some(Money::from_cents(264_000)));
}

#[test]
fn deleting_the_last_linked_bill_orphans_its_adjustment() {
    let mut before = household();
    let (m, oct, nov) = (acct(&before, "Mortgage"), snap(&before, 10), snap(&before, 11));
    before.set_paid_in(m, oct, nov, None, Some(Money::from_cents(-10_000)));
    let bill = before.linked_between(m, Date::new(2026, 10, 1).unwrap_or_else(|| panic!()), Date::new(2026, 11, 1).unwrap_or_else(|| panic!()))[0].id;
    let mut after = before.clone();
    after.delete_bill(bill);
    let c = link_changes(&before, &after);
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].kind, c[0].amount), (LinkKind::Orphaned, Money::from_cents(-10_000)));
    after.resolve_link_changes(&c);
    assert_eq!(after.paid_pair(m, oct, nov).amount, None, "unknown, never a phantom payment");
    // A change that keeps a bill in the pair touches nothing.
    let mut edited = before.clone();
    if let Some(b) = edited.bills.iter_mut().find(|b| b.id == bill) { b.amount = Money::from_cents(250_000); }
    assert!(link_changes(&before, &edited).is_empty());
}
