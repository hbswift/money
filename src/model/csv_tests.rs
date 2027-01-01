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
    // The first character that isn't whitespace, whatever whitespace comes first (Astra 21,
    // Gemini 11): spaces and a tab, a no-break space.
    assert_eq!(text_cell(" \t=1+1"), ("' \t=1+1".into(), true));
    assert_eq!(text_cell("\u{a0}@SUM(A1)"), ("'\u{a0}@SUM(A1)".into(), true));
    assert_eq!(text_cell("  +44 20"), ("'  +44 20".into(), true));
    assert_eq!(text_cell("\tTabbed"), ("'\tTabbed".into(), true));
    assert_eq!(amount(Money::from_cents(-12_000)), "-120.00");
    assert_eq!(amount(Money::from_cents(299)), "2.99");
    assert_eq!(amount(Money::from_cents(5)), "0.05");
}

#[test]
fn the_households_2026_bills_export_newest_first() {
    let d = household();
    let year = Period { from: crate::model::Date::new(2026, 1, 1).unwrap_or_else(|| panic!("date")), to: crate::model::demo::today() };
    let selected = d.matching_bill_rows(year, Scope::All, None, "", |_| true);
    let csv = bills(&d, &selected, Scope::All, None, false, false);
    assert_eq!(csv.rows, 232);
    let lines: Vec<&str> = csv.text.split("\r\n").collect();
    assert_eq!(lines[0], "Date,Payee,Category,Amount (USD)");
    assert_eq!(lines[1], "2026-11-19,Cloud Storage,Subscriptions,2.99");
    assert_eq!(lines[2], "2026-11-19,Tunes,Subscriptions,10.99");
    assert_eq!(lines[3], "2026-11-16,Costco,Groceries,141.77");
    assert!(csv.text.ends_with("\r\n") && !csv.text.starts_with('\u{feff}'));
    let all = d.matching_bill_rows(Period { from: crate::model::Date::new(1, 1, 1).unwrap_or_else(|| panic!("date")), to: crate::model::Date::new(9999, 12, 31).unwrap_or_else(|| panic!("date")) }, Scope::All, None, "", |_| true);
    assert_eq!(bills(&d, &all, Scope::All, None, true, true).rows, 505);
}

#[test]
fn the_households_snapshots_export_every_balance() {
    let d = household();
    let all = Period { from: crate::model::Date::new(1, 1, 1).unwrap_or_else(|| panic!("date")), to: crate::model::Date::new(9999, 12, 31).unwrap_or_else(|| panic!("date")) };
    let rows = balance_rows(&d, all);
    assert_eq!(rows.len(), 204);
    assert_eq!(snapshot_count(&rows), 18);
    let sample: Vec<String> = balance_sample(&rows).into_iter().map(|i| format!("{} {} {} {}", rows[i].date.iso(), rows[i].account, rows[i].kind(), amount(rows[i].amount))).collect();
    assert_eq!(sample, ["2026-11-01 Everyday Checking Asset 3278.07", "2026-11-01 High-Yield Savings Asset 35053.49", "2026-11-01 Mortgage Debt 394828.92"]);
    let csv = balances(&d, &rows, true);
    assert_eq!(csv.rows, 204);
    let lines: Vec<&str> = csv.text.split("\r\n").collect();
    assert_eq!(lines[0], "Date,Account,Kind,Balance (USD),Snapshot note");
    assert_eq!(lines[1], "2026-11-01,Everyday Checking,Asset,3278.07,");
    for note in ["Started tracking", "Closed the credit union account", "Annual home appraisal"] {
        assert!(csv.text.contains(note), "{note}");
    }
    assert!(lines.iter().any(|l| l.starts_with("2025-06-01,") && l.ends_with(",Started tracking")));
}

#[test]
fn a_debt_in_credit_exports_negative() {
    let d = crate::model::demo_more::overpaid();
    let all = Period { from: crate::model::Date::new(1, 1, 1).unwrap_or_else(|| panic!("date")), to: crate::model::Date::new(9999, 12, 31).unwrap_or_else(|| panic!("date")) };
    let rows = balance_rows(&d, all);
    assert!(rows.iter().any(|r| r.debt && r.amount == Money::from_cents(-12_000)));
    assert!(balances(&d, &rows, false).text.contains(",Debt,-120.00\r\n"));
}
