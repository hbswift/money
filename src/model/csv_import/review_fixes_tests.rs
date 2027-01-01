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
        SourceAccount { id: chase_cc, name: "Chase card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
        SourceAccount { id: amex_cc, name: "Amex card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
        SourceAccount { id: checking, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() },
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
            debt: Some(mortgage), splits: Vec::new()
        });
    }
    data.add_bill(BillInput {
        date: d(2026, 9, 10),
        category: other,
        amount: cents(30000),
        payee: "Mixed Lender".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: Some(auto_loan), splits: Vec::new()
    });
    data.add_bill(BillInput {
        date: d(2026, 10, 10),
        category: other,
        amount: cents(5000),
        payee: "Mixed Lender".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });

    let chk = SourceAccountId(1);
    let accounts = vec![SourceAccount {
        id: chk,
        name: "Checking".into(),
        kind: SourceKind::Checking,
        last_four: None,
        layouts: Vec::new(),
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

#[test]
fn transfers_do_not_take_decided_row_or_unmarked_credit_card_charge() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let transport = cat_id(&data, "Transport");
    let card_a = SourceAccountId(1);
    let card_b = SourceAccountId(2);
    let chk = SourceAccountId(3);
    let accounts = vec![
        SourceAccount { id: card_a, name: "Card A".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
        SourceAccount { id: card_b, name: "Card B".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
        SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    // 1. Unmarked money-out charge on a mapped credit card must never pair with another card's payment.
    let rev = ImportReview::new(
        vec![
            FileInput {
                name: "card_a.csv".into(),
                source_account: card_a,
                rows: vec![parsed(2, d(2026, 11, 17), "Quill Fuel", 4123, StatementKind::Unknown)],
                errors: vec![],
            },
            FileInput {
                name: "card_b.csv".into(),
                source_account: card_b,
                rows: vec![parsed(2, d(2026, 11, 18), "Payment Thank You", -4123, StatementKind::CardPayment)],
                errors: vec![],
            },
        ],
        &ctx,
    );
    assert_eq!(rev.rows[0].state.bucket(), RowBucket::ToReview);
    assert_eq!(
        rev.rows[1].state,
        RowState::Skipped(SkipReason::Transfer { counterpart: None, other_account: None })
    );

    // 2. A decided checking row must not be taken by a card payment added later; the payment stands alone.
    let mut rev2 = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![parsed(2, d(2026, 11, 17), "Quill Fuel", 4123, StatementKind::Unknown)],
            errors: vec![],
        }],
        &ctx,
    );
    let chk_row = rev2.rows[0].id;
    rev2.step(ReviewAction::SetCategory { row: chk_row, category: transport, remember_rule: false }, &ctx).unwrap();
    rev2.add_files(
        vec![FileInput {
            name: "card_b.csv".into(),
            source_account: card_b,
            rows: vec![parsed(2, d(2026, 11, 18), "Payment Thank You", -4123, StatementKind::CardPayment)],
            errors: vec![],
        }],
        &ctx,
    );
    assert_eq!(rev2.row(chk_row).unwrap().state.category(), Some(transport));
    assert_eq!(
        rev2.rows[1].state,
        RowState::Skipped(SkipReason::Transfer { counterpart: None, other_account: None })
    );
}

#[test]
fn payment_services_never_take_category_from_history_unless_rule_exists() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let groceries = cat_id(&data, "Groceries");
    let other = cat_id(&data, "Other");
    for name in ["Venmo", "PayPal", "Zelle", "Cash App"] {
        data.add_bill(BillInput {
            date: d(2026, 10, 1),
            category: groceries,
            amount: cents(1500),
            payee: name.into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    }
    let chk = SourceAccountId(1);
    let accounts = vec![SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() }];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let rev = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![
                parsed(2, d(2026, 11, 10), "Venmo", 65025, StatementKind::Unknown),
                parsed(3, d(2026, 11, 11), "PayPal", 4200, StatementKind::Unknown),
                parsed(4, d(2026, 11, 12), "Zelle", 12000, StatementKind::Unknown),
                parsed(5, d(2026, 11, 13), "Cash App", 3100, StatementKind::Unknown),
            ],
            errors: vec![],
        }],
        &ctx,
    );
    for row in &rev.rows {
        assert_eq!(row.state.bucket(), RowBucket::ToReview, "payment service must not inherit history");
    }

    // An explicit merchant rule made by the person still applies.
    let rules = vec![super::MerchantRule { key: "venmo".into(), payee: "Venmo".into(), category: other }];
    let ctx_rule = ReviewContext { data: &data, source_accounts: &accounts, rules: &rules, handled: &[], today };
    let rev_rule = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![parsed(2, d(2026, 11, 10), "Venmo", 65025, StatementKind::Unknown)],
            errors: vec![],
        }],
        &ctx_rule,
    );
    assert_eq!(rev_rule.rows[0].state.category(), Some(other));
}

#[test]
fn restoring_skipped_row_brings_back_choice_made_before_skip() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let other = cat_id(&data, "Other");
    let chk = SourceAccountId(1);
    let accounts = vec![SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() }];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let mut rev = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![parsed(2, d(2026, 11, 10), "Pine & Row", 2400, StatementKind::Unknown)],
            errors: vec![],
        }],
        &ctx,
    );
    let id = rev.rows[0].id;
    rev.step(ReviewAction::SetCategory { row: id, category: other, remember_rule: false }, &ctx).unwrap();
    rev.step(ReviewAction::Skip { rows: vec![id] }, &ctx).unwrap();
    assert_eq!(rev.row(id).unwrap().state, RowState::Skipped(SkipReason::UserSkipped));
    rev.step(ReviewAction::Restore { row: id }, &ctx).unwrap();
    assert_eq!(rev.row(id).unwrap().state.category(), Some(other));
}

#[test]
fn merchant_group_sums_multiple_transfers_counting_pairs_once() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let chk = SourceAccountId(1);
    let card = SourceAccountId(2);
    let accounts = vec![
        SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() },
        SourceAccount { id: card, name: "Card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let rev = ImportReview::new(
        vec![
            FileInput {
                name: "chk.csv".into(),
                source_account: chk,
                rows: vec![
                    parsed(2, d(2026, 11, 5), "Card payment", 84000, StatementKind::CardPayment),
                    parsed(3, d(2026, 11, 15), "Card payment", 50000, StatementKind::CardPayment),
                ],
                errors: vec![],
            },
            FileInput {
                name: "card.csv".into(),
                source_account: card,
                rows: vec![
                    parsed(2, d(2026, 11, 5), "Card payment", -84000, StatementKind::CardPayment),
                    parsed(3, d(2026, 11, 15), "Card payment", -50000, StatementKind::CardPayment),
                ],
                errors: vec![],
            },
        ],
        &ctx,
    );
    let groups = rev.merchant_groups(&super::ReviewFilter::default());
    let g = groups.iter().find(|g| g.key == "card payment").expect("transfer group");
    assert_eq!(g.rows.len(), 4);
    assert_eq!(g.total, cents(134000), "two paired transfers must sum each pair once");
}

#[test]
fn held_schedule_does_not_keep_one_against_earlier_imported_receipt() {
    use crate::model::schedules::{Cadence, ScheduleInput};
    let mut data = Data::new_file();
    let date = d(2026, 11, 20);
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let row = parsed(2, date, "Pine Row", -12345, StatementKind::Deposit);
    let file = FileInput { name: "juniper.csv".into(), source_account: acct, errors: vec![], rows: vec![row.clone()] };
    data.start_or_add_import_draft(vec![file.clone()], date);
    let first = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(ReviewAction::ConfirmIncome { row: first }, date).unwrap();
    let confirmed = data.import_post_confirmation(date).unwrap();
    assert!(matches!(data.post_import_draft(date, &confirmed), Ok(super::PostResult::Posted(_))));

    let (sc, due) = data.create_income_schedule(
        ScheduleInput { source: "Pine Row".into(), amount: cents(12345), cadence: Cadence::Monthly { last_day: false }, first_date: date, end_date: None, pay_link: None },
        date, false, false,
    );
    assert_eq!(due.new_pending, 1);

    data.start_or_add_import_draft(vec![FileInput { rows: vec![row.clone(), row], ..file }], date);
    let second = data.import.draft.as_ref().unwrap().rows[1].id;
    data.step_import_draft(ReviewAction::UseScheduledIncome { row: second, schedule: sc, nominal: date }, date).unwrap();
    let confirmed = data.import_post_confirmation(date).unwrap();
    assert!(matches!(data.post_import_draft(date, &confirmed), Ok(super::PostResult::Posted(_))));
    assert_eq!(data.receipts.len(), 2, "new deposit must not settle with KeepOne on earlier imported receipt");
}

#[test]
fn statement_check_is_never_paired_as_transfer() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let (chk, card) = (SourceAccountId(1), SourceAccountId(2));
    let accounts = vec![
        SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() },
        SourceAccount { id: card, name: "Card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let rev = ImportReview::new(vec![
        FileInput { name: "card.csv".into(), source_account: card, errors: vec![], rows: vec![parsed(2, d(2026, 11, 19), "PAYMENT THANK YOU", -32000, StatementKind::CardPayment)] },
        FileInput { name: "chk.csv".into(), source_account: chk, errors: vec![], rows: vec![parsed(2, d(2026, 11, 17), "CHECK 01234", 32000, StatementKind::Check)] },
    ], &ctx);
    assert_eq!(rev.rows[1].state.bucket(), super::RowBucket::ToReview, "check must ask, never pair as transfer");
}

#[test]
fn payment_services_with_punctuation_never_inherit_history() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let groceries = cat_id(&data, "Groceries");
    let payees = ["VENMO*PINE", "PAYPAL*LANTERN", "CASH APP*CEDAR", "ZELLE*HARBOR", "ZELLER BAKERY"];
    for payee in payees {
        data.add_bill(BillInput { date: d(2026, 10, 1), category: groceries, amount: cents(4510), payee: payee.into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    }
    let card = SourceAccountId(1);
    let accounts = vec![SourceAccount { id: card, name: "Card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() }];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let rows = payees.iter().enumerate().map(|(i, p)| parsed(2 + i, d(2026, 11, 19 - i as u32), p, 4510, StatementKind::Purchase)).collect();
    let rev = ImportReview::new(vec![FileInput { name: "card.csv".into(), source_account: card, errors: vec![], rows }], &ctx);
    for idx in 0..4 {
        assert_eq!(rev.rows[idx].state.bucket(), super::RowBucket::ToReview, "row {idx} is a payment service");
    }
    assert_eq!(rev.rows[4].state.category(), Some(groceries), "Zeller Bakery is not Zelle");
}
