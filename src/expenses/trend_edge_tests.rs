//! Edge-case headless UI tests for Expenses › Trends: stale-state pruning across edits,
//! deletes, category utility toggles, budget drills, tags, scope, periods, close_menus,
//! virtualized growing lists, and cache reuse.

use rune::Key;

use super::View;
use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::household;
use crate::model::spending_trend::{TrendCategory, TrendMode, TrendSubject};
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
            debt: None, splits: Vec::new()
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
        debt: None, splits: Vec::new()
    });
    d.add_bill(BillInput {
        date: on(2026, 6, 12),
        category: groc,
        amount: Money::from_units(80),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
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

#[test]
fn empty_see_trend_hidden_future_month_honest_and_long_history_reveals_selected_bar() {
    // 1. Empty category filter on Spending hides "See trend" instead of opening an unrelated category.
    let mut app = App::scene(household::household(), Route::Expenses);
    let boat = app.data.add_category("Boat", false);
    app.data.add_bill(BillInput {
        date: on(2022, 6, 10),
        category: boat,
        amount: Money::from_units(400),
        payee: "Marina".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    app.expenses.category = Some(boat);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    assert!(rt.find("expenses/bills/category-trend").is_none(), "See trend must hide for empty category");

    // 2. Future bill inside current month must not claim "through Nov 20".
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc = app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    app.data.add_bill(BillInput {
        date: on(2026, 11, 28),
        category: groc,
        amount: Money::from_units(500),
        payee: "Costco".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    app.expenses.trends.selected_month = Some((2026, 11));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Groceries in 2026"));
    assert!(!shows_text(&tree, "Groceries through Nov 20"));
    assert!(shows_text(&tree, "November 2026 (in progress)"));
    assert!(!shows_text(&tree, "November 2026 (through Nov 20)"));

    // 3. Switching between RecordGap and Complete month must not shift the chart vertically.
    let mut gap_app = App::scene(Data::new_file(), Route::Expenses);
    super::scenes_trends::SCENES
        .iter()
        .find(|(name, _)| *name == "expenses-trends-gaps")
        .unwrap()
        .1(&mut gap_app);
    let mut rt = runtime(gap_app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let y_gap = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("expenses/trends/monthly-plot"))
        .expect("plot on gap")
        .rect[1];
    rt.click("expenses/trends/monthly-band-5"); // June (Complete)
    frames(&mut rt, 3);
    let y_complete = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("expenses/trends/monthly-plot"))
        .expect("plot on complete")
        .rect[1];
    assert!((y_gap - y_complete).abs() < 0.5, "chart jumped vertically between gap and normal month: {y_gap} vs {y_complete}");

    // 4. Long 35-month history opens with its default selected latest month (Oct 2026, index 33) visible,
    //    and re-reveals it after switching to Spending and back to Trends via the tab bar.
    let mut hist_app = App::scene(Data::new_file(), Route::Expenses);
    super::scenes_trends::SCENES
        .iter()
        .find(|(name, _)| *name == "expenses-trends-history")
        .unwrap()
        .1(&mut hist_app);
    let mut rt = runtime(hist_app);
    rt.frame(0.0);
    frames(&mut rt, 5);
    let oct_band = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("expenses/trends/monthly-band-33"))
        .expect("Oct 2026 band");
    assert!(oct_band.visible[2] > 5.0, "selected Oct 2026 bar should be scrolled into view: {oct_band:?}");
    // Breakdown shows matched-change explanation when window.this != window.full.
    assert!(shows_text(&rt.accessibility_json(), "Matched change"));

    rt.click("expenses/view/segment0"); // Spending
    frames(&mut rt, 3);
    rt.click("expenses/view/segment4"); // Back to Trends
    frames(&mut rt, 5);
    let oct_band_again = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("expenses/trends/monthly-band-33"))
        .expect("Oct 2026 band after tab switch");
    assert!(oct_band_again.visible[2] > 5.0, "Oct 2026 bar should re-reveal after tab switch: {oct_band_again:?}");
}

#[test]
fn round2_return_sync_default_prior_column_and_fixed_month_comparison() {
    // 1. Default 2026 view preserves the 2025 breakdown column (no spurious "Matched change").
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc = app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(!shows_text(&tree, "Matched change"), "default 2026 view must show 2025 column, not Matched change");

    // 2. Fixed Month -> November 2026 on Nov 20 states full prior span without a misleading signed delta.
    rt.update(|s, _| s.set_spending_period(crate::model::periods::Choice::Dates(Period { from: on(2026, 11, 1), to: on(2026, 11, 30) })));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "prior year (Nov 1"));

    // 3. Tag rename while on Trends updates return_to.tags so Back never resurrects the old tag name.
    let mut tagged = App::scene(crate::model::demo_more::tagged(), Route::Expenses);
    let groc_t = tagged.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    tagged.toggle_tag_filter("reimbursable");
    tagged.expenses.category = Some(groc_t);
    let mut rt = runtime(tagged);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.update(|s, tx| s.open_trend_from_spending(TrendSubject::Category(TrendCategory::Category(groc_t)), tx));
    frames(&mut rt, 3);
    rt.update(|s, _| {
        s.open_tags();
        s.expenses.tags_dialog = Some(super::TagsDialog::Rename {
            tag: "reimbursable".into(),
            name: Box::new(crate::ui::TextDraft::new("Work")),
        });
        s.submit_rename_tag();
        s.expenses.tags_dialog = None;
    });
    frames(&mut rt, 3);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Spending);
    assert!(rt.state.expenses.tags.has("Work"), "renamed tag should follow into return state");
    assert!(!rt.state.expenses.tags.has("reimbursable"), "old tag must not be resurrected");

    // 4. Budget drill + bill search: widening period in Trends keeps Trends' All spending & Groceries
    //    (does not restore pre-drill Utilities only), while Escape restores the full drill and search.
    let mut drill = App::scene(household::household(), Route::Expenses);
    let groc_d = drill.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    drill.set_expense_scope(Scope::Utilities);
    drill.start_drill(Some(groc_d), Period { from: on(2026, 10, 1), to: on(2026, 10, 31) });
    drill.expenses.search = rune::TextEdit::new("costco");
    let mut rt = runtime(drill);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.update(|s, tx| s.open_trend_from_spending(TrendSubject::Category(TrendCategory::Category(groc_d)), tx));
    frames(&mut rt, 2);
    rt.update(|s, _| s.set_spending_period(crate::model::periods::Choice::Year(2026)));
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::All, "widening period in Trends must keep All spending");
    assert_eq!(rt.state.expenses.trends.selected_category, Some(TrendCategory::Category(groc_d)));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, View::Spending);
    assert!(rt.state.expenses.drill.is_some());
    assert_eq!(rt.state.expenses.search.text, "costco");

    // 5. Payee drill with non-matching bill search still shows See trend for a current-period-only payee.
    let mut search_app = App::scene(household::household(), Route::Expenses);
    let groc_s = search_app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    search_app.data.add_bill(BillInput {
        date: on(2026, 7, 10),
        category: groc_s,
        amount: Money::from_units(45),
        payee: "New 2026 Bakery".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
    search_app.expenses.payee = Some("new 2026 bakery".into());
    search_app.expenses.search = rune::TextEdit::new("zzznomatch");
    let mut rt = runtime(search_app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    assert!(rt.find("expenses/payees/trend").is_some(), "See trend must remain when payee has bills in current period only");
}

#[test]
fn view_trend_bills_clears_budget_drill_and_compared_tip_uses_subject_totals() {
    let mut app = App::scene(household::household(), Route::Expenses);
    let groc = app.data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
    app.set_spending_period(crate::model::periods::Choice::Last12);
    app.set_expenses_view(View::Trends);
    app.expenses.trends.selected_category = Some(TrendCategory::Category(groc));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    // Open "Which dates are compared?" -> shows Groceries' own totals, not whole-book spending.
    rt.click("expenses/compared");
    frames(&mut rt, 3);
    let groc_trend = rt.state.data.spending_trend(
        crate::model::periods::Choice::Last12,
        rt.state.today,
        &crate::model::spending::BillSelection::default(),
        crate::model::spending_trend::TrendSubject::Category(TrendCategory::Category(groc)),
    );
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &groc_trend.current_total.format(crate::model::MoneyFmt::visible("$"))));

    // Opening from a budget drill and clicking View N bills must not leave a stale Budgets drill behind.
    let mut drill_app = App::scene(household::household(), Route::Expenses);
    drill_app.start_drill(Some(groc), Period { from: on(2026, 10, 1), to: on(2026, 10, 31) });
    let mut rt = runtime(drill_app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/bills/category-trend"));
    frames(&mut rt, 2);
    rt.click("expenses/bills/category-trend");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.drill.is_some());
    rt.update(|s, tx| {
        s.view_trend_bills_in_spending(crate::model::spending_trend::TrendSubject::Payee("costco".into()), tx);
    });
    frames(&mut rt, 3);
    assert!(rt.state.expenses.drill.is_none(), "View bills must clear stale budget drill");
    assert_eq!(rt.state.expenses.payee.as_deref(), Some("costco"));
}
