//! Headless UI tests for CSV import screens: entry points, multi-file chooser & drop,
//! Match columns, worked example clicked end to end, tags & multi-row selection, Escape at
//! every step, draft persistence across quit/reopen, locked/read-only books, and 5,000 rows.

use rune::Key;

use super::ImportView;
use super::scene_data::{AMBIGUOUS_DATE_CSV, JUNIPER_CSV, worked_app, worked_book};
use crate::app::{App, Route};
use crate::model::csv_import::{FileInput, ParsedRow, RowBucket, StatementKind};
use crate::model::{Date, Money, demo};
use crate::testutil::{TempDir, boxed_runtime, frames, node, press, runtime, settle, shows_text, store, type_text};

fn write_csv(dir: &TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = dir.0.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn both_entry_points_open_picker_and_cancel_or_escape_creates_nothing() {
    // 1. Expenses -> Spending -> Import CSV -> Cancel.
    let (data, ..) = worked_book();
    let mut rt = boxed_runtime(App::scene(data.clone(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 4);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/import-csv"));
    frames(&mut rt, 4);
    rt.click("expenses/import-csv");
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_some());
    assert!(rt.state.data.import.draft.is_none());
    rt.click("import/picker/cancel");
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_none());
    assert!(rt.state.data.import.draft.is_none());

    // 2. File -> Import Transactions… from NetWorth -> Escape returns with no draft.
    let mut rt = boxed_runtime(App::scene(data, Route::NetWorth));
    rt.frame(0.0);
    frames(&mut rt, 4);
    rt.update(|s, tx| {
        let cmd = crate::menu::COMMANDS.iter().find(|c| c.id == "import-transactions").unwrap();
        crate::menu::run(s, cmd, tx);
    });
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_none());
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.data.import.draft.is_none());
}

#[test]
fn multi_file_chooser_drop_and_match_columns_reuse_mapping() {
    let dir = TempDir::new("import-ui-files");
    let chase_path = write_csv(&dir, "Chase4821_Activity.csv", include_bytes!("../model/csv_import/fixtures/chase_credit.csv"));
    let juniper_path = write_csv(&dir, "Juniper3349.csv", JUNIPER_CSV);
    let ambig_path = write_csv(&dir, "AmbigDate.csv", AMBIGUOUS_DATE_CSV);

    let (data, ..) = worked_book();
    let mut app = App::new(data, Some(store(&dir.0)), super::scene_data::day(11, 20));
    app.route = Route::Expenses;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // Open picker; with 0 files selected, Review transactions is disabled.
    rt.update(|s, _| s.open_csv_import(false));
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.as_ref().unwrap().included_count() == 0);

    // Choose 2 files via native multi-file dialog (resolved headlessly) -> read on store thread.
    rt.click("import/picker/choose-empty");
    frames(&mut rt, 2);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog_files(Some(vec![chase_path.clone(), juniper_path.clone()])).unwrap();
    settle(&mut rt);
    let p = rt.state.import.picker.as_ref().unwrap();
    assert_eq!(p.files.len(), 2);
    assert_eq!(p.included_count(), 2);
    let fid_j = p.files[1].id;
    // Unfamiliar Juniper3349.csv has no kind hint, so confirm it first, then submit opens Match columns.
    rt.click(&format!("import/picker/row-{fid_j}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/confirm-{fid_j}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.mapping.is_some());
    // Juniper dates (11/20/2026) are unambiguous, so Date order is NOT asked.
    assert!(!rt.state.import.mapping.as_ref().unwrap().date_order_ambiguous);
    assert!(node(&rt.accessibility_json(), "import/mapping/date-order-row").is_none());

    // Backing out of Match columns keeps the file selection and creates nothing in the book.
    rt.click("import/mapping/cancel");
    frames(&mut rt, 4);
    assert!(rt.state.import.mapping.is_none());
    assert_eq!(rt.state.import.picker.as_ref().unwrap().files.len(), 2);
    assert!(rt.state.data.import.draft.is_none());

    // Open Match columns again and confirm -> enters Review and saves Juniper's column mapping on its account.
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    rt.click("import/mapping/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.open && rt.state.has_import_draft());
    assert!(rt.state.data.import.source_accounts.iter().any(|a| {
        a.last_four.as_deref() == Some("3349")
            && a.layouts.iter().any(|l| matches!(l, crate::model::csv_import::AccountLayout::Mapped { .. }))
    }));

    // Drop the ambiguous-date file directly onto the review screen -> confirm kind, then asks Date order!
    rt.drop_files(vec![ambig_path], Some((500.0, 350.0)));
    settle(&mut rt);
    assert!(rt.state.import.picker.is_some());
    let fid_a = rt.state.import.picker.as_ref().unwrap().files.last().unwrap().id;
    rt.click(&format!("import/picker/row-{fid_a}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/confirm-{fid_a}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.mapping.as_ref().unwrap().date_order_ambiguous);
    assert!(node(&rt.accessibility_json(), "import/mapping/date-order-row").is_some());

    // Back out, then re-drop Juniper3349.csv -> mapping is remembered, no Match columns!
    rt.click("import/mapping/cancel");
    frames(&mut rt, 4);
    rt.click("import/picker/cancel");
    frames(&mut rt, 4);
    rt.drop_files(vec![juniper_path], Some((500.0, 350.0)));
    settle(&mut rt);
    let p = rt.state.import.picker.as_ref().unwrap();
    assert!(p.first_confirmed_unfamiliar().is_none(), "remembered Juniper mapping skips Match columns");
}

#[test]
fn worked_example_clicked_end_to_end_posts_exact_totals_and_survives_reopen() {
    let dir = TempDir::new("import-ui-worked");
    let (mut data, accts, _) = worked_book();
    data.start_or_add_import_draft(super::scene_data::worked_inputs(accts), super::scene_data::day(11, 20));
    let mut app = App::new(data, Some(store(&dir.0)), super::scene_data::day(11, 20));
    app.route = Route::Expenses;
    app.import.open = true;
    app.sync_import_selection();
    if let Some(rx) = find_desc(&app, "EAST PIER PHARM #014") {
        app.select_import_row(rx, true);
    }
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // 13 rows start as 4 ready, 4 to review, 5 skipped.
    let counts = rt.state.data.import.draft.as_ref().unwrap().counts(None);
    assert_eq!((counts.all, counts.ready, counts.to_review, counts.skipped), (13, 4, 4, 5));

    // Switch to Merchants, tick Remember in Home, apply Health to both East Pier Pharmacy charges.
    rt.click("import/view-tabs/segment1");
    frames(&mut rt, 4);
    assert_eq!(rt.state.import.view, ImportView::Merchants);
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    rt.click("import/detail/apply-all");
    frames(&mut rt, 4);

    // Switch back to Transactions; leave via Expenses -> draft strip shows 2 to review.
    rt.click("import/view-tabs/segment0");
    frames(&mut rt, 4);
    rt.click("import/back");
    frames(&mut rt, 4);
    assert!(!rt.state.import.open);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "import/draft-strip"));
    frames(&mut rt, 4);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Saved draft"));
    assert!(shows_text(&tree, "4 files · 13 transactions · 2 to review"));

    // Quit and reopen from TempDir -> draft and pending rule survive.
    assert!(rt.state.may_quit());
    rt.state.finish_quit();
    drop(rt);
    let startup = crate::books::migrate::startup(&dir.0, Some("Home"));
    let mut reopened = App::start(startup, Some(dir.0.clone()), crate::testutil::trash_of(&dir.0), super::scene_data::day(11, 20));
    reopened.route = Route::Expenses;
    let mut rt = boxed_runtime(reopened);
    rt.frame(0.0);
    frames(&mut rt, 4);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "import/draft-strip/resume"));
    frames(&mut rt, 4);
    rt.click("import/draft-strip/resume");
    frames(&mut rt, 4);
    assert!(rt.state.import.open);

    // Filter to To review: Cedar Fiber -> Use existing; Northstar Studio -> Confirm income.
    rt.click("import/stat/review");
    frames(&mut rt, 4);
    let cedar_id = find_desc(&rt.state, "CEDAR FIBER WEB PAY").unwrap();
    rt.update(move |s, _| s.select_import_row(cedar_id, true));
    frames(&mut rt, 4);
    rt.click("import/detail/use-existing");
    frames(&mut rt, 4);
    let pay_id = find_desc(&rt.state, "NORTHSTAR STUDIO PAYROLL").unwrap();
    rt.update(move |s, _| s.select_import_row(pay_id, true));
    frames(&mut rt, 4);
    // Deposits never show a Tags input.
    assert!(node(&rt.accessibility_json(), "import/detail/tags").is_none());
    rt.click("import/detail/confirm-income");
    frames(&mut rt, 4);

    // Review and post -> verify exact counts and totals before confirming.
    rt.click("import/footer/review-post");
    frames(&mut rt, 4);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Post to Home?"));
    assert!(shows_text(&tree, "$110.19"));
    assert!(shows_text(&tree, "$100.99"));
    assert!(shows_text(&tree, "$2,842.81"));

    // Confirm post -> returns to Spending with summary banner and exact ledger entries.
    rt.click("import/post/confirm");
    frames(&mut rt, 4);
    assert!(!rt.state.import.open);
    assert!(!rt.state.has_import_draft());
    let out = rt.state.import.last_post.as_ref().unwrap();
    assert_eq!((out.entries, out.bills, out.refunds, out.receipts, out.skipped.total()), (7, 5, 1, 1, 6));
    assert_eq!(out.spending_added, Money::from_cents(10099));
    assert_eq!(out.income_added, Money::from_cents(284281));
    assert!(shows_text(&rt.accessibility_json(), "Imported 7 entries"));
}

#[test]
fn tags_on_one_and_several_rows_escape_steps_and_discard_confirm() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // Tag one purchase via chip input.
    let lan_id = find_desc(&rt.state, "LANTERN MKT #032").unwrap();
    rt.update(move |s, _| s.select_import_row(lan_id, true));
    frames(&mut rt, 4);
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "pantry,");
    frames(&mut rt, 4);
    assert_eq!(rt.state.data.import.draft.as_ref().unwrap().row(lan_id).unwrap().decision.tags, vec!["pantry"]);

    // Select several rows (including a purchase and refund) and add a tag together via bulk bar.
    let rx_id = find_desc(&rt.state, "EAST PIER PHARM #014").unwrap();
    let ref_id = find_desc(&rt.state, "LANTERN MKT #032 RETURN").unwrap();
    rt.update(move |s, _| {
        s.import.multi_selected.insert(lan_id);
        s.import.multi_selected.insert(rx_id);
        s.import.multi_selected.insert(ref_id);
    });
    frames(&mut rt, 4);
    assert!(node(&rt.accessibility_json(), "import/bulk-bar").is_some());
    rt.click("import/bulk/tags-toggle");
    frames(&mut rt, 2);
    rt.click("import/bulk/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "nov-batch,");
    frames(&mut rt, 4);
    let draft = rt.state.data.import.draft.as_ref().unwrap();
    for id in [lan_id, rx_id, ref_id] {
        assert!(draft.row(id).unwrap().decision.tags.contains(&"nov-batch".to_owned()));
    }

    // Escape goes back one step at a time: tag list (if open) -> blur field -> multi-select -> detail -> bucket -> account -> Expenses.
    rt.update(|s, _| {
        s.import.filter.bucket = Some(RowBucket::Ready);
        s.import.filter.account = s.data.import.source_accounts.first().map(|a| a.id);
    });
    frames(&mut rt, 2);
    if rt.state.import.bulk_tags.list_open(&rt.state.data) {
        press(&mut rt, Key::Escape); // closes tag suggestions list
        frames(&mut rt, 2);
    }
    press(&mut rt, Key::Escape); // leaves bulk tag input focus
    frames(&mut rt, 2);
    assert_eq!(rt.state.back_step(), Some(crate::back::Step::ImportMultiSelect));
    press(&mut rt, Key::Escape); // clears multi-select
    frames(&mut rt, 2);
    assert!(rt.state.selected_import_rows().len() <= 1);
    assert_eq!(rt.state.back_step(), Some(crate::back::Step::ImportDetail));
    press(&mut rt, Key::Escape); // closes detail card
    frames(&mut rt, 2);
    assert!(!rt.state.import.detail_open);
    assert_eq!(rt.state.back_step(), Some(crate::back::Step::ImportBucket));
    press(&mut rt, Key::Escape); // clears status filter
    frames(&mut rt, 2);
    assert!(rt.state.import.filter.bucket.is_none());
    assert_eq!(rt.state.back_step(), Some(crate::back::Step::ImportAccount));
    press(&mut rt, Key::Escape); // clears account filter
    frames(&mut rt, 2);
    assert!(rt.state.import.filter.account.is_none());
    assert_eq!(rt.state.back_step(), Some(crate::back::Step::ImportReview));
    press(&mut rt, Key::Escape); // returns to Expenses keeping draft intact
    frames(&mut rt, 2);
    assert!(!rt.state.import.open && rt.state.has_import_draft());

    // Discard draft via strip -> confirmed destructive dialog removes draft cleanly.
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "import/draft-strip/discard"));
    frames(&mut rt, 4);
    rt.click("import/draft-strip/discard");
    frames(&mut rt, 4);
    assert!(rt.state.import.discard_confirm);
    rt.click("import/discard/confirm");
    frames(&mut rt, 4);
    assert!(!rt.state.has_import_draft());
}

#[test]
fn read_only_and_locked_books_refuse_import_and_5000_rows_render_cleanly() {
    // Newer Money read-only book disables Import CSV and refuses menu command.
    let mut ro = demo::data();
    ro.level = crate::model::LEVEL + 1;
    let mut rt = runtime(App::scene(ro, Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt.update(|s, tx| {
        let cmd = crate::menu::COMMANDS.iter().find(|c| c.id == "import-transactions").unwrap();
        crate::menu::run(s, cmd, tx);
    });
    frames(&mut rt, 2);
    assert!(rt.state.import.picker.is_none());

    // Locked book refuses menu command.
    let mut locked = crate::books::scenes::family(Route::Expenses);
    locked.show_locked("Home".into(), Default::default(), Default::default(), false);
    let mut rt = runtime(locked);
    rt.frame(0.0);
    rt.update(|s, tx| {
        let cmd = crate::menu::COMMANDS.iter().find(|c| c.id == "import-transactions").unwrap();
        crate::menu::run(s, cmd, tx);
    });
    frames(&mut rt, 2);
    assert!(rt.state.import.picker.is_none());

    // 5,000 rows render cleanly in both Transactions (Table) and Merchants (virtual_rows).
    let (mut data, accts, _) = worked_book();
    let rows: Vec<ParsedRow> = (0..5_000)
        .map(|i| ParsedRow {
            line: i + 2,
            date: Date::new(2026, 11, ((i % 20) + 1) as u32).unwrap(),
            payee: format!("Merchant {:04}", i % 400),
            original_description: format!("MERCHANT {:04} #{i}", i % 400),
            amount: Money::from_cents(100 + (i as i64 % 5000)),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        })
        .collect();
    data.start_or_add_import_draft(
        vec![FileInput { name: "Large.csv".into(), source_account: accts[0], rows, errors: vec![] }],
        super::scene_data::day(11, 20),
    );
    let mut app = App::scene(data, Route::Expenses);
    app.import.open = true;
    app.sync_import_selection();
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    assert!(rt.duplicate_keys().is_empty());
    rt.click("import/view-tabs/segment1");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.view, ImportView::Merchants);
    assert!(rt.duplicate_keys().is_empty());
}

#[test]
fn reimport_nothing_new_add_separately_and_rules_delete() {
    // Post the worked example first, then re-import the same files -> all AlreadyImported.
    let (mut app, cedar) = worked_app(true);
    super::scene_data::resolve_worked(&mut app, cedar);
    let confirmed = app.import_post_confirmation().unwrap();
    let posted = app.post_import_draft(&confirmed).unwrap();
    assert!(matches!(posted, crate::model::csv_import::PostResult::Posted(ref o) if o.entries == 7));
    let accts: [_; 4] = app
        .data
        .import
        .source_accounts
        .iter()
        .map(|a| a.id)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let files = super::scene_data::worked_inputs(accts);
    app.start_or_add_import_draft(files).unwrap();
    app.sync_import_selection();

    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    assert!(node(&rt.accessibility_json(), "import/nothing-new").is_some());
    assert!(shows_text(&rt.accessibility_json(), "Nothing new in these files"));

    // Select a skipped already-imported row and click "Add separately" -> becomes Ready/ToReview.
    let lan_id = find_desc(&rt.state, "LANTERN MKT #032").unwrap();
    rt.update(move |s, _| s.select_import_row(lan_id, true));
    frames(&mut rt, 4);
    rt.click("import/detail/add-duplicate");
    frames(&mut rt, 4);
    assert!(node(&rt.accessibility_json(), "import/nothing-new").is_none());

    // Open Merchant rules dialog and remove a saved rule.
    let saved_before = rt.state.data.import.rules.len();
    assert!(saved_before >= 1);
    let rule_key = rt.state.data.import.rules[0].key.clone();
    rt.click("import/rules-button");
    frames(&mut rt, 4);
    rt.click(&format!("import/rules/remove-saved-{rule_key}"));
    frames(&mut rt, 4);
    assert_eq!(rt.state.data.import.rules.len(), saved_before - 1);
    rt.click("import/rules/done");
    frames(&mut rt, 2);
    assert!(!rt.state.import.rules_open);
}

fn find_desc(app: &App, desc: &str) -> Option<crate::model::csv_import::ImportRowId> {
    let draft = app.data.import.draft.as_ref()?;
    draft
        .rows
        .iter()
        .find(|r| draft.parsed(r).is_some_and(|p| p.original_description == desc))
        .map(|r| r.id)
}
