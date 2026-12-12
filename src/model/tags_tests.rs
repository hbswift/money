use super::*;
use crate::model::expenses::{BillInput, Period};
use crate::model::{BillId, Data, Date};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn bill(d: &mut Data, date: Date, cents: i64, tags: &[&str]) -> BillId {
    let category = d.categories.iter().find(|c| c.name == "Transport").map(|c| c.id).unwrap_or_default();
    d.add_bill(BillInput { date, category, amount: Money::from_cents(cents), payee: String::new(), note: String::new(), tags: tags.iter().map(|t| (*t).to_owned()).collect() })
}

fn fixture() -> Data {
    let mut d = Data::new_file();
    bill(&mut d, on(2025, 6, 1), 10_000, &["conference"]);
    bill(&mut d, on(2026, 3, 1), 4_850, &["conference", "reimbursable"]);
    bill(&mut d, on(2026, 3, 2), 20_000, &["Reimbursable"]);
    bill(&mut d, on(2026, 4, 9), 7_500, &["vacation 2027"]);
    bill(&mut d, on(2026, 5, 9), 1_200, &[]);
    d
}

#[test]
fn a_typed_field_becomes_tidy_tags() {
    assert_eq!(parse_tags(" conference,  reimbursable ,,Conference , kitchen   remodel"), Ok(vec!["conference".into(), "reimbursable".into(), "kitchen remodel".into()]));
    assert_eq!(parse_tags(""), Ok(Vec::new()));
    assert!(parse_tags(&"x".repeat(41)).is_err());
    assert_eq!(join_tags(&["a".into(), "b c".into()]), "a, b c");
}

#[test]
fn completing_replaces_only_the_part_being_typed() {
    assert_eq!(typing("conference, re"), "re");
    assert_eq!(typing("re"), "re");
    assert_eq!(typing("conference, "), "");
    assert_eq!(complete("conference, re", "reimbursable"), "conference, reimbursable, ");
    assert_eq!(complete("re", "reimbursable"), "reimbursable, ");
    let d = fixture();
    assert_eq!(d.suggest_tag("re", &[]), Some("reimbursable".into()));
    assert_eq!(d.suggest_tag("RE", &["reimbursable".into()]), None, "not one already on the bill");
    assert_eq!(d.suggest_tag("", &[]), None);
    assert_eq!(d.suggest_tag("conference", &[]), None, "nothing to add once typed in full");
    assert_eq!(d.suggest_tag("v", &[]), Some("vacation 2027".into()));
}

#[test]
fn a_tag_keeps_its_first_spelling_and_is_counted_across_years() {
    let d = fixture();
    assert_eq!(d.bills[2].tags, ["reimbursable"], "saved in the spelling already in use");
    let all = d.tags();
    let rows: Vec<(&str, usize, i64)> = all.iter().map(|t| (t.name.as_str(), t.bills, t.total.cents())).collect();
    assert_eq!(rows, [("conference", 2, 14_850), ("reimbursable", 2, 24_850), ("vacation 2027", 1, 7_500)]);
    let in_2026: Vec<(String, usize)> = d.tags_in(2026, Scope::All).into_iter().map(|t| (t.name, t.bills)).collect();
    assert_eq!(in_2026, [("conference".to_owned(), 1), ("reimbursable".to_owned(), 2), ("vacation 2027".to_owned(), 1)]);
    assert_eq!(d.tag_total("Conference", Scope::All).total.cents(), 14_850);
    assert_eq!(d.tag_total("conference", Scope::Utilities).bills, 0, "the utilities filter applies to it too");
}

#[test]
fn the_filter_is_any_by_default_and_all_on_request() {
    let d = fixture();
    let mut f = TagFilter::default();
    assert!(!f.is_active() && d.bills.iter().all(|b| f.matches(b)));
    f.toggle("conference");
    f.toggle("REIMBURSABLE");
    assert_eq!(d.bills.iter().filter(|b| f.matches(b)).count(), 3, "any");
    assert_eq!(f.words(), "conference or REIMBURSABLE");
    f.all = true;
    assert_eq!(d.bills.iter().filter(|b| f.matches(b)).count(), 1, "all");
    f.toggle("conference");
    assert_eq!(f.single(), Some("REIMBURSABLE"));

    // The filtered document is what every Expenses figure is computed from.
    let shown = d.tagged(&f);
    assert_eq!(shown.bills.len(), 2);
    assert_eq!(shown.total(Period::year(2026), Scope::All).cents(), 24_850);
    assert_eq!(shown.categories, d.categories);
}

#[test]
fn renaming_onto_an_existing_tag_merges_and_deleting_leaves_the_bills() {
    let mut d = fixture();
    assert_eq!(d.rename_tag("conference", "Reimbursable"), 2);
    assert_eq!(d.bills[0].tags, ["reimbursable"], "the tag merged into keeps its spelling");
    assert_eq!(d.bills[1].tags, ["reimbursable"], "a bill that had both keeps one");
    assert_eq!(d.tags().len(), 2);
    // A plain rename, and a change of case only.
    assert_eq!(d.rename_tag("vacation 2027", "Italy 2027"), 1);
    assert_eq!(d.rename_tag("reimbursable", "Reimbursable"), 3);
    assert_eq!(d.tags().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Italy 2027", "Reimbursable"]);
    assert_eq!(d.rename_tag("Reimbursable", "  "), 0, "an empty name changes nothing");
    let bills = d.bills.len();
    assert_eq!(d.delete_tag("italy 2027"), 1);
    assert_eq!(d.bills.len(), bills, "the bills stay");
    assert!(d.bills[3].tags.is_empty());
}

#[test]
fn a_bill_without_tags_is_saved_as_before() {
    let d = fixture();
    let plain = serde_json::to_string(&d.bills[4]).unwrap_or_default();
    assert!(!plain.contains("tags"), "{plain}");
    let back: Bill = serde_json::from_str(&serde_json::to_string(&d.bills[1]).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, d.bills[1]);
    let old: Bill = serde_json::from_str(r#"{"id":3,"date":"2026-01-02","category":4,"amount":500}"#).unwrap_or_else(|e| panic!("{e}"));
    assert!(old.tags.is_empty());
}
