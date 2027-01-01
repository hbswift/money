//! Tests for deposits against scheduled income (before/after recording, held matches),
//! unpaired transfers, adding skipped rows as income, source-account suggestions, and 5,000-row
//! scale/merchant-group performance.

use super::{
    AccountLayout, BuiltinLayout, DetectedLayout, FileInput, HandledOutcome, HandledRow,
    ImportReview, IncomeCandidate, InvalidationReason, ParsedRow, ReadyKind, ReviewAction,
    ReviewContext, ReviewFilter, ReviewReason, RowIdentity, RowState, SkipReason, SourceAccount,
    SourceAccountId, SourceAccountSuggestion, SourceKind, StatementKind, parse_builtin, read_csv,
    suggest_source_account_for_table,
};
use crate::model::BillId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::Date;
use crate::model::Money;
use crate::model::expenses::BillInput;
use crate::model::income::ReceiptInput;
use crate::model::schedules::Cadence;
use crate::model::schedules::ScheduleInput;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn checking_account(id: u64) -> SourceAccount {
    SourceAccount {
        id: SourceAccountId(id),
        name: format!("Checking {id}"),
        kind: SourceKind::Checking,
        last_four: None,
        layouts: Vec::new(),
    }
}

#[test]
fn scheduled_paycheck_before_and_after_recording_and_held_matches() {
    let mut data = Data::new_file();
    let chk = SourceAccountId(1);
    let accounts = vec![checking_account(1)];

    let (sched_id, _) = data.create_income_schedule(
        ScheduleInput {
            source: "Northstar Studio".into(),
            amount: cents(284281),
            cadence: Cadence::EveryTwoWeeks,
            first_date: d(2026, 11, 20),
            end_date: None,
            pay_link: None,
        },
        d(2026, 11, 19),
        false,
        false,
    );

    let deposit = ParsedRow {
        line: 2,
        date: d(2026, 11, 19),
        payee: "Northstar Studio".into(),
        original_description: "NORTHSTAR STUDIO PAYROLL".into(),
        amount: cents(-284281),
        bank_category: None,
        statement_kind: StatementKind::Deposit,
    };

    let ctx_before = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &[],
        today: d(2026, 11, 19),
    };
    let mut review = ImportReview::new(
        vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: vec![deposit.clone()], errors: vec![] }],
        &ctx_before,
    );
    let row_id = review.rows[0].id;
    assert!(matches!(
        &review.rows[0].state,
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, changed: None }
            if matches!(
                matches.first(),
                Some(IncomeCandidate::UpcomingSchedule { schedule, nominal, .. })
                    if *schedule == sched_id && *nominal == d(2026, 11, 20)
            )
    ));

    review
        .step(
            ReviewAction::UseScheduledIncome {
                row: row_id,
                schedule: sched_id,
                nominal: d(2026, 11, 20),
            },
            &ctx_before,
        )
        .unwrap();
    assert_eq!(review.row(row_id).unwrap().state.label(), "In book");
    assert_eq!(review.posting_preview(&ctx_before).income_added, Money::ZERO);
    // Fix 3: all rows resolved as UseScheduledIncome -> can_post() MUST be true to remember decision.
    assert!(review.posting_preview(&ctx_before).can_post());

    let due = data.process_due_schedules(d(2026, 11, 20));
    assert_eq!(due.recorded.len(), 1);
    let rec_id = due.recorded[0];
    let ctx_after = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &[],
        today: d(2026, 11, 20),
    };

    review.recompute(&ctx_after);
    assert_eq!(
        review.row(row_id).unwrap().state,
        RowState::Skipped(SkipReason::MatchedExistingReceipt(rec_id))
    );

    // Two deposits matching one receipt: both show it, and claiming it on one clears it on the other.
    let mut deposit2 = deposit.clone();
    deposit2.line = 3;
    deposit2.date = d(2026, 11, 20);
    let mut fresh = ImportReview::new(
        vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: vec![deposit, deposit2], errors: vec![] }],
        &ctx_after,
    );
    let d1 = fresh.rows[0].id;
    let d2 = fresh.rows[1].id;
    for id in [d1, d2] {
        assert!(matches!(
            &fresh.row(id).unwrap().state,
            RowState::ToReview { reason: ReviewReason::Deposit { matches }, changed: None }
                if matches!(matches.first(), Some(IncomeCandidate::Receipt { id, scheduled: true, .. }) if *id == rec_id)
        ));
    }
    fresh.step(ReviewAction::UseExistingReceipt { row: d1, receipt: rec_id }, &ctx_after).unwrap();
    assert!(matches!(
        &fresh.row(d2).unwrap().state,
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, changed: None } if matches.is_empty()
    ));

    // Deleting that matched receipt returns d1 to ToReview { changed: Some(MatchedReceiptDeleted) }.
    data.delete_receipt(rec_id);
    let ctx_deleted = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &[],
        today: d(2026, 11, 20),
    };
    fresh.recompute(&ctx_deleted);
    assert!(matches!(
        fresh.row(d1).unwrap().state,
        RowState::ToReview {
            reason: ReviewReason::Deposit { .. },
            changed: Some(InvalidationReason::MatchedReceiptDeleted),
        }
    ));

    // Held schedule match (PendingMatch) also shows up as HeldScheduleMatch.
    let mut data_held = Data::new_file();
    data_held.add_receipt(ReceiptInput {
        date: d(2026, 11, 20),
        amount: cents(150000),
        source: "Side Co".into(),
        note: String::new(),
    });
    let (held_sched, due_held) = data_held.create_income_schedule(
        ScheduleInput {
            source: "Side Co".into(),
            amount: cents(155000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: d(2026, 11, 20),
            end_date: None,
            pay_link: None,
        },
        d(2026, 11, 20),
        false,
        false,
    );
    assert_eq!(due_held.new_pending, 1);
    let ctx_held = ReviewContext {
        data: &data_held,
        source_accounts: &accounts,
        rules: &[],
        handled: &[],
        today: d(2026, 11, 20),
    };
    let held_dep = ParsedRow {
        line: 2,
        date: d(2026, 11, 20),
        payee: "Side Co".into(),
        original_description: "SIDE CO PAY".into(),
        amount: cents(-155000),
        bank_category: None,
        statement_kind: StatementKind::Deposit,
    };
    let rev_held = ImportReview::new(
        vec![FileInput { name: "h.csv".into(), source_account: chk, rows: vec![held_dep], errors: vec![] }],
        &ctx_held,
    );
    assert!(matches!(
        &rev_held.rows[0].state,
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, changed: None }
            if matches!(
                matches.first(),
                Some(IncomeCandidate::HeldScheduleMatch { schedule, nominal, .. })
                    if *schedule == held_sched && *nominal == d(2026, 11, 20)
            )
    ));
}

#[test]
fn unpaired_transfer_stays_to_review_and_skipped_inflow_can_be_added_as_income() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let chk = SourceAccountId(1);
    let sav = SourceAccountId(2);
    let accounts = vec![
        checking_account(1),
        SourceAccount {
            id: sav,
            name: "Savings".into(),
            kind: SourceKind::Savings,
            last_four: None,
            layouts: Vec::new(),
        },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let rev_unpaired = ImportReview::new(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk,
            rows: vec![ParsedRow {
                line: 2,
                date: d(2026, 11, 11),
                payee: "Transfer To External".into(),
                original_description: "TRANSFER TO EXTERNAL".into(),
                amount: cents(30000),
                bank_category: None,
                statement_kind: StatementKind::Transfer,
            }], errors: vec![] }],
        &ctx,
    );
    assert_eq!(
        rev_unpaired.rows[0].state,
        RowState::ToReview { reason: ReviewReason::UnclearTransfer, changed: None }
    );

    let mut rev_pair = ImportReview::new(
        vec![
            FileInput {
                name: "chk.csv".into(),
                source_account: chk,
                rows: vec![ParsedRow {
                    line: 2,
                    date: d(2026, 11, 11),
                    payee: "Transfer To Savings".into(),
                    original_description: "TRANSFER TO SAVINGS".into(),
                    amount: cents(30000),
                    bank_category: None,
                    statement_kind: StatementKind::Transfer,
                }], errors: vec![] },
            FileInput {
                name: "sav.csv".into(),
                source_account: sav,
                rows: vec![ParsedRow {
                    line: 2,
                    date: d(2026, 11, 11),
                    payee: "Transfer From Checking".into(),
                    original_description: "TRANSFER FROM CHECKING".into(),
                    amount: cents(-30000),
                    bank_category: None,
                    statement_kind: StatementKind::Transfer,
                }], errors: vec![] },
        ],
        &ctx,
    );
    let sav_id = rev_pair.rows[1].id;
    assert!(matches!(
        rev_pair.row(sav_id).unwrap().state,
        RowState::Skipped(SkipReason::Transfer { counterpart: Some(_), .. })
    ));
    rev_pair.step(ReviewAction::AddSkippedAsIncome { row: sav_id }, &ctx).unwrap();
    assert_eq!(rev_pair.row(sav_id).unwrap().state, RowState::Ready(ReadyKind::Income));
}

#[test]
fn suggests_source_accounts_from_filename_overlap_and_layout() {
    let a1 = SourceAccountId(1);
    let a2 = SourceAccountId(2);
    let a3 = SourceAccountId(3);
    let accounts = vec![
        SourceAccount { id: a1, name: "Chase card".into(), kind: SourceKind::CreditCard, last_four: Some("4821".into()), layouts: vec![AccountLayout::Builtin(BuiltinLayout::ChaseCredit)] },
        SourceAccount { id: a2, name: "Amex card".into(), kind: SourceKind::CreditCard, last_four: Some("3102".into()), layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)] },
        SourceAccount { id: a3, name: "Chase checking".into(), kind: SourceKind::Checking, last_four: Some("9012".into()), layouts: vec![AccountLayout::Builtin(BuiltinLayout::ChaseChecking)] },
    ];
    let cc_det = DetectedLayout::Builtin(BuiltinLayout::ChaseCredit);
    let chk_det = DetectedLayout::Builtin(BuiltinLayout::ChaseChecking);
    let amex_det = DetectedLayout::Builtin(BuiltinLayout::AmexCredit);

    assert_eq!(suggest_source_account_for_table(&accounts, &[], &[], "Chase4821_Activity20261031.CSV", Some(&cc_det), &[], None), SourceAccountSuggestion::Matched(a1));
    // Checking file with same last four digits as a credit card must NEVER match the card.
    assert_eq!(suggest_source_account_for_table(&accounts, &[], &[], "Chase4821_Activity20261031.CSV", Some(&chk_det), &[], None), SourceAccountSuggestion::None);
    assert_eq!(suggest_source_account_for_table(&accounts, &[], &[], "activity.csv", Some(&amex_det), &[], None), SourceAccountSuggestion::NeedsConfirmation(a2));
    // A file name with digits that no existing account has must never fall back to another card.
    assert_eq!(suggest_source_account_for_table(&accounts, &[], &[], "Chase9999_Activity20261031.CSV", Some(&cc_det), &[], None), SourceAccountSuggestion::None);

    let a4 = SourceAccountId(4);
    let mut with_two_amex = accounts.clone();
    with_two_amex.push(SourceAccount { id: a4, name: "Amex business".into(), kind: SourceKind::CreditCard, last_four: Some("7788".into()), layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)] });
    assert_eq!(suggest_source_account_for_table(&with_two_amex, &[], &[], "activity.csv", Some(&amex_det), &[], None), SourceAccountSuggestion::Ambiguous(vec![a2, a4]));

    let amex_rows = parse_builtin("activity.csv", &read_csv(include_bytes!("fixtures/amex_credit.csv")).unwrap(), BuiltinLayout::AmexCredit, "$", d(2026, 12, 29)).rows;
    let handled = vec![HandledRow::new(RowIdentity::from_parsed(a4, &amex_rows[0]), HandledOutcome::Bill(BillId(1)), d(2026, 11, 1))];
    assert_eq!(suggest_source_account_for_table(&with_two_amex, &handled, &[], "activity.csv", Some(&amex_det), &amex_rows, None), SourceAccountSuggestion::Matched(a4));
}

#[test]
fn overlap_requires_at_least_half_of_rows_in_seen_date_span() {
    let a1 = SourceAccountId(1);
    let a2 = SourceAccountId(2);
    let accounts = vec![
        SourceAccount { id: a1, name: "Amex everyday".into(), kind: SourceKind::CreditCard, last_four: Some("3102".into()), layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)] },
        SourceAccount { id: a2, name: "Amex travel".into(), kind: SourceKind::CreditCard, last_four: Some("7788".into()), layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)] },
    ];
    let det = DetectedLayout::Builtin(BuiltinLayout::AmexCredit);
    let mk = |line, day_n, payee: &str, amount| ParsedRow {
        line,
        date: d(2026, 10, day_n),
        payee: payee.into(),
        original_description: payee.to_uppercase(),
        amount: cents(amount),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    };
    let shared = mk(2, 10, "Corner Coffee", 475);
    // Card 1 has already seen rows spanning Oct 2..Oct 28.
    let handled = vec![
        HandledRow::new(RowIdentity::from_parsed(a1, &mk(1, 2, "Harbor Market", 4200)), HandledOutcome::Bill(BillId(1)), d(2026, 10, 30)),
        HandledRow::new(RowIdentity::from_parsed(a1, &shared), HandledOutcome::Bill(BillId(2)), d(2026, 10, 30)),
        HandledRow::new(RowIdentity::from_parsed(a1, &mk(3, 28, "Parkside Books", 1890)), HandledOutcome::Bill(BillId(3)), d(2026, 10, 30)),
    ];

    // Second card's file has 4 rows inside Oct 2..Oct 28, only 1 of which coincides with card 1 (1/4 < 1/2):
    // must ask to confirm card 1 rather than silently matching it.
    let other_card_rows = vec![
        shared.clone(),
        mk(3, 12, "Metro Transit", 275),
        mk(4, 18, "Pine Bakery", 1120),
        mk(5, 25, "Northside Hardware", 3410),
    ];
    assert_eq!(
        suggest_source_account_for_table(&accounts, &handled, &[], "activity.csv", Some(&det), &other_card_rows, None),
        SourceAccountSuggestion::NeedsConfirmation(a1),
    );

    // Same card's YTD export has 2 of 4 rows inside Oct 2..Oct 28 matching (exactly half), plus
    // newer November rows outside the seen span that must not dilute the ratio: auto-matches.
    let ytd_rows = vec![
        shared,
        mk(3, 28, "Parkside Books", 1890),
        mk(4, 15, "Late Adjustment", 900),
        mk(5, 20, "Fuel Stop", 3100),
        ParsedRow { line: 6, date: d(2026, 11, 4), payee: "Nov Cafe".into(), original_description: "NOV CAFE".into(), amount: cents(650), bank_category: None, statement_kind: StatementKind::Purchase },
        ParsedRow { line: 7, date: d(2026, 11, 12), payee: "Nov Grocer".into(), original_description: "NOV GROCER".into(), amount: cents(5400), bank_category: None, statement_kind: StatementKind::Purchase },
        ParsedRow { line: 8, date: d(2026, 11, 18), payee: "Nov Pharmacy".into(), original_description: "NOV PHARMACY".into(), amount: cents(1490), bank_category: None, statement_kind: StatementKind::Purchase },
    ];
    assert_eq!(
        suggest_source_account_for_table(&accounts, &handled, &[], "activity.csv", Some(&det), &ytd_rows, None),
        SourceAccountSuggestion::Matched(a1),
    );
}

#[test]
fn handles_5000_rows_against_20000_bills_merchant_groups_and_bulk_skip() {
    let today = d(2026, 12, 29);
    let mut data = Data::new_file();
    let other: CategoryId = data.categories.iter().find(|c| c.name == "Other").unwrap().id;
    let base = d(2025, 1, 1);

    for i in 0..19_500i64 {
        data.add_bill(BillInput {
            date: base.add_days(i % 700),
            category: other,
            amount: cents(1000 + (i % 4000)),
            payee: format!("Merchant {}", i % 200),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    }
    for i in 0..500i64 {
        data.add_bill(BillInput {
            date: d(2026, 11, 1).add_days(i % 10),
            category: other,
            amount: cents(837),
            payee: format!("Equal Shop {}", i % 50),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    }

    let acct = SourceAccountId(1);
    let accounts = vec![SourceAccount {
        id: acct,
        name: "Big Card".into(),
        kind: SourceKind::CreditCard,
        last_four: None,
        layouts: Vec::new(),
    }];
    let mk = |line: usize, date: Date, payee: String, amount_cents: i64| ParsedRow {
        line,
        date,
        original_description: payee.to_uppercase(),
        payee,
        amount: cents(amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    };
    let mut import_rows = Vec::with_capacity(5_000);
    for i in 0..4_500usize {
        import_rows.push(mk(
            i + 2,
            base.add_days((i as i64) % 700),
            format!("Import Merchant {}", i % 300),
            5000 + (i as i64 % 3000),
        ));
    }
    for i in 0..500usize {
        import_rows.push(mk(
            4502 + i,
            d(2026, 11, 1).add_days((i as i64) % 10),
            format!("Equal Shop {}", i % 50),
            837,
        ));
    }

    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let mut rev = ImportReview::new(
        vec![FileInput { name: "big.csv".into(), source_account: acct, rows: import_rows, errors: vec![] }],
        &ctx,
    );
    assert_eq!(rev.rows.len(), 5_000);

    // Every $8.37 row sees its matching equal-amount bills, capped cleanly at MAX_DUPLICATE_CANDIDATES.
    let matched_equal = rev
        .rows
        .iter()
        .filter(|r| {
            rev.parsed(r).is_some_and(|p| p.amount == cents(837))
                && matches!(
                    &r.state,
                    RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. }
                        if !candidates.is_empty() && candidates.len() <= super::MAX_DUPLICATE_CANDIDATES
                )
        })
        .count();
    assert_eq!(matched_equal, 500);

    // Fix 7: merchant_groups and bulk Skip run linearly over all 5,000 rows.
    let groups = rev.merchant_groups(&ReviewFilter::default());
    assert!(!groups.is_empty());
    let all_ids: Vec<_> = rev.rows.iter().map(|r| r.id).collect();
    let outcome = rev.step(ReviewAction::Skip { rows: all_ids }, &ctx).unwrap();
    assert_eq!(outcome.affected, 5_000);
    assert_eq!(outcome.skipped, 0);
}
