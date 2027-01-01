//! End-to-end headless UI tests for Expenses › Trends (issue #37).

use rune::{Env, Key, Runtime};

use super::super::View;
use super::super::trend_actions::TrendOrigin;
use crate::app::{App, Route};
use crate::model::expenses::Scope;
use crate::model::household;
use crate::model::periods::Choice;
use crate::model::spending_trend::{TrendCategory, TrendMode};
use crate::testutil::{focused_key, frames, node, press, runtime, shows_text};

fn small_runtime(app: App) -> Runtime<App> {
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt
}

#[test]
fn five_tab_view_row_fits_at_860x560_with_sidebar_open() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::Trends);
    let rt = small_runtime(app);
    assert!(rt.state.sidebar.is_open());

    let elems = rt.elements();
    let view_tabs = elems.iter().find(|e| e.key.as_deref() == Some("expenses/view")).expect("view tabs");
    let scope = elems.iter().find(|e| e.key.as_deref() == Some("expenses/scope")).expect("scope switch");
    let view_row = elems.iter().find(|e| e.key.as_deref() == Some("expenses/view-row")).expect("view row");

    // Neither control clips off the right edge of the 860 pt window.
    assert!(view_tabs.rect[0] + view_tabs.rect[2] <= 860.0 - 30.0, "tabs rect: {:?}", view_tabs.rect);
    assert!(scope.rect[0] + scope.rect[2] <= 860.0 - 30.0, "scope rect: {:?}", scope.rect);
    assert!(view_tabs.visible[2] >= view_tabs.rect[2] - 1.0, "tabs clipped: {:?}", view_tabs);
    assert!(scope.visible[2] >= scope.rect[2] - 1.0, "scope clipped: {:?}", scope);
    // All 5 tabs + All spending / Utilities only fit on ONE single 32pt row at 860x560 with sidebar open!
    assert!(view_row.rect[3] <= 32.5, "view row wrapped at 860x560: {:?}", view_row.rect);
    assert!((view_tabs.rect[1] - scope.rect[1]).abs() < 1.0, "tabs and scope on different lines: tabs={:?} scope={:?}", view_tabs.rect, scope.rect);
    assert!(view_tabs.rect[0] + view_tabs.rect[2] <= scope.rect[0], "tabs overlap scope: tabs={:?} scope={:?}", view_tabs.rect, scope.rect);
}

#[test]
fn household_groceries_month_selection_and_breakdown_navigation() {
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc_id = app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc_id));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Groceries through Nov 20"));
    assert!(shows_text(&tree, "3-month avg uses 3 consecutive whole calendar months"));
    assert!(shows_text(&tree, "October 2026"));

    // Hovering another month updates the live hover strip without shifting the chart vertically.
    let chart_y_before = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("expenses/trends/monthly"))
        .expect("chart")
        .rect[1];
    rt.update(|s, _| s.expenses.trends.hover = Some(6)); // July 2026
    frames(&mut rt, 2);
    let chart_y_after = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("expenses/trends/monthly"))
        .expect("chart after hover")
        .rect[1];
    assert!((chart_y_before - chart_y_after).abs() < 0.5, "chart moved on hover: {chart_y_before} -> {chart_y_after}");
    assert!(shows_text(&rt.accessibility_json(), "July 2026"));
    rt.update(|s, _| s.expenses.trends.hover = None);
    frames(&mut rt, 2);

    // Click November (index 10, incomplete month) -> shows incomplete status & Nov bills.
    rt.click("expenses/trends/monthly-band-10");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 11)));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "November 2026 (through Nov 20)"));
    assert!(shows_text(&tree, "Incomplete · through Nov 20"));

    // Click Costco in the breakdown table -> switches to By payee mode for Costco.
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/trends/row-payee-costco"));
    frames(&mut rt, 2);
    rt.click("expenses/trends/row-payee-costco");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.mode, TrendMode::Payee);
    assert_eq!(rt.state.expenses.trends.selected_payee.as_deref(), Some("costco"));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Costco through Nov 20"));

    // Click View N bills -> opens Spending › Bills filtered to Costco.
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/trends/view-bills"));
    frames(&mut rt, 2);
    rt.click("expenses/trends/view-bills");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Spending);
    assert_eq!(rt.state.expenses.payee.as_deref(), Some("costco"));
    assert_eq!(rt.state.unlanded, 0);
}

#[test]
fn open_from_what_changed_and_return_keeps_selection_and_filters() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_spending_period(Choice::Last12);
    app.set_expenses_view(View::WhatChanged);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Open category trend from What changed?
    rt.click("expenses/change/category-trend");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Trends);
    assert_eq!(rt.state.expenses.trends.return_to.as_ref().map(|r| r.origin), Some(TrendOrigin::WhatChanged));
    assert_eq!(rt.state.expenses.choice(rt.state.today), Choice::Last12);
    assert_eq!(rt.state.unlanded, 0);
    let wc_group = rt.state.expenses.what_changed.selected_group;
    assert!(wc_group.is_some());

    // Change scope & period while exploring Trends -> Escape still restores original What changed? filters!
    rt.update(|s, _| {
        s.set_expense_scope(Scope::Utilities);
        s.set_spending_period(Choice::Year(2026));
    });
    frames(&mut rt, 2);

    // Return via Escape -> back to What changed? with exact selection, scope, & period kept.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::WhatChanged);
    assert_eq!(rt.state.expenses.what_changed.selected_group, wc_group);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert_eq!(rt.state.expenses.choice(rt.state.today), Choice::Last12);
    assert_eq!(rt.state.unlanded, 0);

    // Open payee trend from What changed? and return via back button.
    rt.click("expenses/change/payee-trend");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Trends);
    assert_eq!(rt.state.expenses.trends.mode, TrendMode::Payee);
    assert_eq!(rt.state.expenses.trends.return_to.as_ref().map(|r| r.origin), Some(TrendOrigin::WhatChanged));
    let wc_payee = rt.state.expenses.what_changed.selected_payee.clone();
    assert!(wc_payee.is_some());

    rt.click("expenses/trends/back");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::WhatChanged);
    assert_eq!(rt.state.expenses.what_changed.selected_payee, wc_payee);
    assert_eq!(rt.state.unlanded, 0);
}

#[test]
fn open_from_spending_category_and_payee_preserves_state_on_return() {
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc_id = app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    app.expenses.category = Some(groc_id);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/bills/category-trend"));
    frames(&mut rt, 2);
    rt.click("expenses/bills/category-trend");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Trends);
    assert_eq!(rt.state.expenses.trends.selected_category, Some(TrendCategory::Category(groc_id)));
    assert_eq!(rt.state.expenses.trends.return_to.as_ref().map(|r| r.origin), Some(TrendOrigin::Spending));

    // Exploring Utilities only on Trends must not erase Spending's All spending + Groceries on Back.
    rt.update(|s, _| s.set_expense_scope(Scope::Utilities));
    frames(&mut rt, 2);

    rt.click("expenses/trends/back");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Spending);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert_eq!(rt.state.expenses.category, Some(groc_id));

    // Now from Payee drill on Spending.
    rt.update(|s, tx| s.show_payee("costco".into(), tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/payees/trend"));
    frames(&mut rt, 2);
    rt.click("expenses/payees/trend");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Trends);
    assert_eq!(rt.state.expenses.trends.mode, TrendMode::Payee);
    assert_eq!(rt.state.expenses.trends.selected_payee.as_deref(), Some("costco"));

    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Spending);
    assert_eq!(rt.state.expenses.payee.as_deref(), Some("costco"));
    assert_eq!(rt.state.unlanded, 0);
}

#[test]
fn stacked_860x560_clicking_month_reveals_detail_and_no_pointer_focus_ring() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::Trends);
    let mut rt = small_runtime(app);

    rt.click("expenses/trends/monthly-band-5");
    frames(&mut rt, 4);
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 6)));
    // Pointer click must never show keyboard focus highlight.
    assert_eq!(rt.state.expenses.trends.focused_month, None);

    let detail = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/trends/month-detail")).expect("month detail");
    assert!(detail.visible[3] > 20.0, "month detail should be scrolled into view at 860x560: {detail:?}");

    // Keyboard navigation across month bars moves focus and activates with Space.
    rt.update(|_, tx| tx.focus("expenses/trends/monthly-band-5", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Right);
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/trends/monthly-band-6"));
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.selected_month, Some((2026, 7)));
}

#[test]
fn edit_bill_pins_implicit_selection_and_updates_totals() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.set_expenses_view(View::Trends);
    // Leave selected_category = None (implicit top category: Housing) and selected_month = None.
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Find the first bill button in the month detail card.
    let bill_key = rt
        .elements()
        .into_iter()
        .find_map(|e| e.key.filter(|k| k.starts_with("expenses/trends/bill-")))
        .expect("bill row");
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", bill_key.clone()));
    frames(&mut rt, 2);
    rt.click(&bill_key);
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_some());
    // Implicit category and month are now pinned!
    assert!(rt.state.expenses.trends.selected_category.is_some());
    assert!(rt.state.expenses.trends.selected_month.is_some());
    let pinned_cat = rt.state.expenses.trends.selected_category;
    let pinned_ym = rt.state.expenses.trends.selected_month;
    let old_total = rt
        .state
        .expenses
        .caches
        .trend
        .get_or_compute(
            (
                rt.state.data_revision,
                rt.state.today,
                rt.state.expenses.choice(rt.state.today),
                rt.state.expenses.scope,
                rt.state.expenses.tags.clone(),
                crate::model::spending_trend::TrendSubject::Category(pinned_cat.unwrap()),
            ),
            || panic!("trend must be cached"),
        )
        .full_total;

    // Actually edit the bill's amount, save it, and verify the headline total updates & selection stays pinned.
    rt.update(|s, _| {
        if let Some(f) = s.expenses.form.as_mut() {
            f.amount.set_text("9999.00");
        }
    });
    frames(&mut rt, 1);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 4);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.expenses.trends.selected_category, pinned_cat);
    assert_eq!(rt.state.expenses.trends.selected_month, pinned_ym);
    let new_total = rt
        .state
        .data
        .spending_trend(
            rt.state.expenses.choice(rt.state.today),
            rt.state.today,
            &crate::model::spending::BillSelection::default(),
            crate::model::spending_trend::TrendSubject::Category(pinned_cat.unwrap()),
        )
        .full_total;
    assert_ne!(new_total, old_total, "saving edited bill must update trend total");
    assert!(shows_text(&rt.accessibility_json(), &new_total.format(crate::model::MoneyFmt::visible("$"))));
}

#[test]
fn read_only_newer_book_allows_exploration_without_bill_editing() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.data.level = crate::model::LEVEL + 1;
    app.set_expenses_view(View::Trends);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    let tree = rt.accessibility_json();
    let bill_node = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("expenses/trends/bill-")))
        .expect("bill row in read-only book");
    assert_ne!(bill_node.role, "button", "read-only bill row must not be an edit button");

    // Switching By payee and selecting a month still work in read-only books.
    rt.click("expenses/trends/mode/segment1");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.mode, TrendMode::Payee);
    assert!(node(&tree, "expenses/trends/monthly").is_some());
}

#[test]
fn utilities_scope_and_empty_states_are_honest() {
    // Empty book
    let mut empty = App::scene(crate::model::Data::new_file(), Route::Expenses);
    empty.set_expenses_view(View::Trends);
    let mut rt = runtime(empty);
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "No bills yet"));

    // Utilities only with tag filter matching no utility bills
    let mut app = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
    app.set_expenses_view(View::Trends);
    app.set_expense_scope(Scope::Utilities);
    app.toggle_tag_filter("reimbursable");
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No utility bill"));
}
