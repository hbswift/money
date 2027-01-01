//! Headless scenes for every CSV import screen and state (listed in `docs/scenes.md`).

use super::ImportView;
use super::files::{CsvFileError, ReadFileOutcome};
use super::scene_data::{
    AMBIGUOUS_DATE_CSV, JUNIPER_CSV, cat, day, resolve_worked, stage_bytes,
    stage_unfamiliar_juniper, worked_app, worked_book, worked_inputs,
};
use crate::app::{App, Route, Scene};
use crate::model::csv_import::{
    AccountLayout, BuiltinLayout, FileRowError, HandledOutcome, HandledRow, PostOutcome,
    PostRecheck, ReviewAction, RowBucket, RowIdentity, SkippedBreakdown, SourceKind,
};
use crate::model::expenses::BillInput;
use crate::model::{BillId, Money};

pub const SCENES: &[Scene] = &[
    ("import-picker-empty", |s| {
        let (data, ..) = worked_book();
        *s = App::scene(data, Route::Expenses);
        s.open_csv_import(false);
    }),
    ("import-picker", |s| {
        let (data, ..) = worked_book();
        let mut app = App::scene(data, Route::Expenses);
        app.open_csv_import(false);
        if let Some(p) = &mut app.import.picker {
            let today = app.today;
            let id1 = stage_bytes(p, "Chase4821_Activity.csv", include_bytes!("../model/csv_import/fixtures/chase_credit.csv"), &app.data, today);
            stage_bytes(p, "Amex3102_Activity.csv", include_bytes!("../model/csv_import/fixtures/amex_credit.csv"), &app.data, today);
            stage_bytes(p, "Chase0526_Checking.csv", include_bytes!("../model/csv_import/fixtures/chase_checking.csv"), &app.data, today);
            stage_unfamiliar_juniper(p, &app.data, today);
            p.selected = Some(id1);
        }
        *s = app;
    }),
    ("import-picker-ambiguous", |s| {
        let (mut data, ..) = worked_book();
        data.add_source_account("Chase card (second)", SourceKind::CreditCard, Some("4821".into()), Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
        let mut app = App::scene(data, Route::Expenses);
        app.open_csv_import(false);
        if let Some(p) = &mut app.import.picker {
            let chase_csv = include_bytes!("../model/csv_import/fixtures/chase_credit.csv");
            let id1 = stage_bytes(p, "Chase4821_Activity.csv", chase_csv, &app.data, app.today);
            let bad = ReadFileOutcome {
                path: "BrokenExport.csv".into(),
                file_name: "BrokenExport.csv".into(),
                result: Err(CsvFileError::Unreadable),
            };
            p.stage_read_outcome(bad, &app.data, app.today);
            p.selected = Some(id1);
        }
        *s = app;
    }),
    ("import-mapping", |s| {
        let (data, ..) = worked_book();
        let mut app = App::scene(data, Route::Expenses);
        app.open_csv_import(false);
        let fid = {
            let p = app.import.picker.as_mut().unwrap();
            let id = stage_bytes(p, "Juniper3349.csv", JUNIPER_CSV, &app.data, app.today);
            p.files[0].account_status = super::files::AccountStatus::Chosen;
            p.selected = Some(id);
            id
        };
        app.open_column_mapping(fid, false);
        *s = app;
    }),
    ("import-mapping-ambiguous-date", |s| {
        let (data, ..) = worked_book();
        let mut app = App::scene(data, Route::Expenses);
        app.open_csv_import(false);
        let fid = {
            let p = app.import.picker.as_mut().unwrap();
            let id = stage_bytes(p, "HarborStatement.csv", AMBIGUOUS_DATE_CSV, &app.data, app.today);
            p.files[0].account_status = super::files::AccountStatus::Chosen;
            p.selected = Some(id);
            id
        };
        app.open_column_mapping(fid, false);
        *s = app;
    }),
    ("import-transactions", |s| {
        let (app, _) = worked_app(true);
        *s = app;
    }),
    ("import-merchants", |s| {
        let (mut app, _) = worked_app(true);
        app.import.view = ImportView::Merchants;
        *s = app;
    }),
    ("import-compare", |s| {
        let (mut app, _) = worked_app(true);
        app.import.filter.bucket = Some(RowBucket::ToReview);
        if let Some(id) = find_desc(&app, "CEDAR FIBER WEB PAY") {
            app.select_import_row(id, true);
        }
        *s = app;
    }),
    ("import-income", |s| {
        let (mut app, _) = worked_app(true);
        if let Some(id) = find_desc(&app, "NORTHSTAR STUDIO PAYROLL") {
            app.select_import_row(id, true);
        }
        *s = app;
    }),
    ("import-transfer", |s| {
        let (mut app, _) = worked_app(true);
        app.import.filter.bucket = Some(RowBucket::Skipped);
        if let Some(id) = find_desc(&app, "CHASE CARD AUTOPAY") {
            app.select_import_row(id, true);
            app.import.pair_row = Some(id);
        }
        *s = app;
    }),
    ("import-bulk", |s| {
        let (mut app, _) = worked_app(true);
        let ids: Vec<_> = app
            .data
            .import
            .draft
            .as_ref()
            .unwrap()
            .filtered_rows(&app.import.filter)
            .into_iter()
            .take(3)
            .map(|r| r.id)
            .collect();
        for id in ids {
            app.import.multi_selected.insert(id);
        }
        app.import.bulk_tags_open = true;
        *s = app;
    }),
    ("import-tags", |s| {
        let (mut app, _) = worked_app(true);
        if let Some(id) = find_desc(&app, "LANTERN MKT #032") {
            let _ = app.step_import_draft(ReviewAction::SetTags {
                rows: vec![id],
                tags: vec!["weekly".into(), "reimbursable".into()],
            });
            app.select_import_row(id, true);
        }
        *s = app;
    }),
    ("import-rules", |s| {
        let (mut app, cedar) = worked_app(true);
        resolve_worked(&mut app, cedar);
        app.import.rules_open = true;
        *s = app;
    }),
    ("import-row-errors", |s| {
        let (mut app, _) = worked_app(true);
        if let Some(draft) = &mut app.data.import.draft {
            if let Some(f) = draft.files.first_mut() {
                f.errors.push(FileRowError {
                    line: 9,
                    field: "Transaction Date".into(),
                    reason: "Date is in the future.".into(),
                });
            }
            if let Some(f) = draft.files.get_mut(2) {
                f.errors.push(FileRowError {
                    line: 14,
                    field: "Amount".into(),
                    reason: "Not a valid amount.".into(),
                });
            }
        }
        app.import.errors_open = true;
        *s = app;
    }),
    ("import-post", |s| {
        let (mut app, cedar) = worked_app(true);
        resolve_worked(&mut app, cedar);
        app.import.post_dialog = Some(Default::default());
        *s = app;
    }),
    ("import-post-links", |s| {
        let (mut app, cedar) = worked_app(true);
        resolve_worked(&mut app, cedar);
        // Add a Nov 20 snapshot and a loan with a manual Saved vs grew entry for Nov 1 – Nov 20,
        // then add the Nov 16 Checking row separately and link it to that loan so Saved vs grew asks.
        if let Some(row_id) = find_desc(&app, "CEDAR FIBER WEB PAY")
            && let Some(prev) = app.data.snapshots.last().cloned()
        {
            let loan = app.data.add_account("Home equity loan", crate::model::AccountCategory::Loan);
            let b = crate::model::Balance { account: loan, amount: Money::from_units(18_500), by: Default::default() };
            if let Some(last) = app.data.snapshots.last_mut() {
                last.balances.push(b);
            }
            let mut bal = prev.balances.clone();
            bal.push(b);
            let nov20 = app.data.save_snapshot(None, day(11, 20), "", bal);
            app.data.set_paid_in(loan, prev.id, nov20, Some(Money::from_units(1_200)), None);
            let _ = app.step_import_draft(ReviewAction::Restore { row: row_id });
            let _ = app.step_import_draft(ReviewAction::AddSeparately { row: row_id });
            let _ = app.step_import_draft(ReviewAction::SetDebt { row: row_id, debt: Some(loan) });
        }
        app.import.post_dialog = Some(Default::default());
        *s = app;
    }),
    ("import-draft-saved", |s| {
        let (mut app, cedar) = worked_app(true);
        let health = cat(&app.data, "Health");
        let filter = app.import.filter;
        if let Some(rx) = find_desc(&app, "EAST PIER PHARM #014") {
            let _ = app.step_import_draft(ReviewAction::ApplyCategoryToMerchant {
                row: rx,
                category: health,
                filter,
                remember_rule: true,
            });
        }
        if let Some(net) = find_desc(&app, "CEDAR FIBER WEB PAY") {
            let _ = app.step_import_draft(ReviewAction::UseExistingBill { row: net, bill: cedar });
        }
        app.sync_import_selection();
        app.import.draft_saved = true;
        *s = app;
    }),
    ("import-discard", |s| {
        let (mut app, _) = worked_app(true);
        app.import.discard_confirm = true;
        *s = app;
    }),
    ("import-spending-draft", |s| {
        let (mut app, cedar) = worked_app(false);
        let health = cat(&app.data, "Health");
        let filter = app.import.filter;
        if let Some(rx) = find_desc(&app, "EAST PIER PHARM #014") {
            let _ = app.step_import_draft(ReviewAction::ApplyCategoryToMerchant {
                row: rx,
                category: health,
                filter,
                remember_rule: false,
            });
        }
        if let Some(net) = find_desc(&app, "CEDAR FIBER WEB PAY") {
            let _ = app.step_import_draft(ReviewAction::UseExistingBill { row: net, bill: cedar });
        }
        *s = app;
    }),
    ("import-spending-posted", |s| {
        let (mut data, ..) = worked_book();
        let health = cat(&data, "Health");
        data.add_bill(BillInput {
            date: day(11, 18),
            category: health,
            amount: Money::from_cents(1680),
            payee: "East Pier Pharmacy".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
        let mut app = App::scene(data, Route::Expenses);
        app.import.last_post = Some(PostOutcome {
            bills: 5,
            bills_total: Money::from_cents(11019),
            refunds: 1,
            refunds_total: Money::from_cents(-920),
            spending_added: Money::from_cents(10099),
            receipts: 1,
            income_added: Money::from_cents(284281),
            entries: 7,
            skipped: SkippedBreakdown { transfer: 4, in_book: 1, duplicate: 1, ..Default::default() },
            rules_saved: 1,
            handled_recorded: 12,
            ..Default::default()
        });
        *s = app;
    }),
    ("import-empty-filter", |s| {
        let (mut app, _) = worked_app(true);
        if let Some(sav) = app.data.import.source_accounts.iter().find(|a| a.kind == SourceKind::Savings).map(|a| a.id) {
            app.import.filter.account = Some(sav);
            app.import.filter.bucket = Some(RowBucket::ToReview);
            app.sync_import_selection();
        }
        *s = app;
    }),
    ("import-nothing-new", |s| {
        let (mut data, accts, _) = worked_book();
        let inputs = worked_inputs(accts);
        // Mark every row in Chase card file as already handled.
        for row in &inputs[0].rows {
            data.import.handled.push(HandledRow::new(
                RowIdentity::from_parsed(accts[0], row),
                HandledOutcome::Bill(BillId(88_888)),
                day(11, 19),
            ));
        }
        data.start_or_add_import_draft(vec![inputs[0].clone()], day(11, 20));
        let mut app = App::scene(data, Route::Expenses);
        app.import.open = true;
        app.sync_import_selection();
        *s = app;
    }),
    ("import-recheck", |s| {
        let (mut app, _) = worked_app(true);
        app.import.filter.bucket = Some(RowBucket::ToReview);
        app.import.recheck = Some(PostRecheck {
            to_review: 1,
            invalidated: Vec::new(),
            newly_flagged: Vec::new(),
            changes: vec!["1 row\u{2019}s matched bill changed.".into()],
        });
        app.sync_import_selection();
        *s = app;
    }),
    ("import-picker-change-columns", |s| {
        use crate::model::csv_import::{AmountColumns, AmountSign, ColumnMapping, DateOrder, layout_signature};
        let (mut data, ..) = worked_book();
        let sig = layout_signature(&[
            "Posted".into(), "Purchased".into(), "Narrative".into(), "Merchant".into(), "Change".into(),
        ]);
        data.add_source_account(
            "Juniper card",
            SourceKind::CreditCard,
            Some("3349".into()),
            Some(AccountLayout::Mapped {
                signature: sig,
                mapping: ColumnMapping {
                    date: 1,
                    description: 3,
                    amount: AmountColumns::Signed { column: 4, sign: AmountSign::NegativeIsOut },
                    date_order: DateOrder::MonthDayYear,
                    category: None,
                },
            }),
        );
        let mut app = App::scene(data, Route::Expenses);
        app.open_csv_import(false);
        if let Some(p) = &mut app.import.picker {
            let id = stage_bytes(p, "Juniper3349.csv", JUNIPER_CSV, &app.data, app.today);
            p.selected = Some(id);
        }
        *s = app;
    }),
    ("import-picker-confirm", |s| {
        let (data, ..) = worked_book();
        let mut app = App::scene(data, Route::Expenses);
        app.open_csv_import(false);
        if let Some(p) = &mut app.import.picker {
            let amex = include_bytes!("../model/csv_import/fixtures/amex_credit.csv");
            let id = stage_bytes(p, "activity.csv", amex, &app.data, app.today);
            p.selected = Some(id);
        }
        *s = app;
    }),
    ("import-overlap", |s| {
        let (mut data, accts, _) = worked_book();
        let mut inputs = worked_inputs(accts);
        let mut second = inputs[0].clone();
        second.name = "Chase4821_Overlap.csv".into();
        second.rows.truncate(3);
        inputs.push(second);
        data.start_or_add_import_draft(inputs, day(11, 20));
        let mut app = App::scene(data, Route::Expenses);
        app.import.open = true;
        app.sync_import_selection();
        *s = app;
    }),
    ("import-add-refund", |s| {
        let (mut data, accts, _) = worked_book();
        data.start_or_add_import_draft(
            vec![crate::model::csv_import::FileInput {
                name: "360Checking0526.csv".into(),
                source_account: accts[2],
                rows: vec![crate::model::csv_import::ParsedRow {
                    line: 2,
                    date: day(11, 14),
                    payee: "Harbor Supply".into(),
                    original_description: "HARBOR SUPPLY REFUND".into(),
                    amount: Money::from_cents(-2850),
                    bank_category: None,
                    statement_kind: crate::model::csv_import::StatementKind::Deposit,
                }],
                errors: vec![],
            }],
            day(11, 20),
        );
        let mut app = App::scene(data, Route::Expenses);
        app.import.open = true;
        app.sync_import_selection();
        *s = app;
    }),
    ("import-spending-empty", |s| {
        *s = App::scene(crate::model::Data::new_file(), Route::Expenses);
    }),
    ("import-undo-choice", |s| {
        let (mut app, _) = worked_app(true);
        if let Some(id) = find_desc(&app, "NORTHSTAR STUDIO PAYROLL") {
            let _ = app.step_import_draft(ReviewAction::AddSkippedAsBill { row: id, category: None });
            app.select_import_row(id, true);
        }
        *s = app;
    }),
    ("import-merchants-many", |s| {
        let mut data = crate::model::Data::new_file();
        let date = day(11, 20);
        let acct = data.add_source_account("Juniper card", SourceKind::CreditCard, Some("3349".into()), None);
        let rows = (0..5000)
            .map(|i| crate::model::csv_import::ParsedRow {
                line: 2 + i,
                date,
                payee: format!("Pine Row {}", i % 250),
                original_description: format!("PINE ROW {i}"),
                amount: Money::from_cents(12345),
                bank_category: None,
                statement_kind: crate::model::csv_import::StatementKind::Purchase,
            })
            .collect();
        data.start_or_add_import_draft(
            vec![crate::model::csv_import::FileInput {
                name: "Juniper3349.csv".into(),
                source_account: acct,
                errors: vec![],
                rows,
            }],
            date,
        );
        let mut app = App::scene(data, Route::Expenses);
        app.import.open = true;
        app.import.view = ImportView::Merchants;
        app.sync_import_selection();
        *s = app;
    }),
    ("import-compact-notices", |s| {
        let (mut app, _) = worked_app(true);
        if let Some(draft) = &mut app.data.import.draft {
            draft.files[0].errors.push(FileRowError {
                line: 9,
                field: "Amount".into(),
                reason: "Missing amount.".into(),
            });
            draft.overlapping_rows_collapsed = 3;
        }
        *s = app;
    }),
    ("import-spending-empty-year", |s| {
        let (base, _) = worked_app(false);
        let mut data = base.data;
        data.normalize();
        let mut app = App::scene(data, Route::Expenses);
        app.today = crate::model::Date::new(2027, 1, 2).unwrap();
        app.recompute_import_draft();
        *s = app;
    }),
];

fn find_desc(app: &App, desc: &str) -> Option<crate::model::csv_import::ImportRowId> {
    let draft = app.data.import.draft.as_ref()?;
    draft
        .rows
        .iter()
        .find(|r| draft.parsed(r).is_some_and(|p| p.original_description == desc))
        .map(|r| r.id)
}
