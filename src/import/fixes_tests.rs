//! Regression tests for PR 3 review fixes:
//! 1. Adding a handled row back replaces its occurrence instead of inflating the handled count.
//! 2. Posting debt-linked bills asks agreement for Saved vs grew link changes and clears open
//!    Money in and out drafts.
//! 3. Held scheduled payments settle on post via `resolve_pending_match` (`KeepOne` vs
//!    `RecordBoth`), count recorded receipts in preview/outcome, and recheck if answered in Cash flow.

use crate::app::App;
use crate::books::folder;
use crate::model::csv_import::{
    FileInput, HandledOutcome, InvalidationReason, ParsedRow, PostResult, ReadyKind, ReviewAction,
    RowBucket, RowState, SkipReason, SourceKind, StatementKind,
};
use crate::model::income::ReceiptInput;
use crate::model::saved_links::LinkKind;
use crate::model::schedules::{Cadence, ScheduleInput, ScheduledOrigin};
use crate::model::schedules_due::PendingResolution;
use crate::model::{AccountCategory, Balance, CategoryId, Data, Date, Money};
use crate::testutil::{TempDir, trash_of};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn open_in(dir: &TempDir, data: &Data, today: Date) -> App {
    folder::create(&dir.0, "Home", data).unwrap();
    let startup = crate::books::migrate::startup(&dir.0, Some("Home"));
    App::start(startup, Some(dir.0.clone()), trash_of(&dir.0), today)
}

fn purchase(line: usize, date: Date, payee: &str, desc: &str, amount_cents: i64) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: payee.into(),
        original_description: desc.into(),
        amount: cents(amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    }
}

#[test]
fn adding_back_handled_row_replaces_its_slot_so_later_real_purchase_is_not_skipped() {
    let dir = TempDir::new("import-fix-handled-count");
    let mut seed = Data::new_file();
    let card = seed.add_source_account("Card", SourceKind::CreditCard, None, None);
    let groceries = cat_id(&seed, "Groceries");
    let mut app = open_in(&dir, &seed, d(2026, 11, 10));

    // 1. Import one purchase X and post -> handled count for X is 1.
    let row_x = purchase(2, d(2026, 11, 5), "Corner Shop", "CORNER SHOP", 1945);
    app.start_or_add_import_draft(vec![FileInput {
        name: "nov10.csv".into(),
        source_account: card,
        rows: vec![row_x.clone()], errors: vec![] }])
    .unwrap();
    let r1 = app.import_draft().unwrap().rows[0].id;
    app.step_import_draft(ReviewAction::SetCategory { row: r1, category: groceries, remember_rule: false }).unwrap();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out1) = app.post_import_draft(&confirmed).unwrap() else { panic!("post 1") };
    let first_bill = out1.created_bills[0];
    assert_eq!(app.data.import.handled.len(), 1);

    // 2. Delete the bill, re-import X, add it back from Skipped, and post on a later date.
    app.edit(|data| data.delete_bill(first_bill));
    app.today = d(2026, 11, 15);
    app.start_or_add_import_draft(vec![FileInput {
        name: "nov15.csv".into(),
        source_account: card,
        rows: vec![row_x.clone()], errors: vec![] }])
    .unwrap();
    let r2 = app.import_draft().unwrap().rows[0].id;
    assert!(matches!(app.import_draft().unwrap().row(r2).unwrap().state, RowState::Skipped(SkipReason::AlreadyImported { .. })));
    app.step_import_draft(ReviewAction::AddSkippedAsBill { row: r2, category: Some(groceries) }).unwrap();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out2) = app.post_import_draft(&confirmed).unwrap() else { panic!("post 2") };
    let readded_bill = out2.created_bills[0];

    // Handled count for X must STILL be 1, updated in place with the new bill id and date.
    assert_eq!(app.data.import.handled.len(), 1);
    assert_eq!(app.data.import.handled[0].outcome, HandledOutcome::Bill(readded_bill));
    assert_eq!(app.data.import.handled[0].handled_on, d(2026, 11, 15));

    // 3. Next overlapping file has X plus a second genuine purchase X on the same day.
    app.today = d(2026, 12, 1);
    let mut row_x2 = row_x.clone();
    row_x2.line = 3;
    app.start_or_add_import_draft(vec![FileInput {
        name: "dec01.csv".into(),
        source_account: card,
        rows: vec![row_x, row_x2], errors: vec![] }])
    .unwrap();
    let draft = app.import_draft().unwrap();
    assert!(matches!(
        draft.rows[0].state,
        RowState::Skipped(SkipReason::AlreadyImported { handled_on, previous_outcome: HandledOutcome::Bill(bid) })
            if handled_on == d(2026, 11, 15) && bid == readded_bill
    ));
    assert_ne!(
        draft.rows[1].state.bucket(),
        RowBucket::Skipped,
        "second genuine purchase must NOT be skipped as already imported"
    );
    let r3 = draft.rows[1].id;
    app.step_import_draft(ReviewAction::SetCategory { row: r3, category: groceries, remember_rule: false }).unwrap();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out3) = app.post_import_draft(&confirmed).unwrap() else { panic!("post 3") };
    assert_eq!(out3.bills, 1);
    assert_eq!(app.data.bills.len(), 2);
    assert_eq!(app.data.import.handled.len(), 2);
}

#[test]
fn posting_debt_bill_requires_link_agreement_and_clears_open_money_in_out_draft() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-fix-links");
    let mut seed = Data::new_file();
    let mortgage = seed.add_account("Mortgage", AccountCategory::Mortgage);
    let s1 = seed.upsert_snapshot(
        d(2026, 10, 1),
        "",
        vec![Balance { account: mortgage, amount: Money::from_units(200_000), by: Default::default() }],
    );
    let s2 = seed.upsert_snapshot(
        d(2026, 12, 1),
        "",
        vec![Balance { account: mortgage, amount: Money::from_units(198_500), by: Default::default() }],
    );
    seed.paid_in.push(crate::model::saved::PaidIn {
        account: mortgage,
        from: s1,
        to: s2,
        amount: Some(Money::from_units(1_500)),
        adjustment: None,
    });
    let chk = seed.add_source_account("Checking", SourceKind::Checking, None, None);
    let housing = cat_id(&seed, "Housing");
    let mut app = open_in(&dir, &seed, today);

    app.start_or_add_import_draft(vec![FileInput {
        name: "chk.csv".into(),
        source_account: chk,
        rows: vec![purchase(2, d(2026, 11, 15), "Cedar Mortgage", "CEDAR MORTGAGE", 182000)], errors: vec![] }])
    .unwrap();
    let row_id = app.import_draft().unwrap().rows[0].id;
    app.step_import_draft(ReviewAction::SetCategory { row: row_id, category: housing, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetDebt { row: row_id, debt: Some(mortgage) }).unwrap();
    app.flush();
    assert!(!app.is_dirty());

    // 1. Pure function reports the Saved vs grew replacement; posting without agreement stops cleanly.
    let links = app.import_link_changes();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].kind, LinkKind::Replaced);
    assert_eq!(links[0].amount, Money::from_units(1_500));
    assert!(!links[0].draft);

    let mut confirmed = app.import_post_confirmation().unwrap();
    confirmed.links.clear();
    assert_eq!(app.post_import_draft(&confirmed).unwrap(), PostResult::NeedsLinkAgreement(links.clone()));
    assert!(app.has_import_draft());
    assert!(app.data.bills.is_empty());
    assert_eq!(app.data.paid_in.len(), 1);
    assert!(!app.is_dirty());

    // 2. If the saved paid_in amount changes before posting, stale agreement is refused.
    app.edit(|data| data.paid_in[0].amount = Some(Money::from_units(1_600)));
    confirmed.links = links.clone();
    let PostResult::NeedsLinkAgreement(updated) = app.post_import_draft(&confirmed).unwrap() else {
        panic!("stale agreement must be refused");
    };
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].amount, Money::from_units(1_600));
    assert!(app.data.bills.is_empty());

    // 3. Open Money in and out with a typed amount on Mortgage: must ask for the typed amount
    //    and clear the open draft when agreed and posted.
    app.open_saved_pair(s1, s2);
    let line = app
        .networth
        .saved
        .as_mut()
        .unwrap()
        .lines
        .iter_mut()
        .find(|l| l.account == mortgage)
        .unwrap();
    line.draft = crate::ui::AmountDraft::new(Some(Money::from_units(1_750)));
    let draft_links = app.import_link_changes();
    assert_eq!(draft_links.len(), 1);
    assert!(draft_links[0].draft);
    assert_eq!(draft_links[0].amount, Money::from_units(1_750));

    // Saved-only agreement no longer matches the typed draft amount.
    confirmed.links = updated;
    assert_eq!(app.post_import_draft(&confirmed).unwrap(), PostResult::NeedsLinkAgreement(draft_links.clone()));
    assert!(app.data.bills.is_empty());

    // Agreeing to `draft_links` posts the bill, removes `paid_in`, and clears the open draft.
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out) = app.post_import_draft(&confirmed).unwrap() else {
        panic!("posting with matching agreement must succeed");
    };
    assert_eq!(out.bills, 1);
    assert_eq!(out.replaced_paid_in, 1);
    assert!(app.data.paid_in.is_empty());
    assert_eq!(app.data.bills.len(), 1);
    let cleared = app
        .networth
        .saved
        .as_ref()
        .unwrap()
        .lines
        .iter()
        .find(|l| l.account == mortgage)
        .unwrap();
    assert!(cleared.draft.edit.text.is_empty(), "open Money in and out draft must be cleared");
}

#[test]
fn held_schedule_match_settles_record_both_and_keep_one_and_rechecks_if_answered_in_cash_flow() {
    let today = d(2026, 11, 20);
    let deposit_row = |amount_cents: i64| ParsedRow {
        line: 2,
        date: d(2026, 11, 20),
        payee: "Side Co".into(),
        original_description: "SIDE CO PAY".into(),
        amount: cents(-amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Deposit,
    };

    // Case A: Existing receipt has a DIFFERENT amount ($1,500 vs held $1,550) -> RecordBoth.
    let dir_a = TempDir::new("import-fix-held-record-both");
    let mut seed_a = Data::new_file();
    seed_a.add_receipt(ReceiptInput {
        date: d(2026, 11, 20),
        amount: cents(150000),
        source: "Side Co".into(),
        note: String::new(),
    });
    let (sched_a, due_a) = seed_a.create_income_schedule(
        ScheduleInput {
            source: "Side Co".into(),
            amount: cents(155000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: d(2026, 11, 20),
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    assert_eq!(due_a.new_pending, 1);
    let chk_a = seed_a.add_source_account("Checking", SourceKind::Checking, None, None);
    let mut app_a = open_in(&dir_a, &seed_a, today);

    app_a
        .start_or_add_import_draft(vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk_a,
            rows: vec![deposit_row(155000)], errors: vec![] }])
        .unwrap();
    let row_a = app_a.import_draft().unwrap().rows[0].id;
    app_a
        .step_import_draft(ReviewAction::UseScheduledIncome {
            row: row_a,
            schedule: sched_a,
            nominal: d(2026, 11, 20),
        })
        .unwrap();

    // Must NOT be marked "In book"; must be Ready and counted in preview income_added.
    let st_a = &app_a.import_draft().unwrap().row(row_a).unwrap().state;
    assert_eq!(st_a.label(), "Ready");
    assert_eq!(
        *st_a,
        RowState::Ready(ReadyKind::ScheduledIncome { schedule: sched_a, nominal: d(2026, 11, 20) })
    );
    let prev_a = app_a.import_draft().unwrap().posting_preview(&app_a.data.import_context(today));
    assert_eq!((prev_a.entries, prev_a.receipts, prev_a.income_added), (1, 1, cents(155000)));
    assert_eq!(prev_a.skipped.in_book, 0);

    let confirmed_a = app_a.import_post_confirmation().unwrap();
    let PostResult::Posted(out_a) = app_a.post_import_draft(&confirmed_a).unwrap() else { panic!("post A") };
    assert_eq!((out_a.entries, out_a.receipts, out_a.income_added), (1, 1, cents(155000)));
    assert_eq!(out_a.created_receipts.len(), 1);
    assert_eq!(app_a.data.receipts.len(), 2);
    assert_eq!(
        app_a.data.receipt(out_a.created_receipts[0]).unwrap().scheduled_origin,
        Some(ScheduledOrigin { schedule: sched_a, nominal: d(2026, 11, 20) })
    );
    assert!(app_a.data.all_pending_matches().is_empty(), "held match must be settled on post");

    // Case B: Existing receipt has the SAME amount ($1,550) on that date from that source -> KeepOne.
    let dir_b = TempDir::new("import-fix-held-keep-one");
    let mut seed_b = Data::new_file();
    seed_b.add_receipt(ReceiptInput {
        date: d(2026, 11, 20),
        amount: cents(155000),
        source: "Side Co".into(),
        note: String::new(),
    });
    let (sched_b, due_b) = seed_b.create_income_schedule(
        ScheduleInput {
            source: "Side Co".into(),
            amount: cents(155000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: d(2026, 11, 20),
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    assert_eq!(due_b.new_pending, 1);
    let chk_b = seed_b.add_source_account("Checking", SourceKind::Checking, None, None);
    let mut app_b = open_in(&dir_b, &seed_b, today);

    app_b
        .start_or_add_import_draft(vec![FileInput {
            name: "chk.csv".into(),
            source_account: chk_b,
            rows: vec![deposit_row(155000)], errors: vec![] }])
        .unwrap();
    let row_b = app_b.import_draft().unwrap().rows[0].id;
    app_b
        .step_import_draft(ReviewAction::UseScheduledIncome {
            row: row_b,
            schedule: sched_b,
            nominal: d(2026, 11, 20),
        })
        .unwrap();
    assert_eq!(
        app_b.import_draft().unwrap().row(row_b).unwrap().state,
        RowState::Skipped(SkipReason::SettleHeldSchedule { schedule: sched_b, nominal: d(2026, 11, 20), receipt: app_b.data.receipts[0].id })
    );
    let prev_b = app_b.import_draft().unwrap().posting_preview(&app_b.data.import_context(today));
    assert_eq!((prev_b.receipts, prev_b.income_added, prev_b.skipped.in_book), (0, Money::ZERO, 1));
    assert!(prev_b.can_post());

    let confirmed_b = app_b.import_post_confirmation().unwrap();
    let PostResult::Posted(out_b) = app_b.post_import_draft(&confirmed_b).unwrap() else { panic!("post B") };
    assert_eq!((out_b.receipts, out_b.income_added, out_b.skipped.in_book), (0, Money::ZERO, 1));
    assert_eq!(app_b.data.receipts.len(), 1, "KeepOne must not add a duplicate receipt");
    assert!(app_b.data.all_pending_matches().is_empty(), "held match must be settled by KeepOne");

    // Case C: Cash flow answers the held match meanwhile (even via RecordBoth) -> returns To review.
    for resolution in [PendingResolution::RecordBoth, PendingResolution::KeepOne] {
        let dir_c = TempDir::new("import-fix-held-answered");
        let mut app_c = open_in(&dir_c, &seed_a, today);
        app_c
            .start_or_add_import_draft(vec![FileInput {
                name: "chk.csv".into(),
                source_account: chk_a,
                rows: vec![deposit_row(155000)], errors: vec![] }])
            .unwrap();
        let row_c = app_c.import_draft().unwrap().rows[0].id;
        app_c
            .step_import_draft(ReviewAction::UseScheduledIncome {
                row: row_c,
                schedule: sched_a,
                nominal: d(2026, 11, 20),
            })
            .unwrap();
        app_c.edit(|data| {
            data.resolve_pending_match(sched_a, d(2026, 11, 20), resolution, today).unwrap();
        });
        let receipts_before = app_c.data.receipts.len();
        let confirmed_c = app_c.import_post_confirmation().unwrap();
        let PostResult::NeedsReview(recheck) = app_c.post_import_draft(&confirmed_c).unwrap() else {
            panic!("expected NeedsReview when Cash flow already answered ({resolution:?})");
        };
        assert_eq!(recheck.to_review, 1);
        assert_eq!(recheck.invalidated, vec![(row_c, InvalidationReason::MatchedScheduleGone)]);
        assert_eq!(app_c.data.receipts.len(), receipts_before);
    }
}

#[test]
fn two_deposits_cannot_share_one_receipt_when_held_schedule_settles() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    let rid = data.add_receipt(ReceiptInput {
        date: today,
        amount: cents(155000),
        source: "Side Co".into(),
        note: String::new(),
    });
    let (sched, due) = data.create_income_schedule(
        ScheduleInput {
            source: "Side Co".into(),
            amount: cents(155000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: today,
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    assert_eq!(due.new_pending, 1);
    let chk = data.add_source_account("Checking", SourceKind::Checking, None, None);
    let mut row = purchase(2, today, "Side Co", "SIDE CO PAY", -155000);
    row.statement_kind = StatementKind::Deposit;
    data.start_or_add_import_draft(
        vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: vec![row.clone(), row], errors: vec![] }],
        today,
    );
    let draft = data.import.draft.as_ref().unwrap();
    let a = draft.rows[0].id;
    let b = draft.rows[1].id;
    // Row a settles the held schedule (initially KeepOne against rid); row b should NOT also see rid as free!
    data.step_import_draft(ReviewAction::UseScheduledIncome { row: a, schedule: sched, nominal: today }, today).unwrap();
    let b_matches_rid = matches!(
        &data.import.draft.as_ref().unwrap().row(b).unwrap().state,
        RowState::ToReview { reason: crate::model::csv_import::ReviewReason::Deposit { matches }, .. }
            if matches.iter().any(|m| matches!(m, crate::model::csv_import::IncomeCandidate::Receipt { id, .. } if *id == rid))
    );
    assert!(!b_matches_rid, "receipt relied on by KeepOne must be locked from other deposits");

    // If row b explicitly uses rid, explicit UseExistingReceipt locks rid first so row a becomes RecordBoth -> 2 receipts total.
    data.step_import_draft(ReviewAction::UseExistingReceipt { row: b, receipt: rid }, today).unwrap();
    let confirmed = data.import_post_confirmation(today).unwrap();
    let PostResult::Posted(_) = data.post_import_draft(today, &confirmed).unwrap() else {
        panic!("expected post");
    };
    assert_eq!(data.receipts.len(), 2);
}
