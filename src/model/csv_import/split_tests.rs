use super::*;
use crate::books::crypt::{Cost, Lock};
use crate::books::folder::{Access, book_path, read_with};
use crate::books::write::{to_bytes, write_with};
use crate::model::expenses::BillInput;
use crate::model::splits::SplitLine;
use crate::model::{CategoryId, Data, Date, Money};
use crate::testutil::TempDir;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cat(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn sample_parsed(date: Date, payee: &str, amount_cents: i64, line: usize) -> ParsedRow {
    ParsedRow {
        line,
        date,
        original_description: payee.to_uppercase(),
        payee: payee.to_owned(),
        amount: Money::from_cents(amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    }
}

fn setup_book() -> (Data, SourceAccountId, CategoryId, CategoryId) {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat(&data, "Groceries");
    let acct = data.add_source_account(
        "Chase card",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    (data, acct, groceries, household)
}

#[test]
fn unfinished_split_persists_in_draft_plain_and_encrypted_then_posts_and_reimports_cleanly() {
    let (mut data, acct, groceries, household) = setup_book();
    let today = d(2026, 11, 20);
    let file_input = FileInput {
        name: "chase.csv".into(),
        source_account: acct,
        rows: vec![sample_parsed(d(2026, 11, 16), "Costco", 12_000, 2)],
        errors: Vec::new(),
    };
    data.start_or_add_import_draft(vec![file_input.clone()], today);
    let row_id = data.import.draft.as_ref().unwrap().rows[0].id;

    // Start an unfinished split ($85 Groceries, $35 left unassigned).
    data.step_import_draft(
        ReviewAction::SetSplit {
            row: row_id,
            lines: vec![
                DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(85)) },
                DraftSplitLine { category: Some(household), amount: None },
            ],
        },
        today,
    )
    .unwrap();

    // Row stays ToReview with Mismatch remaining $35 and cannot post.
    let row_state = data.import.draft.as_ref().unwrap().row(row_id).unwrap().state.clone();
    assert_eq!(row_state.bucket(), RowBucket::ToReview);
    assert_eq!(row_state.label(), "Finish split");
    assert_eq!(
        row_state,
        RowState::ToReview {
            reason: ReviewReason::IncompleteSplit { issue: SplitIssue::Mismatch { remaining: Money::from_units(35) } },
            changed: None,
        }
    );
    let conf = data.import_post_confirmation(today).unwrap();
    assert!(!conf.preview.can_post());
    assert!(matches!(data.post_import_draft(today, &conf), Ok(PostResult::NeedsReview(_))));

    // Round-trip plain AND encrypted books with the unfinished draft.
    let plain_bytes = to_bytes(&data).unwrap();
    let mut reopened = crate::books::folder::parse(&plain_bytes).unwrap();
    reopened.recompute_import_draft(today);
    assert_eq!(reopened.import.draft.as_ref().unwrap().row(row_id).unwrap().state, row_state);

    let dir = TempDir::new("split-draft-enc");
    let path = book_path(&dir.0, "Home");
    let lock = Lock::with_cost("example only", Cost::TEST).unwrap();
    write_with(&path, &data, Some(&lock)).unwrap();
    let (mut dec, _) = read_with(&path, Access::Password("example only")).unwrap();
    dec.recompute_import_draft(today);
    assert_eq!(dec.import.draft.as_ref().unwrap().row(row_id).unwrap().state, row_state);

    // Finish the split on the reopened book ($85 + $35 = $120).
    reopened
        .step_import_draft(
            ReviewAction::SetSplit {
                row: row_id,
                lines: vec![
                    DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(85)) },
                    DraftSplitLine { category: Some(household), amount: Some(Money::from_units(35)) },
                ],
            },
            today,
        )
        .unwrap();
    let ready_row = reopened.import.draft.as_ref().unwrap().row(row_id).unwrap();
    assert_eq!(ready_row.state.bucket(), RowBucket::Ready);
    assert_eq!(ready_row.state.label(), "Split");
    assert!(reopened.import.draft.as_ref().unwrap().pending_rules.is_empty(), "split never saves a rule");

    // Post the draft: creates ONE $120 split bill.
    let conf = reopened.import_post_confirmation(today).unwrap();
    assert!(conf.preview.can_post());
    assert_eq!(conf.preview.bills, 1);
    assert_eq!(conf.preview.spending_added, Money::from_units(120));
    let PostResult::Posted(out) = reopened.post_import_draft(today, &conf).unwrap() else {
        panic!("expected post");
    };
    assert_eq!(out.bills, 1);
    assert_eq!(reopened.bills.len(), 1);
    let bill = &reopened.bills[0];
    assert_eq!(bill.amount, Money::from_units(120));
    assert_eq!(bill.category, groceries);
    assert_eq!(bill.splits, vec![
        SplitLine { category: groceries, amount: Money::from_units(85) },
        SplitLine { category: household, amount: Money::from_units(35) },
    ]);

    // Re-importing the exact same CSV file skips it as AlreadyImported (nothing new).
    reopened.start_or_add_import_draft(vec![file_input], today);
    let re = &reopened.import.draft.as_ref().unwrap().rows[0];
    assert!(matches!(re.state, RowState::Skipped(SkipReason::AlreadyImported { .. })));
    assert!(!reopened.import_post_confirmation(today).unwrap().preview.can_post());
}

#[test]
fn duplicate_matching_matches_single_statement_row_against_posted_split_bill() {
    let (mut data, acct, groceries, household) = setup_book();
    let today = d(2026, 11, 20);
    let bid = data.add_bill(BillInput {
        date: d(2026, 11, 16),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ],
    });
    // One $120 statement row matches the existing $120 split bill.
    data.start_or_add_import_draft(
        vec![FileInput {
            name: "chase.csv".into(),
            source_account: acct,
            rows: vec![sample_parsed(d(2026, 11, 16), "Costco", 12_000, 2)],
            errors: Vec::new(),
        }],
        today,
    );
    let row = &data.import.draft.as_ref().unwrap().rows[0];
    match &row.state {
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            assert_eq!(candidates.len(), 1);
            assert_eq!(candidates[0].bill, bid);
            assert_eq!(candidates[0].amount, Money::from_units(120));
        }
        other => panic!("expected duplicate match, got {other:?}"),
    }
}

#[test]
fn refund_split_and_category_lifecycle_and_bulk_protection_in_csv_review() {
    let (mut data, acct, groceries, household) = setup_book();
    let health = cat(&data, "Health");
    let today = d(2026, 11, 20);
    data.start_or_add_import_draft(
        vec![FileInput {
            name: "chase.csv".into(),
            source_account: acct,
            rows: vec![
                ParsedRow {
                    line: 2,
                    date: d(2026, 11, 15),
                    original_description: "COSTCO RETURN".into(),
                    payee: "Costco".into(),
                    amount: Money::from_units(-120),
                    bank_category: None,
                    statement_kind: StatementKind::Refund,
                },
                sample_parsed(d(2026, 11, 16), "Corner Shop", 2_500, 3),
            ],
            errors: Vec::new(),
        }],
        today,
    );
    let refund_id = data.import.draft.as_ref().unwrap().rows[0].id;
    let plain_id = data.import.draft.as_ref().unwrap().rows[1].id;

    // Split the -$120 refund across Groceries (-$85) and Household (-$35).
    data.step_import_draft(
        ReviewAction::SetSplit {
            row: refund_id,
            lines: vec![
                DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(-85)) },
                DraftSplitLine { category: Some(household), amount: Some(Money::from_units(-35)) },
            ],
        },
        today,
    )
    .unwrap();
    assert_eq!(data.import.draft.as_ref().unwrap().row(refund_id).unwrap().state.bucket(), RowBucket::Ready);

    // Bulk SetCategoryRows leaves the split row untouched while categorizing the plain row.
    let out = data
        .step_import_draft(ReviewAction::SetCategoryRows { rows: vec![refund_id, plain_id], category: health }, today)
        .unwrap();
    assert_eq!(out.affected, 1);
    assert_eq!(out.skipped, 1);
    assert_eq!(data.import.draft.as_ref().unwrap().row(refund_id).unwrap().state.splits().len(), 2);

    // Archiving Household invalidates the split row.
    data.set_category_archived(household, true);
    data.recompute_import_draft(today);
    assert_eq!(
        data.import.draft.as_ref().unwrap().row(refund_id).unwrap().state,
        RowState::ToReview {
            reason: ReviewReason::IncompleteSplit { issue: SplitIssue::MissingCategory },
            changed: Some(InvalidationReason::CategoryArchived),
        }
    );

    // Restoring Household returns the draft split back to Ready with both lines intact.
    data.set_category_archived(household, false);
    data.recompute_import_draft(today);
    let row = data.import.draft.as_ref().unwrap().row(refund_id).unwrap();
    assert_eq!(row.state.bucket(), RowBucket::Ready);
    assert_eq!(row.state.splits().len(), 2);
}

#[test]
fn split_bills_are_excluded_from_past_payee_category_suggestions() {
    let (mut data, acct, groceries, household) = setup_book();
    let today = d(2026, 11, 20);

    // Costco has two ordinary Groceries bills and one split bill (Groceries + Household).
    // The split bill must NOT turn later Costco rows into a ConflictingHistory review item.
    for day in [2, 9] {
        data.add_bill(BillInput {
            date: d(2026, 11, day),
            category: groceries,
            amount: Money::from_units(60),
            payee: "Costco".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None,
            splits: Vec::new(),
        });
    }
    data.add_bill(BillInput {
        date: d(2026, 11, 14),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ],
    });

    // Target has ONLY split bills: later Target rows get no past-payee suggestion (and no conflict).
    data.add_bill(BillInput {
        date: d(2026, 11, 12),
        category: groceries,
        amount: Money::from_units(90),
        payee: "Target".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(50) },
            SplitLine { category: household, amount: Money::from_units(40) },
        ],
    });

    data.start_or_add_import_draft(
        vec![FileInput {
            name: "chase.csv".into(),
            source_account: acct,
            rows: vec![
                sample_parsed(d(2026, 11, 19), "Costco", 7_500, 2),
                sample_parsed(d(2026, 11, 19), "Target", 4_500, 3),
            ],
            errors: Vec::new(),
        }],
        today,
    );
    let draft = data.import.draft.as_ref().unwrap();
    assert_eq!(
        draft.rows[0].state,
        RowState::Ready(ReadyKind::Bill {
            category: groceries,
            splits: Vec::new(),
            suggestion: Some(SuggestionSource::PastPayee),
            is_refund: false,
        })
    );
    assert_eq!(
        draft.rows[1].state,
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: None }, changed: None }
    );
}

#[test]
fn add_separately_preserves_split_and_invalid_debt_protects_split_from_merchant_apply() {
    let (mut data, _, groceries, household) = setup_book();
    let health = cat(&data, "Health");
    let checking = data.add_source_account(
        "Checking",
        SourceKind::Checking,
        Some("1001".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseChecking)),
    );
    let loan = data.add_account("Car Loan", crate::model::AccountCategory::Loan);
    let today = d(2026, 11, 20);

    // Existing merchant rule for Costco -> Groceries to ensure Add separately doesn't silently
    // drop the split into a single-category rule match.
    data.import.rules.push(MerchantRule { key: "costco".into(), payee: "Costco".into(), category: groceries });

    data.start_or_add_import_draft(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: checking,
            rows: vec![
                sample_parsed(d(2026, 11, 16), "Costco", 12_000, 2),
                sample_parsed(d(2026, 11, 17), "Costco", 5_000, 3),
                ParsedRow {
                    line: 4,
                    date: d(2026, 11, 18),
                    original_description: "STORE REFUND".into(),
                    payee: "Store".into(),
                    amount: Money::from_units(-60),
                    bank_category: None,
                    statement_kind: StatementKind::Deposit,
                },
            ],
            errors: Vec::new(),
        }],
        today,
    );
    let split_id = data.import.draft.as_ref().unwrap().rows[0].id;
    let other_id = data.import.draft.as_ref().unwrap().rows[1].id;
    let refund_id = data.import.draft.as_ref().unwrap().rows[2].id;

    // 1. Save an unfinished split on row 1 ($85 Groceries, Household blank), then add a matching
    // $120 bill to trigger PossibleDuplicate; Add separately must preserve the unfinished split!
    data.step_import_draft(
        ReviewAction::SetSplit {
            row: split_id,
            lines: vec![
                DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(85)) },
                DraftSplitLine { category: Some(household), amount: None },
            ],
        },
        today,
    ).unwrap();
    data.add_bill(BillInput {
        date: d(2026, 11, 16), category: groceries, amount: Money::from_units(120),
        payee: "Other".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
    });
    data.recompute_import_draft(today);
    assert!(matches!(
        data.import.draft.as_ref().unwrap().row(split_id).unwrap().state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. }
    ));
    data.step_import_draft(ReviewAction::AddSeparately { row: split_id }, today).unwrap();
    let after_sep = data.import.draft.as_ref().unwrap().row(split_id).unwrap();
    assert!(matches!(after_sep.decision.action, Some(UserOutcome::Split { .. })));
    assert_eq!(after_sep.state.bucket(), RowBucket::ToReview);
    assert_eq!(after_sep.state.label(), "Finish split");
    // Undoing Add separately returns to PossibleDuplicate without losing the unfinished split,
    // so a second Add separately still restores the unfinished split!
    data.step_import_draft(ReviewAction::Restore { row: split_id }, today).unwrap();
    assert!(matches!(
        data.import.draft.as_ref().unwrap().row(split_id).unwrap().state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. }
    ));
    data.step_import_draft(ReviewAction::AddSeparately { row: split_id }, today).unwrap();
    let after_sep2 = data.import.draft.as_ref().unwrap().row(split_id).unwrap();
    assert!(matches!(after_sep2.decision.action, Some(UserOutcome::Split { .. })));
    assert_eq!(after_sep2.state.label(), "Finish split");

    // 2. Finish split on row 1 and link Pays debt to loan; then archive loan. Row 1 returns to
    // ToReview for debt, MUST NOT appear in matching_merchant_rows for row 2, and applying a
    // category to Costco in view must NOT overwrite row 1's split!
    data.step_import_draft(
        ReviewAction::SetSplit {
            row: split_id,
            lines: vec![
                DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(85)) },
                DraftSplitLine { category: Some(household), amount: Some(Money::from_units(35)) },
            ],
        },
        today,
    ).unwrap();
    data.step_import_draft(ReviewAction::SetDebt { row: split_id, debt: Some(loan) }, today).unwrap();
    data.import.rules.clear();
    data.accounts.iter_mut().find(|a| a.id == loan).unwrap().archived = true;
    data.recompute_import_draft(today);
    let draft = data.import.draft.as_ref().unwrap();
    assert!(!draft.matching_merchant_rows(other_id, &ReviewFilter::default()).contains(&split_id));
    data.step_import_draft(
        ReviewAction::ApplyCategoryToMerchant {
            row: other_id,
            category: health,
            filter: ReviewFilter::default(),
            remember_rule: false,
        },
        today,
    ).unwrap();
    assert!(matches!(
        data.import.draft.as_ref().unwrap().row(split_id).unwrap().decision.action,
        Some(UserOutcome::Split { .. })
    ));

    // 3. Checking deposit converted to refund, split, then Remove split -> stays refund review,
    // never bounces back to Income?.
    data.step_import_draft(ReviewAction::AddSkippedAsBill { row: refund_id, category: None }, today).unwrap();
    data.step_import_draft(
        ReviewAction::SetSplit {
            row: refund_id,
            lines: vec![
                DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(-40)) },
                DraftSplitLine { category: Some(household), amount: Some(Money::from_units(-20)) },
            ],
        },
        today,
    ).unwrap();
    data.step_import_draft(ReviewAction::ClearSplit { row: refund_id }, today).unwrap();
    let cleared = data.import.draft.as_ref().unwrap().row(refund_id).unwrap();
    assert!(matches!(
        cleared.state,
        RowState::ToReview { reason: ReviewReason::NeedsCategory { .. }, .. }
    ));

    // 4. A split row invalidated by RowNowAlreadyImported can be re-saved via SetSplit to
    // override and return to Ready.
    let parsed_split = data.import.draft.as_ref().unwrap().parsed(
        data.import.draft.as_ref().unwrap().row(split_id).unwrap()
    ).unwrap().clone();
    data.step_import_draft(ReviewAction::SetDebt { row: split_id, debt: None }, today).unwrap();
    data.import.handled.push(HandledRow {
        source_account: checking,
        date: parsed_split.date,
        amount: parsed_split.amount,
        description: parsed_split.original_description.clone(),
        outcome: HandledOutcome::Skipped,
        handled_on: today,
    });
    data.recompute_import_draft(today);
    assert!(matches!(
        data.import.draft.as_ref().unwrap().row(split_id).unwrap().state,
        RowState::ToReview { changed: Some(InvalidationReason::RowNowAlreadyImported), .. }
    ));
    data.step_import_draft(
        ReviewAction::SetSplit {
            row: split_id,
            lines: vec![
                DraftSplitLine { category: Some(groceries), amount: Some(Money::from_units(85)) },
                DraftSplitLine { category: Some(household), amount: Some(Money::from_units(35)) },
            ],
        },
        today,
    ).unwrap();
    assert_eq!(data.import.draft.as_ref().unwrap().row(split_id).unwrap().state.bucket(), RowBucket::Ready);
}
