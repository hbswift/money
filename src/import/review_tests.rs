//! UI regression tests for CSV import review behavior (Groups C and D).

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::{cat, day, worked_app, worked_book};
use crate::app::{App, Route};
use crate::model::csv_import::{
    FileInput, ParsedRow, ReviewAction, RowBucket, SourceKind, StatementKind,
};
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory, Data, Money};
use crate::testutil::{TempDir, boxed_runtime, frames, node, shows_text, store, type_text};

fn find_desc(app: &App, desc: &str) -> crate::model::csv_import::ImportRowId {
    let d = app.import_draft().unwrap();
    d.rows.iter().find(|r| d.parsed(r).unwrap().original_description == desc).unwrap().id
}

fn parsed_row(line: usize, m: u32, d: u32, desc: &str, cents: i64, kind: StatementKind) -> ParsedRow {
    ParsedRow {
        line,
        date: day(m, d),
        payee: desc.into(),
        original_description: desc.into(),
        amount: Money::from_cents(cents),
        bank_category: None,
        statement_kind: kind,
    }
}

#[test]
fn remember_rule_applies_only_to_next_import_and_untick_or_rules_remove_clears_it() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // East Pier Pharmacy (2 rows in view): ticking Remember + "Just this one" leaves the other row To review.
    let first_id = rt.state.import.selected.unwrap();
    let health = cat(&rt.state.data, "Health");
    rt.update(move |s, _| s.import.detail_cat_pick = Some((first_id, health)));
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    rt.click("import/detail/just-this-one");
    frames(&mut rt, 4);
    let d = rt.state.import_draft().unwrap();
    assert_eq!(d.counts(None).to_review, 3, "pending rule must not categorize other rows in this import");
    assert_eq!(d.pending_rules.len(), 1);

    // Simulate a restart (transient detail_remember cleared) and reselect the row: checkbox reflects draft's pending rule.
    rt.update(move |s, _| {
        s.import.detail_remember = None;
        s.select_import_row(first_id, true);
    });
    frames(&mut rt, 3);
    // Unticking Remember removes the pending rule immediately.
    rt.click("import/detail/remember");
    frames(&mut rt, 3);
    assert!(rt.state.import_draft().unwrap().pending_rules.is_empty());

    // Tick Remember again, apply, then remove via Rules dialog -> box is unticked again.
    rt.click("import/detail/remember");
    frames(&mut rt, 2);
    rt.click("import/detail/apply");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import_draft().unwrap().pending_rules.len(), 1);
    rt.click("import/rules-button");
    frames(&mut rt, 3);
    let key = rt.state.import_draft().unwrap().pending_rules[0].key.clone();
    rt.click(&format!("import/rules/remove-pending-{key}"));
    frames(&mut rt, 3);
    assert!(rt.state.import_draft().unwrap().pending_rules.is_empty());
    assert_eq!(rt.state.import.detail_remember, None);
}

#[test]
fn no_invented_default_category_and_picked_category_survives_debt_and_tags() {
    let (mut data, accts, _) = worked_book();
    let debt = data.payable_debts()[0].id;
    data.start_or_add_import_draft(
        vec![FileInput {
            name: "c.csv".into(),
            source_account: accts[2],
            errors: vec![],
            rows: vec![
                parsed_row(2, 11, 10, "NEW LENDER 12", 61234, StatementKind::Unknown),
                parsed_row(3, 11, 9, "OTHER SHOP", 4321, StatementKind::Unknown),
            ],
        }],
        day(11, 20),
    );
    let mut app = App::scene(data, Route::Expenses);
    app.import.open = true;
    let id = find_desc(&app, "NEW LENDER 12");
    app.select_import_row(id, true);
    assert_eq!(app.import.detail_cat_pick, None, "must not invent a default category");

    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let trigger = node(&tree, "import/detail/category-trigger").expect("category trigger");
    assert_eq!(trigger.get("value").and_then(|v| v.as_str()).unwrap_or(""), "");
    let apply = node(&tree, "import/detail/apply").expect("Apply button");
    assert!(crate::testutil::has_state(apply, "disabled"), "Apply must be disabled until a category is chosen");

    // Pick Insurance without applying yet, then set Pays debt -> category stays Insurance, selection stays on row.
    let ins = cat(&rt.state.data, "Insurance");
    rt.update(move |s, _| s.import.detail_cat_pick = Some((id, ins)));
    rt.update(move |s, _| s.run_import_step(ReviewAction::SetDebt { row: id, debt: Some(debt) }));
    frames(&mut rt, 2);
    assert_eq!(rt.state.import.selected, Some(id));
    assert_eq!(rt.state.import.detail_cat_pick, Some((id, ins)));

    rt.click("import/detail/apply");
    frames(&mut rt, 2);
    assert_eq!(rt.state.import_draft().unwrap().row(id).unwrap().state.category(), Some(ins));

    // Add as bill on a skipped transfer passes no category so the row asks for one.
    let (app2, _) = worked_app(true);
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    frames(&mut rt2, 3);
    let xfer = find_desc(&rt2.state, "CHASE CARD AUTOPAY");
    rt2.update(move |s, _| s.select_import_row(xfer, true));
    frames(&mut rt2, 2);
    rt2.click("import/detail/add-transfer");
    frames(&mut rt2, 3);
    assert_eq!(rt2.state.import_draft().unwrap().row(xfer).unwrap().state.bucket(), RowBucket::ToReview);
    assert_eq!(rt2.state.import_draft().unwrap().row(xfer).unwrap().state.category(), None);
}

#[test]
fn typed_tag_commits_before_row_action_and_before_selection_moves() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    let id = rt.state.import.selected.unwrap();
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "reimburse");
    frames(&mut rt, 2);
    rt.click("import/detail/just-this-one");
    frames(&mut rt, 3);
    let tags = &rt.state.import_draft().unwrap().row(id).unwrap().decision.tags;
    assert_eq!(tags, &vec!["reimburse".to_owned()]);

    // Also commit typed tag before selection moves to another row.
    let lantern = find_desc(&rt.state, "LANTERN MKT #032");
    let bay = find_desc(&rt.state, "BAY LINE FARE");
    rt.update(move |s, _| s.select_import_row(lantern, true));
    frames(&mut rt, 2);
    rt.click("import/detail/tags");
    frames(&mut rt, 2);
    type_text(&mut rt, "weekly");
    frames(&mut rt, 2);
    rt.update(move |s, _| s.select_import_row(bay, true));
    frames(&mut rt, 2);
    assert_eq!(
        rt.state.import_draft().unwrap().row(lantern).unwrap().decision.tags,
        vec!["weekly".to_owned()]
    );
}

#[test]
fn selection_advances_only_when_to_review_row_is_settled() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);

    // Editing a Ready row (Save changes) must NOT move selection away.
    let lantern = find_desc(&rt.state, "LANTERN MKT #032");
    rt.update(move |s, _| s.select_import_row(lantern, true));
    frames(&mut rt, 2);
    let other = cat(&rt.state.data, "Other");
    rt.update(move |s, _| s.import.detail_cat_pick = Some((lantern, other)));
    rt.click("import/detail/apply");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.selected, Some(lantern), "editing Ready row must not jump away");

    // Settling a ToReview row DOES advance to the next ToReview row.
    let rx = find_desc(&rt.state, "EAST PIER PHARM #014");
    rt.update(move |s, _| s.select_import_row(rx, true));
    frames(&mut rt, 2);
    rt.click("import/detail/just-this-one");
    frames(&mut rt, 3);
    assert_ne!(rt.state.import.selected, Some(rx), "settling ToReview row must advance");
}

#[test]
fn deleted_or_archived_debt_stays_visible_and_clearable() {
    // 1. Deleted last debt in the book on a checking row.
    let mut d = Data::new_file();
    let debt = d.add_account("Mortgage", AccountCategory::Mortgage);
    let chk = d.add_source_account("Checking", SourceKind::Checking, None, None);
    let housing = cat(&d, "Housing");
    d.start_or_add_import_draft(
        vec![FileInput {
            name: "bank.csv".into(),
            source_account: chk,
            rows: vec![parsed_row(2, 11, 1, "CEDAR MORTGAGE", 45050, StatementKind::Unknown)],
            errors: vec![],
        }],
        day(11, 20),
    );
    let mut app = App::scene(d, Route::Expenses);
    app.import.open = true;
    let id = app.import_draft().unwrap().rows[0].id;
    app.step_import_draft(ReviewAction::SetCategory { row: id, category: housing, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetDebt { row: id, debt: Some(debt) }).unwrap();
    app.leave_import_draft();
    app.edit(|d| d.delete_account(debt));
    app.resume_import_draft().unwrap();
    app.sync_import_selection();
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    assert!(
        node(&rt.accessibility_json(), "import/detail/debt-trigger").is_some(),
        "Pays debt must show when row has a deleted debt decision even with zero eligible debts"
    );
    rt.click("import/detail/debt-trigger");
    frames(&mut rt, 2);
    rt.click("import/detail/debt-option-");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import_draft().unwrap().counts(None).to_review, 0);

    // 2. Archived debt on a credit card row must also show Pays debt so it can be cleared.
    let (mut d2, accts, _) = worked_book();
    let loan = d2.payable_debts()[0].id;
    let ins = cat(&d2, "Insurance");
    d2.start_or_add_import_draft(
        vec![FileInput {
            name: "card.csv".into(),
            source_account: accts[0],
            rows: vec![parsed_row(2, 11, 10, "NEW LENDER", 61234, StatementKind::Purchase)],
            errors: vec![],
        }],
        day(11, 20),
    );
    let mut app2 = App::scene(d2, Route::Expenses);
    app2.import.open = true;
    let cid = app2.import_draft().unwrap().rows[0].id;
    app2.step_import_draft(ReviewAction::SetCategory { row: cid, category: ins, remember_rule: false }).unwrap();
    app2.step_import_draft(ReviewAction::SetDebt { row: cid, debt: Some(loan) }).unwrap();
    app2.data.accounts.iter_mut().find(|a| a.id == loan).unwrap().archived = true;
    app2.recompute_import_draft();
    app2.select_import_row(cid, true);
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    frames(&mut rt2, 3);
    assert!(node(&rt2.accessibility_json(), "import/detail/debt-trigger").is_some());
}

#[test]
fn checking_deposit_can_be_added_as_refund() {
    let dir = TempDir::new("csv-add-refund");
    let (mut data, accts, _) = worked_book();
    data.start_or_add_import_draft(
        vec![FileInput {
            name: "chk.csv".into(),
            source_account: accts[2],
            rows: vec![parsed_row(2, 11, 14, "HARBOR STORE REFUND", -2550, StatementKind::Deposit)],
            errors: vec![],
        }],
        day(11, 20),
    );
    let mut app = App::new(data, Some(store(&dir.0)), day(11, 20));
    app.route = Route::Expenses;
    app.import.open = true;
    app.sync_import_selection();
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "import/detail/add-refund").is_some());
    rt.click("import/detail/add-refund");
    frames(&mut rt, 3);
    let id = rt.state.import_draft().unwrap().rows[0].id;
    assert_eq!(rt.state.import_draft().unwrap().row(id).unwrap().state.bucket(), RowBucket::ToReview);
    assert_eq!(rt.state.import_draft().unwrap().row(id).unwrap().state.category(), None);

    let groceries = cat(&rt.state.data, "Groceries");
    rt.update(move |s, _| s.import.detail_cat_pick = Some((id, groceries)));
    frames(&mut rt, 2);
    rt.click("import/detail/apply");
    frames(&mut rt, 3);
    let prev = rt.state.import_draft().unwrap().posting_preview(&rt.state.data.import_context(day(11, 20)));
    assert_eq!((prev.refunds, prev.receipts, prev.spending_added.cents()), (1, 0, -2550));
}

#[test]
fn replacing_export_keeps_decisions_and_removing_filtered_account_resets_filter() {
    let dir = TempDir::new("csv-replace-export");
    let path_a = dir.0.join("Chase4821_A.csv");
    let path_b = dir.0.join("Chase4821_B.csv");
    let hdr = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n";
    let shared = "11/10/2026,11/11/2026,HARBOR BOOKS,Shopping,Sale,-22.10,\n";
    fs::write(&path_a, format!("{hdr}{shared}")).unwrap();
    fs::write(&path_b, format!("{hdr}11/12/2026,11/13/2026,PINE ROW,Shopping,Sale,-9.10,\n{shared}")).unwrap();

    let mut rt = boxed_runtime(App::new(Data::new_file(), Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt.update(|s, tx| {
        s.open_csv_import(false);
        let e = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, e));
        s.csv_files_read(1, e, read_csv_files_job(vec![path_a]));
        s.continue_csv_picker(tx);
    });
    let id = rt.state.import_draft().unwrap().rows[0].id;
    let g = cat(&rt.state.data, "Groceries");
    rt.state.step_import_draft(ReviewAction::SetCategory { row: id, category: g, remember_rule: false }).unwrap();
    rt.state.step_import_draft(ReviewAction::SetTags { rows: vec![id], tags: vec!["gift".into()] }).unwrap();

    // Untick A, add B, continue in one step -> Harbor Books keeps Groceries and tag "gift".
    rt.update(|s, tx| {
        s.open_csv_import(true);
        let e = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((2, e));
        s.csv_files_read(2, e, read_csv_files_job(vec![path_b]));
        s.import.picker.as_mut().unwrap().files[0].included = false;
        s.continue_csv_picker(tx);
    });
    let shared_row = rt.state.import_draft().unwrap().rows.iter().find(|r| {
        rt.state.import_draft().unwrap().parsed(r).unwrap().original_description == "HARBOR BOOKS"
    }).unwrap();
    assert_eq!(shared_row.state.category(), Some(g));
    assert_eq!(shared_row.decision.tags, vec!["gift".to_owned()]);

    // Item 19: removing the last file of the filtered account resets the account filter.
    let (mut app2, _) = worked_app(true);
    let sav = app2.data.import.source_accounts.iter().find(|a| a.kind == SourceKind::Savings).unwrap().id;
    let sav_file = app2.import_draft().unwrap().files.iter().find(|f| f.source_account == sav).unwrap().id;
    app2.import.filter.account = Some(sav);
    app2.update_import_draft_files(vec![sav_file], Vec::new()).unwrap();
    app2.sync_import_selection();
    assert_eq!(app2.import.filter.account, None, "account filter must reset when its last file is removed");
}

#[test]
fn add_bill_menu_during_review_leaves_review_and_shows_form() {
    let (app, _) = worked_app(true);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 4);
    rt.update(crate::menu::add_bill);
    frames(&mut rt, 4);
    assert!(!rt.state.import.open && rt.state.has_import_draft());
    assert!(node(&rt.accessibility_json(), "expenses/bill/category-trigger").is_some());
}

#[test]
fn posting_refuses_when_recheck_changes_confirmed_preview() {
    let mut data = Data::new_file();
    let today = day(11, 20);
    let rid = data.add_receipt(ReceiptInput {
        date: today,
        amount: Money::from_cents(155000),
        source: "Side Co".into(),
        note: String::new(),
    });
    let (sched, _) = data.create_income_schedule(
        ScheduleInput {
            source: "Side Co".into(),
            amount: Money::from_cents(155000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: today,
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    let chk = data.add_source_account("Checking", SourceKind::Checking, None, None);
    let row = parsed_row(2, 11, 20, "SIDE CO PAY", -155000, StatementKind::Deposit);
    data.start_or_add_import_draft(vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: vec![row], errors: vec![] }], today);
    let a = data.import.draft.as_ref().unwrap().rows[0].id;
    data.step_import_draft(ReviewAction::UseScheduledIncome { row: a, schedule: sched, nominal: today }, today).unwrap();
    let confirmed = data.import_post_confirmation(today).unwrap();
    assert_eq!(confirmed.preview.receipts, 0);

    // Receipt deleted before user presses Confirm -> preview now adds 1 receipt!
    let mut app = App::scene(data, Route::Expenses);
    app.import.open = true;
    app.import.post_dialog = Some(Default::default());
    app.data.receipts.retain(|r| r.id != rid);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    rt.update(move |s, tx| s.confirm_post_import(confirmed, tx));
    assert!(rt.state.has_import_draft(), "must not post when preview changed after confirmation");
    assert!(rt.state.import.post_dialog.is_some());
    assert!(rt.state.import.post_dialog.as_ref().unwrap().error.is_some());
}

#[test]
fn draft_strip_recomputes_after_book_change_and_empty_spending_shows_import_csv() {
    // Item 22: deleting Cedar Fiber on Spending updates draft strip counts automatically.
    let (app, cedar) = worked_app(false);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "4 to review"));
    rt.update(move |s, _| s.edit(|d| { d.bills.retain(|b| b.id != cedar); }));
    frames(&mut rt, 3);
    assert!(
        shows_text(&rt.accessibility_json(), "3 to review"),
        "draft strip must recompute when book changes"
    );

    // Item 23: empty book Spending shows Import CSV beside Add bill.
    let mut rt_empty = boxed_runtime(App::scene(Data::new_file(), Route::Expenses));
    rt_empty.frame(0.0);
    frames(&mut rt_empty, 3);
    assert!(node(&rt_empty.accessibility_json(), "expenses/import-csv").is_some());
    rt_empty.click("expenses/import-csv");
    frames(&mut rt_empty, 3);
    assert!(rt_empty.state.import.picker.is_some());
}

#[test]
fn selected_row_stays_in_view_at_860x560_and_when_list_height_changes() {
    let rect_of = |rt: &rune::Runtime<App>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .map(|e| e.rect)
            .unwrap_or_else(|| panic!("missing element {key}"))
    };
    let assert_selected_visible = |rt: &rune::Runtime<App>, label: &str| {
        let sel = rt.state.import.selected.expect("selected row");
        let tbl = rect_of(rt, "import/transactions/table");
        let row = rect_of(rt, &super::copy::row_key(sel));
        let body_top = tbl[1] + 32.0;
        let body_bot = tbl[1] + tbl[3];
        assert!(
            row[1] >= body_top - 1.0 && row[1] + row[3] <= body_bot + 1.0,
            "{label}: selected row {row:?} must stay inside table body y=[{body_top}..{body_bot}] (table {tbl:?})"
        );
    };

    // 1. At 860x560 with an overlap banner (row 1 = East Pier Pharmacy selected), it must be in view.
    let (mut data, accts, _) = worked_book();
    let mut inputs = super::scene_data::worked_inputs(accts);
    let mut overlap = inputs[0].clone();
    overlap.name = "Chase4821_Overlap.csv".into();
    overlap.rows.truncate(3);
    inputs.push(overlap);
    data.start_or_add_import_draft(inputs, day(11, 20));
    let mut app = App::scene(data, Route::Expenses);
    app.import.open = true;
    app.sync_import_selection();
    let mut rt = Box::new(
        crate::rune_app()
            .init(move || app)
            .headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0)),
    );
    rt.frame(0.0);
    frames(&mut rt, 12);
    assert_selected_visible(&rt, "initial 860x560 with overlap banner");

    // 2. Selecting a row further down while at 860x560 scrolls it into view.
    let northstar = find_desc(&rt.state, "NORTHSTAR STUDIO PAYROLL");
    rt.update(move |s, _| s.select_import_row(northstar, true));
    frames(&mut rt, 12);
    assert_selected_visible(&rt, "after selecting distant row at 860x560");

    // 3. Starting taller where row 3 (Cedar Fiber) is visible without scrolling, then shrinking
    //    the list (banner appears + shorter window) keeps Cedar Fiber in view.
    let (app2, _) = worked_app(true);
    let cedar = find_desc(&app2, "CEDAR FIBER WEB PAY");
    let mut rt2 = Box::new(
        crate::rune_app()
            .init(move || app2)
            .headless_runtime((860.0, 760.0), rune::Env::new(false, 1.0)),
    );
    rt2.frame(0.0);
    frames(&mut rt2, 6);
    rt2.update(move |s, _| s.select_import_row(cedar, true));
    frames(&mut rt2, 6);
    assert_selected_visible(&rt2, "Cedar Fiber at 860x760");
    rt2.update(|s, _| {
        s.import.recheck = Some(crate::model::csv_import::PostRecheck {
            to_review: 1,
            invalidated: Vec::new(),
            newly_flagged: Vec::new(),
            changes: vec!["1 row\u{2019}s matched bill changed.".into()],
        });
    });
    rt2.set_viewport((860.0, 560.0), 1.0);
    frames(&mut rt2, 12);
    assert_selected_visible(&rt2, "Cedar Fiber after banner + resize to 860x560");
}
