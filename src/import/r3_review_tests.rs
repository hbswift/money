//! Round-3 review, tag-flush, income-formatting, and copy tests (items 9, 10, 11, 14).

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::{day, worked_app};
use crate::app::{App, Route};
use crate::books::folder;
use crate::books::vault::{Keys, Vault};
use crate::model::csv_import::{
    FileInput, ParsedRow, PostOutcome, ReviewAction, SkippedBreakdown, SourceKind, StatementKind,
};
use crate::model::income::ReceiptInput;
use crate::model::{Data, Money};
use crate::testutil::{
    TempDir, boxed_runtime, frames, node, saved, settle, shows_text, store, trash_of, type_text,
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

// Item 9: Typed tags survive quit, switching books, and locking.
#[test]
fn typed_detail_tags_survive_quit_switch_and_lock() {
    // 1. Quit
    let dir = TempDir::new("r3-item9-quit");
    let (example, _) = worked_app(true);
    folder::create(&dir.0, "Home", &example.data).unwrap();
    let keys = Keys::default();
    let startup = crate::books::migrate::startup_with(&dir.0, Some("Home"), &keys);
    let mut app = App::start_with(startup, Some(dir.0.clone()), trash_of(&dir.0), day(11, 20), (keys, Vault::memory()));
    app.route = Route::Expenses;
    app.resume_import_draft().unwrap();
    app.sync_import_selection();
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    let id = rt.state.import.selected.unwrap();
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "reimburse");
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.detail_tags.typed(), "reimburse");
    assert!(rt.state.may_quit());
    rt.state.finish_quit();
    drop(rt);
    assert_eq!(saved(&dir.0, "Home").import.draft.unwrap().row(id).unwrap().decision.tags, vec!["reimburse"]);

    // 2. Switch book
    let dir2 = TempDir::new("r3-item9-switch");
    folder::create(&dir2.0, "Home", &example.data).unwrap();
    folder::create(&dir2.0, "Other", &Data::new_file()).unwrap();
    let keys2 = Keys::default();
    let startup2 = crate::books::migrate::startup_with(&dir2.0, Some("Home"), &keys2);
    let mut app2 = App::start_with(startup2, Some(dir2.0.clone()), trash_of(&dir2.0), day(11, 20), (keys2, Vault::memory()));
    app2.route = Route::Expenses;
    app2.resume_import_draft().unwrap();
    app2.sync_import_selection();
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    frames(&mut rt2, 4);
    let id2 = rt2.state.import.selected.unwrap();
    rt2.click("import/detail/tags");
    frames(&mut rt2, 2);
    type_text(&mut rt2, "travel");
    frames(&mut rt2, 2);
    rt2.update(|s, _| s.switch_book("Other"));
    settle(&mut rt2);
    assert_eq!(rt2.state.book_name(), "Other");
    assert_eq!(saved(&dir2.0, "Home").import.draft.unwrap().row(id2).unwrap().decision.tags, vec!["travel"]);

    // 3. Lock encrypted book
    let dir3 = TempDir::new("r3-item9-lock");
    folder::create(&dir3.0, "Home", &Data::new_file()).unwrap();
    let vault3 = Vault::memory();
    let keys3 = Keys::default();
    let startup3 = crate::books::migrate::startup_with(&dir3.0, Some("Home"), &keys3);
    let mut rt3 = boxed_runtime(App::start_with(
        startup3,
        Some(dir3.0.clone()),
        trash_of(&dir3.0),
        day(11, 20),
        (keys3, vault3),
    ));
    rt3.frame(0.0);
    settle(&mut rt3);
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
    assert_eq!(rt3.state.book_name(), "Private");
    rt3.update(|s, _| {
        let acct = s.add_source_account("Card", SourceKind::CreditCard, None, None).unwrap();
        let row = ParsedRow {
            line: 2,
            date: day(11, 19),
            payee: "Lantern".into(),
            original_description: "LANTERN".into(),
            amount: Money::from_cents(1425),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        };
        s.start_or_add_import_draft(vec![FileInput { name: "c.csv".into(), source_account: acct, rows: vec![row], errors: vec![] }]).unwrap();
        s.route = Route::Expenses;
        s.sync_import_selection();
    });
    frames(&mut rt3, 3);
    let id3 = rt3.state.import.selected.unwrap();
    rt3.click("import/detail/tags");
    frames(&mut rt3, 2);
    type_text(&mut rt3, "office");
    frames(&mut rt3, 2);
    rt3.update(|s, _| s.lock_now());
    settle(&mut rt3);
    assert!(rt3.state.is_locked());
    rt3.update(|s, _| {
        s.books.locked.as_mut().unwrap().password = PasswordDraft::holding("hunter2");
        s.submit_unlock();
    });
    settle(&mut rt3);
    assert!(!rt3.state.is_locked());
    assert_eq!(rt3.state.import_draft().unwrap().row(id3).unwrap().decision.tags, vec!["office"]);
}

#[test]
fn typed_bulk_tags_commit_when_another_bulk_action_runs() {
    let dir = TempDir::new("r3-item9-bulk");
    let (mut app, _) = worked_app(true);
    let ids: Vec<_> = app
        .data
        .import
        .draft
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .filter(|r| r.allows_tags(app.data.import.draft.as_ref().unwrap().parsed(r).unwrap(), SourceKind::CreditCard))
        .take(2)
        .map(|r| r.id)
        .collect();
    for &id in &ids {
        app.import.multi_selected.insert(id);
    }
    app.import.bulk_tags_open = true;
    app.store = Some(store(&dir.0));
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.click("import/bulk/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "shared");
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.bulk_tags.typed(), "shared");
    rt.click("import/bulk/skip");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().unwrap();
    for &id in &ids {
        assert_eq!(draft.row(id).unwrap().decision.tags, vec!["shared"], "bulk typed tag must commit before bulk Skip");
    }
}

// Item 10: Leaving the review always lands on Spending, even when opened from Budgets.
#[test]
fn leaving_review_from_budgets_always_lands_on_spending() {
    let dir = TempDir::new("r3-item10");
    let mut rt = app_with(Data::new_file(), &dir);
    rt.update(|s, _| {
        s.route = Route::Expenses;
        s.set_expenses_view(crate::expenses::View::Budgets);
    });
    frames(&mut rt, 3);
    let a = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
        11/18/2026,11/18/2026,PINE ROW,Groceries,Sale,-73.17,\n";
    pick_files(&mut rt, &dir, false, &[("Chase4821.csv", a)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.open);
    rt.click("import/back");
    frames(&mut rt, 3);
    assert!(!rt.state.import.open);
    assert_eq!(rt.state.expenses.view, crate::expenses::View::Spending);
    assert!(node(&rt.accessibility_json(), "import/draft-strip").is_some());
}

// Item 11: A deposit matched to a receipt keeps the plus sign and income formatting.
#[test]
fn deposit_matched_to_receipt_keeps_plus_sign_and_income_state() {
    let dir = TempDir::new("r3-item11");
    let (mut app, _) = worked_app(true);
    let rec = app.data.add_receipt(ReceiptInput {
        date: day(11, 15),
        amount: Money::from_cents(284_281),
        source: "Northstar Studio".into(),
        note: String::new(),
    });
    app.recompute_import_draft();
    let pay_id = app
        .import_draft()
        .unwrap()
        .rows
        .iter()
        .find(|r| app.import_draft().unwrap().parsed(r).unwrap().original_description == "NORTHSTAR STUDIO PAYROLL")
        .unwrap()
        .id;
    app.store = Some(store(&dir.0));
    app.step_import_draft(ReviewAction::UseExistingReceipt { row: pay_id, receipt: rec }).unwrap();
    assert!(app.import_draft().unwrap().row(pay_id).unwrap().is_income_row());
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "+$2,842.81"), "matched deposit must keep + sign");
    assert!(!shows_text(&tree, "\u{2212}$2,842.81"), "matched deposit must not show minus");
}

// Item 14: Picker submit label waits for confirmation; posted banner includes unreadable rows when
// nothing was added; merchant with 2 refunds and 0 purchases says "2 refunds".
#[test]
fn picker_submit_label_posted_unreadable_rows_and_refund_only_merchant_label() {
    let dir = TempDir::new("r3-item14");
    let mut rt = app_with(Data::new_file(), &dir);
    pick_files(&mut rt, &dir, false, &[("statement.csv", "Date,Description,Amount\n11/19/2026,PINE,-10.00\n")]);
    assert!(shows_text(&rt.accessibility_json(), "Review transactions"));
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    rt.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Match columns"));

    let mut app = App::scene(Data::new_file(), Route::Expenses);
    app.import.last_post = Some(PostOutcome {
        skipped: SkippedBreakdown { user_skipped: 2, ..Default::default() },
        ..Default::default()
    });
    app.import.last_post_unread = 3;
    let mut rt2 = boxed_runtime(app);
    rt2.frame(0.0);
    frames(&mut rt2, 2);
    assert!(shows_text(&rt2.accessibility_json(), "3 rows couldn\u{2019}t be read"));

    let mut data = Data::new_file();
    let card = data.add_source_account("Card", SourceKind::CreditCard, None, None);
    let r = |line, d| ParsedRow {
        line,
        date: day(11, d),
        payee: "Lantern Market".into(),
        original_description: format!("LANTERN REFUND {d}"),
        amount: Money::from_cents(-920),
        bank_category: Some("Groceries".into()),
        statement_kind: StatementKind::Refund,
    };
    data.start_or_add_import_draft(
        vec![FileInput { name: "c.csv".into(), source_account: card, rows: vec![r(2, 17), r(3, 18)], errors: vec![] }],
        day(11, 20),
    );
    let mut app3 = App::scene(data, Route::Expenses);
    app3.import.open = true;
    app3.import.view = super::ImportView::Merchants;
    app3.sync_import_selection();
    let mut rt3 = boxed_runtime(app3);
    rt3.frame(0.0);
    frames(&mut rt3, 3);
    let tree = rt3.accessibility_json();
    assert!(shows_text(&tree, "2 refunds"), "2-refund merchant must say 2 refunds");
    assert!(!shows_text(&tree, "Purchase and refund"), "must not say Purchase and refund");
}
