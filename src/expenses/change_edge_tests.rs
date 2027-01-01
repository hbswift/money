//! Edge-case, stacked-scroll, virtualization, and stale-state regression tests for
//! Expenses › What changed? (issue #24).

use super::View;
use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::periods::Choice;
use crate::model::spending_change::ChangeGroup;
use crate::model::{Data, Date, Money, household};
use crate::testutil::{boxed_runtime, boxed_runtime_at, frames, shows_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn cat_id(d: &Data, name: &str) -> crate::model::CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).expect(name)
}

#[test]
fn overlapping_custom_range_has_unique_bill_keys() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    app.set_spending_period(Choice::Dates(Period { from: on(2025, 9, 1), to: on(2027, 11, 20) }));
    let housing = cat_id(&app.data, "Housing");
    app.expenses.what_changed.selected_group = Some(ChangeGroup::Category(housing));
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    // Strict keys would panic if overlapping bills shared sibling keys.
    let keys: Vec<String> = rt.elements().iter().filter_map(|e| e.key.clone()).collect();
    assert!(keys.iter().any(|k| k.starts_with("expenses/change/bill-cur-")));
}

#[test]
fn implicit_default_selection_survives_bill_edit_and_payee_pick() {
    // 1. Open a bill directly from the default view (without clicking category/payee first)
    //    and edit it so Health drops below Other -> must stay on Health -> Riverside Clinic.
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let health_id = cat_id(&app.data, "Health");
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    assert_eq!(rt.state.expenses.what_changed.selected_group, None);
    let clinic_bill = rt
        .state
        .data
        .bills
        .iter()
        .find(|b| b.category == health_id && b.payee == "Riverside Clinic" && b.amount == Money::from_cents(21_604))
        .map(|b| b.id)
        .expect("clinic bill");
    rt.click(&format!("expenses/change/bill-cur-{clinic_bill}"));
    frames(&mut rt, 2);
    rt.update(|s, tx| {
        if let Some(f) = s.expenses.form.as_mut() {
            f.amount.set_text("21.60");
        }
        s.submit_bill_form_tx(tx);
    });
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    assert_eq!(rt.state.expenses.what_changed.selected_payee.as_deref(), Some("riverside clinic"));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Health details"));

    // 2. Clicking a payee directly on fresh default view pins both category and payee across rank change.
    let mut app2 = App::scene(household::household(), Route::Expenses);
    app2.set_expenses_view(View::WhatChanged);
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    rt2.click("expenses/change/payee-peak fitness");
    frames(&mut rt2, 2);
    assert_eq!(rt2.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    assert_eq!(rt2.state.expenses.what_changed.selected_payee.as_deref(), Some("peak fitness"));
    let gym_bill = rt2
        .state
        .data
        .bills
        .iter()
        .filter(|b| b.category == health_id && b.payee == "Peak Fitness" && b.date.year() == 2026)
        .max_by_key(|b| (b.date, b.id))
        .map(|b| b.id)
        .expect("Peak Fitness bill");
    let bill_key = format!("expenses/change/bill-cur-{gym_bill}");
    rt2.update({
        let bill_key = bill_key.clone();
        move |_, tx| tx.scroll_into_view_in("expenses/page", bill_key)
    });
    frames(&mut rt2, 2);
    rt2.click(&bill_key);
    frames(&mut rt2, 2);
    rt2.update(|s, tx| {
        if let Some(f) = s.expenses.form.as_mut() {
            f.amount.set_text("1.00");
        }
        s.submit_bill_form_tx(tx);
    });
    frames(&mut rt2, 3);
    assert_eq!(rt2.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    assert_eq!(rt2.state.expenses.what_changed.selected_payee.as_deref(), Some("peak fitness"));
}

#[test]
fn small_window_category_click_reveals_detail_card() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let health_id = cat_id(&app.data, "Health");
    let other_id = cat_id(&app.data, "Other");
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    rt.frame(0.0);
    frames(&mut rt, 2);

    let before_y = rt.find("expenses/change/detail-head").map(|p| p.1).unwrap_or(0.0);
    assert!(before_y > 560.0, "precondition: detail starts below 560pt viewport, got {before_y}");

    // Clicking the already-leading Health row still reveals the detail card in stacked layout.
    rt.click(&format!("expenses/change/cat-{health_id}"));
    frames(&mut rt, 4);
    let health_y = rt.find("expenses/change/detail-head").map(|p| p.1).unwrap_or(999.0);
    assert!(health_y < 560.0, "clicking default category at 860x560 must scroll detail into view, got {health_y}");

    // Scroll back to top and click Other -> reveals Other's detail card and first payee.
    rt.update(|_, tx| tx.scroll_to_y("expenses/page", 0.0));
    frames(&mut rt, 3);
    rt.click(&format!("expenses/change/cat-{other_id}"));
    frames(&mut rt, 4);
    let after_y = rt.find("expenses/change/detail-head").map(|p| p.1).unwrap_or(999.0);
    assert!(after_y < 560.0, "clicking Other at 860x560 must scroll detail into view, got {after_y}");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Other details"));
}

#[test]
fn honest_empty_states_for_future_bills_and_utilities_only_dates() {
    // Future-only bill in 2026 must NOT say "No bills in 2026".
    let mut d = Data::new_file();
    let other = cat_id(&d, "Other");
    d.add_bill(BillInput { date: on(2026, 11, 28), category: other, amount: Money::from_units(50), payee: "Future".into(), note: String::new(), tags: vec![], debt: None });
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "No bills in 2026"));
    assert!(shows_text(&tree, "No earlier period to compare"));
    assert!(shows_text(&tree, "falls outside Jan 1 \u{2013} Nov 20, 2026"));
    assert!(shows_text(&tree, "from Jan 1 \u{2013} Nov 20, 2025 to compare 2026 with"));

    // One-day custom range with ordinary bills under Utilities only must say "no utility bills".
    let mut app2 = App::scene(household::household(), Route::Expenses);
    app2.set_expenses_view(View::WhatChanged);
    app2.set_spending_period(Choice::Dates(Period { from: on(2026, 11, 19), to: on(2026, 11, 19) }));
    app2.set_expense_scope(Scope::Utilities);
    let mut rt2 = boxed_runtime(app2);
    rt2.frame(0.0);
    let tree2 = rt2.accessibility_json();
    assert!(shows_text(&tree2, "No utility bills for these dates"));
    assert!(shows_text(&tree2, "has no utility bills on Nov 19, 2026"));
}

#[test]
fn category_utility_toggle_stale_payee_guard_and_virtualization() {
    // 1. Toggling a selected category's utility flag in All spending maps selection to Utilities.
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let health_id = cat_id(&app.data, "Health");
    app.expenses.what_changed.selected_group = Some(ChangeGroup::Category(health_id));
    app.open_edit_category(health_id);
    app.expenses.category_form.utility = true;
    app.submit_category_form();
    assert_eq!(app.expenses.what_changed.selected_group, Some(ChangeGroup::Utilities));

    // 2. Stale selected_payee never leaks into a fallback category when stored group vanishes.
    let mut d = Data::new_file();
    let health = cat_id(&d, "Health");
    let other = cat_id(&d, "Other");
    d.add_bill(BillInput { date: on(2025, 4, 1), category: other, amount: Money::from_units(100), payee: "BigMover".into(), note: String::new(), tags: vec![], debt: None });
    d.add_bill(BillInput { date: on(2026, 4, 1), category: other, amount: Money::from_units(400), payee: "BigMover".into(), note: String::new(), tags: vec![], debt: None });
    d.add_bill(BillInput { date: on(2025, 4, 1), category: other, amount: Money::from_units(50), payee: "Shared".into(), note: String::new(), tags: vec![], debt: None });
    d.add_bill(BillInput { date: on(2026, 4, 1), category: other, amount: Money::from_units(50), payee: "Shared".into(), note: String::new(), tags: vec![], debt: None });
    let mut app_f = App::scene(d, Route::Expenses);
    app_f.set_expenses_view(View::WhatChanged);
    app_f.expenses.what_changed.selected_group = Some(ChangeGroup::Category(health));
    app_f.expenses.what_changed.selected_payee = Some("shared".into());
    let mut rt_f = boxed_runtime(app_f);
    rt_f.frame(0.0);
    let tree_f = rt_f.accessibility_json();
    // Should fall back to Other's top mover ("BigMover"), NOT stale "Shared".
    assert!(shows_text(&tree_f, "BigMover \u{b7}"));

    // 3. Heavy book: 1,000 bills under one payee and 100 payees under one category both virtualize.
    let mut heavy = Data::new_file();
    let groceries = cat_id(&heavy, "Groceries");
    let transport = cat_id(&heavy, "Transport");
    for i in 0..500 {
        let day = (i % 28) + 1;
        let month = ((i / 28) % 10) + 1;
        heavy.add_bill(BillInput { date: on(2025, month as u32, day as u32), category: groceries, amount: Money::from_cents(1_000 + i), payee: "MegaMart".into(), note: String::new(), tags: vec![], debt: None });
        heavy.add_bill(BillInput { date: on(2026, month as u32, day as u32), category: groceries, amount: Money::from_cents(1_100 + i), payee: "MegaMart".into(), note: String::new(), tags: vec![], debt: None });
    }
    for i in 0..100 {
        heavy.add_bill(BillInput { date: on(2025, 3, 1), category: transport, amount: Money::from_cents(500), payee: format!("Vendor {i:03}"), note: String::new(), tags: vec![], debt: None });
        heavy.add_bill(BillInput { date: on(2026, 3, 1), category: transport, amount: Money::from_cents(600 + i), payee: format!("Vendor {i:03}"), note: String::new(), tags: vec![], debt: None });
    }
    let mut app_h = App::scene(heavy, Route::Expenses);
    app_h.set_expenses_view(View::WhatChanged);
    let mut rt_h = boxed_runtime(app_h);
    rt_h.frame(0.0);
    frames(&mut rt_h, 3);
    let mounted_bills = rt_h
        .elements()
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("expenses/change/bill-")))
        .count();
    assert!(mounted_bills > 0 && mounted_bills < 50, "1,000 bills must virtualize, mounted {mounted_bills}");

    rt_h.click(&format!("expenses/change/cat-{transport}"));
    frames(&mut rt_h, 3);
    let mounted_payees = rt_h
        .elements()
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("expenses/change/payee-")))
        .count();
    assert!(mounted_payees > 0 && mounted_payees < 40, "100 payees must virtualize, mounted {mounted_payees}");
}
