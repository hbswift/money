//! Regression tests for transfer-pairing guards and Pays-debt history suggestions.

use super::{
    DebtDecision, DebtLink, FileInput, ImportReview, ParsedRow, ReviewAction, ReviewContext,
    RowBucket, RowState, SkipReason, SourceAccount, SourceAccountId, SourceKind, StatementKind,
};
use crate::model::Account;
use crate::model::AccountCategory;
use crate::model::AccountId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::Date;
use crate::model::Money;
use crate::model::expenses::BillInput;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn add_account(data: &mut Data, name: &str, category: AccountCategory) -> AccountId {
    let id = AccountId(data.new_id());
    data.accounts.push(Account {
        id,
        name: name.into(),
        category,
        archived: false,
        place: String::new(),
        tax: None,
        breakdown: None,
        credit_limit: None,
    });
    id
}

fn parsed(
    line: usize,
    date: Date,
    payee: &str,
    amount_cents: i64,
    kind: StatementKind,
) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: payee.into(),
        original_description: payee.to_uppercase(),
        amount: cents(amount_cents),
        bank_category: None,
        statement_kind: kind,
    }
}

#[test]
fn transfer_pairing_never_swallows_purchase_or_refund_and_prefers_marked_pairs() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let chase_cc = SourceAccountId(1);
    let amex_cc = SourceAccountId(2);
    let checking = SourceAccountId(3);
    let accounts = vec![
        SourceAccount { id: chase_cc, name: "Chase card".into(), kind: SourceKind::CreditCard, last_four: None, layout: None },
        SourceAccount { id: amex_cc, name: "Amex card".into(), kind: SourceKind::CreditCard, last_four: None, layout: None },
        SourceAccount { id: checking, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layout: None },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    // $42.00 Amex Purchase must NOT pair with $42.00 Chase CardPayment, and $19.00 Amex Refund
    // must NOT pair with $19.00 checking CardPayment outflow.
    let rev1 = ImportReview::new(
        vec![
            FileInput {
                name: "amex.csv".into(),
                source_account: amex_cc,
                rows: vec![
                    parsed(2, d(2026, 11, 10), "Bookshop", 4200, StatementKind::Purchase),
                    parsed(3, d(2026, 11, 11), "Bookshop", -1900, StatementKind::Refund),
                ], errors: vec![] },
            FileInput {
                name: "chase.csv".into(),
                source_account: chase_cc,
                rows: vec![parsed(2, d(2026, 11, 10), "Payment Thank You", -4200, StatementKind::CardPayment)], errors: vec![] },
            FileInput {
                name: "chk.csv".into(),
                source_account: checking,
                rows: vec![parsed(
                    2,
                    d(2026, 11, 11),
                    "Payment to Chase card ending in 4821",
                    1900,
                    StatementKind::CardPayment,
                )], errors: vec![] },
        ],
        &ctx,
    );
    assert_eq!(rev1.rows[0].state.bucket(), RowBucket::ToReview);
    assert_eq!(rev1.rows[1].state.bucket(), RowBucket::ToReview);
    assert_eq!(
        rev1.rows[2].state,
        RowState::Skipped(SkipReason::Transfer { counterpart: None, other_account: None })
    );
    assert_eq!(
        rev1.rows[3].state,
        RowState::Skipped(SkipReason::Transfer { counterpart: None, other_account: None })
    );

    // Both-marked pair 2 days apart (Oct 17 <-> Oct 19) MUST beat an unmarked PayPal row 1 day
    // away (Oct 18).
    let rev2 = ImportReview::new(
        vec![
            FileInput {
                name: "chase.csv".into(),
                source_account: chase_cc,
                rows: vec![parsed(2, d(2026, 10, 17), "Payment Thank You", -8614, StatementKind::CardPayment)], errors: vec![] },
            FileInput {
                name: "chk.csv".into(),
                source_account: checking,
                rows: vec![
                    parsed(2, d(2026, 10, 18), "Paypal", 8614, StatementKind::Unknown),
                    parsed(
                        3,
                        d(2026, 10, 19),
                        "Payment to Chase card ending in 4821",
                        8614,
                        StatementKind::CardPayment,
                    ),
                ], errors: vec![] },
        ],
        &ctx,
    );
    let card_pmt = &rev2.rows[0];
    let paypal = &rev2.rows[1];
    let chk_pmt = &rev2.rows[2];
    assert_eq!(
        card_pmt.state,
        RowState::Skipped(SkipReason::Transfer {
            counterpart: Some(chk_pmt.id),
            other_account: Some(checking),
        })
    );
    assert_eq!(paypal.state.bucket(), RowBucket::ToReview);
}

#[test]
fn pays_debt_suggested_from_consistent_history_and_can_be_cleared() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let housing = cat_id(&data, "Housing");
    let other = cat_id(&data, "Other");
    let mortgage = add_account(&mut data, "Home Mortgage", AccountCategory::Mortgage);
    let auto_loan = add_account(&mut data, "Car Loan", AccountCategory::Loan);

    for day in [5, 6] {
        data.add_bill(BillInput {
            date: d(2026, 9, day),
            category: housing,
            amount: cents(264000),
            payee: "Cedar Mortgage".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: Some(mortgage),
        });
    }
    data.add_bill(BillInput {
        date: d(2026, 9, 10),
        category: other,
        amount: cents(30000),
        payee: "Mixed Lender".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: Some(auto_loan),
    });
    data.add_bill(BillInput {
        date: d(2026, 10, 10),
        category: other,
        amount: cents(5000),
        payee: "Mixed Lender".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });

    let chk = SourceAccountId(1);
    let accounts = vec![SourceAccount {
        id: chk,
        name: "Checking".into(),
        kind: SourceKind::Checking,
        last_four: None,
        layout: None,
    }];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let mut rev = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![
                parsed(2, d(2026, 11, 5), "Cedar Mortgage", 264000, StatementKind::Unknown),
                parsed(3, d(2026, 11, 10), "Mixed Lender", 30000, StatementKind::Unknown),
            ], errors: vec![] }],
        &ctx,
    );
    let mort_row = rev.rows[0].id;
    let mixed_row = rev.rows[1].id;

    assert_eq!(rev.row(mort_row).unwrap().state.category(), Some(housing));
    assert_eq!(
        rev.row(mort_row).unwrap().debt,
        Some(DebtLink { account: mortgage, suggested: true })
    );
    assert_eq!(rev.row(mixed_row).unwrap().debt, None);

    rev.step(ReviewAction::SetDebt { row: mort_row, debt: None }, &ctx).unwrap();
    assert_eq!(rev.row(mort_row).unwrap().decision.debt, Some(DebtDecision::Cleared));
    assert_eq!(rev.row(mort_row).unwrap().debt, None);
    rev.recompute(&ctx);
    assert_eq!(rev.row(mort_row).unwrap().debt, None);

    rev.step(ReviewAction::SetDebt { row: mort_row, debt: Some(auto_loan) }, &ctx).unwrap();
    assert_eq!(
        rev.row(mort_row).unwrap().debt,
        Some(DebtLink { account: auto_loan, suggested: false })
    );

    rev.rows[0].decision.debt = None;
    data.accounts.iter_mut().find(|a| a.id == mortgage).unwrap().archived = true;
    let ctx2 = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    rev.recompute(&ctx2);
    assert_eq!(rev.row(mort_row).unwrap().debt, None);
    assert_eq!(rev.row(mort_row).unwrap().state.bucket(), RowBucket::Ready);
}
