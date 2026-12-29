//! Round-4 model tests: Amex evidence & non-Amex account suggestion (item 1) and
//! single-use receipts with combined coverage counting (item 3).

use super::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder,
    DetectedLayout, FileInput, HandledOutcome, HandledRow, IncomeCandidate, ParsedRow, PostResult,
    ReviewAction, ReviewContext, ReviewReason, RowIdentity, RowState, SourceAccount,
    SourceAccountId, SourceAccountSuggestion, SourceKind, StatementKind, detect_layout,
    layout_signature, read_csv, suggest_source_account_for_table,
};
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn deposit(line: usize, date: Date, desc: &str, amount_cents: i64) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: desc.to_owned(),
        original_description: desc.to_owned(),
        amount: cents(-amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Deposit,
    }
}

// Item 1: Amex needs either a negative payment line or at least as many charges as credits.
#[test]
fn amex_detection_requires_payment_or_at_least_as_many_charges_as_credits() {
    // Two negative checking rows with two-space state suffixes and no payment line -> Unfamiliar.
    let all_negative = read_csv(
        b"Date,Description,Amount\n\
          11/19/2026,PINE & ROW  OR,-41.21\n\
          11/18/2026,LANTERN MARKET  OR,-14.25\n",
    )
    .unwrap();
    assert!(
        matches!(detect_layout(&all_negative), DetectedLayout::Unfamiliar { .. }),
        "all-negative rows with no Amex payment line must not trigger Amex"
    );

    // More negative rows than positive rows, all fixed-width, no payment line -> Unfamiliar.
    let more_credits = read_csv(
        b"Date,Description,Amount\n\
          11/19/2026,PINE & ROW          PORTLAND            OR,-41.21\n\
          11/18/2026,LANTERN MARKET      PORTLAND            OR,-14.25\n\
          11/17/2026,CEDAR BOOKS         PORTLAND            OR,23.17\n",
    )
    .unwrap();
    assert!(
        matches!(detect_layout(&more_credits), DetectedLayout::Unfamiliar { .. }),
        "more credits than charges without a payment line must not trigger Amex"
    );

    // More refunds than charges WITH a negative Amex payment line -> Amex.
    let refunds_with_payment = read_csv(
        b"Date,Description,Amount\n\
          11/19/2026,PINE & ROW          PORTLAND            OR,-41.21\n\
          11/18/2026,LANTERN MARKET      PORTLAND            OR,-14.25\n\
          11/17/2026,MOBILE PAYMENT - THANK YOU,-172.13\n",
    )
    .unwrap();
    assert_eq!(
        detect_layout(&refunds_with_payment),
        DetectedLayout::Builtin(BuiltinLayout::AmexCredit)
    );

    // Equal charges and credits (1 each) with Amex marks -> Amex.
    let equal_charges_credits = read_csv(
        b"Date,Description,Amount\n\
          11/19/2026,PINE & ROW          PORTLAND            OR,41.21\n\
          11/18/2026,LANTERN MARKET      PORTLAND            OR,-14.25\n",
    )
    .unwrap();
    assert_eq!(
        detect_layout(&equal_charges_credits),
        DetectedLayout::Builtin(BuiltinLayout::AmexCredit)
    );
}

// Item 1: When a saved non-Amex account has the file's digits or its own columns for Amex's
// headings, suggest that account and ask rather than creating an unasked Amex card.
#[test]
fn amex_detected_file_suggests_saved_non_amex_account_by_digits_or_columns_and_asks() {
    let amex_det = DetectedLayout::Builtin(BuiltinLayout::AmexCredit);
    let amex_sig = BuiltinLayout::AmexCredit.header_signature();
    let juniper_map = AccountLayout::Mapped {
        signature: amex_sig,
        mapping: ColumnMapping {
            date: 0,
            description: 1,
            category: None,
            date_order: DateOrder::MonthDayYear,
            amount: AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut },
        },
    };

    // Saved checking account with matching digits (no layout yet) -> suggest and ask.
    let chk_digits = SourceAccount {
        id: SourceAccountId(1),
        name: "Juniper".into(),
        kind: SourceKind::Checking,
        last_four: Some("4821".into()),
        layouts: Vec::new(),
    };
    assert_eq!(
        suggest_source_account_for_table(
            &[chk_digits],
            &[],
            &[],
            "juniper4821.csv",
            Some(&amex_det),
            &[],
            None,
        ),
        SourceAccountSuggestion::NeedsConfirmation(SourceAccountId(1))
    );

    // Saved checking account with no digits and its own columns for Date,Description,Amount -> ask.
    let chk_cols = SourceAccount {
        id: SourceAccountId(2),
        name: "Juniper".into(),
        kind: SourceKind::Checking,
        last_four: None,
        layouts: vec![juniper_map],
    };
    assert_eq!(
        suggest_source_account_for_table(
            &[chk_cols],
            &[],
            &[],
            "activity.csv",
            Some(&amex_det),
            &[],
            None,
        ),
        SourceAccountSuggestion::NeedsConfirmation(SourceAccountId(2))
    );

    // Saved non-Amex credit card with matching digits -> suggest and ask (never auto-confirm).
    let non_amex_card = SourceAccount {
        id: SourceAccountId(3),
        name: "Chase card".into(),
        kind: SourceKind::CreditCard,
        last_four: Some("4821".into()),
        layouts: vec![AccountLayout::Builtin(BuiltinLayout::ChaseCredit)],
    };
    assert_eq!(
        suggest_source_account_for_table(
            &[non_amex_card],
            &[],
            &[],
            "export4821.csv",
            Some(&amex_det),
            &[],
            None,
        ),
        SourceAccountSuggestion::NeedsConfirmation(SourceAccountId(3))
    );
}

// Item 3 (way 1): A typed receipt kept by a held schedule (KeepOne) stores that receipt's id and
// cannot be offered again when an overlapping file brings a second identical deposit.
#[test]
fn typed_receipt_kept_by_held_schedule_cannot_be_reused_for_second_deposit() {
    let mut data = Data::new_file();
    let date = d(2026, 11, 20);
    let amount = cents(12345);
    let rid = data.add_receipt(ReceiptInput {
        date,
        amount,
        source: "Pine Row".into(),
        note: String::new(),
    });
    let (schedule, due) = data.create_income_schedule(
        ScheduleInput {
            source: "Pine Row".into(),
            amount,
            first_date: date,
            cadence: Cadence::Monthly { last_day: false },
            end_date: None,
            pay_link: None,
        },
        date,
        false,
        false,
    );
    assert_eq!(due.new_pending, 1);
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let dep = deposit(2, date, "PINE ROW PAY", 12345);
    let mut file = FileInput {
        name: "juniper.csv".into(),
        source_account: acct,
        errors: vec![],
        rows: vec![dep.clone()],
    };
    data.start_or_add_import_draft(vec![file.clone()], date);
    let id = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(ReviewAction::UseScheduledIncome { row: id, schedule, nominal: date }, date)
        .unwrap();
    let confirm = data.import_post_confirmation(date).unwrap();
    assert!(matches!(data.post_import_draft(date, &confirm), Ok(PostResult::Posted(_))));
    assert!(data.all_pending_matches().is_empty());
    assert_eq!(data.receipts.len(), 1);
    assert_eq!(data.import.handled[0].outcome, HandledOutcome::ExistingReceipt(rid));

    file.rows.push(ParsedRow { line: 3, ..dep });
    data.start_or_add_import_draft(vec![file], date);
    let dr = data.import.draft.as_ref().unwrap();
    let second = &dr.rows[1];
    assert_eq!(
        second.state,
        RowState::ToReview { reason: ReviewReason::Deposit { matches: vec![] }, changed: None },
        "second identical deposit must come out as new income, not reuse kept receipt"
    );
}

// Item 3 (way 2): A scheduled receipt used once cannot be reused for a second identical deposit.
#[test]
fn scheduled_receipt_cannot_be_reused_for_second_deposit() {
    let mut data = Data::new_file();
    let date = d(2026, 11, 20);
    let amount = cents(284281);
    let (_, due) = data.create_income_schedule(
        ScheduleInput {
            source: "Northstar Studio".into(),
            amount,
            first_date: date,
            cadence: Cadence::Monthly { last_day: false },
            end_date: None,
            pay_link: None,
        },
        date,
        false,
        false,
    );
    assert_eq!(due.recorded.len(), 1);
    let rid = data.receipts[0].id;
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let dep = deposit(2, date, "NORTHSTAR STUDIO PAYROLL", 284281);
    let mut file = FileInput {
        name: "juniper.csv".into(),
        source_account: acct,
        errors: vec![],
        rows: vec![dep.clone()],
    };
    data.start_or_add_import_draft(vec![file.clone()], date);
    let id = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(ReviewAction::UseExistingReceipt { row: id, receipt: rid }, date)
        .unwrap();
    let confirm = data.import_post_confirmation(date).unwrap();
    assert!(matches!(data.post_import_draft(date, &confirm), Ok(PostResult::Posted(_))));
    assert_eq!(data.import.handled[0].outcome, HandledOutcome::ExistingReceipt(rid));

    file.rows.push(ParsedRow { line: 3, ..dep });
    data.start_or_add_import_draft(vec![file], date);
    let second = &data.import.draft.as_ref().unwrap().rows[1];
    assert_eq!(
        second.state,
        RowState::ToReview { reason: ReviewReason::Deposit { matches: vec![] }, changed: None },
        "second identical deposit must come out as new income, not reuse scheduled receipt"
    );
}

// Item 3 (way 3): A receipt created by an import cannot be reused for a second identical deposit.
#[test]
fn imported_receipt_cannot_be_reused_for_second_deposit() {
    let mut data = Data::new_file();
    let date = d(2026, 11, 20);
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let dep = deposit(2, date, "HILLTOP BROKER", 37412);
    let mut file = FileInput {
        name: "juniper.csv".into(),
        source_account: acct,
        errors: vec![],
        rows: vec![dep.clone()],
    };
    data.start_or_add_import_draft(vec![file.clone()], date);
    let id = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(ReviewAction::ConfirmIncome { row: id }, date).unwrap();
    let confirm = data.import_post_confirmation(date).unwrap();
    assert!(matches!(data.post_import_draft(date, &confirm), Ok(PostResult::Posted(_))));
    assert_eq!(data.receipts.len(), 1);
    let rid = data.receipts[0].id;
    assert_eq!(data.import.handled[0].outcome, HandledOutcome::Receipt(rid));

    file.rows.push(ParsedRow { line: 3, ..dep });
    data.start_or_add_import_draft(vec![file], date);
    let second = &data.import.draft.as_ref().unwrap().rows[1];
    assert_eq!(
        second.state,
        RowState::ToReview { reason: ReviewReason::Deposit { matches: vec![] }, changed: None },
        "second identical deposit must come out as new income, not reuse imported receipt"
    );
}

// Item 3 (combined coverage): Handled receipts and scheduled slots of the same row identity count
// together under the coverage rule rather than in two separate lists.
#[test]
fn coverage_rule_counts_handled_receipts_and_scheduled_slots_together() {
    let mut data = Data::new_file();
    let date = d(2026, 11, 20);
    let earlier = d(2026, 11, 18);
    let acct = data.add_source_account("Juniper", SourceKind::Checking, None, None);
    let r1 = data.add_receipt(ReceiptInput {
        date,
        amount: cents(12345),
        source: "Pine Row".into(),
        note: String::new(),
    });
    let (sc, _) = data.create_income_schedule(
        ScheduleInput {
            source: "Pine Row".into(),
            amount: cents(12345),
            first_date: d(2026, 11, 22),
            cadence: Cadence::Monthly { last_day: false },
            end_date: None,
            pay_link: None,
        },
        date,
        false,
        false,
    );

    // Two handled rows with the exact same identity: one Receipt (earlier) and one ScheduledIncome (later).
    let orig = deposit(2, date, "PINE ROW PAY", 12345);
    let id = RowIdentity::from_parsed(acct, &orig);
    data.import.handled.push(HandledRow::new(id.clone(), HandledOutcome::Receipt(r1), earlier));
    data.import.handled.push(HandledRow::new(
        id,
        HandledOutcome::ScheduledIncome { schedule: sc, nominal: d(2026, 11, 22) },
        date,
    ));

    // Covering file has only ONE copy of the original identity plus one bank-changed deposit.
    // Combined coverage allows excluding at most 1 of the 2 handled outcomes (r1), leaving the
    // scheduled slot available to match the changed deposit.
    let changed = deposit(3, date, "PINE ROW PAYROLL ADJ", 12345);
    let ctx = ReviewContext {
        data: &data,
        source_accounts: &data.import.source_accounts,
        rules: &[],
        handled: &data.import.handled,
        today: date,
    };
    let rev = super::ImportReview::new(
        vec![FileInput {
            name: "juniper.csv".into(),
            source_account: acct,
            errors: vec![],
            rows: vec![orig, changed],
        }],
        &ctx,
    );
    let matches = match &rev.rows[1].state {
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } => matches,
        other => panic!("expected Deposit review state, got {other:?}"),
    };
    assert!(
        !matches.iter().any(|c| matches!(c, IncomeCandidate::Receipt { id, .. } if *id == r1)),
        "covered receipt r1 stays excluded"
    );
    assert!(
        matches.iter().any(|c| matches!(
            c,
            IncomeCandidate::UpcomingSchedule { schedule, nominal, .. }
                if *schedule == sc && *nominal == d(2026, 11, 22)
        )),
        "second handled outcome for the missing occurrence must remain available: {matches:?}"
    );
    let _ = layout_signature(&["Date".into(), "Description".into(), "Amount".into()]);
}

fn mapped_card(id: SourceAccountId) -> SourceAccount {
    SourceAccount {
        id, name: "Other card".into(), kind: SourceKind::CreditCard, last_four: None,
        layouts: vec![AccountLayout::Mapped {
            signature: BuiltinLayout::AmexCredit.header_signature(),
            mapping: ColumnMapping {
                date: 0, description: 1, category: None, date_order: DateOrder::MonthDayYear,
                amount: AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut },
            },
        }],
    }
}

// Round-4 follow-up item 2: An Amex-marked file whose rows overlap a saved non-Amex card must ask
// (NeedsConfirmation), never auto-confirm onto that card and reverse its signs.
#[test]
fn amex_file_overlapping_non_amex_card_asks_for_confirmation() {
    let card_id = SourceAccountId(1);
    let shared = ParsedRow {
        line: 2, date: d(2026, 11, 18), payee: "Mobile Payment - Thank You".into(),
        original_description: "MOBILE PAYMENT - THANK YOU".into(), amount: cents(-17213),
        bank_category: None, statement_kind: StatementKind::CardPayment,
    };
    let purchase = ParsedRow {
        line: 3, date: d(2026, 11, 19), payee: "Pine & Row".into(),
        original_description: "PINE & ROW          PORTLAND            OR".into(), amount: cents(4121),
        bank_category: None, statement_kind: StatementKind::Purchase,
    };
    let handled = vec![HandledRow::new(RowIdentity::from_parsed(card_id, &shared), HandledOutcome::Skipped, d(2026, 11, 18))];
    let amex_det = DetectedLayout::Builtin(BuiltinLayout::AmexCredit);
    assert_eq!(
        suggest_source_account_for_table(
            &[mapped_card(card_id)], &handled, &[], "activity.csv", Some(&amex_det), &[shared, purchase], None,
        ),
        SourceAccountSuggestion::NeedsConfirmation(card_id)
    );
}

#[test]
fn multi_account_overlap_suggests_most_hits_with_confirmation_and_single_strong_matches() {
    let (mapped_id, amex_a, amex_b) = (SourceAccountId(1), SourceAccountId(2), SourceAccountId(3));
    let mapped = mapped_card(mapped_id);
    let mk_amex = |id, name: &str| SourceAccount {
        id, name: name.into(), kind: SourceKind::CreditCard, last_four: None,
        layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)],
    };
    let row = |line, day_n, desc: &str, c| ParsedRow {
        line, date: d(2026, 11, day_n), payee: desc.into(), original_description: desc.into(),
        amount: cents(c), bank_category: None, statement_kind: StatementKind::Purchase,
    };
    let (r1, r2, r3, r4) = (
        row(2, 16, "PINE & ROW          PORTLAND            OR", 4121),
        row(3, 17, "LANTERN MARKET      PORTLAND            OR", 1425),
        row(4, 18, "CEDAR BOOKS         PORTLAND            OR", 2317),
        row(5, 19, "QUILL FUEL          PORTLAND            OR", 3317),
    );
    let h = |acct, r: &ParsedRow| HandledRow::new(RowIdentity::from_parsed(acct, r), HandledOutcome::Skipped, r.date);
    let amex_det = DetectedLayout::Builtin(BuiltinLayout::AmexCredit);

    // Astra's case: mapped non-Amex card shares 2 rows, built-in Amex card shares 1 -> mapped card asks.
    let handled_astra = vec![h(mapped_id, &r1), h(mapped_id, &r2), h(amex_a, &r3)];
    assert_eq!(
        suggest_source_account_for_table(
            &[mapped, mk_amex(amex_a, "Amex A")], &handled_astra, &[], "activity.csv",
            Some(&amex_det), &[r1.clone(), r2.clone(), r3.clone()], None,
        ),
        SourceAccountSuggestion::NeedsConfirmation(mapped_id)
    );

    // Two built-in Amex cards: Amex A shares 3 rows, Amex B shares 1 -> Amex A asks; tie -> Ambiguous.
    let two_amex = [mk_amex(amex_a, "Amex A"), mk_amex(amex_b, "Amex B")];
    let handled_two = vec![h(amex_a, &r1), h(amex_a, &r2), h(amex_a, &r3), h(amex_b, &r4)];
    assert_eq!(
        suggest_source_account_for_table(
            &two_amex, &handled_two, &[], "activity.csv", Some(&amex_det),
            &[r1.clone(), r2.clone(), r3.clone(), r4.clone()], None,
        ),
        SourceAccountSuggestion::NeedsConfirmation(amex_a)
    );
    let handled_tie = vec![h(amex_a, &r1), h(amex_b, &r2)];
    assert_eq!(
        suggest_source_account_for_table(
            &two_amex, &handled_tie, &[], "activity.csv", Some(&amex_det),
            &[r1.clone(), r2.clone()], None,
        ),
        SourceAccountSuggestion::Ambiguous(vec![amex_a, amex_b])
    );

    // One account sharing most rows (no other account overlapping) still matches by itself.
    let handled_one = vec![h(amex_a, &r1), h(amex_a, &r2), h(amex_a, &r3)];
    assert_eq!(
        suggest_source_account_for_table(
            &two_amex, &handled_one, &[], "activity.csv", Some(&amex_det),
            &[r1, r2, r3, r4], None,
        ),
        SourceAccountSuggestion::Matched(amex_a)
    );
}
