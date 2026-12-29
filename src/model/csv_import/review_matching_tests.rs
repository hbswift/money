//! Tests for row identity, overlapping files, repeats, bill duplicates (no false positives,
//! bank-changed rows, deleted/edited bills, two rows wanting one bill, multi-candidate selection),
//! and scheduled income deposits (before/after recording, held matches).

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
        layout: None,
    }
}

#[test]
fn overlapping_files_same_file_twice_and_identical_repeats() {
    let today = d(2026, 11, 20);
    let data = Data::new_file();
    let acct = SourceAccountId(1);
    let accounts = vec![card_account(1)];

    // 4 identical rows in one file -> 4 transactions.
    let four = vec![
        row(2, d(2026, 11, 10), "Coffee", "COFFEE  SHOP", 450),
        row(3, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
        row(4, d(2026, 11, 10), "Coffee", "COFFEE   SHOP", 450),
        row(5, d(2026, 11, 10), "Coffee", "COFFEE SHOP", 450),
    ];
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let r = ImportReview::new(
        vec![FileInput { name: "a.csv".into(), source_account: acct, rows: four.clone() }],
        &ctx,
    );
    assert_eq!(r.rows.len(), 4);
    assert_eq!(r.overlapping_rows_collapsed, 0);

    // Same file twice in one import -> still 4 rows, 4 collapsed.
    let dup_file = ImportReview::new(
        vec![
            FileInput { name: "a.csv".into(), source_account: acct, rows: four.clone() },
            FileInput { name: "a_copy.csv".into(), source_account: acct, rows: four.clone() },
        ],
        &ctx,
    );
    assert_eq!(dup_file.rows.len(), 4);
    assert_eq!(dup_file.overlapping_rows_collapsed, 4);

    // Two overlapping files for one account: file1 has 2 copies, file2 has 3 copies -> max(2, 3) = 3!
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
            FileInput { name: "oct.csv".into(), source_account: acct, rows: f1 },
            FileInput { name: "nov.csv".into(), source_account: acct, rows: f2 },
        ],
        &ctx,
    );
    assert_eq!(overlap.rows.len(), 5); // 1 Bakery + 3 Coffee + 1 Market
    assert_eq!(overlap.overlapping_rows_collapsed, 2);

    // Next day's overlapping file against handled rows: if N=2 were handled and import has M=4,
    // first 2 are Skipped (AlreadyImported), last 2 are new.
    let id_coffee = RowIdentity {
        source_account: acct,
        date: d(2026, 11, 10),
        amount: cents(450),
        description: "COFFEE SHOP".into(),
    };
    let handled = vec![
        HandledRow {
            identity: id_coffee.clone(),
            outcome: HandledOutcome::Bill(crate::model::BillId(10)),
            handled_on: d(2026, 11, 11),
        },
        HandledRow {
            identity: id_coffee,
            outcome: HandledOutcome::Bill(crate::model::BillId(11)),
            handled_on: d(2026, 11, 11),
        },
    ];
    let ctx_h = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &handled,
        today,
    };
    let next_day = ImportReview::new(
        vec![FileInput { name: "next.csv".into(), source_account: acct, rows: four }],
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

    // Oct 20 parking ($3.75) was imported earlier as Bill(parking_id).
    let parking_id = data.add_bill(BillInput {
        date: d(2026, 10, 20),
        category: transport,
        amount: cents(375),
        payee: "Elm St Parking".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let handled = vec![HandledRow {
        identity: RowIdentity {
            source_account: acct,
            date: d(2026, 10, 20),
            amount: cents(375),
            description: "ELM ST PARKING".into(),
        },
        outcome: HandledOutcome::Bill(parking_id),
        handled_on: d(2026, 10, 21),
    }];
    let ctx = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &handled,
        today,
    };

    // Case 1: Overlapping file keeps Oct 20 and adds Oct 23 ($3.75, only 3 days later!).
    // Oct 20 is AlreadyImported; Oct 23 must NOT flag Oct 20's imported bill (Ready via past payee!).
    let overlapping = ImportReview::new(
        vec![FileInput {
            name: "chase.csv".into(),
            source_account: acct,
            rows: vec![
                row(2, d(2026, 10, 23), "Elm St Parking", "ELM ST PARKING", 375),
                row(3, d(2026, 10, 20), "Elm St Parking", "ELM ST PARKING", 375),
            ],
        }],
        &ctx,
    );
    assert!(matches!(
        overlapping.rows[1].state,
        RowState::Skipped(SkipReason::AlreadyImported { .. })
    ));
    assert_eq!(overlapping.rows[0].state.bucket(), RowBucket::Ready);

    // Case 2: Non-overlapping file starts on Oct 23 (doesn't cover Oct 20): still NO false duplicate.
    let non_overlap = ImportReview::new(
        vec![FileInput {
            name: "chase_new.csv".into(),
            source_account: acct,
            rows: vec![row(2, d(2026, 10, 23), "Elm St Parking", "ELM ST PARKING", 375)],
        }],
        &ctx,
    );
    assert_eq!(non_overlap.rows[0].state.bucket(), RowBucket::Ready);

    // Case 3: Bank changed the row! Covering file spans Oct 18..Oct 25, Oct 20 "ELM ST PARKING" is
    // GONE, replaced by Oct 21 "ELM STREET GARAGE" for $3.75 -> parking_id IS now a candidate!
    let changed = ImportReview::new(
        vec![FileInput {
            name: "chase_changed.csv".into(),
            source_account: acct,
            rows: vec![
                row(2, d(2026, 10, 25), "Other", "OTHER", 1200),
                row(3, d(2026, 10, 21), "Elm Street Garage", "ELM STREET GARAGE", 375),
                row(4, d(2026, 10, 18), "Start", "START", 900),
            ],
        }],
        &ctx,
    );
    assert!(matches!(
        &changed.rows[1].state,
        RowState::ToReview(ReviewReason::PossibleDuplicate { candidates })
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
        debt: None,
    });
    let b2 = data.add_bill(BillInput {
        date: d(2026, 11, 6),
        category: groceries,
        amount: cents(2500),
        payee: "Market".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let handled = vec![
        HandledRow {
            identity: RowIdentity {
                source_account: acct,
                date: d(2026, 11, 5),
                amount: cents(1999),
                description: "CORNER SHOP".into(),
            },
            outcome: HandledOutcome::Bill(b1),
            handled_on: d(2026, 11, 7),
        },
        HandledRow {
            identity: RowIdentity {
                source_account: acct,
                date: d(2026, 11, 6),
                amount: cents(2500),
                description: "MARKET".into(),
            },
            outcome: HandledOutcome::Bill(b2),
            handled_on: d(2026, 11, 7),
        },
    ];

    // Edit b1 (rename, recategorize, re-date) and delete b2.
    data.update_bill(
        b1,
        BillInput {
            date: d(2026, 11, 4),
            category: health,
            amount: cents(1999),
            payee: "Renamed Shop".into(),
            note: "edited".into(),
            tags: vec!["tag".into()],
            debt: None,
        },
    );
    data.delete_bill(b2);

    let ctx = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &handled,
        today,
    };
    let mut review = ImportReview::new(
        vec![FileInput {
            name: "reimport.csv".into(),
            source_account: acct,
            rows: vec![
                row(2, d(2026, 11, 5), "Corner Shop", "CORNER SHOP", 1999),
                row(3, d(2026, 11, 6), "Market", "MARKET", 2500),
            ],
        }],
        &ctx,
    );
    assert!(matches!(review.rows[0].state, RowState::Skipped(SkipReason::AlreadyImported { .. })));
    assert!(matches!(review.rows[1].state, RowState::Skipped(SkipReason::AlreadyImported { .. })));

    // Deleted bill's row can be added back from Skipped.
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
fn two_rows_wanting_one_bill_are_order_independent_and_keep_all_candidates() {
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
        debt: None,
    });
    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };

    let f_cedar = FileInput {
        name: "c1.csv".into(),
        source_account: a1,
        rows: vec![row(2, d(2026, 11, 16), "Cedar Fiber Web", "CEDAR FIBER WEB", 5500)],
    };
    let f_other = FileInput {
        name: "c2.csv".into(),
        source_account: a2,
        rows: vec![row(2, d(2026, 11, 15), "Mystery Shop", "MYSTERY SHOP", 5500)],
    };

    // File order [other, cedar] vs [cedar, other]: Cedar Fiber MUST claim the bill in both!
    let r_ab = ImportReview::new(vec![f_other.clone(), f_cedar.clone()], &ctx);
    let mut r_ba = ImportReview::new(vec![f_cedar, f_other], &ctx);

    let cedar_ab = r_ab.rows.iter().find(|r| r.display_payee() == "Cedar Fiber Web").unwrap();
    let other_ab = r_ab.rows.iter().find(|r| r.display_payee() == "Mystery Shop").unwrap();
    let cedar_ba = r_ba.rows.iter().find(|r| r.display_payee() == "Cedar Fiber Web").unwrap();
    let other_ba = r_ba.rows.iter().find(|r| r.display_payee() == "Mystery Shop").unwrap();

    assert!(matches!(
        &cedar_ab.state,
        RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) if candidates[0].bill == cedar
    ));
    assert!(matches!(other_ab.state, RowState::ToReview(ReviewReason::NeedsCategory { .. })));
    assert_eq!(cedar_ab.state, cedar_ba.state);
    assert_eq!(other_ab.state, other_ba.state);

    // If Cedar Fiber clicks Add separately, the bill becomes free and Mystery Shop gets offered it!
    let cedar_id = cedar_ba.id;
    let other_id = other_ba.id;
    r_ba.step(ReviewAction::AddSeparately { row: cedar_id }, &ctx).unwrap();
    assert!(matches!(
        &r_ba.row(other_id).unwrap().state,
        RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) if candidates[0].bill == cedar
    ));

    // Multiple candidates for one row: kept best-first, user can pick the 2nd candidate.
    let mut data2 = Data::new_file();
    let other_cat = cat_id(&data2, "Other");
    let far = data2.add_bill(BillInput {
        date: d(2026, 11, 12),
        category: other_cat,
        amount: cents(4000),
        payee: "Unknown Place".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let close = data2.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: other_cat,
        amount: cents(4000),
        payee: "Harbor Cafe".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let ctx2 = ReviewContext { data: &data2, source_accounts: &accounts, rules: &[], handled: &[], today };
    let mut multi = ImportReview::new(
        vec![FileInput {
            name: "m.csv".into(),
            source_account: a1,
            rows: vec![row(2, d(2026, 11, 15), "Harbor Cafe", "HARBOR CAFE", 4000)],
        }],
        &ctx2,
    );
    let RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) = &multi.rows[0].state
    else {
        panic!("expected PossibleDuplicate");
    };
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].bill, close);
    assert_eq!(candidates[1].bill, far);

    // User can choose the 2nd candidate (`far`).
    let rid = multi.rows[0].id;
    multi.step(ReviewAction::UseExistingBill { row: rid, bill: far }, &ctx2).unwrap();
    assert_eq!(multi.row(rid).unwrap().state, RowState::Skipped(SkipReason::MatchedExistingBill(far)));
}

#[test]
fn optimal_bipartite_matching_respects_5_day_window_and_exact_cent_amounts() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let other = cat_id(&data, "Other");
    let a1 = SourceAccountId(1);
    let accounts = vec![card_account(1)];

    // B1 on Nov 10, B2 on Nov 12. R1 on Nov 11 fits both; R2 on Nov 16 fits ONLY B2 (6d from B1).
    // Maximum-cardinality matching must pair R1->B1 and R2->B2.
    let b1 = data.add_bill(BillInput {
        date: d(2026, 11, 10),
        category: other,
        amount: cents(1000),
        payee: "Coffee".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let b2 = data.add_bill(BillInput {
        date: d(2026, 11, 12),
        category: other,
        amount: cents(1000),
        payee: "Coffee".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    // Manual bill $20.00 typed before a $4.00 tip ($24.00 on statement): never matched.
    data.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: other,
        amount: cents(2000),
        payee: "Bistro".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });

    let ctx = ReviewContext { data: &data, source_accounts: &accounts, rules: &[], handled: &[], today };
    let rev = ImportReview::new(
        vec![FileInput {
            name: "opt.csv".into(),
            source_account: a1,
            rows: vec![
                row(2, d(2026, 11, 11), "Coffee", "COFFEE", 1000),
                row(3, d(2026, 11, 16), "Coffee", "COFFEE", 1000),
                row(4, d(2026, 11, 15), "Bistro", "BISTRO", 2400),
                row(5, d(2026, 11, 18), "Coffee", "COFFEE", 1000), // 6d after B2 -> out of window
            ],
        }],
        &ctx,
    );
    assert!(matches!(
        &rev.rows[0].state,
        RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) if candidates[0].bill == b1
    ));
    assert!(matches!(
        &rev.rows[1].state,
        RowState::ToReview(ReviewReason::PossibleDuplicate { candidates }) if candidates[0].bill == b2
    ));
    // Neither the tipped Bistro charge ($24 vs $20) nor the 6-day-away Coffee charge flags as a
    // duplicate; both fall through cleanly to PastPayee suggestion.
    let expected_past = RowState::Ready(ReadyKind::Bill {
        category: other,
        suggestion: Some(SuggestionSource::PastPayee),
        is_refund: false,
    });
    assert_eq!(rev.rows[2].state, expected_past);
    assert_eq!(rev.rows[3].state, expected_past);
}
