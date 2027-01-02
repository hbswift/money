//! Recurring charges in the review: told apart from purchases, and compared with their price.

use super::tests::{add, all, book, listed, monthly, on};
use super::*;
use crate::model::subscriptions::Stage;

#[test]
fn a_yearly_fee_beside_a_monthly_plan_is_listed_once() {
    let mut d = book();
    for m in 0..30 {
        add(&mut d, "Subscriptions", "Photo Vault", on(2024, 6, 3).add_months(m), 1_200);
    }
    let fees: Vec<BillId> = [2024, 2025, 2026].map(|y| add(&mut d, "Subscriptions", "Photo Vault", on(y, 11, 20), 14_000)).into();
    assert_eq!(listed(&d), [(vec![fees[0]], Reason::Payee)]);
}

#[test]
fn a_recurring_charge_that_went_up_is_told_apart() {
    let mut d = book();
    let b = monthly(&mut d, "Other", "Storage Unit", &[10_000, 10_000, 10_000, 10_000, 10_000, 10_000, 18_000, 18_000]);
    let r = all(&d);
    let [f] = r.to_review.as_slice() else { panic!("{:?}", r.to_review) };
    assert_eq!((f.bill(), f.reason, f.usual, f.past.len()), (b[6], Reason::Recurring { every: 1 }, Money::from_cents(10_000), 6));
    // The same when it is a saved subscription, and when it pays something else there too.
    d.add_subscription("Storage Unit", 1, b[..3].to_vec(), Stage::Active);
    assert_eq!(listed(&d), [(vec![b[6]], Reason::Recurring { every: 1 })]);
    // Too far from the price to be one: a purchase.
    d.bills.iter_mut().filter(|x| b[6..].contains(&x.id)).for_each(|x| x.amount = Money::from_cents(39_000));
    assert_eq!(listed(&d), [(vec![b[7]], Reason::Payee), (vec![b[6]], Reason::Payee)]);
}

/// The plan's own charge came that day too, entered before the purchase or after it.
#[test]
fn a_purchase_on_a_charges_day_is_no_rise() {
    for day in [[18_000, 10_000], [10_000, 18_000]] {
        let mut d = book();
        let b = monthly(&mut d, "Other", "Storage Unit", &[10_000; 6]);
        let ids = day.map(|cents| add(&mut d, "Other", "Storage Unit", on(2026, 12, 12), cents));
        let bought = ids[usize::from(day[0] == 10_000)];
        assert_eq!(listed(&d), [(vec![bought], Reason::Payee)], "{day:?}");
        d.add_subscription("Storage Unit", 1, b, Stage::Active);
        assert_eq!(listed(&d), [(vec![bought], Reason::Payee)], "{day:?}");
    }
}

#[test]
fn a_rise_too_small_to_list_is_left_to_subscriptions() {
    let mut d = book();
    monthly(&mut d, "Subscriptions", "StreamFlix", &[999, 999, 999, 999, 999, 1_549, 1_549]);
    monthly(&mut d, "Housing", "Maple Court", &[150_000, 150_000, 150_000, 150_000, 150_000, 172_000]);
    assert_eq!(listed(&d), []);
}

/// A rise given back is no price before: the next charge at it is the first to look at. Small
/// refunds and a debt's payment at the payee change nothing of what is a charge.
#[test]
fn a_plans_price_is_from_what_was_paid_for_it() {
    for saved in [true, false] {
        let mut d = book();
        let b = monthly(&mut d, "Other", "Storage Unit", &[10_000, 10_000, 10_000, 10_000, 18_000, 18_000]);
        add(&mut d, "Other", "Storage Unit", on(2026, 10, 13), -18_000);
        if saved {
            d.add_subscription("Storage Unit", 1, b[..4].to_vec(), Stage::Active);
        }
        assert_eq!(listed(&d), [(vec![b[5]], Reason::Recurring { every: 1 })], "{saved}");

        let mut d = book();
        let b = monthly(&mut d, "Other", "Storage Unit", &[10_000, 10_000, 10_000, 10_000, 18_000]);
        for m in 0..3 {
            add(&mut d, "Other", "Storage Unit", on(2026, 7, 16).add_months(m), -3_000);
        }
        if saved {
            d.add_subscription("Storage Unit", 1, b[..4].to_vec(), Stage::Active);
        }
        assert_eq!(listed(&d), [(vec![b[4]], Reason::Recurring { every: 1 })], "{saved}");
    }
}

/// Two visits a month apart are no plan yet.
#[test]
fn a_monthly_payee_needs_as_many_as_any() {
    let mut d = book();
    monthly(&mut d, "Other", "Corner Barber", &[5_000, 5_000, 12_000]);
    assert_eq!(listed(&d), []);
}

/// A yearly plan has too few charges for its payee's own median, and Subscriptions knows it.
#[test]
fn a_yearly_plan_that_doubled_is_a_recurring_charge() {
    for saved in [true, false] {
        for others in [0, 10] {
            let mut d = book();
            for i in 0..others {
                add(&mut d, "Insurance", &format!("Insurer {i}"), on(2026, 1, 5).add_days(i * 9), 12_000 + i * 100);
            }
            let b: Vec<BillId> = [(2024, 60_000), (2025, 60_000), (2026, 120_000)].map(|(y, cents)| add(&mut d, "Insurance", "Roadway Annual", on(y, 6, 8), cents)).into();
            if saved {
                d.add_subscription("Roadway Annual", 12, b[..2].to_vec(), Stage::Active);
            }
            let r = all(&d);
            let [f] = r.to_review.as_slice() else { panic!("{saved} {others}: {:?}", r.to_review) };
            assert_eq!((f.bill(), f.reason, f.usual), (b[2], Reason::Recurring { every: 12 }, Money::from_cents(60_000)), "{saved} {others}");
        }
    }
}
