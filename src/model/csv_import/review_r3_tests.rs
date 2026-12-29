//! Round-3 model tests: Amex detection rules, payment services out of transfers, scheduled
//! income exclusions, and re-validating chosen bills/receipts against exclusions on recompute.

use super::{
    BuiltinLayout, DetectedLayout, FileInput, ParsedRow, PostResult, ReviewAction, ReviewContext,
    RowBucket, SourceAccount, SourceAccountId, SourceKind, StatementKind, detect_layout, read_csv,
};
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{CategoryId, Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn parsed(line: usize, date: Date, desc: &str, amt: i64, kind: StatementKind) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: desc.to_owned(),
        original_description: desc.to_owned(),
        amount: cents(amt),
        bank_category: None,
        statement_kind: kind,
    }
}

// Item 1: Amex only when more than half of rows carry a real Amex mark and dates read as MDY.
#[test]
fn amex_detection_requires_majority_real_marks_and_mdy_dates() {
    // Ordinary 42-char checking description ending in state (single spaces, no fixed-width padding).
    let checking_42 = read_csv(
        b"Date,Description,Amount\n\
          11/19/2026,DEBIT CARD PURCHASE PINE & ROW PORTLAND OR,-41.21\n\
          11/18/2026,LANTERN MARKET,-14.25\n",
    )
    .unwrap();
    assert!(
        matches!(detect_layout(&checking_42), DetectedLayout::Unfamiliar { .. }),
        "single-spaced 42-char checking text must not trigger Amex"
    );

    // Exactly half (1 of 2) marked is NOT more than half.
    let half_marked = read_csv(
        b"Date,Description,Amount\n\
          11/03/2026,LANTERN ONLINE,41.21\n\
          11/05/2026,MOBILE PAYMENT - THANK YOU,-172.13\n",
    )
    .unwrap();
    assert!(
        matches!(detect_layout(&half_marked), DetectedLayout::Unfamiliar { .. }),
        "50% marked is not more than half"
    );

    // More than half (2 of 3) with real Amex marks (20/20/2 padding, free text + 2 spaces + state,
    // or negative payment) and MDY dates -> Amex.
    let majority_amex = read_csv(
        b"Date,Description,Amount\n\
          11/03/2026,LANTERN ONLINE,41.21\n\
          11/05/2026,LANTERN MKTPLACE NA  VT,12.38\n\
          11/08/2026,PINE & ROW          EAST FENWICK        NY,92.33\n",
    )
    .unwrap();
    assert_eq!(detect_layout(&majority_amex), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));

    // Same marks with non-MDY dates (DMY or YMD) must NOT be recognised as Amex.
    let dmy_dates = read_csv(
        b"Date,Description,Amount\n\
          19/11/2026,PINE & ROW          EAST FENWICK        NY,92.33\n\
          18/11/2026,LANTERN MKTPLACE NA  VT,12.38\n",
    )
    .unwrap();
    assert!(
        matches!(detect_layout(&dmy_dates), DetectedLayout::Unfamiliar { .. }),
        "DMY dates must not be recognised as Amex"
    );
    let ymd_dates = read_csv(
        b"Date,Description,Amount\n\
          2026-11-19,PINE & ROW          EAST FENWICK        NY,92.33\n\
          2026-11-18,LANTERN MKTPLACE NA  VT,12.38\n",
    )
    .unwrap();
    assert!(
        matches!(detect_layout(&ymd_dates), DetectedLayout::Unfamiliar { .. }),
        "YMD dates must not be recognised as Amex"
    );
}

// Item 3: Payment services are never paired automatically as transfers.
#[test]
fn payment_service_debit_is_never_paired_as_transfer() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let (chk, card) = (SourceAccountId(1), SourceAccountId(2));
    let accounts = vec![
        SourceAccount { id: chk, name: "Checking".into(), kind: SourceKind::Checking, last_four: None, layouts: Vec::new() },
        SourceAccount { id: card, name: "Card".into(), kind: SourceKind::CreditCard, last_four: None, layouts: Vec::new() },
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let rev = super::ImportReview::new(
        vec![
            FileInput {
                name: "chk.csv".into(),
                source_account: chk,
                errors: vec![],
                rows: vec![parsed(2, d(2026, 11, 19), "VENMO*PINE", 8765, StatementKind::Unknown)],
            },
            FileInput {
                name: "card.csv".into(),
                source_account: card,
                errors: vec![],
                rows: vec![parsed(2, d(2026, 11, 18), "PAYMENT THANK YOU", -8765, StatementKind::CardPayment)],
            },
        ],
        &ctx,
    );
    assert_eq!(rev.counts(None).to_review, 1, "Venmo debit must stay To review: {:?}", rev.rows);
    assert_eq!(rev.rows[0].state.bucket(), RowBucket::ToReview);
}

// Item 6: A scheduled payment already used by an earlier import (HandledOutcome::ScheduledIncome)
// excludes both the upcoming slot before recording and the receipt it made after recording.
#[test]
fn scheduled_income_used_earlier_excludes_slot_before_recording() {
    let mut data = Data::new_file();
    let due_date = d(2026, 11, 20);
    let yesterday = d(2026, 11, 19);
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let input = ScheduleInput {
        source: "Pine Row".into(),
        amount: cents(12345),
        cadence: Cadence::Monthly { last_day: false },
        first_date: due_date,
        end_date: None,
        pay_link: None,
    };
    let (sc, _) = data.create_income_schedule(input, yesterday, false, false);

    // Import 1: deposit 1 claims the upcoming slot (sc, due_date) before it records.
    let dep1 = parsed(2, yesterday, "Pine Row", -12345, StatementKind::Deposit);
    data.start_or_add_import_draft(
        vec![FileInput { name: "a.csv".into(), source_account: acct, errors: vec![], rows: vec![dep1] }],
        yesterday,
    );
    let r0 = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(
        ReviewAction::UseScheduledIncome { row: r0, schedule: sc, nominal: due_date },
        yesterday,
    )
    .unwrap();
    let confirmed = data.import_post_confirmation(yesterday).unwrap();
    assert!(matches!(data.post_import_draft(yesterday, &confirmed), Ok(PostResult::Posted(_))));

    // Import 2 (still before due_date): a second deposit on a different day must NOT see the used slot.
    let dep2 = parsed(2, d(2026, 11, 18), "Pine Row", -12345, StatementKind::Deposit);
    data.start_or_add_import_draft(
        vec![FileInput { name: "b.csv".into(), source_account: acct, errors: vec![], rows: vec![dep2] }],
        yesterday,
    );
    let row = &data.import.draft.as_ref().unwrap().rows[0];
    assert_eq!(row.state.label(), "Income?", "used schedule slot must be excluded: {:?}", row.state);
}

#[test]
fn two_schedules_same_day_separate_deposits_in_overlapping_exports() {
    let mut data = Data::new_file();
    let date = d(2026, 11, 20);
    let yesterday = date.add_days(-1);
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let mut ids = Vec::new();
    for cadence in [Cadence::Weekly, Cadence::Monthly { last_day: false }] {
        let input = ScheduleInput {
            source: "Pine Row".into(),
            amount: cents(12345),
            cadence,
            first_date: date,
            end_date: None,
            pay_link: None,
        };
        assert!(data.duplicate_schedule(&input, yesterday, None).is_none());
        ids.push(data.create_income_schedule(input, yesterday, false, false).0);
    }
    let row = parsed(2, yesterday, "Pine Row", -12345, StatementKind::Deposit);
    let mut file = FileInput { name: "juniper.csv".into(), source_account: acct, errors: vec![], rows: vec![row] };
    for (idx, today) in [yesterday, date].into_iter().enumerate() {
        if idx == 1 {
            let due = data.process_due_schedules(date);
            assert_eq!(due.new_pending, 1);
            assert_eq!(due.recorded.len(), 1);
            file.rows.push(parsed(3, date, "Pine Row", -12345, StatementKind::Deposit));
        }
        data.start_or_add_import_draft(vec![file.clone()], today);
        let row_id = data.import.draft.as_ref().unwrap().rows[idx].id;
        data.step_import_draft(
            ReviewAction::UseScheduledIncome { row: row_id, schedule: ids[idx], nominal: date },
            today,
        )
        .unwrap();
        let confirmation = data.import_post_confirmation(today).unwrap();
        assert!(matches!(data.post_import_draft(today, &confirmation), Ok(PostResult::Posted(_))));
    }
    assert!(data.all_pending_matches().is_empty());
    assert_eq!(data.receipts.len(), 2, "second deposit must record its own receipt");
}

// Item 7: A row matched to a bill or receipt that an earlier import made must return to To review
// when a fuller file added later brings back the row that made it.
#[test]
fn chosen_existing_bill_returns_to_review_when_original_row_reappears() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    let acct = data.add_source_account("Card", SourceKind::CreditCard, None, None);
    let cat = cat_id(&data, "Transport");
    data.upsert_merchant_rule("Pine Row", "Pine Row", cat);
    let original = parsed(2, today, "Pine Row", 375, StatementKind::Purchase);
    let file = FileInput { name: "original.csv".into(), source_account: acct, errors: vec![], rows: vec![original.clone()] };
    data.start_or_add_import_draft(vec![file.clone()], today);
    let confirmed = data.import_post_confirmation(today).unwrap();
    assert!(matches!(data.post_import_draft(today, &confirmed), Ok(PostResult::Posted(_))));

    let changed = parsed(2, today, "Pine Row Garage", 375, StatementKind::Purchase);
    data.start_or_add_import_draft(
        vec![FileInput { name: "partial.csv".into(), rows: vec![changed.clone()], ..file.clone() }],
        today,
    );
    let row = data.import.draft.as_ref().unwrap().rows[0].id;
    assert_eq!(data.import.draft.as_ref().unwrap().rows[0].state.label(), "Compare");
    data.step_import_draft(ReviewAction::UseExistingBill { row, bill: data.bills[0].id }, today)
        .unwrap();

    data.start_or_add_import_draft(
        vec![FileInput { name: "full.csv".into(), rows: vec![original, changed], ..file }],
        today,
    );
    let dr = data.import.draft.as_ref().unwrap();
    assert_eq!(dr.counts(None).to_review, 1, "matched bill is now excluded: {:?}", dr.rows);
}

#[test]
fn chosen_existing_receipt_returns_to_review_when_original_row_reappears() {
    let mut data = Data::new_file();
    let today = d(2026, 11, 20);
    let acct = data.add_source_account("Checking", SourceKind::Checking, None, None);
    let original = parsed(2, today, "Pine Row Payroll", -125000, StatementKind::Deposit);
    let file = FileInput { name: "original.csv".into(), source_account: acct, errors: vec![], rows: vec![original.clone()] };
    data.start_or_add_import_draft(vec![file.clone()], today);
    let r0 = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(ReviewAction::ConfirmIncome { row: r0 }, today).unwrap();
    let confirmed = data.import_post_confirmation(today).unwrap();
    assert!(matches!(data.post_import_draft(today, &confirmed), Ok(PostResult::Posted(_))));

    let changed = parsed(2, today, "Pine Row Bonus", -125000, StatementKind::Deposit);
    data.start_or_add_import_draft(
        vec![FileInput { name: "partial.csv".into(), rows: vec![changed.clone()], ..file.clone() }],
        today,
    );
    let row = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(
        ReviewAction::UseExistingReceipt { row, receipt: data.receipts[0].id },
        today,
    )
    .unwrap();

    data.start_or_add_import_draft(
        vec![FileInput { name: "full.csv".into(), rows: vec![original, changed], ..file }],
        today,
    );
    let dr = data.import.draft.as_ref().unwrap();
    assert_eq!(dr.counts(None).to_review, 1, "matched receipt is now excluded: {:?}", dr.rows);
}
