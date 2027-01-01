//! Headless UI tests for splitting a purchase row inside CSV import review (issue #35).

use rune::Key;

use crate::app::{App, Route};
use crate::books::write::to_bytes;
use crate::model::csv_import::{
    AccountLayout, BuiltinLayout, FileInput, ParsedRow, RowBucket, RowState, SkipReason,
    SourceKind, StatementKind,
};
use crate::model::splits::SplitLine;
use crate::model::{CategoryId, Data, Date, Money};
use crate::testutil::{boxed_runtime_at, frames, press, runtime, shows_text, type_text};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cat(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

#[test]
fn csv_review_unfinished_split_persists_then_posts_and_reimports_nothing_new() {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat(&data, "Groceries");
    let acct = data.add_source_account(
        "Chase card",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    let file_input = FileInput {
        name: "chase.csv".into(),
        source_account: acct,
        rows: vec![ParsedRow {
            line: 2,
            date: d(2026, 11, 16),
            original_description: "COSTCO WHSE #104".into(),
            payee: "Costco".into(),
            amount: Money::from_units(120),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        }],
        errors: Vec::new(),
    };
    data.start_or_add_import_draft(vec![file_input.clone()], d(2026, 11, 20));

    let mut app = App::scene(data, Route::Expenses);
    app.import.open = true;
    app.sync_import_selection();
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Click Split in single-row detail card.
    rt.click("import/detail/split");
    frames(&mut rt, 15);
    assert!(rt.state.import.split_dialog.is_some());

    // Enter Groceries $85 and Household (blank amount).
    rt.update(|_, tx| tx.focus("import/split/cat-1-trigger", true));
    frames(&mut rt, 3);
    press(&mut rt, Key::Down);
    frames(&mut rt, 12);
    type_text(&mut rt, "groc");
    frames(&mut rt, 15);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 8);
    rt.click("import/split/amt-1");
    frames(&mut rt, 2);
    type_text(&mut rt, "85");
    rt.update(|_, tx| tx.focus("import/split/cat-2-trigger", true));
    frames(&mut rt, 3);
    press(&mut rt, Key::Down);
    frames(&mut rt, 12);
    press(&mut rt, Key::End);
    frames(&mut rt, 15);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 8);

    // Clicking Save split while unfinished refuses with inline message.
    rt.click("import/split/submit");
    frames(&mut rt, 10);
    assert!(rt.state.import.split_dialog.is_some());

    // Save unfinished keeps the draft split, closes dialog, leaves row in To review, hides Remember.
    rt.click("import/split/save-unfinished");
    frames(&mut rt, 15);
    assert!(rt.state.import.split_dialog.is_none());
    let row_id = rt.state.data.import.draft.as_ref().unwrap().rows[0].id;
    assert_eq!(
        rt.state.data.import.draft.as_ref().unwrap().row(row_id).unwrap().state.bucket(),
        RowBucket::ToReview
    );
    let review_tree = rt.accessibility_json();
    assert!(shows_text(&review_tree, "Finish split"));
    assert!(rt.find("import/detail/remember").is_none());
    assert!(rt.find("import/detail/apply-all").is_none());

    // Save book bytes and reopen: unfinished split persists and still blocks posting.
    let bytes = to_bytes(&rt.state.data).unwrap();
    let mut reopened_data = crate::books::folder::parse(&bytes).unwrap();
    reopened_data.recompute_import_draft(d(2026, 11, 20));
    let mut reopened_app = App::scene(reopened_data, Route::Expenses);
    reopened_app.import.open = true;
    reopened_app.sync_import_selection();
    let mut rt2 = runtime(reopened_app);
    rt2.frame(0.0);
    assert!(shows_text(&rt2.accessibility_json(), "Finish split"));
    assert!(!rt2.state.data.import_post_confirmation(d(2026, 11, 20)).unwrap().preview.can_post());

    // Click Finish split, fill $35 on line 2, and Save split.
    rt2.click("import/detail/edit-split");
    frames(&mut rt2, 15);
    rt2.click("import/split/amt-2");
    frames(&mut rt2, 2);
    type_text(&mut rt2, "35");
    frames(&mut rt2, 5);
    assert!(shows_text(&rt2.accessibility_json(), "$0.00 left to split"));
    rt2.click("import/split/submit");
    frames(&mut rt2, 15);
    assert!(rt2.state.import.split_dialog.is_none());
    assert_eq!(
        rt2.state.data.import.draft.as_ref().unwrap().row(row_id).unwrap().state.bucket(),
        RowBucket::Ready
    );
    assert!(rt2.state.data.import.draft.as_ref().unwrap().pending_rules.is_empty());

    // Post the draft -> ONE $120 split bill in book.
    rt2.click("import/footer/review-post");
    frames(&mut rt2, 15);
    rt2.click("import/post/confirm");
    frames(&mut rt2, 20);
    assert_eq!(rt2.state.data.bills.len(), 1);
    let bill = &rt2.state.data.bills[0];
    assert_eq!(bill.amount, Money::from_units(120));
    assert_eq!(bill.splits, vec![
        SplitLine { category: groceries, amount: Money::from_units(85) },
        SplitLine { category: household, amount: Money::from_units(35) },
    ]);

    // Re-importing the same CSV file shows Nothing new (AlreadyImported).
    rt2.update(|s, _| {
        s.data.start_or_add_import_draft(vec![file_input.clone()], d(2026, 11, 20));
        s.import.open = true;
        s.sync_import_selection();
    });
    frames(&mut rt2, 10);
    assert!(matches!(
        rt2.state.data.import.draft.as_ref().unwrap().rows[0].state,
        RowState::Skipped(SkipReason::AlreadyImported { .. })
    ));
    assert!(shows_text(&rt2.accessibility_json(), "Nothing new in these files"));
}

#[test]
fn csv_split_dialog_six_lines_at_min_size_scrolls_error_into_view_and_focuses_line() {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat(&data, "Groceries");
    let water = cat(&data, "Water");
    let elec = cat(&data, "Electricity");
    let health = cat(&data, "Health");
    let other = cat(&data, "Other");
    let acct = data.add_source_account(
        "Chase card",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    data.start_or_add_import_draft(
        vec![FileInput {
            name: "chase.csv".into(),
            source_account: acct,
            rows: vec![ParsedRow {
                line: 2,
                date: d(2026, 11, 16),
                original_description: "DEPT STORE #12".into(),
                payee: "Department Store".into(),
                amount: Money::from_units(320),
                bank_category: None,
                statement_kind: StatementKind::Purchase,
            }],
            errors: Vec::new(),
        }],
        d(2026, 11, 20),
    );
    let row_id = data.import.draft.as_ref().unwrap().rows[0].id;
    let mut app = App::scene(data, Route::Expenses);
    app.import.open = true;
    app.sync_import_selection();
    app.import.split_dialog = Some(crate::import::ImportSplitDialog {
        row: row_id,
        draft: crate::expenses::split_editor::SplitDraft::from_splits(&[
            SplitLine { category: groceries, amount: Money::from_units(80) },
            SplitLine { category: household, amount: Money::from_units(65) },
            SplitLine { category: health, amount: Money::from_units(55) },
            SplitLine { category: water, amount: Money::from_units(45) },
            SplitLine { category: elec, amount: Money::from_units(40) },
            SplitLine { category: other, amount: Money::from_units(20) },
        ]),
    });
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    rt.frame(0.0);
    frames(&mut rt, 10);

    rt.click("import/split/submit");
    frames(&mut rt, 15);
    assert!(rt.state.import.split_dialog.is_some());
    assert!(
        rt.state.import.split_dialog.as_ref().unwrap().draft.lines[5].amount.edit.focused,
        "expected last split line amount focused"
    );

    let els = rt.elements();
    let dlg = els.iter().find(|e| e.key.as_deref() == Some("import/split-dialog")).expect("dialog");
    let err = els.iter().find(|e| e.key.as_deref() == Some("import/split/error")).expect("error");
    let status = els.iter().find(|e| e.key.as_deref() == Some("import/split/controls")).expect("controls");
    let submit = els.iter().find(|e| e.key.as_deref() == Some("import/split/submit")).expect("submit");
    assert!(
        status.rect[1] >= dlg.rect[1] && err.rect[1] + err.rect[3] <= submit.rect[1],
        "expected status {status:?} and error {err:?} visible inside dialog {dlg:?} above footer {submit:?}"
    );
}
