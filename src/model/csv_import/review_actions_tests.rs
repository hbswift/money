//! Tests for category/debt suggestions, user actions (tags, Pays debt, edit payee, bulk skip,
//! bulk category, rule preservation, can_post), decision survival & invalidation, and serde.

use super::{
    BillCandidate, CategorySuggestion, FileInput, HandledOutcome, HandledRow, ImportFile,
    ImportFileId, ImportReview, ImportRowId, IncomeCandidateKey, InvalidationReason,
    MATCH_WINDOW_DAYS, MAX_DUPLICATE_CANDIDATES, MerchantGroup, MerchantRule, ParsedRow,
    PostingPreview, ReadyKind, ReviewAction, ReviewContext, ReviewError, ReviewReason, ReviewRow,
    RowDecision, RowIdentity, RowState, SkipReason, SkippedBreakdown, SourceAccount,
    SourceAccountId, SourceKind, StatementKind, StatusCounts, StepOutcome, SuggestionSource,
    UserOutcome,
};
use crate::model::Account;
use crate::model::AccountCategory;
use crate::model::AccountId;
use crate::model::BillId;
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
        layouts: Vec::new(),
    }];
    let rules = vec![
        MerchantRule { key: "archived rule shop".into(), payee: "Archived Rule Shop".into(), category: archived_cat },
        MerchantRule { key: "deleted rule shop".into(), payee: "Deleted Rule Shop".into(), category: CategoryId(99999) },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &rules, handled: &[], today };

    let rows = vec![
        parsed(2, d(2026, 11, 10), "Quill Fuel", 4200, Some("Gas"), StatementKind::Purchase),
        parsed(3, d(2026, 11, 11), "Corner Mart", 1500, Some("Groceries"), StatementKind::Purchase),
        parsed(4, d(2026, 11, 12), "Big Box", 5000, Some("Shopping"), StatementKind::Purchase),
        parsed(5, d(2026, 11, 13), "Utility Co", 8000, Some("Bills & Utilities"), StatementKind::Purchase),
        parsed(6, d(2026, 11, 14), "Bistro", 3500, Some("Food & Drink"), StatementKind::Purchase),
        parsed(7, d(2026, 11, 15), "Archived Rule Shop", 1900, None, StatementKind::Purchase),
        parsed(8, d(2026, 11, 16), "Deleted Rule Shop", 2100, None, StatementKind::Purchase),
        parsed(9, d(2026, 11, 17), "Zero Auth", 0, Some("Groceries"), StatementKind::Purchase),
    ];

    let mut rev = ImportReview::new(
        vec![FileInput { name: "chase.csv".into(), source_account: acct, rows, errors: vec![] }],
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
    assert!(matches!(
        rev.rows[1].state,
        RowState::ToReview { reason: ReviewReason::ConflictingHistory { .. }, changed: None }
    ));
    for i in 2..=6 {
        assert!(matches!(
            rev.rows[i].state,
            RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: None }, changed: None }
        ));
    }
    assert_eq!(rev.rows[7].state, RowState::Skipped(SkipReason::ZeroAmount));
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
    assert!(matches!(
        rev.rows[0].state,
        RowState::ToReview { reason: ReviewReason::NeedsCategory { .. }, .. }
    ));
    assert_eq!(rev.rows[4].state.category(), Some(dining));
}

#[test]
fn bulk_skip_bulk_category_rule_preservation_and_can_post_rules() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let groceries = cat_id(&data, "Groceries");
    let health = cat_id(&data, "Health");
    let other = cat_id(&data, "Other");
    let existing = data.add_bill(BillInput {
        date: d(2026, 11, 10),
        category: other,
        amount: cents(5500),
        payee: "Fiber".into(),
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
        layouts: Vec::new(),
    }];
    let handled = vec![HandledRow::new(
        RowIdentity {
            source_account: chk,
            date: d(2026, 11, 1),
            amount: cents(1200),
            description: "ALREADY IN".into(),
        },
        HandledOutcome::Bill(BillId(99)),
        d(2026, 11, 2),
    )];
    let ctx =
        ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &handled, today };

    let mut rev = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![
                parsed(2, d(2026, 11, 10), "Lantern", 1500, None, StatementKind::Unknown),
                parsed(3, d(2026, 11, 11), "Lantern", 2500, None, StatementKind::Unknown),
                parsed(4, d(2026, 11, 10), "Fiber", 5500, None, StatementKind::Unknown),
                parsed(5, d(2026, 11, 12), "Payroll", -90000, None, StatementKind::Deposit),
                parsed(6, d(2026, 11, 1), "Already In", 1200, None, StatementKind::Unknown),
                parsed(7, d(2026, 11, 13), "Broker 1", 6100, None, StatementKind::Unknown),
                parsed(8, d(2026, 11, 14), "Broker 2", 6100, None, StatementKind::Unknown),
            ], errors: vec![] }],
        &ctx,
    );
    let lan1 = rev.rows[0].id;
    let lan2 = rev.rows[1].id;
    let dup = rev.rows[2].id;
    let dep = rev.rows[3].id;
    let already = rev.rows[4].id;
    let brk1 = rev.rows[5].id;
    let brk2 = rev.rows[6].id;

    // Fix 4: Remember Lantern -> Other on lan1, then set lan2 to Groceries with remember_rule: false.
    // The pending rule for Lantern -> Other must NOT be deleted!
    rev.step(ReviewAction::SetCategory { row: lan1, category: other, remember_rule: true }, &ctx)
        .unwrap();
    rev.step(ReviewAction::SetCategory { row: lan2, category: groceries, remember_rule: false }, &ctx)
        .unwrap();
    assert_eq!(rev.pending_rules.len(), 1);
    assert_eq!(rev.pending_rules[0].category, other);

    // Fix 8: Bulk SetCategoryRows applies ONLY to category-review & Ready(Bill) rows, leaving
    // Compare (dup), Income? (dep), and Skipped (already) untouched and never dismissing dup!
    let bulk_cat = rev
        .step(
            ReviewAction::SetCategoryRows {
                rows: vec![lan1, brk1, dup, dep, already],
                category: health,
            },
            &ctx,
        )
        .unwrap();
    assert_eq!(bulk_cat, StepOutcome { affected: 2, skipped: 3 });
    assert_eq!(rev.row(lan1).unwrap().state.category(), Some(health));
    assert_eq!(rev.row(brk1).unwrap().state.category(), Some(health));
    assert!(matches!(
        rev.row(dup).unwrap().state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. }
    ));
    assert!(rev.row(dup).unwrap().decision.dismissed_bills.is_empty());
    assert!(matches!(
        rev.row(dep).unwrap().state,
        RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. }
    ));

    // Fix 8: Bulk Skip skips all non-skipped selected rows and counts already-skipped rows.
    let bulk_skip = rev
        .step(ReviewAction::Skip { rows: vec![brk1, brk2, dep, already] }, &ctx)
        .unwrap();
    assert_eq!(bulk_skip, StepOutcome { affected: 3, skipped: 1 });
    assert_eq!(rev.row(brk1).unwrap().state, RowState::Skipped(SkipReason::UserSkipped));
    assert_eq!(rev.row(brk2).unwrap().state, RowState::Skipped(SkipReason::UserSkipped));

    // Fix 3: can_post() is true when every row is Skip/UseExisting, false when all AlreadyImported
    // or empty or zero-amount.
    rev.step(ReviewAction::Skip { rows: vec![lan1, lan2] }, &ctx).unwrap();
    rev.step(ReviewAction::UseExistingBill { row: dup, bill: existing }, &ctx).unwrap();
    let preview = rev.posting_preview(&ctx);
    assert_eq!(preview.entries, 0);
    assert!(preview.all_resolved());
    assert!(preview.can_post());

    let only_already = ImportReview::new(
        vec![FileInput {
            name: "old.csv".into(),
            source_account: chk,
            rows: vec![parsed(2, d(2026, 11, 1), "Already In", 1200, None, StatementKind::Unknown)], errors: vec![] }],
        &ctx,
    );
    assert!(only_already.posting_preview(&ctx).all_resolved());
    assert!(!only_already.posting_preview(&ctx).can_post());

    let empty = ImportReview::new(vec![], &ctx);
    assert!(!empty.posting_preview(&ctx).can_post());
}

#[test]
fn tags_edit_payee_invalidation_serde_and_public_api_checks() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let temp_cat = data.add_category("Temp Cat", false);
    let groceries = cat_id(&data, "Groceries");
    data.add_bill(BillInput {
        date: d(2026, 10, 1),
        category: groceries,
        amount: cents(1000),
        payee: "Prior".into(),
        note: String::new(),
        tags: vec!["Reimbursable".into()],
        debt: None,
    });
    let loan_id = add_account(&mut data, "Car Loan", AccountCategory::Loan);
    let card_id = add_account(&mut data, "Visa", AccountCategory::CreditCard);
    let existing_bill = data.add_bill(BillInput {
        date: d(2026, 11, 10),
        category: groceries,
        amount: cents(5500),
        payee: "Fiber".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });

    let chk = SourceAccountId(1);
    let cc = SourceAccountId(2);
    let accounts = vec![
        SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() },
        SourceAccount { id: cc, name: "Card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let mut rev = ImportReview::new(
        vec![
            FileInput {
                name: "chk.csv".into(),
                source_account: chk,
                rows: vec![
                    parsed(2, d(2026, 11, 10), "Fiber", 5500, None, StatementKind::Unknown),
                    parsed(3, d(2026, 11, 15), "Payroll", -250000, None, StatementKind::Deposit),
                ], errors: vec![] },
            FileInput {
                name: "cc.csv".into(),
                source_account: cc,
                rows: vec![
                    parsed(2, d(2026, 11, 11), "Cat Row", 2200, None, StatementKind::Purchase),
                    parsed(3, d(2026, 11, 12), "Loan Row", 40000, None, StatementKind::Purchase),
                    parsed(4, d(2026, 11, 13), "Refund Row", -400, Some("Groceries"), StatementKind::Refund),
                ], errors: vec![] },
        ],
        &ctx,
    );
    let r_dup = rev.rows[0].id;
    let r_dep = rev.rows[1].id;
    let r_cat = rev.rows[2].id;
    let r_loan = rev.rows[3].id;
    let r_ref = rev.rows[4].id;

    // Tags tidy, spell-match book tags, work on bills & refunds, reject income & >40 chars.
    rev.step(
        ReviewAction::SetTags {
            rows: vec![r_cat, r_ref],
            tags: vec!["  reimbursable ".into(), "trip  2026".into()],
        },
        &ctx,
    )
    .unwrap();
    assert_eq!(rev.row(r_cat).unwrap().decision.tags, vec!["Reimbursable", "trip 2026"]);
    rev.step(ReviewAction::AddTag { rows: vec![r_cat], tag: "shared".into() }, &ctx).unwrap();
    rev.step(ReviewAction::RemoveTag { rows: vec![r_ref], tag: "TRIP 2026".into() }, &ctx).unwrap();
    assert_eq!(rev.row(r_ref).unwrap().decision.tags, vec!["Reimbursable"]);
    assert_eq!(
        rev.step(ReviewAction::SetTags { rows: vec![r_dep], tags: vec!["x".into()] }, &ctx),
        Err(ReviewError::TagsNotAllowedOnIncome)
    );
    assert!(matches!(
        rev.step(ReviewAction::AddTag { rows: vec![r_cat], tag: "a".repeat(41) }, &ctx),
        Err(ReviewError::InvalidTag(_))
    ));
    assert_eq!(
        rev.step(ReviewAction::ConfirmIncome { row: r_ref }, &ctx),
        Err(ReviewError::NotAnIncomeRow)
    );
    assert_eq!(
        rev.step(ReviewAction::SetDebt { row: r_loan, debt: Some(card_id) }, &ctx),
        Err(ReviewError::IneligibleDebt(card_id))
    );
    assert_eq!(
        rev.step(ReviewAction::SetDebt { row: r_dep, debt: Some(loan_id) }, &ctx),
        Err(ReviewError::DebtNotAllowedOnIncome)
    );

    rev.step(ReviewAction::UseExistingBill { row: r_dup, bill: existing_bill }, &ctx).unwrap();
    rev.step(ReviewAction::SetCategory { row: r_cat, category: temp_cat, remember_rule: false }, &ctx).unwrap();
    rev.step(ReviewAction::SetCategory { row: r_loan, category: groceries, remember_rule: false }, &ctx).unwrap();
    rev.step(ReviewAction::SetDebt { row: r_loan, debt: Some(loan_id) }, &ctx).unwrap();
    rev.step(ReviewAction::EditPayee { row: r_ref, payee: "  New  Name ".into() }, &ctx).unwrap();
    assert_eq!(rev.display_payee(rev.row(r_ref).unwrap()), "New Name");
    assert_eq!(
        rev.step(ReviewAction::EditPayee { row: r_ref, payee: "   ".into() }, &ctx),
        Err(ReviewError::EmptyPayee)
    );
    rev.step(ReviewAction::RefuseIncome { row: r_dep }, &ctx).unwrap();
    rev.step(ReviewAction::Restore { row: r_dep }, &ctx).unwrap();

    // Serde round-trip before book mutations: derived state is omitted from JSON and rebuilt on recompute.
    let json = serde_json::to_string(&rev).unwrap();
    assert!(!json.contains("\"state\""), "derived state must not be serialized: {json}");
    assert!(!json.contains("\"candidates\""), "candidate bills must not be serialized: {json}");
    let mut restored: ImportReview = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, rev);
    restored.normalize();
    restored.recompute(&ctx);
    assert_eq!(restored.counts(None), rev.counts(None));
    assert_eq!(restored.posting_preview(&ctx), rev.posting_preview(&ctx));

    // Mutate book: delete existing_bill, archive temp_cat, archive loan_id.
    data.delete_bill(existing_bill);
    data.set_category_archived(temp_cat, true);
    data.accounts.iter_mut().find(|a| a.id == loan_id).unwrap().archived = true;
    let ctx2 = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    rev.recompute(&ctx2);

    assert!(matches!(
        rev.row(r_dup).unwrap().state,
        RowState::ToReview { changed: Some(InvalidationReason::MatchedBillDeleted), .. }
    ));
    assert!(matches!(
        rev.row(r_cat).unwrap().state,
        RowState::ToReview { changed: Some(InvalidationReason::CategoryArchived), .. }
    ));
    assert!(matches!(
        rev.row(r_loan).unwrap().state,
        RowState::ToReview { changed: Some(InvalidationReason::DebtIneligible), .. }
    ));

    // File add/remove & remaining public API checks.
    let added: Vec<ImportFileId> = rev.add_files(
        vec![FileInput {
            name: "extra.csv".into(),
            source_account: cc,
            rows: vec![parsed(2, d(2026, 11, 14), "Extra", 837, None, StatementKind::Purchase)], errors: vec![] }],
        &ctx2,
    );
    assert!(rev.remove_file(added[0], &ctx2));
    assert_eq!(MATCH_WINDOW_DAYS, 5);
    assert_eq!(MAX_DUPLICATE_CANDIDATES, 25);
    let _f: &ImportFile = &rev.files[0];
    let _r: &ReviewRow = rev.row(r_ref).unwrap();
    let _id: ImportRowId = _r.id;
    let _d: &RowDecision = &_r.decision;
    let _u = UserOutcome::Skip;
    let _c: StatusCounts = rev.counts(None);
    let _p: PostingPreview = rev.posting_preview(&ctx2);
    let _s: &SkippedBreakdown = &_p.skipped;
    let _g: Vec<MerchantGroup> = rev.merchant_groups(&Default::default());
    let _ = rev
        .step(ReviewAction::SetPendingRule { key: "k".into(), payee: "K".into(), category: groceries }, &ctx2)
        .unwrap();
    let _ = rev.step(ReviewAction::RemovePendingRule { key: "k".into() }, &ctx2).unwrap();
    let _cand = BillCandidate { bill: existing_bill, date: today, payee: String::new(), category: groceries, amount: cents(100) };
    let _ikey = IncomeCandidateKey::Receipt(crate::model::ReceiptId(1));
    let _sugg = CategorySuggestion::None { hint: None };
    assert!(!ReviewError::EmptyPayee.to_string().is_empty());
}
