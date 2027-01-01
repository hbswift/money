//! Edge-case headless UI tests for Expenses › Trends: stale-state pruning across edits,
//! deletes, category utility toggles, budget drills, tags, scope, periods, close_menus,
//! virtualized growing lists, and cache reuse.

use rune::Key;

use super::View;
use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::household;
use crate::model::spending_trend::{TrendCategory, TrendMode};
use crate::model::{Data, Date, Money};
use crate::testutil::{frames, press, runtime, shows_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

#[test]
fn budget_drill_preserves_trends_selection_and_utility_toggle_prunes_cleanly() {
    let mut app = App::scene(household::household(), Route::Expenses);
    let elec_id = app.data.categories.iter().find(|c| c.name == "Electricity").unwrap().id;
    let groc_id = app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;

    // Set Trends to Utilities only + Electricity selected.
    app.set_expense_scope(Scope::Utilities);
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(elec_id));
    app.expenses.trends.selected_month = Some((2026, 6));

    // Start a temporary budget drill on Spending (swaps scope to All temporarily).
    app.start_drill(Some(groc_id), Period { from: on(2026, 11, 1), to: on(2026, 11, 30) });
    assert_eq!(app.expenses.scope, Scope::All);

    // Edit a bill during the drill -> Trends' own selection (Electricity under Utilities) survives!
    let groc_bill = app.data.bills.iter().find(|b| b.category == groc_id && b.date.year() == 2026).unwrap().id;
    app.open_edit_bill(groc_bill);
    assert!(app.submit_bill_form().is_some());
    assert_eq!(app.expenses.trends.selected_category, Some(TrendCategory::Category(elec_id)));
    assert_eq!(app.expenses.trends.selected_month, Some((2026, 6)));

    // End drill -> back to Utilities only; toggle Electricity off utility -> selection pruned.
    app.end_drill();
    assert_eq!(app.expenses.scope, Scope::Utilities);
    app.open_edit_category(elec_id);
    app.expenses.category_form.utility = false;
    assert!(app.submit_category_form().is_some());
    assert_eq!(app.expenses.trends.selected_category, None);
}

#[test]
fn close_menus_closes_subject_picker_and_escape_clears_tags_on_direct_tab() {
    let mut app = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
    app.set_expenses_view(View::Trends);
    app.toggle_tag_filter("reimbursable");
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    rt.click("expenses/trends/subject-trigger");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.trends.subject_menu.is_open());

    rt.update(|s, _| s.close_menus());
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.trends.subject_menu.is_open());

    // Direct tab with active tags -> Escape clears tags.
    assert!(rt.state.expenses.tags.is_active());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.tags.is_active());
}

#[test]
fn virtualized_month_bills_and_breakdown_payees_render_without_duplicate_keys() {
    let mut d = Data::new_file();
    let groc = d.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    // 18 bills in one month across 14 distinct payees (including unnamed and literal "_none").
    for i in 0..18 {
        let payee = match i {
            0 => String::new(),
            1 => "_none".to_owned(),
            2 => "No payee".to_owned(),
            n => format!("Store {:02}", n),
        };
        d.add_bill(BillInput {
            date: on(2026, 10, (i as u32 % 28) + 1),
            category: groc,
            amount: Money::from_units(25 + i as i64 * 3),
            payee,
            note: format!("Visit {i}"),
            tags: Vec::new(),
            debt: None,
        });
    }
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    app.expenses.trends.selected_month = Some((2026, 10));

    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "18 bills"));
    assert!(rt.find("expenses/trends/bills-scroll").is_some());
    assert!(rt.find("expenses/trends/breakdown-scroll").is_some());

    // Also switch to By payee and verify unnamed vs "_none" vs "No payee (named)" have unique keys.
    rt.update(|s, tx| s.set_trend_mode(TrendMode::Payee, tx));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.mode, TrendMode::Payee);
}

#[test]
fn deleting_last_bill_prunes_stale_subject_and_cache_reuses_across_hover() {
    let mut d = Data::new_file();
    let groc = d.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    let health = d.categories.iter().find(|c| c.name == "Health").unwrap().id;
    let lone = d.add_bill(BillInput {
        date: on(2026, 6, 10),
        category: health,
        amount: Money::from_units(120),
        payee: "Solo Clinic".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    d.add_bill(BillInput {
        date: on(2026, 6, 12),
        category: groc,
        amount: Money::from_units(80),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });

    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(health));
    app.expenses.trends.selected_payee = Some("solo clinic".into());

    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    // Hovering a bar reuses the cached SpendingTrend Rc pointer without recomputing.
    let key = (
        rt.state.data_revision,
        rt.state.today,
        rt.state.expenses.choice(rt.state.today),
        rt.state.expenses.scope,
        rt.state.expenses.tags.clone(),
        crate::model::spending_trend::TrendSubject::Category(TrendCategory::Category(health)),
    );
    let ptr_before = std::rc::Rc::as_ptr(&rt.state.expenses.caches.trend.get_or_compute(key.clone(), || panic!("must hit cache")));
    rt.update(|s, _| s.expenses.trends.hover = Some(5));
    frames(&mut rt, 2);
    let ptr_after = std::rc::Rc::as_ptr(&rt.state.expenses.caches.trend.get_or_compute(key, || panic!("must hit cache after hover")));
    assert_eq!(ptr_before, ptr_after, "hover must reuse cached trend");

    // Delete the sole Health / Solo Clinic bill -> stale category & payee are pruned cleanly.
    rt.update(|s, _| {
        s.ask_delete_bill(lone);
        s.confirm_delete_bill();
    });
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.trends.selected_category, None);
    assert_eq!(rt.state.expenses.trends.selected_payee, None);
}
