use super::*;
use crate::model::SplitLine;
use crate::model::attachments::tests::example;
use crate::model::expenses::Period;
use crate::model::expenses::Scope;
use crate::model::tags::TagFilter;

fn hsa() -> TagFilter {
    TagFilter { tags: vec!["HSA".into()], all: false }
}

#[test]
fn the_list_has_a_row_for_every_bill_and_says_what_came_of_its_files() {
    let (mut d, ids) = example();
    d.bills.iter_mut().find(|b| b.id == ids[3]).unwrap().payee = "=cmd".into();
    let l = d.receipt_list(Period::year(2026), Scope::All, None, &hsa(), |_| true);
    let rows = rows(&d, &l.all(&d));
    assert_eq!(rows[0].stem, "2026-03-14 Riverside Clinic $216.04");
    assert_eq!(numbered(&rows[0].stem, "pdf", 1), "2026-03-14 Riverside Clinic $216.04.pdf");
    assert_eq!(numbered(&rows[0].stem, "pdf", 2), "2026-03-14 Riverside Clinic $216.04 2.pdf");
    let outcomes = vec![vec![Outcome::Saved("a.pdf".into()), Outcome::Missing], vec![Outcome::Missing], vec![Outcome::Unusable], vec![]];
    assert_eq!(
        list(&rows, &outcomes, "USD"),
        "Date,Payee,Category,Amount (USD),Tags,Receipt,Files\r\n\
         2026-03-14,Riverside Clinic,Health,216.04,HSA,1 of 2 files saved,a.pdf\r\n\
         2026-02-24,Fernwick Pharmacy,Health,112.78,HSA,Missing file,\r\n\
         2026-01-27,Orchard Hill Clinic,Health,171.79,HSA,File can\u{2019}t be read,\r\n\
         2026-01-08,'=cmd,Health,48.50,HSA,No receipt,\r\n"
    );
}

#[test]
fn a_split_bill_counts_its_part_and_says_the_whole() {
    let (mut d, ids) = example();
    let other = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id).unwrap();
    let b = d.bills.iter_mut().find(|b| b.id == ids[0]).unwrap();
    let health = b.category;
    b.splits = vec![SplitLine { category: health, amount: Money::from_cents(20_000) }, SplitLine { category: other, amount: Money::from_cents(1_604) }];
    let l = d.receipt_list(Period::year(2026), Scope::All, Some(health), &hsa(), |_| true);
    assert_eq!(l.with[0].counted.cents(), 20_000);
    let rows = rows(&d, &l.with[..1]);
    assert_eq!(rows[0].stem, "2026-03-14 Riverside Clinic $200.00");
    let text = list(&rows, &[vec![Outcome::Saved("x".into()), Outcome::Saved("y".into())]], "USD");
    assert!(text.contains("Amount (USD),Whole bill (USD),Tags"), "{text}");
    assert!(text.contains("\"Health, Groceries\",200.00,216.04,HSA,Saved,x; y"), "{text}");
}

#[test]
fn a_name_holds_nothing_a_mac_cant_use() {
    let (mut d, ids) = example();
    let b = d.bills.iter_mut().find(|b| b.id == ids[0]).unwrap();
    b.payee = "A/B: \u{7}C\\".into();
    b.amount = Money::from_cents(-123_456);
    let l = d.receipt_list(Period::year(2026), Scope::All, None, &hsa(), |_| true);
    assert_eq!(rows(&d, &l.with)[0].stem, "2026-03-14 A B C -$1,234.56");
    d.bills.iter_mut().for_each(|b| b.payee = "  ".into());
    assert_eq!(rows(&d, &l.with)[1].stem, "2026-02-24 No payee $112.78");
    d.bills.iter_mut().for_each(|b| b.payee = "é".repeat(400));
    assert!(rows(&d, &l.with)[1].stem.len() < 250, "a Mac's names are at most 255 bytes");
}

#[test]
fn a_currency_symbol_with_a_slash_makes_no_folder() {
    let (mut d, _) = super::super::attachments::tests::example();
    d.settings.currency_symbol = "USD/unit".into();
    let list = d.receipt_list(Period::year(2026), Default::default(), None, &Default::default(), |_| true);
    assert!(rows(&d, &list.all(&d)).iter().all(|r| !r.stem.contains(['/', ':'])));
}

#[test]
fn no_payee_makes_a_name_longer_than_a_disk_takes() {
    for payee in ["\u{1f3e5}".repeat(80), "\u{533b}".repeat(80), "a".repeat(200)] {
        let (mut d, _) = example();
        d.bills.iter_mut().for_each(|b| b.payee.clone_from(&payee));
        let list = d.receipt_list(Period::year(2026), Default::default(), None, &Default::default(), |_| true);
        for r in rows(&d, &list.all(&d)) {
            assert!(numbered(&r.stem, "heic", 9_999).len() <= 255 && r.stem.contains('$'), "{}", r.stem);
        }
    }
}
