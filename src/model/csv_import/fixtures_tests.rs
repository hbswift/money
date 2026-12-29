//! Full row-by-row verification of the three fictional bank fixtures.

use super::{
    BuiltinLayout, DetectedLayout, ParsedRow, StatementKind, detect_layout, parse_builtin, read_csv,
};
use crate::model::Date;
use crate::model::Money;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn assert_row(
    actual: &ParsedRow,
    line: usize,
    date: Date,
    payee: &str,
    amount_cents: i64,
    category: Option<&str>,
    kind: StatementKind,
) {
    assert_eq!(actual.line, line, "line mismatch for {payee}");
    assert_eq!(actual.date, date, "date mismatch on line {line}");
    assert_eq!(actual.payee, payee, "payee mismatch on line {line}");
    assert_eq!(actual.amount, cents(amount_cents), "amount mismatch on line {line}");
    assert_eq!(actual.bank_category.as_deref(), category, "category mismatch on line {line}");
    assert_eq!(actual.statement_kind, kind, "kind mismatch on line {line}");
}

#[test]
fn parses_every_row_of_chase_credit_fixture() {
    let raw = include_str!("fixtures/chase_credit.csv");
    let table = read_csv(raw.as_bytes()).unwrap();
    assert_eq!(detect_layout(&table.headers), DetectedLayout::Builtin(BuiltinLayout::ChaseCredit));

    let res = parse_builtin("Chase4821_Activity20261031.CSV", &table, BuiltinLayout::ChaseCredit, "$", d(2026, 12, 29));
    assert!(res.errors.is_empty(), "unexpected errors: {:?}", res.errors);
    assert_eq!(res.error_rows, 0);
    assert_eq!(res.total_rows, 6);
    assert_eq!(res.rows.len(), 6);

    assert_row(&res.rows[0], 2, d(2026, 10, 28), "Payment Thank You-Mobile", -375, None, StatementKind::CardPayment);
    assert_row(&res.rows[1], 3, d(2026, 10, 26), "Elm St Parking", 375, Some("Travel"), StatementKind::Purchase);
    assert_row(&res.rows[2], 4, d(2026, 10, 20), "Elm St Parking", 375, Some("Travel"), StatementKind::Purchase);
    assert_row(&res.rows[3], 5, d(2026, 10, 17), "Payment Thank You-Mobile", -8614, None, StatementKind::CardPayment);
    assert_row(&res.rows[4], 6, d(2026, 10, 14), "Jade Lantern Restaurant", 8614, Some("Food & Drink"), StatementKind::Purchase);
    assert_row(&res.rows[5], 7, d(2026, 10, 3), "East Pier Pharm", 1680, Some("Health & Wellness"), StatementKind::Purchase);

    // Original description is always preserved verbatim even after store number trimming.
    assert_eq!(res.rows[5].original_description, "EAST PIER PHARM #014");
    // Transaction Date is used rather than Post Date (row 5: 10/14 vs Post Date 10/16).
    assert_eq!(res.rows[4].date, d(2026, 10, 14));
}

#[test]
fn parses_every_row_of_chase_checking_fixture_with_trailing_comma_and_identical_rows() {
    let raw = include_str!("fixtures/chase_checking.csv");
    let table = read_csv(raw.as_bytes()).unwrap();
    assert_eq!(detect_layout(&table.headers), DetectedLayout::Builtin(BuiltinLayout::ChaseChecking));
    // Every data row has 8 fields under 7 headings (empty trailing field from extra comma).
    assert_eq!(table.headers.len(), 7);
    assert!(table.rows.iter().all(|r| r.fields.len() == 8 && r.fields[7].is_empty()));

    let res = parse_builtin("Chase9012_Activity20261031.CSV", &table, BuiltinLayout::ChaseChecking, "$", d(2026, 12, 29));
    assert!(res.errors.is_empty(), "unexpected errors: {:?}", res.errors);
    assert_eq!(res.error_rows, 0);
    assert_eq!(res.total_rows, 15);
    assert_eq!(res.rows.len(), 15);

    assert_row(&res.rows[0], 2, d(2026, 10, 30), "Paypal", 6530, None, StatementKind::Unknown);
    assert_row(&res.rows[1], 3, d(2026, 10, 28), "Payment to Chase card ending in 4821", 375, None, StatementKind::CardPayment);
    assert_row(&res.rows[2], 4, d(2026, 10, 26), "American Express", 31865, None, StatementKind::CardPayment);
    assert_row(&res.rows[3], 5, d(2026, 10, 26), "American Express", 7219, None, StatementKind::CardPayment);
    assert_row(&res.rows[4], 6, d(2026, 10, 23), "Northstar Studio", -284281, None, StatementKind::Deposit);
    assert_row(&res.rows[5], 7, d(2026, 10, 19), "Payment to Chase card ending in 4821", 8614, None, StatementKind::CardPayment);
    assert_row(&res.rows[6], 8, d(2026, 10, 16), "Check 207", 14250, None, StatementKind::Check);
    assert_row(&res.rows[7], 9, d(2026, 10, 13), "Remote Online Deposit # 1", -4390, None, StatementKind::Deposit);
    assert_row(&res.rows[8], 10, d(2026, 10, 8), "American Express", 15792, None, StatementKind::CardPayment);
    assert_row(&res.rows[9], 11, d(2026, 10, 7), "Hilltop Broker", -37500, None, StatementKind::Deposit);
    // Three identical rows on lines 12, 13, 14 are all kept.
    assert_row(&res.rows[10], 12, d(2026, 10, 6), "Hilltop Funds", 6100, None, StatementKind::Unknown);
    assert_row(&res.rows[11], 13, d(2026, 10, 6), "Hilltop Funds", 6100, None, StatementKind::Unknown);
    assert_row(&res.rows[12], 14, d(2026, 10, 6), "Hilltop Funds", 6100, None, StatementKind::Unknown);
    assert_eq!(res.rows[10].original_description, res.rows[11].original_description);
    assert_eq!(res.rows[11].original_description, res.rows[12].original_description);
    assert_row(&res.rows[13], 15, d(2026, 10, 5), "Cedar Mortgage", 264000, None, StatementKind::Unknown);
    assert_row(&res.rows[14], 16, d(2026, 10, 2), "Glasswater Util", 4108, None, StatementKind::Unknown);

    assert_eq!(
        res.rows[0].original_description,
        "PAYPAL           PAYMENT    1000000000001   WEB ID: 0000000002"
    );
}

#[test]
fn parses_every_row_of_amex_fixture_with_fixed_width_text_and_unterminated_last_line() {
    let raw = include_str!("fixtures/amex_credit.csv");
    assert!(!raw.ends_with('\n'), "fixture must keep the unterminated last line quirk");
    let table = read_csv(raw.as_bytes()).unwrap();
    assert_eq!(detect_layout(&table.headers), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));

    let res = parse_builtin("activity.csv", &table, BuiltinLayout::AmexCredit, "$", d(2026, 12, 29));
    assert!(res.errors.is_empty(), "unexpected errors: {:?}", res.errors);
    assert_eq!(res.error_rows, 0);
    assert_eq!(res.total_rows, 12);
    assert_eq!(res.rows.len(), 12);

    assert_row(&res.rows[0], 2, d(2026, 10, 29), "Quill Fuel 88", 3317, None, StatementKind::Purchase);
    // Glued fixed-width merchant + 10-digit run + city + state -> clean "Harbormart".
    assert_row(&res.rows[1], 3, d(2026, 10, 27), "Harbormart", 6142, None, StatementKind::Purchase);
    assert_eq!(res.rows[1].original_description, "HARBORMART3000444555MILLBROOK           OH");
    // Glued fixed-width merchant + city (no space between SUBSC and PORT).
    assert_row(&res.rows[2], 4, d(2026, 10, 25), "Nimbus *Studio Subsc", 1700, None, StatementKind::Purchase);
    assert_row(&res.rows[3], 5, d(2026, 10, 24), "Mobile Payment - Thank You", -31865, None, StatementKind::CardPayment);
    assert_row(&res.rows[4], 6, d(2026, 10, 23), "Lantern Mktplace Na", 1238, None, StatementKind::Purchase);
    assert_row(&res.rows[5], 7, d(2026, 10, 23), "Lantern Mktplace Na", 5471, None, StatementKind::Purchase);
    assert_row(&res.rows[6], 8, d(2026, 10, 16), "Pine & Row", -1145, None, StatementKind::Refund);
    // Two identical refund rows on lines 9 and 10 are both kept.
    assert_row(&res.rows[7], 9, d(2026, 10, 13), "Lantern.example", -2364, None, StatementKind::Refund);
    assert_row(&res.rows[8], 10, d(2026, 10, 13), "Lantern.example", -2364, None, StatementKind::Refund);
    assert_row(&res.rows[9], 11, d(2026, 10, 8), "Mobile Payment - Thank You", -15792, None, StatementKind::CardPayment);
    assert_row(&res.rows[10], 12, d(2026, 10, 5), "Pine & Row", 9233, None, StatementKind::Purchase);
    // Unterminated last line (line 13).
    assert_row(&res.rows[11], 13, d(2026, 10, 2), "Lantern.example", 856, None, StatementKind::Purchase);
}
