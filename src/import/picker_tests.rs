//! Regression tests for picker account matching, shared new accounts, persisted row errors,
//! and detail-panel Pays debt visibility.

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::{cat, day, worked_app, worked_book};
use crate::app::{App, Route};
use crate::model::csv_import::{BuiltinLayout, DetectedLayout, PostResult, ReviewAction, SourceKind};
use crate::model::Data;
use crate::testutil::{TempDir, boxed_runtime, frames, node, shows_text, store};

#[test]
fn two_files_of_one_new_account_share_one_account_and_collapse_overlap() {
    let dir = TempDir::new("csv-shared-new-acct");
    let data = Data::new_file(); // zero source accounts
    let oct_path = dir.0.join("Chase4821_Oct.csv");
    let nov_path = dir.0.join("Chase4821_Nov.csv");
    fs::write(
        &oct_path,
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
         10/28/2026,10/29/2026,PINE CAFE #01,Food & Drink,Sale,-12.50,\n\
         11/01/2026,11/02/2026,LANTERN MKT #032,Groceries,Sale,-64.20,\n",
    )
    .unwrap();
    fs::write(
        &nov_path,
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
         11/01/2026,11/02/2026,LANTERN MKT #032,Groceries,Sale,-64.20,\n\
         11/05/2026,11/06/2026,BAY LINE TRANSIT,Travel,Sale,-18.00,\n",
    )
    .unwrap();

    let mut rt = boxed_runtime(App::new(data, Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt.update(|s, _| s.open_csv_import(false));
    let outcomes = read_csv_files_job(vec![oct_path, nov_path]);
    rt.update(move |s, _| {
        let epoch = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, epoch));
        s.csv_files_read(1, epoch, outcomes);
    });
    frames(&mut rt, 4);

    // Both files must share ONE staged account (not two separate accounts).
    let p = rt.state.import.picker.as_ref().unwrap();
    assert_eq!(p.files.len(), 2);
    assert_eq!(p.accounts.len(), 1);
    assert_eq!(p.files[0].account, p.files[1].account);
    let shared_aid = p.files[0].account.expect("expected shared staged account");
    assert!(p.account(shared_aid).unwrap().is_new());

    // A file can also explicitly split into its own new account and rejoin the shared one.
    let f2_id = p.files[1].id;
    rt.update(move |s, _| {
        let p = s.import.picker.as_mut().unwrap();
        let aid2 = p.create_new_account(
            "Second card",
            SourceKind::CreditCard,
            Some("4821".into()),
            Some(&DetectedLayout::Builtin(BuiltinLayout::ChaseCredit)),
        );
        p.files[1].account = Some(aid2);
    });
    assert_eq!(rt.state.import.picker.as_ref().unwrap().accounts.len(), 2);
    assert_ne!(rt.state.import.picker.as_ref().unwrap().files[0].account, rt.state.import.picker.as_ref().unwrap().files[1].account);
    // Rejoin the first file's staged account.
    rt.update(move |s, _| {
        let p = s.import.picker.as_mut().unwrap();
        p.files.iter_mut().find(|f| f.id == f2_id).unwrap().account = Some(shared_aid);
    });

    // Continuing creates ONLY ONE SourceAccount and collapses the Nov 1 overlapping purchase.
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.open);
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
    let draft = rt.state.data.import.draft.as_ref().unwrap();
    assert_eq!(draft.files.len(), 2);
    assert_eq!(draft.rows.len(), 3, "overlapping Nov 1 Lantern Market purchase must collapse");
    assert_eq!(draft.overlapping_rows_collapsed, 1);

    // Resolve all 3 rows and post -> exactly 3 bills (never 4).
    let other = cat(&rt.state.data, "Other");
    let ids: Vec<_> = draft.rows.iter().map(|r| r.id).collect();
    for id in ids {
        let _ = rt.state.step_import_draft(ReviewAction::SetCategory {
            row: id,
            category: other,
            remember_rule: false,
        });
    }
    let confirmed = rt.state.import_post_confirmation().unwrap();
    let PostResult::Posted(out) = rt.state.post_import_draft(&confirmed).unwrap() else {
        panic!("expected post");
    };
    assert_eq!(out.bills, 3);
}

#[test]
fn unknown_digits_never_match_other_card_and_amex_layout_match_requires_confirmation() {
    let dir = TempDir::new("csv-account-match");
    let (data, accts, _) = worked_book(); // has Chase 4821 and Amex 3102
    let chase_9999 = dir.0.join("Chase9999_Activity.csv");
    let amex_no_digits = dir.0.join("activity.csv");
    fs::write(
        &chase_9999,
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
         11/10/2026,11/11/2026,HARBOR BOOKS #04,Shopping,Sale,-22.00,\n",
    )
    .unwrap();
    fs::write(
        &amex_no_digits,
        "Date,Description,Amount\n\
         11/10/2026,PINE & ROW          PORTLAND            OR,34.50\n",
    )
    .unwrap();

    let mut rt = boxed_runtime(App::new(data, Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt.update(|s, _| s.open_csv_import(false));
    let outcomes = read_csv_files_job(vec![chase_9999, amex_no_digits]);
    rt.update(move |s, _| {
        let epoch = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, epoch));
        s.csv_files_read(1, epoch, outcomes);
    });
    frames(&mut rt, 4);

    let p = rt.state.import.picker.as_ref().unwrap();
    // Bug 2: Chase9999 must NOT match Chase4821; it proposes a new staged account and asks for
    // confirmation because the book already has an account with the ChaseCredit layout.
    assert!(
        p.file_account(&p.files[0]).is_some_and(|a| a.is_new()),
        "Chase9999 should propose a new account, got {:?}",
        p.file_account(&p.files[0])
    );
    assert_ne!(p.file_existing_account_id(&p.files[0]), Some(accts[0]));
    assert!(p.files[0].needs_account_confirmation());
    let chase_fid = p.files[0].id;

    // Bug 3: Amex file with no digits and no overlapping rows pre-fills Amex 3102 but requires confirmation.
    assert_eq!(p.file_existing_account_id(&p.files[1]), Some(accts[1]));
    assert!(p.files[1].needs_account_confirmation());
    let amex_fid = p.files[1].id;

    // Clicking Review transactions before confirming is refused.
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_some());
    assert!(rt.state.import.picker.as_ref().unwrap().error.is_some());

    // Confirm Chase9999 first; Amex still blocks submission.
    rt.click(&format!("import/picker/confirm-{chase_fid}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_some());
    assert!(rt.state.import.picker.as_ref().unwrap().error.is_some());

    // Account control and Confirm button are visible in preview for the Amex file.
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("import/picker/account-{amex_fid}-trigger")).is_some());
    assert!(node(&tree, &format!("import/picker/confirm-{amex_fid}")).is_some());

    // Confirming allows continuing to Review.
    rt.click(&format!("import/picker/confirm-{amex_fid}"));
    frames(&mut rt, 4);
    assert!(!rt.state.import.picker.as_ref().unwrap().files[1].needs_account_confirmation());
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.picker.is_none() && rt.state.import.open);
}

#[test]
fn unreadable_row_errors_survive_restart_and_clear_when_file_removed() {
    let dir = TempDir::new("csv-row-errors-persist");
    let (data, _, _) = worked_book();
    let bad_csv = dir.0.join("Chase4821_WithBadRow.csv");
    let clean_csv = dir.0.join("Amex3102_Clean.csv");
    fs::write(
        &bad_csv,
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
         11/10/2026,11/11/2026,HARBOR BOOKS #04,Shopping,Sale,-22.00,\n\
         11/12/2026,11/13/2026,SECRET PAYEE LINE,Shopping,Sale,NOT_A_NUMBER,\n",
    )
    .unwrap();
    fs::write(
        &clean_csv,
        "Date,Description,Amount\n\
         11/11/2026,PINE & ROW          PORTLAND            OR,14.00\n",
    )
    .unwrap();

    // Import both files in session 1 and quit with the draft open.
    let mut rt = boxed_runtime(App::new(data, Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt.update(|s, _| s.open_csv_import(false));
    let outcomes = read_csv_files_job(vec![bad_csv, clean_csv]);
    rt.update(move |s, _| {
        let epoch = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, epoch));
        s.csv_files_read(1, epoch, outcomes);
    });
    frames(&mut rt, 4);
    // Confirm the Amex file if needed (it has 3102 in name so it matches directly).
    rt.click("import/picker/submit");
    frames(&mut rt, 4);
    assert!(rt.state.import.open);
    assert_eq!(rt.state.data.import.draft.as_ref().unwrap().row_error_count(), 1);
    assert!(node(&rt.accessibility_json(), "import/row-errors-banner").is_some());

    // Save to disk via real book file and reopen in a fresh App (simulating quit & restart).
    let book_path = dir.0.join("Books").join("Home.json");
    fs::create_dir_all(book_path.parent().unwrap()).unwrap();
    let json = serde_json::to_string(&rt.state.data).unwrap();
    assert!(!json.contains("NOT_A_NUMBER"), "row error must never persist raw cell contents");
    assert!(!json.contains("SECRET PAYEE LINE"), "unreadable row text must never be stored");
    let reopened: Data = serde_json::from_str(&json).unwrap();

    let mut rt2 = boxed_runtime(App::new(reopened, Some(store(&dir.0)), day(11, 20)));
    rt2.frame(0.0);
    rt2.update(|s, _| {
        s.navigate(Route::Expenses);
        s.resume_import_draft().unwrap();
        s.sync_import_selection();
    });
    frames(&mut rt2, 4);

    // Banner, error dialog, and post dialog summary all survive restart.
    assert_eq!(rt2.state.data.import.draft.as_ref().unwrap().row_error_count(), 1);
    assert!(node(&rt2.accessibility_json(), "import/row-errors-banner").is_some());
    rt2.click("import/row-errors-banner/open");
    frames(&mut rt2, 4);
    let err_tree = rt2.accessibility_json();
    assert!(shows_text(&err_tree, "Chase4821_WithBadRow.csv"));
    assert!(shows_text(&err_tree, "Line 3"));
    rt2.click("import/errors/done");
    frames(&mut rt2, 2);

    // Check post dialog shows the unread-row note too after restart.
    let other = cat(&rt2.state.data, "Other");
    let ids: Vec<_> = rt2.state.data.import.draft.as_ref().unwrap().rows.iter().map(|r| r.id).collect();
    for id in ids {
        let _ = rt2.state.step_import_draft(ReviewAction::SetCategory {
            row: id,
            category: other,
            remember_rule: false,
        });
    }
    frames(&mut rt2, 2);
    rt2.click("import/footer/review-post");
    frames(&mut rt2, 4);
    assert!(shows_text(&rt2.accessibility_json(), "1 row couldn\u{2019}t be read"));
    rt2.click("import/post/back");
    frames(&mut rt2, 2);

    // Removing the file with the error removes its errors too.
    let bad_file_id = rt2.state.data.import.draft.as_ref().unwrap().files[0].id;
    rt2.update(move |s, _| {
        s.update_import_draft_files(vec![bad_file_id], Vec::new()).unwrap();
        s.sync_import_selection();
    });
    frames(&mut rt2, 4);
    assert_eq!(rt2.state.data.import.draft.as_ref().unwrap().row_error_count(), 0);
    assert!(node(&rt2.accessibility_json(), "import/row-errors-banner").is_none());
}

#[test]
fn pays_debt_hidden_on_credit_card_purchase_and_shown_on_checking() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // East Pier Pharmacy (Amex credit card) must NOT show Pays debt.
    let tree = rt.accessibility_json();
    assert!(node(&tree, "import/detail/debt-trigger").is_none());

    // Cedar Fiber (Checking): after Add separately, it becomes a checking bill and shows Pays debt.
    let cedar_id = rt
        .state
        .data
        .import
        .draft
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| {
            rt.state
                .data
                .import
                .draft
                .as_ref()
                .unwrap()
                .parsed(r)
                .is_some_and(|p| p.original_description == "CEDAR FIBER WEB PAY")
        })
        .unwrap()
        .id;
    rt.update(move |s, _| {
        s.select_import_row(cedar_id, true);
        s.run_import_step(ReviewAction::AddSeparately { row: cedar_id });
        s.select_import_row(cedar_id, true);
    });
    frames(&mut rt, 4);
    assert!(node(&rt.accessibility_json(), "import/detail/debt-trigger").is_some());
}

#[test]
fn bad_row_with_multiple_problems_counts_as_one_row_keeping_all_reasons() {
    let mut p = super::PickerState::default();
    let mut data = Data::new_file();
    super::scene_data::stage_bytes(
        &mut p,
        "Chase4821.csv",
        b"Transaction Date,Post Date,Description,Category,Type,Amount,Memo\nbad,11/12/2026,,Gas,Sale,missing,\n",
        &data,
        day(11, 20),
    );
    assert_eq!(p.files[0].error_count(), 1);
    let card = data.add_source_account("Chase", SourceKind::CreditCard, None, None);
    let errors: Vec<_> = p.files.pop().unwrap().parse_result.unwrap().errors.into_iter().map(Into::into).collect();
    assert_eq!(errors.len(), 3, "every individual reason must be preserved");
    data.start_or_add_import_draft(
        vec![crate::model::csv_import::FileInput { name: "Chase4821.csv".into(), source_account: card, rows: vec![], errors }],
        day(11, 20),
    );
    let draft = data.import.draft.as_ref().unwrap();
    assert_eq!(draft.row_error_count(), 1);
    assert_eq!(draft.row_errors().len(), 3);
}

#[test]
fn stale_read_after_picker_cancel_does_not_fill_or_close_next_picker() {
    let dir = TempDir::new("csv-stale-read");
    let path = dir.0.join("Chase4821_Activity.csv");
    fs::write(
        &path,
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
         11/10/2026,11/11/2026,LANTERN,Groceries,Sale,-41.23,\n",
    )
    .unwrap();
    let mut app = App::new(Data::new_file(), Some(store(&dir.0)), day(11, 20));
    app.books.epoch = 1;
    // Case 1: cancel picker 1, reopen picker 2 (idle), stale reply from picker 1 must not close or fill picker 2.
    app.open_csv_import(false);
    app.queue_csv_files(vec![path.clone()]);
    let (stale_id, stale_epoch) = app.import.picker.as_ref().unwrap().pending_read.unwrap();
    app.cancel_csv_picker();
    app.open_csv_import(false);
    app.csv_files_read(stale_id, stale_epoch, read_csv_files_job(vec![path.clone()]));
    let picker = app.import.picker.as_ref().expect("reopened picker must not close");
    assert!(picker.files.is_empty());

    // Case 2: picker 2 queues a new read, stale reply from picker 1 must not fill picker 2 or stop its reading state.
    app.queue_csv_files(vec![dir.0.join("second.csv")]);
    app.csv_files_read(stale_id, stale_epoch, read_csv_files_job(vec![path]));
    let picker = app.import.picker.as_ref().unwrap();
    assert!(picker.files.is_empty() && picker.is_reading());
}

#[test]
fn worked_book_rules_label_lantern_market_as_rule_and_picker_prefers_purchase_sample() {
    // Item 27: Lantern Market in scene_data must be labeled "Rule" (matching design), not "Mapped".
    let (app, _) = worked_app(true);
    let draft = app.import_draft().unwrap();
    let lantern = draft
        .rows
        .iter()
        .find(|r| draft.parsed(r).is_some_and(|p| p.original_description == "LANTERN MKT #032"))
        .unwrap();
    assert_eq!(lantern.state.label(), "Rule");

    // Item 28: Picker sample prefers a purchase over an earlier card payment row.
    let data = Data::new_file();
    let mut app2 = App::scene(data, Route::Expenses);
    app2.open_csv_import(false);
    if let Some(p) = &mut app2.import.picker {
        super::scene_data::stage_bytes(
            p,
            "Chase4821_Activity.csv",
            b"Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
              11/18/2026,11/19/2026,PAYMENT THANK YOU,,Payment,840.00,\n\
              11/15/2026,11/16/2026,PINE CAFE #02,Food & Drink,Sale,-12.50,\n",
            &app2.data,
            day(11, 20),
        );
    }
    let mut rt = boxed_runtime(app2);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "PINE CAFE #02"), "picker sample must prefer purchase over card payment");
}

#[test]
fn display_collapses_padded_bank_descriptions_without_changing_stored_text() {
    // 1. Picker preview collapses padded Amex description while preserving stored text.
    let (data, ..) = worked_book();
    let mut app = App::scene(data, Route::Expenses);
    app.open_csv_import(false);
    if let Some(p) = &mut app.import.picker {
        let amex = include_bytes!("../model/csv_import/fixtures/amex_credit.csv");
        let id = super::scene_data::stage_bytes(p, "activity.csv", amex, &app.data, day(11, 20));
        p.selected = Some(id);
    }
    let stored_sample = app
        .import
        .picker
        .as_ref()
        .unwrap()
        .files[0]
        .parse_result
        .as_ref()
        .unwrap()
        .rows[0]
        .original_description
        .clone();
    assert!(stored_sample.contains("     "), "fixture row must keep original spaces");
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "QUILL FUEL 88 ASHFORD NY"), "picker sample must collapse spaces");
    assert!(!shows_text(&tree, "QUILL FUEL 88     ASHFORD"), "picker sample must not show padding");

    // 2. Detail card, Merchants view, and Transfer pair dialog also collapse spaces while storing raw text.
    let mut data2 = Data::new_file();
    let card = data2.add_source_account("Card", SourceKind::CreditCard, Some("3102".into()), None);
    let padded_shop = "QUARTZ HARDWARE    PORTLAND      OR";
    let padded_xfer = "CARD AUTOPAY       ONLINE        WEB";
    data2.start_or_add_import_draft(
        vec![crate::model::csv_import::FileInput {
            name: "card.csv".into(),
            source_account: card,
            rows: vec![
                crate::model::csv_import::ParsedRow {
                    line: 2,
                    date: day(11, 14),
                    payee: "Quartz Hardware".into(),
                    original_description: padded_shop.into(),
                    amount: crate::model::Money::from_cents(2450),
                    bank_category: None,
                    statement_kind: crate::model::csv_import::StatementKind::Purchase,
                },
                crate::model::csv_import::ParsedRow {
                    line: 3,
                    date: day(11, 15),
                    payee: "Card payment".into(),
                    original_description: padded_xfer.into(),
                    amount: crate::model::Money::from_cents(-50000),
                    bank_category: None,
                    statement_kind: crate::model::csv_import::StatementKind::CardPayment,
                },
            ],
            errors: vec![],
        }],
        day(11, 20),
    );
    let mut app2 = App::scene(data2, Route::Expenses);
    app2.import.open = true;
    app2.sync_import_selection();
    let shop_id = app2.import_draft().unwrap().rows[0].id;
    let xfer_id = app2.import_draft().unwrap().rows[1].id;
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    frames(&mut rt2, 3);
    let t_detail = rt2.accessibility_json();
    assert!(shows_text(&t_detail, "QUARTZ HARDWARE PORTLAND OR"), "detail card must collapse spaces");
    assert!(!shows_text(&t_detail, "QUARTZ HARDWARE    PORTLAND"));

    rt2.update(move |s, _| {
        s.import.view = super::ImportView::Merchants;
        s.select_import_row(shop_id, true);
    });
    frames(&mut rt2, 3);
    let t_merch = rt2.accessibility_json();
    assert!(shows_text(&t_merch, "QUARTZ HARDWARE PORTLAND OR"), "merchants row must collapse spaces");
    assert!(!shows_text(&t_merch, "QUARTZ HARDWARE    PORTLAND"));

    rt2.update(move |s, _| s.import.pair_row = Some(xfer_id));
    frames(&mut rt2, 3);
    let t_pair = rt2.accessibility_json();
    assert!(shows_text(&t_pair, "CARD AUTOPAY ONLINE WEB"), "transfer pair dialog must collapse spaces");
    assert!(!shows_text(&t_pair, "CARD AUTOPAY       ONLINE"));

    let draft = rt2.state.import_draft().unwrap();
    assert_eq!(draft.files[0].rows[0].original_description, padded_shop);
    assert_eq!(draft.files[0].rows[1].original_description, padded_xfer);
}
