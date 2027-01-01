//! Regression tests for Group C: review state reset, Undo on reversible choices, tag commit
//! on selection/leave, Compare category refresh, and unapplied Remember scope (items 10–14).

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::{cat, day, worked_app};
use crate::app::App;
use crate::model::csv_import::{ImportRowId, ReviewReason, RowState};
use crate::model::Data;
use crate::testutil::{TempDir, boxed_runtime, frames, has_state, node, press, store, type_text};

fn app_with(data: Data, dir: &TempDir) -> Box<rune::Runtime<App>> {
    let mut rt = boxed_runtime(App::new(data, Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt
}

fn pick_files(rt: &mut rune::Runtime<App>, dir: &TempDir, files: &[(&str, &str)]) {
    let mut paths = Vec::new();
    for (name, body) in files {
        let path = dir.0.join(name);
        fs::write(&path, body).unwrap();
        paths.push(path);
    }
    rt.update(|s, _| s.open_csv_import(false));
    let outcomes = read_csv_files_job(paths);
    rt.update(move |s, _| {
        let epoch = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, epoch));
        s.csv_files_read(1, epoch, outcomes);
    });
    frames(rt, 3);
}

fn find(app: &App, desc: &str) -> ImportRowId {
    let d = app.import_draft().unwrap();
    d.rows.iter().find(|r| d.parsed(r).unwrap().original_description == desc).unwrap().id
}

fn a11y_checked(tree: &rune::rune_json::Value, key: &str) -> bool {
    node(tree, key).is_some_and(|n| has_state(n, "checked"))
}

fn a11y_value(tree: &rune::rune_json::Value, key: &str) -> String {
    node(tree, key)
        .and_then(|n| n.get("value"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned()
}

// Item 10: Posting or discarding a draft resets all review state (selection, category, tags,
// Remember, filters, menus), keeping only the posted line.
#[test]
fn posting_or_discarding_draft_resets_all_review_state_keeping_post_line() {
    let dir = TempDir::new("group-c-item10");
    let mut rt = app_with(Data::new_file(), &dir);
    let hdr = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n";
    let elec = cat(&rt.state.data, "Electricity");

    // First import: choose Electricity, apply, post -> posted line stays.
    pick_files(&mut rt, &dir, &[("Chase4821_a.csv", &format!("{hdr}11/03/2026,11/04/2026,LANTERN,,Sale,-14.10,\n"))]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    rt.click("import/detail/category-trigger");
    frames(&mut rt, 2);
    rt.click(&format!("import/detail/category-option-{}", elec.0));
    frames(&mut rt, 2);
    rt.click("import/detail/apply");
    frames(&mut rt, 3);
    rt.click("import/footer/review-post");
    frames(&mut rt, 3);
    rt.click("import/post/confirm");
    frames(&mut rt, 3);
    assert!(rt.state.import.last_post.is_some(), "posted line must be kept after post");

    // Second import (row ids start again at 1): must NOT carry Electricity from the first draft.
    pick_files(&mut rt, &dir, &[("Chase4821_b.csv", &format!("{hdr}11/15/2026,11/16/2026,QUILL FUEL,,Sale,-31.40,\n"))]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let id = rt.state.import.selected.unwrap();
    let tree = rt.accessibility_json();
    assert_eq!(a11y_value(&tree, "import/detail/category-trigger"), "");
    rt.click("import/detail/apply");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import_draft().unwrap().row(id).unwrap().state.category(), None);

    // Tick Remember, filter to To review, then discard -> all review state resets.
    rt.click("import/detail/remember");
    rt.click("import/stat/review");
    frames(&mut rt, 2);
    rt.update(|s, _| { let _ = s.discard_import_draft(); });
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.filter.bucket, None);

    // Third import of the same merchant: Remember must be unticked and filter clear.
    pick_files(&mut rt, &dir, &[("Chase4821_c.csv", &format!("{hdr}11/15/2026,11/16/2026,QUILL FUEL,,Sale,-31.40,\n"))]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(!a11y_checked(&tree, "import/detail/remember"), "Remember must not leak across drafts");
}

// Item 11: A mistaken Add as refund, Add separately or Confirm income needs a way back, also
// after Skip and Restore: show Undo (the existing Restore) on a row with such a choice.
#[test]
fn undo_reverses_add_as_refund_add_separately_and_confirm_income_also_after_skip_restore() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // 1. Add as refund on a checking deposit -> Skip -> Restore -> Undo returns to Deposit.
    let pay = find(&rt.state, "NORTHSTAR STUDIO PAYROLL");
    rt.update(move |s, _| s.select_import_row(pay, true));
    frames(&mut rt, 2);
    rt.click("import/detail/add-refund");
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "import/detail/undo").is_some(), "Undo must show after Add as refund");
    rt.click("import/detail/skip");
    frames(&mut rt, 3);
    rt.update(move |s, _| s.select_import_row(pay, true));
    frames(&mut rt, 2);
    rt.click("import/detail/restore");
    frames(&mut rt, 3);
    assert!(!rt.state.import_draft().unwrap().row(pay).unwrap().is_income_row());
    assert!(node(&rt.accessibility_json(), "import/detail/undo").is_some(), "Undo must still show after Skip+Restore");
    rt.click("import/detail/undo");
    frames(&mut rt, 3);
    assert!(matches!(
        rt.state.import_draft().unwrap().row(pay).unwrap().state,
        RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. }
    ));

    // 2. Add separately on a Compare row -> Skip -> Restore -> Undo returns to PossibleDuplicate.
    let cedar = find(&rt.state, "CEDAR FIBER WEB PAY");
    rt.update(move |s, _| s.select_import_row(cedar, true));
    frames(&mut rt, 2);
    rt.click("import/detail/add-separately");
    frames(&mut rt, 3);
    rt.update(move |s, _| s.select_import_row(cedar, true));
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "import/detail/undo").is_some(), "Undo must show after Add separately");
    rt.click("import/detail/skip");
    frames(&mut rt, 3);
    rt.update(move |s, _| s.select_import_row(cedar, true));
    frames(&mut rt, 2);
    rt.click("import/detail/restore");
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "import/detail/undo").is_some());
    rt.click("import/detail/undo");
    frames(&mut rt, 3);
    assert!(matches!(
        rt.state.import_draft().unwrap().row(cedar).unwrap().state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. }
    ));

    // 3. Confirm income -> Skip -> Restore -> Undo returns to Deposit.
    rt.update(move |s, _| s.select_import_row(pay, true));
    frames(&mut rt, 2);
    rt.click("import/detail/confirm-income");
    frames(&mut rt, 3);
    rt.update(move |s, _| s.select_import_row(pay, true));
    frames(&mut rt, 2);
    rt.click("import/detail/skip");
    frames(&mut rt, 3);
    rt.update(move |s, _| s.select_import_row(pay, true));
    frames(&mut rt, 2);
    rt.click("import/detail/restore");
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "import/detail/undo-income").is_some());
    rt.click("import/detail/undo-income");
    frames(&mut rt, 3);
    assert!(matches!(
        rt.state.import_draft().unwrap().row(pay).unwrap().state,
        RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. }
    ));
}

// Item 12: Typed tag text is committed when a filter, Show all, Escape or a menu command moves
// the selection or leaves the page.
#[test]
fn typed_tag_commits_on_filter_show_all_escape_and_menu_leave() {
    // Filter tab moves selection.
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    let id = rt.state.import.selected.unwrap();
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "reimburse");
    frames(&mut rt, 2);
    rt.click("import/stat/ready");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(a11y_checked(&tree, "import/stat/ready"));
    assert!(!a11y_checked(&tree, "import/stat/all"));
    assert_ne!(rt.state.import.selected, Some(id));
    assert_eq!(rt.state.import_draft().unwrap().row(id).unwrap().decision.tags, vec!["reimburse"]);

    // Escape closing detail commits typed tag on current Ready row.
    let ready_id = rt.state.import.selected.unwrap();
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "weekly");
    frames(&mut rt, 2);
    rt.update(|s, _| s.import.detail_tags.typing.edit.focused = false);
    frames(&mut rt, 2);
    press(&mut rt, rune::Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.import_draft().unwrap().row(ready_id).unwrap().decision.tags, vec!["weekly"]);

    // Menu command (Add Bill / navigate) leaving review commits typed tag.
    rt.update(move |s, _| s.select_import_row(ready_id, true));
    frames(&mut rt, 2);
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "tax");
    frames(&mut rt, 2);
    rt.update(crate::menu::add_bill);
    frames(&mut rt, 3);
    assert!(!rt.state.import.open);
    assert_eq!(rt.state.import_draft().unwrap().row(ready_id).unwrap().decision.tags, vec!["weekly", "tax"]);
}

// Item 13: After Add separately on a Compare row the category control shows the row's category.
#[test]
fn add_separately_on_compare_row_refreshes_category_control() {
    let dir = TempDir::new("group-c-item13");
    let mut data = Data::new_file();
    let internet = cat(&data, "Internet");
    data.add_bill(crate::model::expenses::BillInput {
        date: day(11, 15),
        category: internet,
        amount: crate::model::Money::from_cents(5500),
        payee: "Cedar Fiber".into(),
        note: String::new(),
        tags: vec![],
        debt: None, splits: Vec::new()
    });
    let mut rt = app_with(data, &dir);
    let csv = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
        11/16/2026,11/16/2026,CEDAR FIBER WEB PAY,Internet,Sale,-55.00,\n";
    pick_files(&mut rt, &dir, &[("Chase4821_a.csv", csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let cedar = rt.state.import.selected.unwrap();
    rt.click("import/detail/add-separately");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.selected, Some(cedar), "single row stays selected");
    assert_eq!(rt.state.import_draft().unwrap().row(cedar).unwrap().state.category(), Some(internet));
    let tree = rt.accessibility_json();
    assert_eq!(
        a11y_value(&tree, "import/detail/category-trigger"),
        "Internet",
        "category control must refresh after Add separately"
    );
}

// Item 14: Remember ticked without Apply clears when the row changes; otherwise shows the draft.
#[test]
fn remember_ticked_without_apply_clears_when_row_changes() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    let rx1 = find(&rt.state, "EAST PIER PHARM #014");
    let rx2 = find(&rt.state, "EAST PIER PHARM #031");
    let other = find(&rt.state, "LANTERN MKT #032");
    assert_eq!(rt.state.import.selected, Some(rx1));

    // Tick Remember WITHOUT clicking Apply.
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    assert!(a11y_checked(&rt.accessibility_json(), "import/detail/remember"));

    // Move to another row of the same merchant: must be unchecked (not in draft).
    rt.update(move |s, _| s.select_import_row(rx2, true));
    frames(&mut rt, 2);
    assert!(!a11y_checked(&rt.accessibility_json(), "import/detail/remember"));

    // Move away and back to the original row: unapplied tick is gone.
    rt.update(move |s, _| s.select_import_row(other, true));
    frames(&mut rt, 2);
    rt.update(move |s, _| s.select_import_row(rx1, true));
    frames(&mut rt, 2);
    assert!(
        !a11y_checked(&rt.accessibility_json(), "import/detail/remember"),
        "unapplied Remember must clear when selection leaves the row"
    );

    // Tick Remember AND click Apply (East Pier Pharmacy already has Health hinted) -> persisted in draft.
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    rt.click("import/detail/just-this-one");
    frames(&mut rt, 3);
    rt.update(move |s, _| s.select_import_row(rx1, true));
    frames(&mut rt, 2);
    assert!(a11y_checked(&rt.accessibility_json(), "import/detail/remember"));
    assert_eq!(rt.state.import_draft().unwrap().pending_rules.len(), 1);
}

// Item 15: Merchants with many groups (5,000 rows, 250 merchants, 1180x760): the expanded card
// is bounded with scrolling rows and Apply stays above the footer.
#[test]
fn virtual_merchants_expanded_card_bounds_rows_and_keeps_apply_above_footer() {
    use crate::model::csv_import::{FileInput, ParsedRow, SourceKind, StatementKind};
    let mut data = Data::new_file();
    let date = day(11, 20);
    let acct = data.add_source_account("Juniper", SourceKind::CreditCard, None, None);
    let rows = (0..5000)
        .map(|i| ParsedRow {
            line: 2 + i,
            date,
            payee: format!("Pine Row {}", i % 250),
            original_description: format!("PINE ROW {i}"),
            amount: crate::model::Money::from_cents(12345),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        })
        .collect();
    data.start_or_add_import_draft(
        vec![FileInput { name: "juniper.csv".into(), source_account: acct, errors: vec![], rows }],
        date,
    );
    let mut app = App::scene(data, crate::app::Route::Expenses);
    app.import.open = true;
    app.sync_import_selection();
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.click("import/view-tabs/segment1");
    frames(&mut rt, 4);
    let rect = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).unwrap().rect;
    let btn = rect("import/detail/apply-all");
    let footer = rect("import/footer");
    assert!(
        btn[1] + btn[3] <= footer[1],
        "Apply button {:?} ran under footer {:?}",
        btn,
        footer
    );
}

// Item 16: At 860x560 with two notices (unreadable rows and overlap) or three (plus recheck),
// notices compact so Apply stays above the footer.
#[test]
fn compact_window_with_multiple_notices_keeps_apply_above_footer() {
    use crate::model::csv_import::{FileRowError, PostRecheck};
    for recheck in [false, true] {
        let (mut app, _) = worked_app(true);
        {
            let dr = app.data.import.draft.as_mut().unwrap();
            dr.files[0].errors.push(FileRowError { line: 9, field: "Amount".into(), reason: "Missing amount.".into() });
            dr.overlapping_rows_collapsed = 3;
        }
        if recheck {
            app.import.recheck = Some(PostRecheck {
                to_review: 1,
                invalidated: vec![],
                newly_flagged: vec![],
                changes: vec!["1 row changed.".into()],
            });
        }
        let mut rt = Box::new(
            crate::rune_app()
                .init(move || app)
                .headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0)),
        );
        rt.frame(0.0);
        frames(&mut rt, 6);
        let rect = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect);
        let btn = rect("import/detail/apply-all").expect("Apply button present");
        let footer = rect("import/footer").expect("footer present");
        assert!(
            btn[1] + btn[3] <= footer[1],
            "recheck={recheck}: Apply {:?} ran under footer {:?}",
            btn,
            footer
        );
        assert!(node(&rt.accessibility_json(), "import/row-errors-banner/open").is_some());
    }
}

// Item 17: Spending shows both the draft strip and Import CSV when the chosen dates have no bills.
#[test]
fn spending_with_no_bills_in_period_shows_draft_strip_and_import_csv() {
    let (app, _) = worked_app(false);
    let mut data = app.data.clone();
    data.normalize();

    // Empty calendar year (Jan 2, 2027 with 2026 bills).
    let mut app_year = App::new(data.clone(), None, crate::model::Date::new(2027, 1, 2).unwrap());
    app_year.route = crate::app::Route::Expenses;
    app_year.recompute_import_draft();
    let mut rt = boxed_runtime(app_year);
    rt.frame(0.0);
    frames(&mut rt, 4);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "import/draft-strip").is_some(), "empty year must show Saved draft strip");
    assert!(node(&tree, "expenses/import-csv").is_some(), "empty year must show Import CSV");

    // Custom date range with no bills.
    let mut app_dates = App::new(data, None, day(11, 20));
    app_dates.route = crate::app::Route::Expenses;
    app_dates.expenses.period = Some(crate::model::periods::Choice::Dates(crate::model::expenses::Period {
        from: crate::model::Date::new(2024, 1, 1).unwrap(),
        to: crate::model::Date::new(2024, 1, 15).unwrap(),
    }));
    app_dates.recompute_import_draft();
    let mut rt2 = boxed_runtime(app_dates);
    rt2.frame(0.0);
    frames(&mut rt2, 4);
    let tree2 = rt2.accessibility_json();
    assert!(node(&tree2, "import/draft-strip").is_some(), "empty custom dates must show Saved draft strip");
    assert!(node(&tree2, "expenses/import-csv").is_some(), "empty custom dates must show Import CSV");
}

// Item 18: Files dropped while others are being read are refused with a message, keeping the first ones.
#[test]
fn second_drop_while_reading_is_refused_with_message_and_keeps_first_files() {
    let dir = TempDir::new("group-e-item18");
    let mut rt = app_with(Data::new_file(), &dir);
    let first = dir.0.join("Chase4821_first.csv");
    let second = dir.0.join("Chase9999_second.csv");
    let csv = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
        11/03/2026,11/04/2026,LANTERN,Groceries,Sale,-14.10,\n";
    fs::write(&first, csv).unwrap();
    fs::write(&second, csv).unwrap();

    rt.update(|s, _| s.open_csv_import(false));
    let (f1, f2) = (first.clone(), second.clone());
    rt.update(move |s, _| {
        s.drop_csv_files(&[f1]);
        s.drop_csv_files(&[f2]);
    });
    let err = rt.state.import.picker.as_ref().unwrap().error.clone();
    assert!(err.as_deref().is_some_and(|e| e.to_ascii_lowercase().contains("reading")), "expected reading refusal, got {:?}", err);

    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        rt.update(|s, _| { s.poll(); });
        if !rt.state.import.picker.as_ref().unwrap().is_reading() {
            break;
        }
    }
    let files: Vec<String> = rt.state.import.picker.as_ref().unwrap().files.iter().map(|f| f.file_name.clone()).collect();
    assert_eq!(files, vec!["Chase4821_first.csv"], "first drop must arrive intact while second was refused");
}
