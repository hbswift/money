//! Tests for mapped layouts, previews, sign conventions, malformed rows, boundaries and strictness.

use super::{
    AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, ParseResult, PreviewRow,
    RowError, StatementKind, parse_builtin, parse_mapped, preview_mapped, read_csv,
};
use crate::model::Date;
use crate::model::MAX_CENTS;
use crate::model::Money;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn assert_accounting(res: &ParseResult) {
    assert_eq!(res.rows.len() + res.error_rows, res.total_rows);
}

#[test]
fn parses_mapped_signed_layout_with_both_sign_conventions_and_preview() {
    let csv = concat!(
        "Posted,Purchased,Narrative,Merchant,Change,Tag\n",
        "09/20/2026,09/19/2026,PARKSIDE BOOKS #08,Parkside Books,-$24.50,Books\n",
        "09/18/2026,09/17/2026,WEST END CAFE 002,West End Cafe,−$7.40,\n",
        "09/16/2026,09/15/2026,TRANSFER TO SAVINGS,Transfer to Savings,-$300.00,\n",
        "09/14/2026,09/14/2026,PARKSIDE BOOKS #08,Parkside Books,$5.00,Books\n",
    );
    let table = read_csv(csv.as_bytes()).unwrap();
    let neg_out = ColumnMapping {
        date: 1,
        description: 2,
        amount: AmountColumns::Signed { column: 4, sign: AmountSign::NegativeIsOut },
        date_order: DateOrder::MonthDayYear,
        category: Some(5),
    };
    let res = parse_mapped("Juniper3349.csv", &table, &neg_out, "$", d(2026, 12, 29)).unwrap();
    assert_accounting(&res);
    assert!(res.errors.is_empty());
    assert_eq!(res.rows[0].date, d(2026, 9, 19));
    assert_eq!(res.rows[0].payee, "Parkside Books");
    assert_eq!(res.rows[0].original_description, "PARKSIDE BOOKS #08");
    assert_eq!(res.rows[0].amount, Money::from_cents(2450));
    assert_eq!(res.rows[0].bank_category.as_deref(), Some("Books"));
    assert_eq!(res.rows[0].statement_kind, StatementKind::Unknown);
    assert_eq!(res.rows[1].payee, "West End Cafe");
    assert_eq!(res.rows[1].amount, Money::from_cents(740));
    assert_eq!(res.rows[2].statement_kind, StatementKind::Transfer);
    assert_eq!(res.rows[2].amount, Money::from_cents(30000));
    assert_eq!(res.rows[3].amount, Money::from_cents(-500));

    // Flipping the sign convention flips every row's sign.
    let pos_out = ColumnMapping {
        amount: AmountColumns::Signed { column: 4, sign: AmountSign::PositiveIsOut },
        ..neg_out.clone()
    };
    let flipped = parse_mapped("Juniper3349.csv", &table, &pos_out, "$", d(2026, 12, 29)).unwrap();
    assert_eq!(flipped.rows[0].amount, Money::from_cents(-2450));
    assert_eq!(flipped.rows[3].amount, Money::from_cents(500));

    // Preview returns only the requested number of rows.
    let preview = preview_mapped("Juniper3349.csv", &table, &neg_out, "$", d(2026, 12, 29), 2).unwrap();
    assert_eq!(preview.len(), 2);
    assert!(matches!(&preview[0], PreviewRow::Parsed(r) if r.amount == Money::from_cents(2450)));
    assert!(matches!(&preview[1], PreviewRow::Parsed(r) if r.amount == Money::from_cents(740)));
}

#[test]
fn parses_mapped_separate_out_and_in_columns_and_rejects_bad_combinations() {
    let csv = concat!(
        "Date,Merchant,Debit,Credit,Category\n",
        "2026-08-22,Bayside Bakery,18.40,,Dining\n",
        "2026-08-21,Bayside Bakery,0.00,6.20,Dining\n",
        "2026-08-20,Zero Auth,0.00,0.00,\n",
        "2026-08-19,Both Filled,10.00,5.00,\n",
        "2026-08-18,Both Blank,,,\n",
        "2026-08-17,Negative Debit,-12.00,,\n",
    );
    let table = read_csv(csv.as_bytes()).unwrap();
    let mapping = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Separate { out_column: 2, in_column: 3 },
        date_order: DateOrder::YearMonthDay,
        category: Some(4),
    };
    let res = parse_mapped("Bank.csv", &table, &mapping, "$", d(2026, 12, 29)).unwrap();
    assert_accounting(&res);
    assert_eq!(res.total_rows, 6);
    assert_eq!(res.rows.len(), 3);
    assert_eq!(res.error_rows, 3);
    assert_eq!(res.rows[0].amount, Money::from_cents(1840));
    assert_eq!(res.rows[1].amount, Money::from_cents(-620));
    assert_eq!(res.rows[2].amount, Money::ZERO);

    assert_eq!(res.errors[0].line, 5);
    assert!(res.errors[0].reason.contains("Both"));
    assert_eq!(res.errors[1].line, 6);
    assert!(res.errors[1].reason.contains("Missing"));
    assert_eq!(res.errors[2].line, 7);
    assert!(res.errors[2].reason.contains("negative"));

    // Preview includes invalid rows inline alongside valid ones.
    let preview = preview_mapped("Bank.csv", &table, &mapping, "$", d(2026, 12, 29), 5).unwrap();
    assert_eq!(preview.len(), 5);
    assert!(matches!(preview[0], PreviewRow::Parsed(_)));
    assert!(matches!(&preview[3], PreviewRow::Invalid { line: 5, errors } if errors.len() == 1));
    assert!(matches!(&preview[4], PreviewRow::Invalid { line: 6, errors } if errors.len() == 1));
}

#[test]
fn collects_every_row_error_for_bad_dates_amounts_surplus_and_missing_fields() {
    let csv = concat!(
        "Date,Description,Amount\n",
        "02/29/2025,Not A Leap Year,10.00\n",          // line 2: invalid calendar date
        "12/30/2026,Tomorrow Charge,15.00\n",          // line 3: future date (today is 2026-12-29)
        "05/10/1885,Ancient Row,12.00\n",              // line 4: absurdly old date
        "04/14/2026,,20.00\n",                         // line 5: missing description
        "04/14/2026,Bad Amount,abc\n",                 // line 6: malformed amount
        "04/14/2026,Too Short\n",                      // line 7: missing field
        "04/14/2026,Bad Surplus,9.00,extra\n",         // line 8: non-empty surplus field
        "04/14/2026,Empty Surplus,9.00,,\n",           // line 9: empty surplus fields -> valid!
        "bad-date,Two Problems,not-a-number\n",        // line 10: two field errors on one row
        "04/15/2026,Valid Row,11.25\n",                // line 11: valid!
    );
    let table = read_csv(csv.as_bytes()).unwrap();
    let res = parse_builtin("mixed.csv", &table, BuiltinLayout::AmexCredit, "$", d(2026, 12, 29));
    assert_accounting(&res);
    assert_eq!(res.total_rows, 10);
    assert_eq!(res.rows.len(), 2);
    assert_eq!(res.error_rows, 8);
    assert_eq!(res.errors.len(), 9); // line 10 produced 2 field errors

    assert_eq!(res.rows[0].line, 9);
    assert_eq!(res.rows[0].amount, Money::from_cents(900));
    assert_eq!(res.rows[1].line, 11);
    assert_eq!(res.rows[1].amount, Money::from_cents(1125));

    assert!(res.errors.iter().all(|e| e.file == "mixed.csv"));
    assert_eq!(res.errors[0].line, 2);
    assert_eq!(res.errors[1].line, 3);
    assert!(res.errors[1].reason.contains("future"));
    assert_eq!(res.errors[2].line, 4);
    assert!(res.errors[2].reason.contains("old"));
    assert_eq!(res.errors[3].line, 5);
    assert_eq!(res.errors[3].field, "Description");
    assert_eq!(res.errors[4].line, 6);
    assert_eq!(res.errors[4].field, "Amount");
    assert_eq!(res.errors[5].line, 7);
    assert!(res.errors[5].reason.contains("fewer"));
    assert_eq!(res.errors[6].line, 8);
    assert!(res.errors[6].reason.contains("more"));
    assert_eq!(res.errors[7].line, 10);
    assert_eq!(res.errors[8].line, 10);
    let first: &RowError = &res.errors[0];
    assert!(first.to_string().starts_with("mixed.csv, line 2 (Date):"));
}

#[test]
fn enforces_money_boundaries_and_strictness_beyond_money_parse() {
    let csv = concat!(
        "Date,Description,Amount\n",
        "06/10/2026,Max Positive,999999999999.99\n",
        "06/10/2026,Max Negative,-999999999999.99\n",
        "06/10/2026,Over Max,1000000000000.00\n",
        "06/10/2026,Three Decimals,12.345\n",
        "06/10/2026,Trailing Dot,12.\n",
        "06/10/2026,Bad Commas,1,47.82\n",
        "06/10/2026,Accounting Neg,(42.10)\n",
        "06/10/2026,Embedded Newline,\"12.34\n\"\n",
    );
    let table = read_csv(csv.as_bytes()).unwrap();
    let res = parse_builtin("bounds.csv", &table, BuiltinLayout::AmexCredit, "$", d(2026, 12, 29));
    assert_accounting(&res);
    assert_eq!(res.rows.len(), 3);
    assert_eq!(res.error_rows, 5);
    assert_eq!(res.rows[0].amount, Money::from_cents(MAX_CENTS));
    assert_eq!(res.rows[1].amount, Money::from_cents(-MAX_CENTS));
    assert_eq!(res.rows[2].amount, Money::from_cents(-4210));

    // Confirm Money::parse alone accepts "12." while our bank parser rejects it.
    assert!(Money::parse("12.", "$").is_ok());
    assert!(res.errors.iter().any(|e| e.line == 6 && e.field == "Amount"));

    // Foreign "$" in a EUR book is rejected rather than silently read as euros.
    let eur_csv = "Date,Description,Amount\n2026-06-10,Euro Shop,€19.50\n2026-06-10,Dollar Shop,$19.50\n";
    let eur_table = read_csv(eur_csv.as_bytes()).unwrap();
    let eur_map = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Signed { column: 2, sign: AmountSign::PositiveIsOut },
        date_order: DateOrder::YearMonthDay,
        category: None,
    };
    let eur = parse_mapped("eur.csv", &eur_table, &eur_map, "€", d(2026, 12, 29)).unwrap();
    assert_accounting(&eur);
    assert_eq!(eur.rows.len(), 1);
    assert_eq!(eur.rows[0].amount, Money::from_cents(1950));
    assert_eq!(eur.error_rows, 1);
    assert!(eur.errors[0].reason.contains("currency symbol"));
}

#[test]
fn classifies_chase_credit_refunds_and_amex_payment_variants() {
    let chase = concat!(
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n",
        "05/12/2026,05/13/2026,HARBOR BOOKS,Shopping,Return,18.25,\n",
        "05/11/2026,05/12/2026,ANNUAL FEE,,Fee,-95.00,\n",
        "05/10/2026,05/11/2026,PROMO CREDIT,,Adjustment,10.00,\n",
    );
    let table = read_csv(chase.as_bytes()).unwrap();
    let res = parse_builtin("chase.csv", &table, BuiltinLayout::ChaseCredit, "$", d(2026, 12, 29));
    assert!(res.errors.is_empty());
    assert_eq!(res.rows[0].statement_kind, StatementKind::Refund);
    assert_eq!(res.rows[0].amount, Money::from_cents(-1825));
    assert_eq!(res.rows[1].statement_kind, StatementKind::Purchase);
    assert_eq!(res.rows[1].amount, Money::from_cents(9500));
    assert_eq!(res.rows[2].statement_kind, StatementKind::Refund);
    assert_eq!(res.rows[2].amount, Money::from_cents(-1000));

    let amex = concat!(
        "Date,Description,Amount\n",
        "05/14/2026,ONLINE PAYMENT - THANK YOU,-250.00\n",
        "05/13/2026,AUTOPAY PAYMENT - THANK YOU,-125.00\n",
        "05/12/2026,ONLINE PAYMENT,-80.00\n",
    );
    let amex_table = read_csv(amex.as_bytes()).unwrap();
    let amex_res = parse_builtin("amex.csv", &amex_table, BuiltinLayout::AmexCredit, "$", d(2026, 12, 29));
    assert!(amex_res.errors.is_empty());
    assert_eq!(amex_res.rows[0].statement_kind, StatementKind::CardPayment);
    assert_eq!(amex_res.rows[1].statement_kind, StatementKind::CardPayment);
    assert_eq!(amex_res.rows[2].statement_kind, StatementKind::CardPayment);
}

#[test]
fn mapped_layout_only_marks_unambiguous_card_payments() {
    let csv = concat!(
        "Date,Description,Amount\n",
        "2026-05-14,ONLINE PAYMENT 5512 TO GLASSWATER UTIL,-41.08\n",
        "2026-05-13,MOBILE PAYMENT TO WATER CO,-28.50\n",
        "2026-05-12,AUTOPAY PAYMENT RENT,-1600.00\n",
        "2026-05-11,MOBILE PAYMENT - THANK YOU,200.00\n",
        "2026-05-10,Payment to Chase card ending in 4821,-86.14\n",
        "2026-05-09,AMERICAN EXPRESS ACH PMT M0001,-157.92\n",
    );
    let table = read_csv(csv.as_bytes()).unwrap();
    let mapping = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut },
        date_order: DateOrder::YearMonthDay,
        category: None,
    };
    let res = parse_mapped("checking.csv", &table, &mapping, "$", d(2026, 12, 29)).unwrap();
    assert!(res.errors.is_empty());
    // Generic "ONLINE/MOBILE/AUTOPAY PAYMENT ..." on a mapped checking file must stay Unknown.
    assert_eq!(res.rows[0].statement_kind, StatementKind::Unknown);
    assert_eq!(res.rows[1].statement_kind, StatementKind::Unknown);
    assert_eq!(res.rows[2].statement_kind, StatementKind::Unknown);
    // Unambiguous card payment lines still classify as CardPayment.
    assert_eq!(res.rows[3].statement_kind, StatementKind::CardPayment);
    assert_eq!(res.rows[4].statement_kind, StatementKind::CardPayment);
    assert_eq!(res.rows[5].statement_kind, StatementKind::CardPayment);
}

#[test]
fn tidies_payees_conservatively_and_never_returns_empty() {
    let tidy = |raw, layout| super::payee::tidy_payee_for_kind(raw, layout, false);
    assert_eq!(tidy("STUDIO 54", None), "Studio 54");
    assert_eq!(tidy("CHECK 1042", None), "Check 1042");
    assert_eq!(tidy("PARKSIDE BOOKS #08", None), "Parkside Books");
    assert_eq!(tidy("WEST END CAFE 002", None), "West End Cafe");
    assert_eq!(tidy("#99999", None), "#99999");
    assert_eq!(tidy("Mixed Case Shop #12", None), "Mixed Case Shop");
    assert_eq!(tidy("POINT OF NO RETURN", None), "Point Of No Return");
    assert_eq!(
        super::payee::tidy_payee_for_kind("LANTERN MKT #032 RETURN", Some(BuiltinLayout::ChaseCredit), true),
        "Lantern Mkt"
    );
    assert_eq!(super::payee::tidy_payee_for_kind("RETURN", None, true), "Return");
}
