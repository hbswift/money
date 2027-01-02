//! What is kept of a review through edits, and how it is saved.

use crate::model::expenses::BillInput;
use crate::model::{BillId, Data, Date, Money, payees};

fn input(d: &Data, id: BillId) -> BillInput {
    let b = d.bill(id).unwrap().clone();
    BillInput { date: b.date, category: b.category, amount: b.amount, payee: b.payee, note: b.note, tags: b.tags, debt: b.debt, splits: b.splits }
}

fn change(d: &mut Data, id: BillId, f: impl FnOnce(&mut BillInput)) {
    let mut i = input(d, id);
    f(&mut i);
    assert!(d.update_bill(id, i));
}

fn rename(d: &mut Data, id: BillId, to: &str) {
    change(d, id, |b| b.payee = to.into());
}

/// Bills of each payee, in order.
fn book(payees: &[&str]) -> (Data, Vec<BillId>) {
    let mut d = Data::new_file();
    let category = d.categories[0].id;
    let ids = payees.iter().enumerate().map(|(i, p)| {
        let date = Date::new(2026, 3, 1).unwrap().add_days(i as i64);
        d.add_bill(BillInput { date, category, amount: Money::from_cents(5_000), payee: (*p).into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() })
    }).collect();
    (d, ids)
}

fn hidden(d: &Data) -> Vec<&str> {
    d.unusual.hidden.iter().map(|h| h.payee.as_str()).collect()
}

#[test]
fn nothing_settled_writes_nothing() {
    let (mut d, ids) = book(&["A", "A"]);
    assert!(!serde_json::to_string(&d).unwrap().contains("unusual"));
    d.mark_right(&ids);
    d.mark_right(&ids);
    d.hide_unusual_payee("  Corner   Grocer ");
    d.hide_unusual_payee("corner grocer");
    d.hide_unusual_payee("  ");
    let json = serde_json::to_string(&d).unwrap();
    let back: Data = serde_json::from_str(&json).unwrap();
    assert_eq!(back.unusual, d.unusual);
    assert_eq!((d.unusual.right.len(), hidden(&d)), (1, vec!["Corner Grocer"]));
    assert!(!json.contains("renamed"));
    d.unmark_right(&ids);
    d.show_unusual_payee("CORNER GROCER");
    assert!(d.unusual.is_empty());
}

#[test]
fn looks_right_holds_until_the_amount_or_the_date_changes() {
    let (mut d, ids) = book(&["A", "A"]);
    d.mark_right(&ids);
    let other = d.categories[1].id;
    change(&mut d, ids[0], |b| (b.payee, b.note, b.category) = ("B".into(), "Note".into(), other));
    assert!(d.unusual.looks_right(&ids));
    change(&mut d, ids[0], |b| b.amount = Money::from_cents(5_001));
    assert!(d.unusual.is_empty(), "no longer a pair");
    d.mark_right(&ids[1..]);
    change(&mut d, ids[1], |b| b.date = b.date.add_days(1));
    assert!(d.unusual.is_empty());
}

/// A pair looked right as a pair: nobody looked at the size of either.
#[test]
fn a_settled_pair_settles_neither_for_its_size() {
    let (mut d, ids) = book(&["A", "A", "A"]);
    d.mark_right(&ids);
    assert!(d.unusual.looks_right(&ids[1..]), "two left of three are still settled");
    assert!(!d.unusual.looks_right(&ids[..1]));
    d.mark_right(&ids[..1]);
    assert!(d.unusual.looks_right(&ids[..1]) && !d.unusual.looks_right(&ids[1..2]));
    d.unmark_right(&ids);
    assert!(d.unusual.looks_right(&ids[..1]), "settled on its own, and still is");
    d.unmark_right(&ids[..1]);
    d.mark_right(&ids);
    d.delete_bill(ids[0]);
    assert!(d.unusual.looks_right(&ids[1..]));
    d.delete_bill(ids[1]);
    assert!(d.unusual.is_empty());
}

#[test]
fn a_deleted_bill_is_forgotten() {
    let (mut d, ids) = book(&["A", "A"]);
    d.mark_right(&ids[..1]);
    assert!(d.delete_bill(ids[0]));
    assert!(d.unusual.is_empty());
    assert!(!d.delete_bill(ids[0]));
}

#[test]
fn a_hidden_payee_renamed_bill_by_bill_stays_hidden() {
    let (mut d, ids) = book(&["Amzn", "Amzn", "AMZN", "Other"]);
    d.hide_unusual_payee("Amzn");
    rename(&mut d, ids[0], "Amazon");
    rename(&mut d, ids[2], "amazon");
    assert_eq!(hidden(&d), ["Amzn"], "part way");
    rename(&mut d, ids[1], "Amazon");
    assert_eq!(hidden(&d).len(), 1);
    assert!(d.unusual.hides(&payees::key("Amazon")) && d.unusual.hidden[0].renamed.is_empty());
    // The same when what is left of it is deleted.
    rename(&mut d, ids[0], "Big River");
    rename(&mut d, ids[1], "Big River");
    assert!(d.delete_bill(ids[2]));
    assert_eq!(hidden(&d), ["Big River"]);
}

#[test]
fn one_renamed_bill_and_a_merge_take_no_hiding_along() {
    let (mut d, ids) = book(&["Costco", "Costco", "Fresh Market"]);
    d.hide_unusual_payee("Costco");
    rename(&mut d, ids[0], "New Shop");
    assert_eq!(hidden(&d), ["Costco"]);
    rename(&mut d, ids[0], "Costco");
    assert!(d.unusual.hidden[0].renamed.is_empty(), "back again");
    // Into a payee there already: that one is not hidden behind the person's back.
    rename(&mut d, ids[0], "Fresh Market");
    rename(&mut d, ids[1], "Fresh Market");
    assert_eq!(hidden(&d), ["Costco"]);
    // No payee is no name to hide.
    let (mut d, ids) = book(&["Costco"]);
    d.hide_unusual_payee("Costco");
    rename(&mut d, ids[0], "");
    assert_eq!(hidden(&d), ["Costco"]);
}

#[test]
fn a_hand_edited_file_is_put_right() {
    let (mut d, ids) = book(&["A"]);
    d.unusual = serde_json::from_str(&format!(r#"{{"right":[[999],[{0}],[{0},999],[]],"hidden":[{{"payee":"A"}},{{"payee":" a "}},{{"payee":""}}]}}"#, ids[0])).unwrap();
    d.normalize();
    assert_eq!((d.unusual.right.clone(), hidden(&d)), (vec![vec![ids[0]]], vec!["A"]));
}
