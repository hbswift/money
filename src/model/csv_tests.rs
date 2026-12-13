use super::*;
use crate::model::expenses::{Period, Scope};
use crate::model::household::household;

#[test]
fn cells_are_quoted_and_guarded_as_the_contract_says() {
    assert_eq!(text_cell("Costco"), ("Costco".into(), false));
    assert_eq!(text_cell("a, b"), ("\"a, b\"".into(), false));
    assert_eq!(text_cell("say \"hi\""), ("\"say \"\"hi\"\"\"".into(), false));
    assert_eq!(text_cell("two\nlines"), ("\"two\nlines\"".into(), false));
    assert_eq!(text_cell(" padded"), ("\" padded\"".into(), false));
    assert_eq!(text_cell("=SUM(A1)"), ("'=SUM(A1)".into(), true));
    assert_eq!(text_cell("-5 refund"), ("'-5 refund".into(), true));
    assert_eq!(amount(Money::from_cents(-12_000)), "-120.00");
    assert_eq!(amount(Money::from_cents(299)), "2.99");
    assert_eq!(amount(Money::from_cents(5)), "0.05");
}

#[test]
fn the_households_2026_bills_export_newest_first() {
    let d = household();
    let year = Period { from: crate::model::Date::new(2026, 1, 1).unwrap_or_else(|| panic!("date")), to: crate::model::demo::today() };
    let ids = d.matching_in(year, Scope::All, None, "");
    let csv = bills(&d, &ids, false, false);
    assert_eq!(csv.rows, 232);
    let lines: Vec<&str> = csv.text.split("\r\n").collect();
    assert_eq!(lines[0], "Date,Payee,Category,Amount (USD)");
    assert_eq!(lines[1], "2026-11-19,Cloud Storage,Subscriptions,2.99");
    assert_eq!(lines[2], "2026-11-19,Tunes,Subscriptions,10.99");
    assert_eq!(lines[3], "2026-11-16,Costco,Groceries,141.77");
    assert!(csv.text.ends_with("\r\n") && !csv.text.starts_with('\u{feff}'));
    let all = d.matching_in(Period { from: crate::model::Date::new(1, 1, 1).unwrap_or_else(|| panic!("date")), to: crate::model::Date::new(9999, 12, 31).unwrap_or_else(|| panic!("date")) }, Scope::All, None, "");
    assert_eq!(bills(&d, &all, true, true).rows, 505);
}
