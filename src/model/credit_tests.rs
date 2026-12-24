use super::*;
use crate::books::folder::parse;
use crate::model::{Balance, Date, demo};

/// Three cards on Nov 1, 2026: $2,400 of $6,000, $1,200 of $10,000 and $1,000 of $4,000.
fn three_cards() -> (Data, [AccountId; 3]) {
    let mut d = Data::new_file();
    let ids = [("Everyday Visa", 2_400, 6_000), ("Travel Plus", 1_200, 10_000), ("Store card", 1_000, 4_000)].map(|(name, owed, limit)| {
        let id = d.add_account(name, AccountCategory::CreditCard);
        d.set_credit_limit(id, Some(Money::from_units(limit)));
        d.record_balance(on(11, 1), id, Money::from_units(owed));
        id
    });
    (d, ids)
}

fn on(m: u32, day: u32) -> Date {
    Date::new(2026, m, day).unwrap_or_else(demo::today)
}

fn units(used: i64, limit: i64) -> Option<Utilization> {
    Some(Utilization { used: Money::from_units(used), limit: Money::from_units(limit) })
}

fn total(d: &Data) -> (Money, Option<Utilization>) {
    let s = d.credit_summary().expect("a card has a limit");
    (s.total_limit, s.utilization)
}

fn of(d: &Data, id: AccountId) -> Option<Utilization> {
    d.utilization(d.account(id).expect("the card"))
}

#[test]
fn each_card_and_all_of_them_together() {
    let (d, [visa, ..]) = three_cards();
    assert_eq!(of(&d, visa), units(2_400, 6_000));
    assert_eq!(total(&d), (Money::from_units(20_000), units(4_600, 20_000)));
    assert_eq!(total(&d).1.map(Utilization::ratio), Some(0.23));
}

/// Each is exactly 23.35%, so cards of one percentage never show another together.
#[test]
fn equal_shares_have_equal_ratios() {
    let ratio = |used, limit| Utilization { used: Money::from_cents(used), limit: Money::from_cents(limit) }.ratio();
    let together = ratio(23_350, 100_000);
    assert_eq!([ratio(7_005, 30_000), ratio(16_345, 70_000)], [together; 2]);
}

#[test]
fn a_card_without_a_limit_is_left_out() {
    let (mut d, [.., store]) = three_cards();
    d.set_credit_limit(store, None);
    assert_eq!(of(&d, store), None);
    assert_eq!(total(&d), (Money::from_units(16_000), units(3_600, 16_000)));
}

#[test]
fn a_card_missing_from_the_latest_snapshot_counts_in_the_total_limit_only() {
    let (mut d, [visa, travel, store]) = three_cards();
    let owed = |account, units| Balance { account, amount: Money::from_units(units), by: Default::default() };
    // Its Nov 1 balance is older than the latest snapshot, and isn't carried forward.
    d.upsert_snapshot(on(11, 20), "", vec![owed(visa, 2_400), owed(travel, 1_200)]);
    assert!(d.latest_balance(store).is_some());
    assert_eq!(of(&d, store), None);
    assert_eq!(total(&d), (Money::from_units(20_000), units(3_600, 16_000)));
    // None of the cards in it: the total limit stands alone.
    let cash = d.add_account("Checking", AccountCategory::Cash);
    d.upsert_snapshot(on(11, 21), "", vec![owed(cash, 50)]);
    assert_eq!(total(&d), (Money::from_units(20_000), None));
    d.snapshots.clear();
    assert_eq!(total(&d), (Money::from_units(20_000), None));
}

#[test]
fn zero_is_a_balance_and_a_credit_has_used_nothing() {
    let (mut d, [.., store]) = three_cards();
    for cents in [0, -12_000] {
        d.record_balance(on(11, 1), store, Money::from_cents(cents));
        assert_eq!(of(&d, store), units(0, 4_000));
        assert_eq!(total(&d), (Money::from_units(20_000), units(3_600, 20_000)));
    }
}

#[test]
fn over_the_limit_starts_a_cent_past_it() {
    let (mut d, [.., store]) = three_cards();
    let mut owe = |cents| {
        d.record_balance(on(11, 1), store, Money::from_cents(cents));
        (of(&d, store).expect("both figures"), total(&d).1.expect("both figures"))
    };
    let (at, _) = owe(400_000);
    assert!(!at.is_over() && at.ratio() == 1.0);
    let (past, all) = owe(400_001);
    assert!(past.is_over() && !all.is_over());
    let (far, all) = owe(432_000);
    assert_eq!(far.ratio(), 1.08);
    assert_eq!(Some(all), units(7_920, 20_000));
    // The total has the same boundary: $20,000 less the other cards' $3,600.
    assert!(!owe(1_640_000).1.is_over());
    assert!(owe(1_640_001).1.is_over());
}

#[test]
fn archived_cards_are_left_out() {
    let (mut d, [visa, travel, store]) = three_cards();
    d.set_archived(store, true);
    assert_eq!(of(&d, store), None);
    assert_eq!(total(&d), (Money::from_units(16_000), units(3_600, 16_000)));
    d.set_archived(visa, true);
    d.set_archived(travel, true);
    assert_eq!(d.credit_summary(), None);
    assert!(d.accounts.iter().all(|a| a.credit_limit.is_some()), "kept for when it is restored");
}

#[test]
fn no_limits_no_summary() {
    assert_eq!(demo::data().credit_summary(), None);
}

#[test]
fn only_a_credit_card_keeps_a_limit() {
    let (mut d, [visa, travel, store]) = three_cards();
    d.update_account(visa, "Visa", AccountCategory::CreditCard);
    assert_eq!(d.account(visa).and_then(|a| a.credit_limit), Some(Money::from_units(6_000)), "a rename keeps it");
    d.update_account(visa, "Visa", AccountCategory::Loan);
    assert_eq!(d.account(visa).and_then(|a| a.credit_limit), None);
    d.set_credit_limit(visa, Some(Money::from_units(1)));
    assert_eq!(d.account(visa).and_then(|a| a.credit_limit), None);

    // A hand-edited file: a limit on a loan, a zero and a negative one.
    for (id, cents) in [(visa, 100), (travel, 0), (store, -100)] {
        d.accounts.iter_mut().filter(|a| a.id == id).for_each(|a| a.credit_limit = Some(Money::from_cents(cents)));
    }
    d.normalize();
    assert!(d.accounts.iter().all(|a| a.credit_limit.is_none()));
}

#[test]
fn the_limit_is_saved_in_cents_and_left_out_when_there_is_none() {
    let (mut d, [visa, ..]) = three_cards();
    d.set_credit_limit(visa, None);
    let json = serde_json::to_value(&d).unwrap();
    assert!(json["accounts"][0].get("credit_limit").is_none());
    assert_eq!(json["accounts"][1]["credit_limit"], 1_000_000);
    assert_eq!(parse(json.to_string().as_bytes()).unwrap(), d);
}
