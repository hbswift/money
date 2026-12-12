use super::*;
use crate::model::{AccountCategory as C, Balance, Data, Date, Money, demo};

fn on(m: u32) -> Date {
    Date::new(2026, m, 1).unwrap_or_else(demo::today)
}

fn fixture() -> (Data, [AccountId; 6]) {
    let mut d = Data::new_file();
    let ids = [
        d.add_account("Checking", C::Cash),
        d.add_account("Brokerage", C::Investment),
        d.add_account("House", C::Property),
        d.add_account("Roth", C::Retirement),
        d.add_account("Mortgage", C::Mortgage),
        d.add_account("Card", C::CreditCard),
    ];
    d.set_place(ids[0], "Cascade Bank");
    d.set_place(ids[1], "Fidelity");
    d.set_place(ids[3], " fidelity ");
    d.set_place(ids[4], "Cascade Bank");
    (d, ids)
}

#[test]
fn a_place_is_spelled_as_it_was_first() {
    let (d, ids) = fixture();
    assert_eq!(d.account(ids[3]).and_then(Account::place), Some("Fidelity"), "joins the place already there");
    assert_eq!(d.account(ids[2]).and_then(Account::place), None);
    assert_eq!(d.places(), [("Cascade Bank".to_owned(), 2), ("Fidelity".to_owned(), 2)]);
    assert!(d.uses_places());
    assert!(!Data::new_file().uses_places());
}

#[test]
fn groups_follow_first_appearance_with_no_place_last() {
    let (d, ids) = fixture();
    let assets = group_by_place(d.accounts.iter().filter(|a| !a.is_liability()));
    let names: Vec<(&str, Vec<AccountId>)> = assets.iter().map(|g| (g.title(), g.accounts.iter().map(|a| a.id).collect())).collect();
    assert_eq!(names, [("Cascade Bank", vec![ids[0]]), ("Fidelity", vec![ids[1], ids[3]]), ("No place", vec![ids[2]])]);
    // The same bank shows again under liabilities; the two are never netted.
    let debts = group_by_place(d.accounts.iter().filter(|a| a.is_liability()));
    assert_eq!(debts.iter().map(|g| g.title()).collect::<Vec<_>>(), ["Cascade Bank", "No place"]);
    assert_eq!(debts[0].key(), assets[0].key());
}

#[test]
fn subtotals_and_the_places_that_moved_most() {
    let (mut d, ids) = fixture();
    let bal = |i: usize, units: i64| Balance { account: ids[i], amount: Money::from_cents(units * 100), by: Default::default() };
    d.upsert_snapshot(on(10), "", vec![bal(0, 1_000), bal(1, 5_000), bal(2, 300_000), bal(3, 2_000), bal(4, 200_000), bal(5, 400)]);
    // The card is left blank in the later snapshot: not recorded isn't a fall to zero.
    d.upsert_snapshot(on(11), "", vec![bal(0, 1_500), bal(1, 5_600), bal(2, 300_000), bal(3, 2_100), bal(4, 199_000)]);
    let latest = d.latest_snapshot().cloned().unwrap_or_else(|| panic!("a snapshot"));
    let assets = group_by_place(d.accounts.iter().filter(|a| !a.is_liability()));
    assert_eq!(assets[1].subtotal(&latest), Some(Money::from_cents(770_000)));
    let debts = group_by_place(d.accounts.iter().filter(|a| a.is_liability()));
    assert_eq!(debts[1].subtotal(&latest), None, "nothing recorded for the group");
    // Subtotals add up to the snapshot's totals.
    let sum: Money = assets.iter().filter_map(|g| g.subtotal(&latest)).sum();
    assert_eq!(sum, latest.totals(&d.accounts).assets);

    let moved = d.biggest_place_changes(5);
    let lines: Vec<(Option<&str>, bool, i64)> = moved.iter().map(|c| (c.place.as_deref(), c.liability, c.change().cents())).collect();
    assert_eq!(lines, [(Some("Cascade Bank"), true, -100_000), (Some("Fidelity"), false, 70_000), (Some("Cascade Bank"), false, 50_000)]);
    assert_eq!(d.biggest_place_changes(1).len(), 1);
}

#[test]
fn a_file_without_places_reads_and_writes_as_before() {
    let json = r#"{"id":7,"name":"Checking","category":"cash"}"#;
    let a: Account = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.place(), None);
    assert!(!serde_json::to_string(&a).unwrap_or_default().contains("place"), "nothing new is written for an account without one");
    let placed = Account { place: "Fidelity".into(), ..a };
    let back: Account = serde_json::from_str(&serde_json::to_string(&placed).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, placed);
}
