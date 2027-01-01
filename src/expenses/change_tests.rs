//! End-to-end headless UI tests for Expenses › What changed? (issue #24).

use rune::{Key, KeyEvent, Mods};

use super::super::View;
use crate::app::{App, Route};
use crate::model::currency::Currency;
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::periods::Choice;
use crate::model::spending_change::{ChangeGroup, ChangeUnit};
use crate::model::{Data, Date, Money, demo, demo_more, household};
use crate::testutil::{boxed_runtime, focused_key, frames, node, press, shows_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn cat_id(d: &Data, name: &str) -> crate::model::CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).expect(name)
}

#[test]
fn household_example_shows_exact_figures_and_drill_down() {
    let mut rt = boxed_runtime(App::scene(household::household(), Route::Expenses));
    rt.frame(0.0);

    // Click the 4th tab: "What changed?"
    rt.click("expenses/view/segment3");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::WhatChanged);

    let tree = rt.accessibility_json();
    // Exact totals and date ranges from the issue #24 worked example.
    assert!(shows_text(&tree, "+$534.93"));
    assert!(shows_text(&tree, "0.9% more than last year"));
    assert!(shows_text(&tree, "$59,603.37"));
    assert!(shows_text(&tree, "Jan 1 \u{2013} Nov 20, 2026"));
    assert!(shows_text(&tree, "$59,068.44"));
    assert!(shows_text(&tree, "Jan 1 \u{2013} Nov 20, 2025"));

    // Health leads by default, showing Riverside Clinic's 3 bills and unchanged Peak Fitness.
    assert!(shows_text(&tree, "Health"));
    assert!(shows_text(&tree, "+$500.59"));
    assert!(shows_text(&tree, "$495.00"));
    assert!(shows_text(&tree, "$995.59"));
    assert!(shows_text(&tree, "Riverside Clinic"));
    assert!(shows_text(&tree, "3 bills in 2026, none in 2025 (Jan 1 \u{2013} Nov 20)"));
    assert!(shows_text(&tree, "$216.04"));
    assert!(shows_text(&tree, "$112.76"));
    assert!(shows_text(&tree, "$171.79"));
    assert!(shows_text(&tree, "Peak Fitness"));
    assert!(shows_text(&tree, "Housing"));

    // Select Peak Fitness to inspect its bills in both years.
    rt.click("expenses/change/payee-peak fitness");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "11 bills in 2026 ($495.00), 11 bills in 2025 ($495.00) (Jan 1 \u{2013} Nov 20)"));

    // Select Other (decrease) and verify its payees replace Health's.
    let other_id = cat_id(&rt.state.data, "Other");
    rt.click(&format!("expenses/change/cat-{other_id}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "\u{2212}$487.65"));
    assert!(shows_text(&tree, "Other details"));
}

#[test]
fn percent_mode_explains_undefined_percentages_and_refunds() {
    let mut d = household::household();
    let subs = cat_id(&d, "Subscriptions");
    // Add a refund to existing StreamFlix (positive-to-negative sign flip) and a new refund payee.
    d.add_bill(BillInput {
        date: on(2026, 6, 10),
        category: subs,
        amount: Money::from_cents(-42_000),
        payee: "StreamFlix".into(),
        note: "Annual refund".into(),
        tags: vec![],
        debt: None, splits: Vec::new()
    });
    d.add_bill(BillInput {
        date: on(2026, 7, 10),
        category: subs,
        amount: Money::from_cents(-2_500),
        payee: "Cancelled App".into(),
        note: "One-time refund".into(),
        tags: vec![],
        debt: None, splits: Vec::new()
    });
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);

    // Switch to Percent mode.
    rt.click("expenses/change/unit/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.unit, ChangeUnit::Percent);

    let subs_id = cat_id(&rt.state.data, "Subscriptions");
    rt.click(&format!("expenses/change/cat-{subs_id}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "StreamFlix"));
    assert!(shows_text(&tree, "\u{2212}246%"));
    assert!(shows_text(&tree, "\u{2212}$420.00"));
    assert!(shows_text(&tree, "Cancelled App"));
    assert!(shows_text(&tree, "New refund"));
    assert!(shows_text(&tree, "Refund with no prior spending"));

    let health_id = cat_id(&rt.state.data, "Health");
    rt.click(&format!("expenses/change/cat-{health_id}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "+101%"));
    assert!(shows_text(&tree, "New"));
    assert!(shows_text(&tree, "No prior spending"));
    assert!(shows_text(&tree, "0.0%"));
}

#[test]
fn returning_from_edit_bill_and_other_tabs_preserves_selection_and_filters() {
    let mut app = App::scene(demo_more::tagged(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);

    // Set filters: Last 12 months, Percent unit, select a specific category and payee.
    rt.update(|s, _| {
        s.set_spending_period(Choice::Last12);
        s.set_what_changed_unit(ChangeUnit::Percent);
    });
    frames(&mut rt, 2);

    let health_id = cat_id(&rt.state.data, "Health");
    rt.click(&format!("expenses/change/cat-{health_id}"));
    frames(&mut rt, 2);
    rt.click("expenses/change/payee-peak fitness");
    frames(&mut rt, 2);

    // Open the newest Peak Fitness bill from the detail card, then cancel Edit bill -> state preserved.
    let bill_id = rt
        .state
        .data
        .bills
        .iter()
        .filter(|b| b.category == health_id && b.payee == "Peak Fitness" && b.date.year() == 2026)
        .max_by_key(|b| (b.date, b.id))
        .map(|b| b.id)
        .expect("Peak Fitness bill");
    let bill_key = format!("expenses/change/bill-cur-{bill_id}");
    rt.update({
        let bill_key = bill_key.clone();
        move |_, tx| tx.scroll_into_view_in("expenses/page", bill_key)
    });
    frames(&mut rt, 3);
    rt.click(&bill_key);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_some());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 20);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.expenses.view, View::WhatChanged);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    assert_eq!(rt.state.expenses.what_changed.selected_payee.as_deref(), Some("peak fitness"));
    assert_eq!(rt.state.expenses.what_changed.unit, ChangeUnit::Percent);
    assert_eq!(rt.state.expenses.period, Some(Choice::Last12));

    // Also verify saving an edit on a bill keeps What changed?, selection, and filters.
    rt.click(&bill_key);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_some());
    rt.click("expenses/bill/submit");
    frames(&mut rt, 10);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.expenses.view, View::WhatChanged);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    assert_eq!(rt.state.expenses.what_changed.selected_payee.as_deref(), Some("peak fitness"));
    assert_eq!(rt.state.expenses.what_changed.unit, ChangeUnit::Percent);
    assert_eq!(rt.state.expenses.period, Some(Choice::Last12));

    // Switch to Spending, then Budgets, then back to What changed? -> preserved.
    rt.click("expenses/view/segment0");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.view, View::Spending);
    rt.click("expenses/view/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.view, View::Budgets);
    rt.click("expenses/view/segment3");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.view, View::WhatChanged);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    assert_eq!(rt.state.expenses.what_changed.selected_payee.as_deref(), Some("peak fitness"));
    assert_eq!(rt.state.expenses.what_changed.unit, ChangeUnit::Percent);
    assert_eq!(rt.state.expenses.period, Some(Choice::Last12));
}

#[test]
fn stale_state_recovers_after_deletes_scope_period_tags_and_book_switch() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);

    let health_id = cat_id(&rt.state.data, "Health");
    let elec_id = cat_id(&rt.state.data, "Electricity");

    // Select Health -> delete all Health bills -> cleanly falls back to next category (Other).
    rt.click(&format!("expenses/change/cat-{health_id}"));
    frames(&mut rt, 2);
    rt.update(move |s, _| {
        s.edit(|d| d.bills.retain(|b| b.category != health_id));
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Other details"));

    // Switch to Utilities only, select Electricity, then back to All spending -> maps to Utilities group.
    rt.click("expenses/scope/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    rt.click(&format!("expenses/change/cat-{elec_id}"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(elec_id)));
    rt.click("expenses/scope/segment0");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Utilities));

    // Period with no prior data shows no-prior state cleanly.
    rt.update(|s, _| s.set_spending_period(Choice::Dates(Period { from: on(2024, 12, 1), to: on(2025, 6, 30) })));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/change/no-prior").is_some());
    assert!(shows_text(&tree, "No earlier period to compare"));

    // Opening another book resets What changed? state.
    rt.update(|s, _| s.open_book("Other".into(), Data::new_file()));
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.selected_group, None);
    assert_eq!(rt.state.expenses.what_changed.selected_payee, None);
    assert_eq!(rt.state.expenses.what_changed.unit, ChangeUnit::Amount);
}

#[test]
fn keyboard_navigation_and_pointer_focus_ring_suppression() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);

    let health_id = cat_id(&rt.state.data, "Health");
    let other_id = cat_id(&rt.state.data, "Other");
    let other_key = format!("expenses/change/cat-{other_id}");

    // Mouse click selects Other without showing a keyboard focus ring.
    rt.click(&other_key);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(other_id)));
    let focus_ring_visible = rt.elements().iter().any(|e| {
        e.key.as_deref() == Some(other_key.as_str()) && e.focus_visible
    });
    assert!(!focus_ring_visible, "mouse click should not draw a keyboard focus ring");

    // Re-select Health first so Space on Other proves keyboard activation changes selection.
    let health_key = format!("expenses/change/cat-{health_id}");
    rt.click(&health_key);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));

    // Keyboard navigation from Health down to Other does not change selection until Space activates it.
    rt.update(move |_, tx| tx.focus(health_key, true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Down);
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some(other_key.as_str()));
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(health_id)));
    rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.selected_group, Some(ChangeGroup::Category(other_id)));
    assert_eq!(focused_key(&rt).as_deref(), Some(other_key.as_str()));
}

#[test]
fn escape_clears_tags_and_close_menus_shuts_open_controls() {
    let mut app = App::scene(demo_more::tagged(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    app.toggle_tag_filter("reimbursable");
    app.set_spending_period(Choice::Last12);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);

    // Open period menu, tags menu, and comparison info tip -> close_menus shuts all.
    rt.update(|s, _| {
        s.expenses.period_menu = true;
        s.expenses.tags_menu = true;
        s.expenses.period_info = true;
    });
    frames(&mut rt, 2);
    rt.update(|s, _| s.close_menus());
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.period_menu);
    assert!(!rt.state.expenses.tags_menu);
    assert!(!rt.state.expenses.period_info);

    // Escape clears active tags while staying on What changed?.
    assert!(rt.state.expenses.tags.is_active());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(!rt.state.expenses.tags.is_active());
    assert_eq!(rt.state.expenses.view, View::WhatChanged);

    // Second Escape stays on What changed?.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.view, View::WhatChanged);
}

#[test]
fn read_only_newer_book_blocks_bill_editing_while_keeping_navigation() {
    let mut d = household::household();
    d.level = crate::model::LEVEL + 1;
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);

    // Can still switch to Percent and select categories/payees.
    rt.click("expenses/change/unit/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.what_changed.unit, ChangeUnit::Percent);

    // Bill rows are not buttons and clicking one does not open Edit bill.
    let health_id = cat_id(&rt.state.data, "Health");
    let clinic_bill = rt
        .state
        .data
        .bills
        .iter()
        .find(|b| b.category == health_id && b.payee == "Riverside Clinic" && b.date.year() == 2026)
        .map(|b| b.id)
        .expect("clinic bill");
    let bill_key = format!("expenses/change/bill-cur-{clinic_bill}");
    let tree = rt.accessibility_json();
    let n = node(&tree, &bill_key).expect("bill row present");
    assert_ne!(n["role"].as_str(), Some("button"));
    rt.click(&bill_key);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_none());

    // Read-only no-prior message must not instruct the user to log earlier bills.
    rt.update(|s, _| s.set_spending_period(Choice::Dates(Period { from: on(2024, 12, 1), to: on(2025, 6, 30) })));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "log earlier bills"));
}

#[test]
fn non_usd_currency_and_empty_book_render_cleanly() {
    let mut d = household::household();
    d.set_currency(Currency::by_code("EUR").unwrap());
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "+\u{20ac}534.93"));
    assert!(shows_text(&tree, "\u{20ac}59,603.37"));

    // Empty book shows empty state.
    let mut empty = App::scene(Data::new_file(), Route::Expenses);
    empty.set_expenses_view(View::WhatChanged);
    let mut rt2 = boxed_runtime(empty);
    rt2.frame(0.0);
    let tree2 = rt2.accessibility_json();
    assert!(shows_text(&tree2, "No bills yet"));
}

#[test]
fn selection_changes_reuse_cached_report_without_recomputing() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    let rev = rt.state.data_revision;
    let first = rt.state.expenses.caches.changes.get_or_compute(
        (rev, demo::today(), Choice::Year(2026), Scope::All, crate::model::tags::TagFilter::default()),
        || panic!("cache should already be populated"),
    );
    let other_id = cat_id(&rt.state.data, "Other");
    rt.click(&format!("expenses/change/cat-{other_id}"));
    rt.click("expenses/change/unit/segment1");
    frames(&mut rt, 2);
    let second = rt.state.expenses.caches.changes.get_or_compute(
        (rev, demo::today(), Choice::Year(2026), Scope::All, crate::model::tags::TagFilter::default()),
        || panic!("selection/unit change must reuse cached report"),
    );
    assert!(std::rc::Rc::ptr_eq(&first, &second));
}
