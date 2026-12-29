//! Tests for deposits against scheduled income (before/after recording, held matches),
//! unpaired transfers, adding skipped rows as income, and source-account suggestions.

use super::{
    BuiltinLayout, FileInput, HandledOutcome, HandledRow, ImportReview, IncomeCandidate, ParsedRow,
    ReadyKind, ReviewAction, ReviewContext, ReviewReason, RowIdentity, RowState, SkipReason,
    SourceAccount, SourceAccountId, SourceAccountSuggestion, SourceKind, StatementKind,
    parse_builtin, read_csv, suggest_source_account,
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
        layout: None,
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

    // BEFORE schedule records it (today = Nov 19): matches UpcomingSchedule for Nov 20.
    let ctx_before = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &[],
        today: d(2026, 11, 19),
    };
    let mut review = ImportReview::new(
        vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: vec![deposit.clone()] }],
        &ctx_before,
    );
    let row_id = review.rows[0].id;
    assert!(matches!(
        &review.rows[0].state,
        RowState::ToReview(ReviewReason::Deposit { matches })
            if matches!(
                matches.first(),
                Some(IncomeCandidate::UpcomingSchedule { schedule, nominal, .. })
                    if *schedule == sched_id && *nominal == d(2026, 11, 20)
            )
    ));

    // User chooses UseScheduledIncome -> Skipped ("In book"), $0 added so paycheck counts once.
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

    // AFTER schedule records it on Nov 20:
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

    // Existing review recomputed seamlessly resolves UseScheduledIncome -> MatchedExistingReceipt!
    review.recompute(&ctx_after);
    assert_eq!(
        review.row(row_id).unwrap().state,
        RowState::Skipped(SkipReason::MatchedExistingReceipt(rec_id))
    );

    // Fresh import after recording matches the scheduled Receipt directly and can UseExistingReceipt.
    let mut fresh = ImportReview::new(
        vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: vec![deposit] }],
        &ctx_after,
    );
    assert!(matches!(
        &fresh.rows[0].state,
        RowState::ToReview(ReviewReason::Deposit { matches })
            if matches!(
                matches.first(),
                Some(IncomeCandidate::Receipt { id, scheduled: true, .. }) if *id == rec_id
            )
    ));
    let fresh_id = fresh.rows[0].id;
    fresh
        .step(ReviewAction::UseExistingReceipt { row: fresh_id, receipt: rec_id }, &ctx_after)
        .unwrap();
    assert_eq!(
        fresh.row(fresh_id).unwrap().state,
        RowState::Skipped(SkipReason::MatchedExistingReceipt(rec_id))
    );
    let p_all_skip = fresh.posting_preview(&ctx_after);
    assert!(p_all_skip.all_resolved());
    assert!(!p_all_skip.can_post());

    // Deleting that matched receipt returns the row to ToReview(Invalidated).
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
        fresh.row(fresh_id).unwrap().state,
        RowState::ToReview(ReviewReason::Invalidated {
            why: super::InvalidationReason::MatchedReceiptDeleted,
            ..
        })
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
        vec![FileInput { name: "h.csv".into(), source_account: chk, rows: vec![held_dep] }],
        &ctx_held,
    );
    assert!(matches!(
        &rev_held.rows[0].state,
        RowState::ToReview(ReviewReason::Deposit { matches })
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
            layout: None,
        },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    // Unpaired Transfer outflow stays ToReview(UnclearTransfer).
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
            }],
        }],
        &ctx,
    );
    assert_eq!(rev_unpaired.rows[0].state, RowState::ToReview(ReviewReason::UnclearTransfer));

    // Paired transfer inflow on savings can still be added after all as income if user overrides.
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
                }],
            },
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
                }],
            },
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
        SourceAccount {
            id: a1,
            name: "Chase card".into(),
            kind: SourceKind::CreditCard,
            last_four: Some("4821".into()),
            layout: Some(BuiltinLayout::ChaseCredit),
        },
        SourceAccount {
            id: a2,
            name: "Amex card".into(),
            kind: SourceKind::CreditCard,
            last_four: Some("3102".into()),
            layout: Some(BuiltinLayout::AmexCredit),
        },
        SourceAccount {
            id: a3,
            name: "Chase checking".into(),
            kind: SourceKind::Checking,
            last_four: Some("9012".into()),
            layout: Some(BuiltinLayout::ChaseChecking),
        },
    ];

    assert_eq!(
        suggest_source_account(
            &accounts,
            &[],
            "Chase4821_Activity20261031.CSV",
            Some(BuiltinLayout::ChaseCredit),
            &[]
        ),
        SourceAccountSuggestion::Matched(a1)
    );
    assert_eq!(
        suggest_source_account(&accounts, &[], "activity.csv", Some(BuiltinLayout::AmexCredit), &[]),
        SourceAccountSuggestion::Matched(a2)
    );

    let a4 = SourceAccountId(4);
    let mut with_two_amex = accounts.clone();
    with_two_amex.push(SourceAccount {
        id: a4,
        name: "Amex business".into(),
        kind: SourceKind::CreditCard,
        last_four: Some("7788".into()),
        layout: Some(BuiltinLayout::AmexCredit),
    });
    assert_eq!(
        suggest_source_account(
            &with_two_amex,
            &[],
            "activity.csv",
            Some(BuiltinLayout::AmexCredit),
            &[]
        ),
        SourceAccountSuggestion::Ambiguous(vec![a2, a4])
    );

    let amex_rows = parse_builtin(
        "activity.csv",
        &read_csv(include_bytes!("fixtures/amex_credit.csv")).unwrap(),
        BuiltinLayout::AmexCredit,
        "$",
        d(2026, 12, 29),
    )
    .rows;
    let handled = vec![HandledRow {
        identity: RowIdentity::from_parsed(a4, &amex_rows[0]),
        outcome: HandledOutcome::Bill(BillId(1)),
        handled_on: d(2026, 11, 1),
    }];
    assert_eq!(
        suggest_source_account(
            &with_two_amex,
            &handled,
            "activity.csv",
            Some(BuiltinLayout::AmexCredit),
            &amex_rows
        ),
        SourceAccountSuggestion::Matched(a4)
    );
}

#[test]
fn handles_5000_rows_against_20000_bills_and_adversarial_equal_amounts() {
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
            debt: None,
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
            debt: None,
        });
    }

    let acct = SourceAccountId(1);
    let accounts = vec![SourceAccount {
        id: acct,
        name: "Big Card".into(),
        kind: SourceKind::CreditCard,
        last_four: None,
        layout: None,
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
    let rev = ImportReview::new(
        vec![FileInput { name: "big.csv".into(), source_account: acct, rows: import_rows }],
        &ctx,
    );
    assert_eq!(rev.rows.len(), 5_000);

    let mut seen_primary = std::collections::HashSet::new();
    let mut matched_equal = 0usize;
    for r in &rev.rows {
        if r.parsed.amount == cents(837)
            && let RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) = &r.state
        {
            assert!(seen_primary.insert(candidates[0].bill));
            matched_equal += 1;
        }
    }
    assert_eq!(matched_equal, 500);
}
