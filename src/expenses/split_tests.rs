//! Headless UI tests for splitting bills across expense categories (issue #35).

use rune::Key;

use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Scope};
use crate::model::splits::SplitLine;
use crate::model::{CategoryId, Data, Date, Money};
use crate::testutil::{boxed_runtime_at, focused_key, frames, node, press, runtime, shows_text, type_text};

fn cat(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn book_with_household() -> (Data, CategoryId, CategoryId, CategoryId) {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat(&data, "Groceries");
    let water = cat(&data, "Water");
    (data, groceries, household, water)
}

fn pick_option(rt: &mut rune::Runtime<App>, trigger: &str, query: &str) {
    rt.update(|_, tx| tx.focus(trigger.to_owned(), true));
    frames(rt, 3);
    press(rt, Key::Down);
    frames(rt, 12);
    type_text(rt, query);
    frames(rt, 15);
    press(rt, Key::Enter);
    frames(rt, 8);
}

#[test]
fn issue_35_worked_example_click_through_and_bill_list_views() {
    let (data, groceries, household, _) = book_with_household();
    let mut rt = runtime(App::scene(data, Route::Expenses));
    rt.frame(0.0);

    // Open Add bill, enter $120 Costco, start split across Groceries ($85) and Household ($35).
    rt.click("expenses/add-bill");
    frames(&mut rt, 15);
    rt.click("expenses/bill/amount");
    frames(&mut rt, 2);
    type_text(&mut rt, "120");
    rt.click("expenses/bill/payee");
    frames(&mut rt, 2);
    type_text(&mut rt, "Costco");
    rt.click("expenses/bill/split");
    frames(&mut rt, 10);

    // Choose Groceries on line 1 via Select keyboard type-ahead, enter 85.
    pick_option(&mut rt, "expenses/bill/split/cat-1-trigger", "groc");
    rt.click("expenses/bill/split/amt-1");
    frames(&mut rt, 2);
    type_text(&mut rt, "85");

    // Line 2 must NOT offer Groceries (already used on line 1); pick Household (last option).
    rt.update(|_, tx| tx.focus("expenses/bill/split/cat-2-trigger", true));
    frames(&mut rt, 3);
    press(&mut rt, Key::Down);
    frames(&mut rt, 12);
    assert!(rt.find(&format!("expenses/bill/split/cat-2-option-{groceries}")).is_none());
    press(&mut rt, Key::End);
    frames(&mut rt, 15);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 8);
    rt.click("expenses/bill/split/amt-2");
    frames(&mut rt, 2);
    type_text(&mut rt, "35");
    frames(&mut rt, 5);
    assert!(shows_text(&rt.accessibility_json(), "$0.00 left to split"));

    // Submit creates ONE $120 bill with 2 split lines.
    rt.click("expenses/bill/submit");
    frames(&mut rt, 20);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.data.bills.len(), 1);
    let bill_id = {
        let bill = &rt.state.data.bills[0];
        assert_eq!(bill.amount, Money::from_units(120));
        assert_eq!(bill.category, groceries);
        assert_eq!(bill.splits, vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ]);
        bill.id
    };

    // Unfiltered bill list shows whole amount ($120.00) and both categories.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Groceries, Household"));
    assert!(shows_text(&tree, "$120.00"));

    // Filtered by Groceries shows $85.00 with quiet "of $120.00".
    rt.update(|s, _| s.expenses.category = Some(groceries));
    frames(&mut rt, 5);
    let filtered_tree = rt.accessibility_json();
    assert!(shows_text(&filtered_tree, "$85.00"));
    assert!(shows_text(&filtered_tree, "of $120.00"));

    // Search finds the split bill by its second category ("Household").
    rt.update(|s, _| {
        s.expenses.category = None;
        s.expenses.search = rune::TextEdit::new("Household");
    });
    frames(&mut rt, 5);
    assert!(rt.find(&format!("expenses/bills/open-{bill_id}")).is_some());
}

#[test]
fn invalid_split_refused_and_editing_amount_keeps_lines_and_removing_unsplits() {
    let (data, groceries, _household, _) = book_with_household();
    let mut rt = runtime(App::scene(data, Route::Expenses));
    rt.frame(0.0);

    rt.click("expenses/add-bill");
    frames(&mut rt, 10);
    rt.click("expenses/bill/amount");
    type_text(&mut rt, "120");
    rt.click("expenses/bill/split");
    frames(&mut rt, 5);
    pick_option(&mut rt, "expenses/bill/split/cat-1-trigger", "groc");
    rt.click("expenses/bill/split/amt-1");
    type_text(&mut rt, "85");
    pick_option(&mut rt, "expenses/bill/split/cat-2-trigger", "hou");
    rt.click("expenses/bill/split/amt-2");
    type_text(&mut rt, "20");
    frames(&mut rt, 5);

    // Clicking Add bill when lines sum to $105 instead of $120 refuses with inline message
    // (without repeating "$15.00 left to split" inside the alert itself).
    rt.click("expenses/bill/submit");
    frames(&mut rt, 10);
    assert!(rt.state.expenses.form.is_some());
    assert!(rt.state.data.bills.is_empty());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$15.00 left to split"));
    let err_name = node(&tree, "expenses/bill/split/error")
        .and_then(|n| n.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert_eq!(err_name, "Split lines must add up to $120.00.");

    // Fix line 2 to 35 and save.
    rt.update(|s, _| {
        s.expenses.form.as_mut().unwrap().splits.as_mut().unwrap().lines[1].amount.set_text("35");
    });
    frames(&mut rt, 5);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 15);
    assert!(rt.state.expenses.form.is_none());
    let id = rt.state.data.bills[0].id;

    // Reopen for editing, change bill total to 150: lines stay, shows $30.00 left, Save waits.
    rt.click(&format!("expenses/bills/open-{id}"));
    frames(&mut rt, 15);
    rt.update(|s, _| s.expenses.form.as_mut().unwrap().amount.set_text("150"));
    frames(&mut rt, 5);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().splits.as_ref().unwrap().lines.len(), 2);
    assert!(shows_text(&rt.accessibility_json(), "$30.00 left to split"));
    rt.click("expenses/bill/submit");
    frames(&mut rt, 5);
    assert!(rt.state.expenses.form.is_some());
    assert_eq!(rt.state.data.bill(id).unwrap().amount, Money::from_units(120));

    // Change bill total to 100: shows $20.00 over, Save waits.
    rt.update(|s, _| s.expenses.form.as_mut().unwrap().amount.set_text("100"));
    frames(&mut rt, 5);
    assert!(shows_text(&rt.accessibility_json(), "$20.00 over"));
    rt.click("expenses/bill/submit");
    frames(&mut rt, 5);
    assert!(rt.state.expenses.form.is_some());

    // Removing line 2 turns it back into an ordinary Groceries bill for $100.
    rt.click("expenses/bill/split/remove-2");
    frames(&mut rt, 10);
    assert!(rt.state.expenses.form.as_ref().unwrap().splits.is_none());
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().category, Some(groceries));
    rt.click("expenses/bill/submit");
    frames(&mut rt, 15);
    assert!(rt.state.expenses.form.is_none());
    let saved = rt.state.data.bill(id).unwrap();
    assert!(!saved.is_split());
    assert_eq!(saved.category, groceries);
    assert_eq!(saved.amount, Money::from_units(100));
}

#[test]
fn refund_split_and_add_category_prefills_remaining() {
    let (data, groceries, household, water) = book_with_household();
    let mut rt = runtime(App::scene(data, Route::Expenses));
    rt.frame(0.0);

    rt.click("expenses/add-bill");
    frames(&mut rt, 10);
    rt.update(|s, _| s.expenses.form.as_mut().unwrap().amount.set_text("-120"));
    rt.click("expenses/bill/split");
    frames(&mut rt, 5);
    rt.update(|s, _| {
        let sp = s.expenses.form.as_mut().unwrap().splits.as_mut().unwrap();
        sp.lines[0].category = Some(groceries);
        sp.lines[0].amount.set_text("-50");
        sp.lines[1].category = Some(household);
        sp.lines[1].amount.set_text("-35");
    });
    frames(&mut rt, 5);

    // Adding a 3rd category prefills the remaining -35.00!
    rt.click("expenses/bill/split/add");
    frames(&mut rt, 10);
    let sp = rt.state.expenses.form.as_ref().unwrap().splits.as_ref().unwrap();
    assert_eq!(sp.lines.len(), 3);
    assert_eq!(sp.lines[2].amount.edit.text, "-35.00");

    rt.update(|s, _| {
        s.expenses.form.as_mut().unwrap().splits.as_mut().unwrap().lines[2].category = Some(water);
    });
    frames(&mut rt, 5);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 15);
    assert!(rt.state.expenses.form.is_none());
    let bill = &rt.state.data.bills[0];
    assert_eq!(bill.amount, Money::from_units(-120));
    assert_eq!(bill.splits.len(), 3);
    assert_eq!(bill.splits[2], SplitLine { category: water, amount: Money::from_units(-35) });
}

#[test]
fn keyboard_tab_order_and_escape_keep_typed_amounts() {
    let (data, groceries, ..) = book_with_household();
    let mut rt = runtime(App::scene(data, Route::Expenses));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);

    rt.click("expenses/add-bill");
    frames(&mut rt, 10);
    rt.click("expenses/bill/amount");
    type_text(&mut rt, "120");
    rt.click("expenses/bill/split");
    frames(&mut rt, 10);
    rt.click("expenses/bill/split/amt-1");
    type_text(&mut rt, "85");

    // Open line 1's category menu and press Escape: menu closes, dialog and typed "85" stay!
    rt.click("expenses/bill/split/cat-1-trigger");
    frames(&mut rt, 10);
    assert!(rt.state.expenses.form.as_ref().unwrap().splits.as_ref().unwrap().lines[0].category_menu.is_open());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 10);
    assert!(!rt.state.expenses.form.as_ref().unwrap().splits.as_ref().unwrap().lines[0].category_menu.is_open());
    assert!(rt.state.expenses.form.is_some());
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().splits.as_ref().unwrap().lines[0].amount.edit.text, "85");

    // Pick Groceries on line 1 and verify visual Tab order from bill amount through split lines.
    rt.update(|s, tx| {
        s.expenses.form.as_mut().unwrap().splits.as_mut().unwrap().lines[0].category = Some(groceries);
        tx.focus("expenses/bill/amount", true);
    });
    frames(&mut rt, 5);
    fn stop(rt: &rune::Runtime<App>) -> String {
        let f = rt.state.expenses.form.as_ref().unwrap();
        if f.amount.edit.focused { return "expenses/bill/amount".into(); }
        if f.payee.edit.focused { return "expenses/bill/payee".into(); }
        if let Some(sp) = &f.splits {
            for l in &sp.lines {
                if l.amount.edit.focused {
                    return format!("expenses/bill/split/amt-{}", l.id);
                }
            }
        }
        focused_key(rt).unwrap_or_default()
    }
    let expected = [
        "expenses/bill/split/cat-1-trigger",
        "expenses/bill/split/amt-1",
        "expenses/bill/split/remove-1",
        "expenses/bill/split/cat-2-trigger",
        "expenses/bill/split/amt-2",
        "expenses/bill/split/remove-2",
        "expenses/bill/split/add",
        "expenses/bill/payee",
    ];
    for key in expected {
        press(&mut rt, Key::Tab);
        frames(&mut rt, 2);
        assert_eq!(stop(&rt), key);
    }
}

#[test]
fn read_only_book_export_note_and_privacy_mask_for_splits() {
    let (mut data, groceries, household, water) = book_with_household();
    let id = data.add_bill(BillInput {
        date: Date::new(2026, 11, 16).unwrap(),
        category: groceries,
        amount: Money::from_units(120),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: water, amount: Money::from_units(35) },
        ],
    });
    data.level = crate::model::LEVEL + 1;
    let app = App::scene(data, Route::Expenses);
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Utilities only shows $35.00 of $120.00.
    rt.update(|s, _| s.set_expense_scope(Scope::Utilities));
    frames(&mut rt, 5);
    let util_tree = rt.accessibility_json();
    assert!(shows_text(&util_tree, "$35.00"));
    assert!(shows_text(&util_tree, "of $120.00"));

    // Privacy mode masks every split amount (both in bill list and in edit form).
    rt.update(|s, _| {
        s.hide_amounts = true;
        s.open_edit_bill(id);
    });
    frames(&mut rt, 10);
    let hidden_tree = rt.accessibility_json();
    assert!(!shows_text(&hidden_tree, "120"));
    assert!(!shows_text(&hidden_tree, "85"));
    assert!(!shows_text(&hidden_tree, "35"));

    // Read-only newer book refuses edits: Save does nothing and form stays locked.
    rt.click("expenses/bill/submit");
    frames(&mut rt, 5);
    assert!(rt.state.expenses.form.is_some());
    assert_eq!(rt.state.data.bill(id).unwrap().splits[1].category, water);

    // Export CSV is refused while read-only; on a writable book it explains one row per category.
    rt.update(|s, _| {
        s.expenses.form = None;
        s.hide_amounts = false;
        s.set_expense_scope(Scope::All);
        s.open_csv_export(Some(crate::csv::Origin::Bills));
    });
    assert!(rt.state.csv.dialog.is_none());
    rt.update(|s, _| {
        s.data.level = crate::model::LEVEL;
        s.open_csv_export(Some(crate::csv::Origin::Bills));
    });
    frames(&mut rt, 10);
    let csv_tree = rt.accessibility_json();
    assert!(shows_text(&csv_tree, "one row per category"));
    assert!(shows_text(&csv_tree, "2 rows"));
    let _ = household;
}

#[test]
fn six_line_invalid_split_at_min_size_scrolls_error_into_view_and_focuses_line() {
    let (data, groceries, household, water) = book_with_household();
    let elec = cat(&data, "Electricity");
    let health = cat(&data, "Health");
    let other = cat(&data, "Other");
    let mut app = App::scene(data, Route::Expenses);
    let mut form = crate::expenses::BillForm::new(Date::new(2026, 11, 19).unwrap(), Some(groceries));
    form.amount = crate::ui::AmountDraft::new(Some(Money::from_units(320)));
    form.payee = crate::ui::TextDraft::new("Department Store");
    form.splits = Some(crate::expenses::split_editor::SplitDraft::from_splits(&[
        SplitLine { category: groceries, amount: Money::from_units(80) },
        SplitLine { category: household, amount: Money::from_units(65) },
        SplitLine { category: health, amount: Money::from_units(55) },
        SplitLine { category: water, amount: Money::from_units(45) },
        SplitLine { category: elec, amount: Money::from_units(40) },
        SplitLine { category: other, amount: Money::from_units(20) },
    ]));
    app.expenses.form = Some(form);
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    rt.frame(0.0);
    frames(&mut rt, 10);

    // At 860x560 with 6 lines, controls/status start below the dialog viewport fold.
    rt.click("expenses/bill/submit");
    frames(&mut rt, 15);
    assert!(rt.state.expenses.form.is_some());

    // Focus moves to the last split line's amount field so the user can adjust it immediately.
    let f = rt.state.expenses.form.as_ref().unwrap();
    assert!(f.splits.as_ref().unwrap().lines[5].amount.edit.focused, "expected last split line amount focused");

    // Both the remaining status and the inline error must now sit within the dialog's visible body.
    let els = rt.elements();
    let dlg = els.iter().find(|e| e.key.as_deref() == Some("expenses/bill-dialog")).expect("dialog");
    let err = els.iter().find(|e| e.key.as_deref() == Some("expenses/bill/split/error")).expect("error");
    let status = els.iter().find(|e| e.key.as_deref() == Some("expenses/bill/split/controls")).expect("controls");
    let submit = els.iter().find(|e| e.key.as_deref() == Some("expenses/bill/submit")).expect("submit");
    assert!(status.rect[1] >= dlg.rect[1] && err.rect[1] + err.rect[3] <= submit.rect[1],
        "expected status {status:?} and error {err:?} visible inside dialog {dlg:?} above footer {submit:?}");
}

#[test]
fn choose_dates_utilities_preview_category_toggle_archived_slot_and_privacy_sign() {
    let (mut data, groceries, household, water) = book_with_household();
    let id = data.add_bill(BillInput {
        date: Date::new(2026, 11, 16).unwrap(), category: groceries, amount: Money::from_units(120),
        payee: "City Combo".into(), note: String::new(), tags: Vec::new(), debt: None,
        splits: vec![SplitLine { category: groceries, amount: Money::from_units(85) }, SplitLine { category: water, amount: Money::from_units(35) }],
    });
    let mut rt = runtime(App::scene(data, Route::Expenses));
    rt.frame(0.0);

    // 1. Choose dates under Utilities only previews $35.00 (the utility share), not $120.00.
    rt.update(|s, _| {
        s.set_expense_scope(Scope::Utilities);
        s.open_choose_dates();
        let d = s.expenses.dates.as_mut().unwrap();
        d.from = crate::ui::DateDraft::new(Date::new(2026, 11, 1).unwrap());
        d.to = crate::ui::DateDraft::new(Date::new(2026, 11, 30).unwrap());
    });
    frames(&mut rt, 10);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$35.00") && !shows_text(&tree, "$120.00"));
    rt.click("expenses/dates/cancel");
    rt.settle_all();

    // 2. Turning off Water's utility flag while filtered to Water under Utilities clears the filter.
    rt.update(|s, _| {
        s.expenses.category = Some(water);
        s.open_edit_category(water);
        s.expenses.category_form.utility = false;
        s.submit_category_form();
    });
    assert_eq!(rt.state.expenses.category, None);
    rt.update(|s, _| {
        s.open_edit_category(water);
        s.expenses.category_form.utility = true;
        s.submit_category_form();
        s.expenses.categories = None;
        s.set_expense_scope(Scope::All);
    });
    rt.settle_all();

    // 3. Retained archived category on an edited split bill does NOT consume an active slot.
    rt.update(|s, _| {
        for c in &mut s.data.categories { if c.id != groceries && c.id != household { c.archived = true; } }
        s.open_edit_bill(id);
    });
    frames(&mut rt, 10);
    rt.click("expenses/bill/split/add");
    frames(&mut rt, 5);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().splits.as_ref().unwrap().lines.len(), 3);

    // 4. Privacy mode masks wrong-sign inline error neutrally (never says "refund" or "positive").
    rt.update(|s, _| {
        s.expenses.form = Some(crate::expenses::BillForm::new(Date::new(2026, 11, 16).unwrap(), Some(groceries)));
        let f = s.expenses.form.as_mut().unwrap();
        f.amount.set_text("-120");
        f.splits = Some(crate::expenses::split_editor::SplitDraft::from_splits(&[
            SplitLine { category: groceries, amount: Money::from_units(-85) },
            SplitLine { category: household, amount: Money::from_units(35) },
        ]));
        s.hide_amounts = true;
    });
    frames(&mut rt, 5);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 10);
    let hidden_tree = rt.accessibility_json();
    let line2 = node(&hidden_tree, "expenses/bill/split/line-2").expect("split line 2");
    assert!(shows_text(line2, "Enter a valid amount.") && !shows_text(line2, "refund") && !shows_text(line2, "negative") && !shows_text(line2, "positive"));

    // 5. Turning off utility during a budget drill clears restored filter on end_drill, and Payees
    // never falls back to full bill amount on (Scope::Utilities, Some(non_utility)).
    rt.update(|s, _| {
        s.expenses.form = None;
        s.hide_amounts = false;
        for c in &mut s.data.categories { c.archived = false; }
        s.set_expense_scope(Scope::Utilities);
        s.expenses.category = Some(water);
        s.expenses.lower = super::Lower::Payees;
        s.show_budget_bills(water, crate::model::expenses::Period::year(2026));
        s.open_edit_category(water);
        s.expenses.category_form.utility = false;
        s.submit_category_form();
        s.expenses.categories = None;
        s.end_drill();
    });
    assert_eq!((rt.state.expenses.scope, rt.state.expenses.category), (Scope::Utilities, None));
    rt.update(|s, _| s.expenses.category = Some(water));
    let w = rt.state.data.window(rt.state.expenses.choice(rt.state.today), rt.state.today);
    let r = crate::expenses::payees::ranking(&rt.state, &rt.state.data, &w);
    assert!(r.rows.is_empty() && r.total.is_zero());
}
