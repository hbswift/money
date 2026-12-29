//! Round-4 picker, Amex recognition, bulk/detail tag, date-order, and account-kind tests (items 1–6).

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::{day, worked_app};
use crate::app::{App, Route};
use crate::books::folder;
use crate::books::vault::{Keys, Vault};
use crate::model::Data;
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder,
    DetectedLayout, FileInput, ParsedRow, PostResult, SourceKind, StatementKind, layout_signature,
};
use crate::testutil::{
    TempDir, boxed_runtime, frames, node, settle, shows_text, store, trash_of, type_text,
};
use crate::ui::PasswordDraft;

fn app_with(data: Data, dir: &TempDir) -> Box<rune::Runtime<App>> {
    let mut rt = boxed_runtime(App::new(data, Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt
}

fn pick_files(rt: &mut rune::Runtime<App>, dir: &TempDir, from_review: bool, files: &[(&str, &str)]) {
    let mut paths = Vec::new();
    for (name, body) in files {
        let path = dir.0.join(name);
        fs::write(&path, body).unwrap();
        paths.push(path);
    }
    rt.update(move |s, _| s.open_csv_import(from_review));
    let outcomes = read_csv_files_job(paths);
    rt.update(move |s, _| {
        let epoch = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, epoch));
        s.csv_files_read(1, epoch, outcomes);
    });
    frames(rt, 3);
}

fn juniper_mapped_book() -> Data {
    let mut data = Data::new_file();
    data.add_source_account(
        "Juniper",
        SourceKind::Checking,
        Some("4821".into()),
        Some(AccountLayout::Mapped {
            signature: layout_signature(&["Date".into(), "Description".into(), "Amount".into()]),
            mapping: ColumnMapping {
                date: 0,
                description: 1,
                category: None,
                date_order: DateOrder::MonthDayYear,
                amount: AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut },
            },
        }),
    );
    data
}

// Item 1: Checking/savings filenames are never taken for Amex; JuniperChecking4821.csv with
// two-space state suffixes matches saved Juniper with the right signs.
#[test]
fn checking_and_savings_filenames_are_never_amex_and_keep_juniper_signs() {
    let dir = TempDir::new("r4-item1-checking");
    let mut data = juniper_mapped_book();
    let groceries = data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    data.upsert_merchant_rule("Lantern Market", "Lantern Market", groceries);
    data.upsert_merchant_rule("Pine & Row", "Pine & Row", groceries);
    let mut rt = app_with(data, &dir);
    let csv = "Date,Description,Amount\n\
        11/19/2026,PINE & ROW  OR,-41.21\n\
        11/18/2026,LANTERN MARKET  OR,-14.25\n";
    pick_files(&mut rt, &dir, false, &[("JuniperChecking4821.csv", csv)]);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert!(matches!(p.files[0].detected, Some(DetectedLayout::Unfamiliar { .. })));
        assert!(!p.files[0].needs_account_confirmation());
        assert_eq!(
            p.file_existing_account_id(&p.files[0]),
            Some(rt.state.data.import.source_accounts[0].id)
        );
    }
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    {
        let dr = rt.state.import_draft().expect("review open");
        assert_eq!(dr.files[0].rows[0].amount.cents(), 4121);
        assert_eq!(dr.files[0].rows[1].amount.cents(), 1425);
    }
    let row_ids: Vec<_> = rt.state.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    rt.update(move |s, _| {
        s.step_import_draft(crate::model::csv_import::ReviewAction::SetCategoryRows {
            rows: row_ids,
            category: groceries,
        })
        .unwrap();
    });
    let confirm = rt.state.import_post_confirmation().expect("review open");
    let PostResult::Posted(out) = rt.state.post_import_draft(&confirm).unwrap() else {
        panic!("expected post")
    };
    assert_eq!(out.spending_added.cents(), 5546);

    // Even when amounts are positive with Amex fixed-width rows, a checking or savings filename
    // must not be detected as Amex.
    let positive_marked = "Date,Description,Amount\n\
        11/19/2026,PINE & ROW          PORTLAND            OR,41.21\n\
        11/18/2026,LANTERN MARKET      PORTLAND            OR,14.25\n";
    pick_files(
        &mut rt,
        &dir,
        false,
        &[("JuniperChecking9911.csv", positive_marked), ("360Savings0874.csv", positive_marked)],
    );
    let p = rt.state.import.picker.as_ref().unwrap();
    assert!(matches!(p.files[0].detected, Some(DetectedLayout::Unfamiliar { .. })));
    assert!(matches!(p.files[1].detected, Some(DetectedLayout::Unfamiliar { .. })));
}

// Item 1 & Item 6: Changing a new Amex account's kind to Checking or Savings re-reads its files
// and sends them through Match columns (leaving Change columns available afterwards).
#[test]
fn changing_new_amex_account_kind_reparses_files_and_opens_match_columns() {
    let dir = TempDir::new("r4-item1-kind");
    let mut rt = app_with(Data::new_file(), &dir);
    let csv = "Date,Description,Amount\n\
        11/19/2026,PINE & ROW          PORTLAND            OR,41.21\n\
        11/18/2026,LANTERN MARKET      PORTLAND            OR,14.25\n";
    pick_files(&mut rt, &dir, false, &[("activity.csv", csv)]);
    let fid = {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.files[0].detected, Some(DetectedLayout::Builtin(BuiltinLayout::AmexCredit)));
        assert!(p.files[0].parse_result.is_some());
        p.files[0].id
    };

    // Change kind to Checking -> file is re-read (parse_result cleared) and needs Match columns.
    rt.click(&format!("import/picker/kind-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{fid}-option-checking"));
    frames(&mut rt, 2);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert!(p.needs_mapping(&p.files[0]), "Checking account must go through Match columns");
        assert!(p.files[0].parse_result.is_none(), "changing kind must re-read the file");
    }

    // Switching back to Credit card re-reads it as Amex again.
    rt.click(&format!("import/picker/kind-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{fid}-option-card"));
    frames(&mut rt, 2);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert!(!p.needs_mapping(&p.files[0]));
        assert!(p.files[0].parse_result.is_some(), "switching back to card must re-read as Amex");
    }

    // Change to Savings -> opens Match columns on submit.
    rt.click(&format!("import/picker/kind-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{fid}-option-savings"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some(), "Savings account must open Match columns");
    assert_eq!(rt.state.import.mapping.as_ref().unwrap().amount_sign, AmountSign::NegativeIsOut);
}

// Item 1: On an account that already has the built-in Amex layout, a file with Amex's headings
// is read as Amex once confirmed, marks or not, without opening Match columns.
#[test]
fn confirmed_amex_account_reads_amex_headings_without_marks_as_amex() {
    let dir = TempDir::new("r4-item1-amex-quiet");
    let mut data = Data::new_file();
    let amex = data.add_source_account(
        "Amex card",
        SourceKind::CreditCard,
        None,
        Some(AccountLayout::Builtin(BuiltinLayout::AmexCredit)),
    );
    let mut rt = app_with(data, &dir);
    let quiet = "Date,Description,Amount\n11/03/2026,LANTERN ONLINE,41.21\n";
    pick_files(&mut rt, &dir, false, &[("activity.csv", quiet)]);
    let fid = {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.file_existing_account_id(&p.files[0]), Some(amex));
        assert!(p.files[0].needs_account_confirmation());
        p.files[0].id
    };
    rt.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt, 2);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert!(!p.needs_mapping(&p.files[0]), "confirmed Amex account must not need Match columns");
        assert_eq!(p.files[0].parse_result.as_ref().unwrap().rows[0].amount.cents(), 4121);
    }
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_none(), "must enter Review directly without Match columns");
    let dr = rt.state.import_draft().expect("review open");
    assert_eq!(dr.rows[0].source_account, amex);
    assert_eq!(dr.parsed(&dr.rows[0]).unwrap().amount.cents(), 4121);
}

// Item 2: Bulk tags typed for rows A and B commit to A and B when row C is clicked before Return.
#[test]
fn typed_bulk_tag_commits_to_original_rows_when_another_row_is_clicked() {
    let dir = TempDir::new("r4-item2-bulk-move");
    let (mut app, _) = worked_app(true);
    let ids: Vec<_> = app.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    app.select_import_row(ids[0], true);
    app.store = Some(store(&dir.0));
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    rt.click(&super::copy::row_key(ids[0]));
    frames(&mut rt, 3);
    rt.key(rune::KeyEvent {
        key: rune::Key::Down,
        mods: rune::Mods { shift: true, ..rune::Mods::default() },
    });
    frames(&mut rt, 3);
    let initial = rt.state.eligible_bulk_tag_rows();
    assert_eq!(initial.len(), 2);
    assert!(!initial.contains(&ids[3]));
    rt.click("import/bulk/tags-toggle");
    frames(&mut rt, 2);
    rt.click("import/bulk/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "shared");
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.bulk_tags.typed(), "shared");
    rt.click(&super::copy::row_key(ids[3]));
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.selected, Some(ids[3]));
    rt.click("import/back");
    frames(&mut rt, 3);
    assert!(!rt.state.import.open);
    let d = rt.state.import_draft().unwrap();
    assert!(d.row(ids[3]).unwrap().decision.tags.is_empty(), "tag must not land on row C");
    for id in initial {
        assert_eq!(d.row(id).unwrap().decision.tags, vec!["shared"]);
    }
}

// Item 2: Invalid bulk and detail tags stay visible where typed (preventing selection move or card
// close) and never block quit, lock, or book switch.
#[test]
fn invalid_bulk_and_detail_tags_stay_visible_on_move_or_close_and_drop_on_quit_lock_switch() {
    let too_long = "a".repeat(45);

    // 1. Bulk invalid tag: clicking another row, Clear, Merchants tab, or Back keeps selection and shows error.
    let dir = TempDir::new("r4-item2-invalid-bulk");
    let (mut app, _) = worked_app(true);
    let ids: Vec<_> = app.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    app.select_import_row(ids[0], true);
    app.store = Some(store(&dir.0));
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    rt.click(&super::copy::row_key(ids[0]));
    frames(&mut rt, 3);
    rt.key(rune::KeyEvent {
        key: rune::Key::Down,
        mods: rune::Mods { shift: true, ..rune::Mods::default() },
    });
    frames(&mut rt, 3);
    let initial = rt.state.selected_import_rows();
    assert_eq!(initial.len(), 2);
    rt.click("import/bulk/tags-toggle");
    frames(&mut rt, 2);
    rt.click("import/bulk/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, &too_long);
    frames(&mut rt, 2);

    rt.click(&super::copy::row_key(ids[3]));
    frames(&mut rt, 3);
    assert_ne!(rt.state.import.selected, Some(ids[3]), "selection must not move with invalid bulk tag");
    assert_eq!(rt.state.selected_import_rows().len(), 2, "original bulk selection must remain visible");
    assert!(rt.state.import.bulk_tags.typing.error.is_some());
    assert!(node(&rt.accessibility_json(), "import/bulk/tags").is_some(), "bulk tag field must stay visible");
    assert!(shows_text(&rt.accessibility_json(), "40 characters"));

    rt.click("import/bulk/clear");
    frames(&mut rt, 2);
    assert_eq!(rt.state.selected_import_rows().len(), 2, "Clear must not hide invalid bulk tag");

    rt.click("import/back");
    frames(&mut rt, 2);
    assert!(rt.state.import.open, "Back must not hide invalid bulk tag");

    rt.click("import/view-tabs/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.view, super::ImportView::Transactions, "Merchants tab must not hide invalid bulk tag");

    // 2. Single-row detail invalid tag: clicking another row or closing the card keeps it visible.
    let dir2 = TempDir::new("r4-item2-invalid-detail");
    let (mut app2, _) = worked_app(true);
    let ids2: Vec<_> = app2.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    app2.select_import_row(ids2[0], true);
    app2.store = Some(store(&dir2.0));
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    frames(&mut rt2, 4);
    rt2.click("import/detail/tags");
    frames(&mut rt2, 2);
    type_text(&mut rt2, &too_long);
    frames(&mut rt2, 2);

    rt2.click(&super::copy::row_key(ids2[1]));
    frames(&mut rt2, 3);
    assert_eq!(rt2.state.import.selected, Some(ids2[0]), "selection must stay on row with invalid tag");
    assert!(rt2.state.import.detail_open);
    assert!(rt2.state.import.detail_tags.typing.error.is_some());
    assert!(shows_text(&rt2.accessibility_json(), "40 characters"));

    rt2.click("import/detail/close");
    frames(&mut rt2, 2);
    assert!(rt2.state.import.detail_open, "Close details must not hide invalid single-row tag");

    rt2.click("import/back");
    frames(&mut rt2, 2);
    assert!(rt2.state.import.open, "Back must not hide invalid single-row tag");

    // 3. Quit, book switch, and lock drop invalid tags and never block.
    let dir3 = TempDir::new("r4-item2-quit-switch-lock");
    let (example, _) = worked_app(true);
    folder::create(&dir3.0, "Home", &example.data).unwrap();
    folder::create(&dir3.0, "Other", &Data::new_file()).unwrap();
    let keys = Keys::default();
    let startup = crate::books::migrate::startup_with(&dir3.0, Some("Home"), &keys);
    let mut app3 = App::start_with(
        startup,
        Some(dir3.0.clone()),
        trash_of(&dir3.0),
        day(11, 20),
        (keys, Vault::memory()),
    );
    app3.route = Route::Expenses;
    app3.resume_import_draft().unwrap();
    app3.sync_import_selection();
    let mut rt3 = boxed_runtime(app3);
    rt3.frame(0.0);
    frames(&mut rt3, 4);
    rt3.click("import/detail/tags");
    frames(&mut rt3, 2);
    type_text(&mut rt3, &too_long);
    frames(&mut rt3, 2);
    assert!(rt3.state.may_quit(), "invalid tag must never block quit");
    assert!(rt3.state.import.detail_tags.typed().is_empty(), "invalid tag dropped on quit");

    // Book switch drops invalid tag without blocking.
    rt3.click("import/detail/tags");
    frames(&mut rt3, 2);
    type_text(&mut rt3, &too_long);
    frames(&mut rt3, 2);
    rt3.update(|s, _| s.switch_book("Other"));
    settle(&mut rt3);
    assert_eq!(rt3.state.book_name(), "Other");

    // Lock encrypted book drops invalid tag without blocking.
    rt3.update(|s, _| {
        s.open_new_book();
        if let Some(f) = &mut s.books.new_book {
            f.name.set_text("Private");
            f.password = PasswordDraft::holding("hunter2");
            f.again = PasswordDraft::holding("hunter2");
        }
        s.submit_new_book();
    });
    settle(&mut rt3);
    rt3.update(|s, _| {
        let acct = s.add_source_account("Card", SourceKind::CreditCard, None, None).unwrap();
        let row = ParsedRow {
            line: 2,
            date: day(11, 19),
            payee: "Lantern".into(),
            original_description: "LANTERN".into(),
            amount: crate::model::Money::from_cents(1425),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        };
        s.start_or_add_import_draft(vec![FileInput {
            name: "c.csv".into(),
            source_account: acct,
            rows: vec![row],
            errors: vec![],
        }])
        .unwrap();
        s.route = Route::Expenses;
        s.sync_import_selection();
    });
    frames(&mut rt3, 3);
    rt3.click("import/detail/tags");
    frames(&mut rt3, 2);
    type_text(&mut rt3, &too_long);
    frames(&mut rt3, 2);
    rt3.update(|s, _| s.lock_now());
    settle(&mut rt3);
    assert!(rt3.state.is_locked(), "invalid tag must never block lock");
}

// Item 4: Change columns on a file that has its own date order must not change the account's
// date order (a sibling's 03/04/2026 stays March 4, not April 3).
#[test]
fn change_columns_on_file_with_own_date_order_preserves_accounts_order() {
    let dir = TempDir::new("r4-item4-dates");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let a = "Date,Description,Amount\n03/04/2026,LANTERN ONLINE,-41.21\n";
    let b = "Date,Description,Amount\n18/11/2026,PINE ROW,-13.21\n03/11/2026,LANTERN,-17.21\n";
    let c = "Date,Description,Amount\n2026-11-17,CEDAR BOOKS,-45.24\n";
    pick_files(
        &mut rt,
        &dir,
        false,
        &[("juniper4821.csv", a), ("juniper4821 (1).csv", b), ("juniper4821 (2).csv", c)],
    );
    let fid_b = rt.state.import.picker.as_ref().unwrap().files[1].id;
    // Submit picker -> Match columns for file B (DMY) -> submit -> Match columns for file C (YMD).
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.mapping.as_ref().unwrap().date_order, DateOrder::DayMonthYear);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.mapping.as_ref().unwrap().date_order, DateOrder::YearMonthDay);
    // Cancel file C's mapping to return to the picker, then open Change columns on file B.
    rt.click("import/mapping/cancel");
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/row-{fid_b}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/change-columns-{fid_b}"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.mapping.as_ref().unwrap().date_order, DateOrder::DayMonthYear);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    // Finish file C and enter Review: file A's 03/04/2026 must still be March 4!
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.mapping.as_ref().unwrap().date_order, DateOrder::YearMonthDay);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    let dr = rt.state.import_draft().expect("review open");
    let dates: Vec<_> = dr.rows.iter().map(|r| dr.parsed(r).unwrap().date).collect();
    assert_eq!(
        dates,
        vec![day(3, 4), day(11, 18), day(11, 3), day(11, 17)],
        "sibling 03/04/2026 must stay March 4, not move to April 3"
    );
    let saved_map = rt.state.data.import.source_accounts[0]
        .mapping_for(&layout_signature(&["Date".into(), "Description".into(), "Amount".into()]))
        .unwrap();
    assert_eq!(saved_map.date_order, DateOrder::MonthDayYear);
}

// Item 5: Choosing "New account…" for a file whose kind is a guess still asks for the kind.
#[test]
fn new_account_chosen_for_guessed_kind_file_still_asks_for_kind() {
    let dir = TempDir::new("r4-item5-new-acct");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let csv = "Date,Description,Amount\n11/19/2026,LANTERN MARKET,-41.21\n";
    pick_files(&mut rt, &dir, false, &[("statement.csv", csv)]);
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    assert!(rt.state.import.picker.as_ref().unwrap().files[0].needs_account_confirmation());

    rt.click(&format!("import/picker/account-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-{fid}-option-create-new"));
    frames(&mut rt, 2);

    let p = rt.state.import.picker.as_ref().unwrap();
    assert!(
        p.files[0].needs_account_confirmation(),
        "New account… for a guessed-kind file must still ask to confirm the kind"
    );
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("import/picker/kind-{fid}-trigger")).is_some());
    assert!(node(&tree, &format!("import/picker/confirm-{fid}")).is_some());
    rt.click("import/picker/submit");
    frames(&mut rt, 2);
    assert!(rt.state.import.mapping.is_none(), "must not open Match columns before kind is confirmed");
}
