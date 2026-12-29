//! Tests for category suggestion rules, user actions (tags, Pays debt, edit payee, skip/restore,
//! add skipped after all, zero-amount), decision survival & invalidation on recompute,
//! serialization round-trip, and adversarial equal-amount / 5,000-row performance.

use super::{
    BillCandidate, CategorySuggestion, FileInput, ImportFile, ImportFileId, ImportReview,
    ImportRowId, IncomeCandidateKey, InvalidationReason, MATCH_WINDOW_DAYS,
    MAX_DUPLICATE_CANDIDATES, MerchantGroup, MerchantRule, ParsedRow, PostingPreview, ReadyKind,
    ReviewAction, ReviewContext, ReviewError, ReviewFallback, ReviewReason, ReviewRow, RowBucket,
    RowDecision, RowState, SkipReason, SkippedBreakdown, SourceAccount, SourceAccountId,
    SourceKind, StatementKind, StatusCounts, StepOutcome, SuggestionSource, UserOutcome,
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

fn parsed(
    line: usize,
    date: Date,
    payee: &str,
    amount_cents: i64,
    bank_cat: Option<&str>,
    kind: StatementKind,
) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: payee.into(),
        original_description: payee.to_uppercase(),
        amount: cents(amount_cents),
        bank_category: bank_cat.map(str::to_owned),
        statement_kind: kind,
    }
}

#[test]
fn category_suggestions_precedence_gas_fuel_vague_and_inactive_rules() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let gas_utility = cat_id(&data, "Gas");
    let transport = cat_id(&data, "Transport");
    let groceries = cat_id(&data, "Groceries");
    let health = cat_id(&data, "Health");
    let other = cat_id(&data, "Other");
    let archived_cat = data.add_category("Old Hobby", false);
    data.set_category_archived(archived_cat, true);

    // Past payee conflict: "Corner Mart" has bills in both Groceries and Health.
    data.add_bill(BillInput {
        date: d(2026, 10, 1),
        category: groceries,
        amount: cents(1000),
        payee: "Corner Mart".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    data.add_bill(BillInput {
        date: d(2026, 10, 2),
        category: health,
        amount: cents(1200),
        payee: "Corner Mart".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });

    let acct = SourceAccountId(1);
    let accounts = vec![SourceAccount {
        id: acct,
        name: "Chase".into(),
        kind: SourceKind::CreditCard,
        last_four: None,
        layout: None,
    }];
    let rules = vec![
        MerchantRule { key: "archived rule shop".into(), payee: "Archived Rule Shop".into(), category: archived_cat },
        MerchantRule { key: "deleted rule shop".into(), payee: "Deleted Rule Shop".into(), category: CategoryId(99999) },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &rules, handled: &[], today };

    let rows = vec![
        // Chase "Gas" -> Transport, NEVER Gas utility.
        parsed(2, d(2026, 11, 10), "Quill Fuel", 4200, Some("Gas"), StatementKind::Purchase),
        // Conflicting past payee stays ToReview even with a clear bank category.
        parsed(3, d(2026, 11, 11), "Corner Mart", 1500, Some("Groceries"), StatementKind::Purchase),
        // Vague categories stay ToReview.
        parsed(4, d(2026, 11, 12), "Big Box", 5000, Some("Shopping"), StatementKind::Purchase),
        parsed(5, d(2026, 11, 13), "Utility Co", 8000, Some("Bills & Utilities"), StatementKind::Purchase),
        // Food & Drink stays ToReview in a book without Dining.
        parsed(6, d(2026, 11, 14), "Bistro", 3500, Some("Food & Drink"), StatementKind::Purchase),
        // Rules pointing to archived or deleted categories are never used.
        parsed(7, d(2026, 11, 15), "Archived Rule Shop", 1900, None, StatementKind::Purchase),
        parsed(8, d(2026, 11, 16), "Deleted Rule Shop", 2100, None, StatementKind::Purchase),
        // Zero-amount row is Skipped.
        parsed(9, d(2026, 11, 17), "Zero Auth", 0, Some("Groceries"), StatementKind::Purchase),
    ];

    let mut rev = ImportReview::new(
        vec![FileInput { name: "chase.csv".into(), source_account: acct, rows }],
        &ctx,
    );

    assert_eq!(
        rev.rows[0].state,
        RowState::Ready(ReadyKind::Bill {
            category: transport,
            suggestion: Some(SuggestionSource::BankCategory),
            is_refund: false,
        })
    );
    assert_ne!(rev.rows[0].state.category(), Some(gas_utility));
    assert!(matches!(rev.rows[1].state, RowState::ToReview(ReviewReason::ConflictingHistory { .. })));
    assert!(matches!(rev.rows[2].state, RowState::ToReview(ReviewReason::NeedsCategory { hint: None })));
    assert!(matches!(rev.rows[3].state, RowState::ToReview(ReviewReason::NeedsCategory { hint: None })));
    assert!(matches!(rev.rows[4].state, RowState::ToReview(ReviewReason::NeedsCategory { hint: None })));
    assert!(matches!(rev.rows[5].state, RowState::ToReview(ReviewReason::NeedsCategory { .. })));
    assert!(matches!(rev.rows[6].state, RowState::ToReview(ReviewReason::NeedsCategory { .. })));
    assert_eq!(rev.rows[7].state, RowState::Skipped(SkipReason::ZeroAmount));

    // Zero-amount row cannot be categorized or added.
    assert_eq!(
        rev.step(
            ReviewAction::SetCategory { row: rev.rows[7].id, category: other, remember_rule: false },
            &ctx
        ),
        Err(ReviewError::ZeroAmountRow)
    );

    // Even if Transport is archived, Chase "Gas" NEVER falls back to Gas utility.
    data.set_category_archived(transport, true);
    let dining = data.add_category("Dining", false);
    let ctx2 = ReviewContext { data: &data, source_accounts: &accounts, rules: &rules, handled: &[], today };
    rev.recompute(&ctx2);
    assert!(matches!(rev.rows[0].state, RowState::ToReview(ReviewReason::NeedsCategory { .. })));
    // And now that Dining exists, Food & Drink maps to Dining!
    assert_eq!(rev.rows[4].state.category(), Some(dining));
}

#[test]
fn tags_pays_debt_edit_payee_skip_restore_and_add_after_all() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let housing = cat_id(&data, "Housing");
    let groceries = cat_id(&data, "Groceries");

    // Existing tag spelling in book ("Reimbursable") should be reused by tags.rs.
    data.add_bill(BillInput {
        date: d(2026, 10, 1),
        category: groceries,
        amount: cents(1000),
        payee: "Prior".into(),
        note: String::new(),
        tags: vec!["Reimbursable".into()],
        debt: None,
    });

    let mortgage_id = AccountId(data.new_id());
    data.accounts.push(Account {
        id: mortgage_id,
        name: "Home Mortgage".into(),
        category: AccountCategory::Mortgage,
        archived: false,
        place: String::new(),
        tax: None,
        breakdown: None,
        credit_limit: None,
    });
    let card_liability_id = AccountId(data.new_id());
    data.accounts.push(Account {
        id: card_liability_id,
        name: "Visa".into(),
        category: AccountCategory::CreditCard,
        archived: false,
        place: String::new(),
        tax: None,
        breakdown: None,
        credit_limit: None,
    });

    let chk = SourceAccountId(1);
    let cc = SourceAccountId(2);
    let accounts = vec![
        SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layout: None },
        SourceAccount { id: cc, name: "Card".into(), kind: SourceKind::CreditCard, last_four: None, layout: None },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let mut rev = ImportReview::new(
        vec![
            FileInput {
                name: "chk.csv".into(),
                source_account: chk,
                rows: vec![
                    parsed(2, d(2026, 11, 5), "Cedar Mortgage", 264000, None, StatementKind::Unknown),
                    parsed(3, d(2026, 11, 15), "Payroll", -250000, None, StatementKind::Deposit),
                    parsed(4, d(2026, 11, 16), "Payment to Chase card ending in 4821", 50000, None, StatementKind::CardPayment),
                ],
            },
            FileInput {
                name: "cc.csv".into(),
                source_account: cc,
                rows: vec![
                    parsed(2, d(2026, 11, 10), "Shop A", 1200, Some("Groceries"), StatementKind::Purchase),
                    parsed(3, d(2026, 11, 11), "Shop A", -400, Some("Groceries"), StatementKind::Refund),
                ],
            },
        ],
        &ctx,
    );

    let mort_row = rev.rows[0].id;
    let dep_row = rev.rows[1].id;
    let card_pmt_row = rev.rows[2].id;
    let shop_row = rev.rows[3].id;
    let refund_row = rev.rows[4].id;

    // Tags work on purchases and refunds (single or multi-row), tidy and match existing spelling.
    rev.step(
        ReviewAction::SetTags {
            rows: vec![shop_row, refund_row],
            tags: vec!["  reimbursable ".into(), "trip  2026".into(), "REIMBURSABLE".into()],
        },
        &ctx,
    )
    .unwrap();
    assert_eq!(rev.row(shop_row).unwrap().decision.tags, vec!["Reimbursable", "trip 2026"]);
    assert_eq!(rev.row(refund_row).unwrap().decision.tags, vec!["Reimbursable", "trip 2026"]);

    rev.step(ReviewAction::AddTag { rows: vec![shop_row], tag: "shared".into() }, &ctx).unwrap();
    rev.step(ReviewAction::RemoveTag { rows: vec![refund_row], tag: "TRIP 2026".into() }, &ctx)
        .unwrap();
    assert_eq!(rev.row(shop_row).unwrap().decision.tags.len(), 3);
    assert_eq!(rev.row(refund_row).unwrap().decision.tags, vec!["Reimbursable"]);

    // Tags refused on income rows and when >40 chars.
    assert_eq!(
        rev.step(ReviewAction::SetTags { rows: vec![dep_row], tags: vec!["x".into()] }, &ctx),
        Err(ReviewError::TagsNotAllowedOnIncome)
    );
    assert!(matches!(
        rev.step(ReviewAction::AddTag { rows: vec![shop_row], tag: "a".repeat(41) }, &ctx),
        Err(ReviewError::InvalidTag(_))
    ));

    // Credit card refund can NEVER be confirmed as income.
    assert_eq!(
        rev.step(ReviewAction::ConfirmIncome { row: refund_row }, &ctx),
        Err(ReviewError::NotAnIncomeRow)
    );

    // Pays debt accepts active Mortgage, rejects CreditCard and income rows.
    rev.step(ReviewAction::SetCategory { row: mort_row, category: housing, remember_rule: false }, &ctx)
        .unwrap();
    rev.step(ReviewAction::SetDebt { row: mort_row, debt: Some(mortgage_id) }, &ctx).unwrap();
    assert_eq!(rev.row(mort_row).unwrap().decision.debt, Some(mortgage_id));
    assert_eq!(
        rev.step(ReviewAction::SetDebt { row: mort_row, debt: Some(card_liability_id) }, &ctx),
        Err(ReviewError::IneligibleDebt(card_liability_id))
    );
    assert_eq!(
        rev.step(ReviewAction::SetDebt { row: dep_row, debt: Some(mortgage_id) }, &ctx),
        Err(ReviewError::DebtNotAllowedOnIncome)
    );

    // Skip/Refuse income + Restore, and Skip + Restore on a bill.
    rev.step(ReviewAction::RefuseIncome { row: dep_row }, &ctx).unwrap();
    assert_eq!(rev.row(dep_row).unwrap().state, RowState::Skipped(SkipReason::UserSkipped));
    rev.step(ReviewAction::Restore { row: dep_row }, &ctx).unwrap();
    assert!(matches!(rev.row(dep_row).unwrap().state, RowState::ToReview(ReviewReason::Deposit { .. })));

    rev.step(ReviewAction::Skip { row: shop_row }, &ctx).unwrap();
    assert_eq!(rev.row(shop_row).unwrap().state, RowState::Skipped(SkipReason::UserSkipped));
    rev.step(ReviewAction::Restore { row: shop_row }, &ctx).unwrap();
    assert_eq!(rev.row(shop_row).unwrap().state.bucket(), RowBucket::Ready);

    // One-sided card payment can be added after all as a bill.
    assert!(matches!(
        rev.row(card_pmt_row).unwrap().state,
        RowState::Skipped(SkipReason::Transfer { counterpart: None, .. })
    ));
    rev.step(
        ReviewAction::AddSkippedAsBill { row: card_pmt_row, category: Some(housing) },
        &ctx,
    )
    .unwrap();
    assert_eq!(rev.row(card_pmt_row).unwrap().state.bucket(), RowBucket::Ready);

    // Edit payee updates merchant key and triggers rule/history matching.
    rev.step(ReviewAction::EditPayee { row: shop_row, payee: "  New  Name ".into() }, &ctx).unwrap();
    assert_eq!(rev.row(shop_row).unwrap().display_payee(), "New Name");
    assert_eq!(
        rev.step(ReviewAction::EditPayee { row: shop_row, payee: "   ".into() }, &ctx),
        Err(ReviewError::EmptyPayee)
    );

    // Plain serializable round-trip preserves ids, decisions, tags, debt, and states.
    let json = serde_json::to_string(&rev).unwrap();
    let roundtrip: ImportReview = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, rev);
}

#[test]
fn decisions_survive_recompute_and_flag_invalidations_when_book_changes() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let cat_a = data.add_category("Temp Cat", false);
    let cat_b = cat_id(&data, "Groceries");
    let loan_id = AccountId(data.new_id());
    data.accounts.push(Account {
        id: loan_id,
        name: "Car Loan".into(),
        category: AccountCategory::Loan,
        archived: false,
        place: String::new(),
        tax: None,
        breakdown: None,
        credit_limit: None,
    });
    let existing_bill = data.add_bill(BillInput {
        date: d(2026, 11, 10),
        category: cat_b,
        amount: cents(5500),
        payee: "Fiber".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });

    let acct = SourceAccountId(1);
    let accounts = vec![SourceAccount {
        id: acct,
        name: "Card".into(),
        kind: SourceKind::CreditCard,
        last_four: None,
        layout: None,
    }];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let mut rev = ImportReview::new(
        vec![FileInput {
            name: "f1.csv".into(),
            source_account: acct,
            rows: vec![
                parsed(2, d(2026, 11, 10), "Fiber", 5500, None, StatementKind::Purchase),
                parsed(3, d(2026, 11, 11), "Cat Row", 2200, None, StatementKind::Purchase),
                parsed(4, d(2026, 11, 12), "Loan Row", 40000, None, StatementKind::Purchase),
                parsed(5, d(2026, 11, 13), "Stable Row", 1500, None, StatementKind::Purchase),
            ],
        }],
        &ctx,
    );
    let r_dup = rev.rows[0].id;
    let r_cat = rev.rows[1].id;
    let r_loan = rev.rows[2].id;
    let r_stable = rev.rows[3].id;

    rev.step(ReviewAction::UseExistingBill { row: r_dup, bill: existing_bill }, &ctx).unwrap();
    rev.step(ReviewAction::SetCategory { row: r_cat, category: cat_a, remember_rule: false }, &ctx).unwrap();
    rev.step(ReviewAction::SetCategory { row: r_loan, category: cat_b, remember_rule: false }, &ctx).unwrap();
    rev.step(ReviewAction::SetDebt { row: r_loan, debt: Some(loan_id) }, &ctx).unwrap();
    rev.step(ReviewAction::SetCategory { row: r_stable, category: cat_b, remember_rule: false }, &ctx).unwrap();

    // Mutate book: delete existing_bill, archive cat_a, archive loan_id.
    data.delete_bill(existing_bill);
    data.set_category_archived(cat_a, true);
    data.accounts.iter_mut().find(|a| a.id == loan_id).unwrap().archived = true;

    let ctx2 = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    rev.recompute(&ctx2);

    assert!(matches!(
        rev.row(r_dup).unwrap().state,
        RowState::ToReview(ReviewReason::Invalidated { why: InvalidationReason::MatchedBillDeleted, .. })
    ));
    assert!(matches!(
        rev.row(r_cat).unwrap().state,
        RowState::ToReview(ReviewReason::Invalidated { why: InvalidationReason::CategoryArchived, .. })
    ));
    assert!(matches!(
        rev.row(r_loan).unwrap().state,
        RowState::ToReview(ReviewReason::Invalidated { why: InvalidationReason::DebtIneligible, .. })
    ));
    // Valid decision on Stable Row survives untouched!
    assert_eq!(rev.row(r_stable).unwrap().state.category(), Some(cat_b));

    // A brand-new matching bill added to the book re-flags a previously Ready row!
    let late_bill = data.add_bill(BillInput {
        date: d(2026, 11, 13),
        category: cat_b,
        amount: cents(1500),
        payee: "Stable Row".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let ctx_late = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    rev.recompute(&ctx_late);
    assert!(matches!(
        &rev.row(r_stable).unwrap().state,
        RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) if candidates[0].bill == late_bill
    ));
    data.delete_bill(late_bill);
    let ctx2 = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    rev.recompute(&ctx2);
    assert_eq!(rev.row(r_stable).unwrap().state.category(), Some(cat_b));

    // Adding a new file keeps r_stable's id and decision intact.
    let added_files: Vec<ImportFileId> = rev.add_files(
        vec![FileInput {
            name: "f2.csv".into(),
            source_account: acct,
            rows: vec![parsed(2, d(2026, 11, 14), "Extra", 837, None, StatementKind::Purchase)],
        }],
        &ctx2,
    );
    assert_eq!(added_files.len(), 1);
    assert_eq!(rev.row(r_stable).unwrap().state.category(), Some(cat_b));
    assert_eq!(rev.rows.len(), 5);

    // Removing the second file drops its row while preserving f1's rows and decisions.
    assert!(rev.remove_file(added_files[0], &ctx2));
    assert_eq!(rev.rows.len(), 4);
    assert_eq!(rev.row(r_stable).unwrap().state.category(), Some(cat_b));

    // Exercise public type signatures and constants used by PRs 3 and 4.
    assert_eq!(MATCH_WINDOW_DAYS, 5);
    assert_eq!(MAX_DUPLICATE_CANDIDATES, 25);
    let _file_ref: &ImportFile = &rev.files[0];
    let _row_ref: &ReviewRow = rev.row(r_stable).unwrap();
    let _row_id: ImportRowId = _row_ref.id;
    let _dec_ref: &RowDecision = &_row_ref.decision;
    assert_eq!(_dec_ref.action, Some(UserOutcome::Bill { category: cat_b }));
    let counts: StatusCounts = rev.counts(None);
    assert_eq!(counts.all, 4);
    let preview: PostingPreview = rev.posting_preview(&ctx2);
    let skipped: &SkippedBreakdown = &preview.skipped;
    assert_eq!(skipped.total(), 0);
    let groups: Vec<MerchantGroup> = rev.merchant_groups(&Default::default());
    assert!(!groups.is_empty());
    let _step: StepOutcome = rev
        .step(ReviewAction::SetPendingRule { key: "k".into(), payee: "K".into(), category: cat_b }, &ctx2)
        .unwrap();
    assert_eq!(_step.affected, 1);
    let _ = rev.step(ReviewAction::RemovePendingRule { key: "k".into() }, &ctx2).unwrap();
    let _fallback = ReviewFallback::NeedsCategory { hint: None };
    let _cand = BillCandidate {
        bill: existing_bill,
        date: today,
        payee: String::new(),
        category: cat_b,
        amount: cents(100),
    };
    let _ikey = IncomeCandidateKey::Receipt(crate::model::ReceiptId(1));
    let _sugg = CategorySuggestion::None { hint: None };
    assert!(!ReviewError::EmptyPayee.to_string().is_empty());
}
