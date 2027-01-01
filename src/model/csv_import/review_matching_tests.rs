//! Tests for row identity, overlapping files, repeats, transfer pairing rules, and bill
//! duplicate matching (no false positives, bank-changed rows, deleted/edited bills, two rows
//! sharing one bill, multi-candidate selection, 5-day window, and exact amounts).

use super::{
    FileInput, HandledOutcome, HandledRow, ImportReview, ParsedRow, ReadyKind, ReviewAction,
    ReviewContext, ReviewReason, RowBucket, RowIdentity, RowState, SkipReason, SourceAccount,
    SourceAccountId, SourceKind, StatementKind, SuggestionSource,
};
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

fn row(line: usize, date: Date, payee: &str, raw: &str, amount_cents: i64) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: payee.into(),
        original_description: raw.into(),
        amount: cents(amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    }
}

fn card_account(id: u64) -> SourceAccount {
    SourceAccount {
        id: SourceAccountId(id),
        name: format!("Card {id}"),
        kind: SourceKind::CreditCard,
        last_four: None,
        layouts: Vec::new(),
    }
}

#[test]
fn overlapping_files_same_file_twice_and_identical_repeats() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let acct = SourceAccountId(1);
    let accounts = vec![card_account(1)];

    let four = vec![
        row(2, d(2026, 11, 10), "Coffee", "COFFEE  SHOP", 450),
        row(3, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
        row(4, d(2026, 11, 10), "Coffee", "COFFEE   SHOP", 450),
        row(5, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let r = ImportReview::new(
        vec![FileInput { name: "a.csv".into(), source_account: acct, rows: four.clone(), errors: vec![] }],
        &ctx,
    );
    assert_eq!(r.rows.len(), 4);
    assert_eq!(r.overlapping_rows_collapsed, 0);

    let dup_file = ImportReview::new(
        vec![
            FileInput { name: "a.csv".into(), source_account: acct, rows: four.clone(), errors: vec![] },
            FileInput { name: "a_copy.csv".into(), source_account: acct, rows: four.clone(), errors: vec![] },
        ],
        &ctx,
    );
    assert_eq!(dup_file.rows.len(), 4);
    assert_eq!(dup_file.overlapping_rows_collapsed, 4);

    // Two overlapping files for one account: file1 has 2 copies, file2 has 3 -> max(2, 3) = 3.
    let f1 = vec![
        row(2, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
        row(3, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
        row(4, d(2026, 11, 9), "Bakery", "BAKERY", 800),
    ];
    let f2 = vec![
        row(2, d(2026, 11, 11), "Market", "MARKET", 2200),
        row(3, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
        row(4, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
        row(5, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
    ];
    let overlap = ImportReview::new(
        vec![
            FileInput { name: "oct.csv".into(), source_account: acct, rows: f1, errors: vec![] },
            FileInput { name: "nov.csv".into(), source_account: acct, rows: f2, errors: vec![] },
        ],
        &ctx,
    );
    assert_eq!(overlap.rows.len(), 5);
    assert_eq!(overlap.overlapping_rows_collapsed, 2);

    // N=2 handled before, M=4 in import -> first 2 Skipped (AlreadyImported), last 2 new.
    let id_coffee = RowIdentity {
        source_account: acct,
        date: d(2026, 11, 10),
        amount: cents(450),
        description: "COFFEE SHOP".into(),
    };
    let handled = vec![
        HandledRow::new(id_coffee.clone(), HandledOutcome::Bill(crate::model::BillId(10)), d(2026, 11, 11)),
        HandledRow::new(id_coffee, HandledOutcome::Bill(crate::model::BillId(11)), d(2026, 11, 11)),
    ];
    let ctx_h =
        ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &handled, today };
    let next_day = ImportReview::new(
        vec![FileInput { name: "next.csv".into(), source_account: acct, rows: four, errors: vec![] }],
        &ctx_h,
    );
    let skipped = next_day
        .rows
        .iter()
        .filter(|r| matches!(r.state, RowState::Skipped(SkipReason::AlreadyImported { .. })))
        .count();
    let new_rows = next_day.rows.iter().filter(|r| r.state.bucket() == RowBucket::ToReview).count();
    assert_eq!((skipped, new_rows), (2, 2));
}

#[test]
fn repeated_small_charges_do_not_false_duplicate_and_bank_changed_row_does_match() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let transport = cat_id(&data, "Transport");
    let acct = SourceAccountId(1);
    let accounts = vec![card_account(1)];

    let parking_id = data.add_bill(BillInput {
        date: d(2026, 10, 20),
        category: transport,
        amount: cents(375),
        payee: "Elm St Parking".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let handled = vec![HandledRow::new(
        RowIdentity {
            source_account: acct,
            date: d(2026, 10, 20),
            amount: cents(375),
            description: "ELM ST PARKING".into(),
        },
        HandledOutcome::Bill(parking_id),
        d(2026, 10, 21),
    )];
    let ctx =
        ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &handled, today };

    let overlapping = ImportReview::new(
        vec![FileInput {
            name: "chase.csv".into(),
            source_account: acct,
            rows: vec![
                row(2, d(2026, 10, 23), "Elm St Parking", "ELM ST PARKING", 375),
                row(3, d(2026, 10, 20), "Elm St Parking", "ELM ST PARKING", 375),
            ], errors: vec![] }],
        &ctx,
    );
    assert!(matches!(
        overlapping.rows[1].state,
        RowState::Skipped(SkipReason::AlreadyImported { .. })
    ));
    assert_eq!(overlapping.rows[0].state.bucket(), RowBucket::Ready);

    let non_overlap = ImportReview::new(
        vec![FileInput {
            name: "chase_new.csv".into(),
            source_account: acct,
            rows: vec![row(2, d(2026, 10, 23), "Elm St Parking", "ELM ST PARKING", 375)], errors: vec![] }],
        &ctx,
    );
    assert_eq!(non_overlap.rows[0].state.bucket(), RowBucket::Ready);

    // Bank changed the row in a covering file -> parking_id becomes a candidate.
    let changed = ImportReview::new(
        vec![FileInput {
            name: "chase_changed.csv".into(),
            source_account: acct,
            rows: vec![
                row(2, d(2026, 10, 25), "Other", "OTHER", 1200),
                row(3, d(2026, 10, 21), "Elm Street Garage", "ELM STREET GARAGE", 375),
                row(4, d(2026, 10, 18), "Start", "START", 900),
            ], errors: vec![] }],
        &ctx,
    );
    assert!(matches!(
        &changed.rows[1].state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, changed: None }
            if candidates.len() == 1 && candidates[0].bill == parking_id
    ));
}

#[test]
fn deleted_and_edited_bills_stay_remembered_and_can_be_added_back() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let groceries = cat_id(&data, "Groceries");
    let health = cat_id(&data, "Health");
    let acct = SourceAccountId(1);
    let accounts = vec![card_account(1)];

    let b1 = data.add_bill(BillInput {
        date: d(2026, 11, 5),
        category: groceries,
        amount: cents(1999),
        payee: "Corner Shop".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let b2 = data.add_bill(BillInput {
        date: d(2026, 11, 6),
        category: groceries,
        amount: cents(2500),
        payee: "Market".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let handled = vec![
        HandledRow::new(
            RowIdentity {
                source_account: acct,
                date: d(2026, 11, 5),
                amount: cents(1999),
                description: "CORNER SHOP".into(),
            },
            HandledOutcome::Bill(b1),
            d(2026, 11, 7),
        ),
        HandledRow::new(
            RowIdentity {
                source_account: acct,
                date: d(2026, 11, 6),
                amount: cents(2500),
                description: "MARKET".into(),
            },
            HandledOutcome::Bill(b2),
            d(2026, 11, 7),
        ),
    ];

    data.update_bill(
        b1,
        BillInput {
            date: d(2026, 11, 4),
            category: health,
            amount: cents(1999),
            payee: "Renamed Shop".into(),
            note: "edited".into(),
            tags: vec!["tag".into()],
            debt: None, splits: Vec::new()
        },
    );
    data.delete_bill(b2);

    let ctx =
        ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &handled, today };
    let mut review = ImportReview::new(
        vec![FileInput {
            name: "reimport.csv".into(),
            source_account: acct,
            rows: vec![
                row(2, d(2026, 11, 5), "Corner Shop", "CORNER SHOP", 1999),
                row(3, d(2026, 11, 6), "Market", "MARKET", 2500),
            ], errors: vec![] }],
        &ctx,
    );
    assert!(matches!(review.rows[0].state, RowState::Skipped(SkipReason::AlreadyImported { .. })));
    assert!(matches!(review.rows[1].state, RowState::Skipped(SkipReason::AlreadyImported { .. })));

    let deleted_row_id = review.rows[1].id;
    review
        .step(
            ReviewAction::AddSkippedAsBill { row: deleted_row_id, category: Some(groceries) },
            &ctx,
        )
        .unwrap();
    assert_eq!(review.row(deleted_row_id).unwrap().state.bucket(), RowBucket::Ready);
}

#[test]
fn two_rows_and_one_bill_both_flag_and_other_clears_when_claimed() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let internet = cat_id(&data, "Internet");
    let a1 = SourceAccountId(1);
    let a2 = SourceAccountId(2);
    let accounts = vec![card_account(1), card_account(2)];

    let cedar = data.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: internet,
        amount: cents(5500),
        payee: "Cedar Fiber".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    // Manual bill $20 typed before a $4 tip ($24 on statement) must never match.
    data.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: internet,
        amount: cents(2000),
        payee: "Bistro".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let mut rev = ImportReview::new(
        vec![
            FileInput {
                name: "c1.csv".into(),
                source_account: a1,
                rows: vec![
                    row(2, d(2026, 11, 16), "Cedar Fiber", "CEDAR FIBER", 5500),
                    row(3, d(2026, 11, 15), "Bistro", "BISTRO", 2400),
                    row(4, d(2026, 11, 21 - 1), "Cedar Fiber", "CEDAR FIBER LATE", 5500),
                ], errors: vec![] },
            FileInput {
                name: "c2.csv".into(),
                source_account: a2,
                rows: vec![row(2, d(2026, 11, 15), "Cedar Fiber", "CEDAR FIBER", 5500)], errors: vec![] },
        ],
        &ctx,
    );

    // Fix 5: BOTH rows within ±5 days of `cedar` are flagged (neither is hidden as Ready).
    let r1 = rev.rows[0].id;
    let r_tip = rev.rows[1].id;
    let r_day5 = rev.rows[2].id;
    let r2 = rev.rows[3].id;
    for id in [r1, r_day5, r2] {
        assert!(matches!(
            &rev.row(id).unwrap().state,
            RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, changed: None }
                if candidates.len() == 1 && candidates[0].bill == cedar
        ));
    }
    // Tipped Bistro ($24 vs $20) is NOT a duplicate and falls through to PastPayee.
    assert_eq!(
        rev.row(r_tip).unwrap().state,
        RowState::Ready(ReadyKind::Bill {
            category: internet,
            splits: Vec::new(),
            suggestion: Some(SuggestionSource::PastPayee),
            is_refund: false,
        })
    );

    // AddSeparately on r_day5 clears it to Ready while leaving `cedar` still offered to r1 and r2.
    rev.step(ReviewAction::AddSeparately { row: r_day5 }, &ctx).unwrap();
    assert_eq!(rev.row(r_day5).unwrap().state.bucket(), RowBucket::Ready);
    assert!(matches!(
        &rev.row(r2).unwrap().state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, changed: None }
            if candidates.len() == 1 && candidates[0].bill == cedar
    ));

    // When r1 claims `cedar`, r2 loses `cedar` and clears by itself to Ready!
    rev.step(ReviewAction::UseExistingBill { row: r1, bill: cedar }, &ctx).unwrap();
    assert_eq!(rev.row(r1).unwrap().state, RowState::Skipped(SkipReason::MatchedExistingBill(cedar)));
    assert_eq!(rev.row(r2).unwrap().state.bucket(), RowBucket::Ready);

    // Multiple candidates are ranked best-first (name then date) and user can pick the 2nd.
    let mut data2 = Data::new_file();
    let other_cat = cat_id(&data2, "Other");
    let far = data2.add_bill(BillInput {
        date: d(2026, 11, 12),
        category: other_cat,
        amount: cents(4000),
        payee: "Unknown Place".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let close = data2.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: other_cat,
        amount: cents(4000),
        payee: "Harbor Cafe".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    let ctx2 = ReviewContext { data: &data2, source_accounts: &accounts, rules: &[], handled: &[], today };
    let mut multi = ImportReview::new(
        vec![FileInput {
            name: "m.csv".into(),
            source_account: a1,
            rows: vec![row(2, d(2026, 11, 15), "Harbor Cafe", "HARBOR CAFE", 4000)], errors: vec![] }],
        &ctx2,
    );
    let RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } =
        &multi.rows[0].state
    else {
        panic!("expected PossibleDuplicate");
    };
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].bill, close);
    assert_eq!(candidates[1].bill, far);
    let rid = multi.rows[0].id;
    multi.step(ReviewAction::UseExistingBill { row: rid, bill: far }, &ctx2).unwrap();
    assert_eq!(multi.row(rid).unwrap().state, RowState::Skipped(SkipReason::MatchedExistingBill(far)));
}
