//! Review round 3 (Astra 9, 10): drills and the outside-period notice where Spending's tabs
//! and an empty period meet them.

use crate::app::{App, Route};
use crate::model::expenses::Period;
use crate::model::household::household;
use crate::model::periods::Choice;
use crate::model::{Date, Money};
use crate::testutil::{frames, node, runtime, shows_text, type_text};

fn day(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap_or_else(|| panic!("date"))
}

/// Astra 9: the linked loan bills a Cash flow month opened are a subset of the bill list:
/// leaving the list for Payees ends it (the month stays), so a payee's ranking and its bills
/// agree.
#[test]
fn a_linked_bills_drill_ends_when_the_list_is_left() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.month = Some(day(11, 1));
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    rt.click("cashflow/month-detail/linked");
    frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.linked_only);
    rt.update(|s, _| s.set_lower_tab(2));
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.linked_only);
    assert!(rt.state.expenses.drill.is_some(), "November's dates stay");
    let costco = rt.state.data.bills.iter().filter(|b| b.payee == "Costco" && b.date >= day(11, 1) && b.date <= day(11, 20)).count();
    assert!(costco > 0);
    rt.update(|s, tx| s.show_payee(crate::model::payees::key("Costco"), tx));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &crate::model::book::plural(costco, "bill")), "{tree}");
    assert!(node(&tree, "expenses/linked-chip").is_none());
}

/// Astra 10: a bill added outside a period with no bill in it is said, with Show bill, and on
/// the Payees tab too.
#[test]
fn a_bill_added_outside_an_empty_period_is_said_with_show_bill() {
    let mut app = App::scene(household(), Route::Expenses);
    app.set_spending_period(Choice::Dates(Period { from: day(11, 18), to: day(11, 18) }));
    let category = app.data.bills[0].category;
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    rt.update(|s, _| {
        s.open_add_bill();
        if let Some(f) = &mut s.expenses.form { f.category = Some(category); }
    });
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    type_text(&mut rt, "27");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    let id = rt.state.expenses.outside.unwrap_or_else(|| panic!("outside"));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Bill added outside this period."), "{tree}");
    assert!(node(&tree, "expenses/outside/show").is_some(), "{tree}");
    rt.click("expenses/outside/show");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.choice(rt.state.today), Choice::Year(2026));
    assert!(rt.state.expenses.bills.is_selected(&super::bills::row_id(id)));
    // On the Payees tab too (on a period that still leaves the bill out).
    rt.update(|s, _| { s.set_spending_period(Choice::Year(2025)); s.expenses.outside = Some(id); s.set_lower_tab(2); });
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "expenses/outside/show").is_some());
    assert_eq!(rt.state.data.bill(id).map(|b| b.amount), Some(Money::from_units(27)));
}

/// Astra 10 (B1 workflow 5): a budget's month with no bill at all still has its chip and
/// Back to budgets.
#[test]
fn a_budget_drill_into_a_month_with_no_bill_keeps_its_way_back() {
    let mut d = household();
    d.bills.retain(|b| b.date.year() != 2026 || b.date.month() != 10);
    let category = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id);
    let mut app = App::scene(d, Route::Expenses);
    app.start_drill(category, Period { from: day(10, 1), to: day(10, 31) });
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/budget-back").is_some(), "{tree}");
    rt.click("expenses/budget-back");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, super::View::Budgets);
}

/// Round 4's follow-up (B1 workflow 5): the same in a book with no bills at all, whose
/// Spending is otherwise "No bills yet"; Budgets says "No bills logged yet".
#[test]
fn a_budget_drill_in_a_book_with_no_bills_keeps_its_chip_and_way_back() {
    let mut d = household();
    d.bills.clear();
    let category = d.categories.iter().find(|c| c.name == "Groceries").map(|c| c.id);
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(super::View::Budgets);
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "No bills logged yet"));
    rt.update(|s, _| s.start_drill(category, Period { from: day(11, 1), to: day(11, 20) }));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/budget-chip").is_some(), "{tree}");
    assert!(node(&tree, "expenses/budget-back").is_some(), "{tree}");
    assert!(node(&tree, "expenses/period-empty-add").is_some(), "Add bill in the empty list: {tree}");
    assert!(!shows_text(&tree, "No bills yet"), "{tree}");
    rt.click("expenses/budget-back");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, super::View::Budgets);
    assert_eq!(rt.state.expenses.category, None);
}

/// The review of round 4's follow-ups (Astra): a month that hasn't begun (Budgets on next
/// year) opens on its first day, under This month and This year alike, never on dates that
/// end before they start ("Jan 1, 2027 – Nov 20, 2026").
#[test]
fn a_budget_drill_into_a_month_not_begun_has_no_reversed_dates() {
    use super::budgets::{BudgetView, Place};
    let d = household();
    let gas = d.categories.iter().find(|c| c.name == "Gas").map(|c| c.id).unwrap_or_else(|| panic!("Gas"));
    let first = Date::new(2027, 1, 1).unwrap_or_else(|| panic!("date"));
    for view in [BudgetView::Month, BudgetView::Year] {
        let mut app = App::scene(d.clone(), Route::Expenses);
        app.set_expenses_view(super::View::Budgets);
        app.expenses.budget_place = Some(Place { year: 2027, month: 1, grid_end: 1 });
        app.expenses.budget_view = view;
        let mut rt = runtime(app);
        frames(&mut rt, 3);
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "Show Gas bills for Jan 1, 2027"), "{tree}");
        assert!(!shows_text(&tree, "Nov 20, 2026"), "{tree}");
        rt.click(&format!("expenses/budget-monthly-{gas}"));
        frames(&mut rt, 3);
        let span = rt.state.expenses.drill.as_ref().map(|d| d.span);
        assert_eq!(span, Some(Period { from: first, to: first }));
        let tree = rt.accessibility_json();
        assert!(node(&tree, "expenses/budget-chip").is_some(), "{tree}");
        assert!(node(&tree, "expenses/budget-back").is_some(), "{tree}");
        assert!(!shows_text(&tree, "Nov 20, 2026"), "{tree}");
        assert!(shows_text(&tree, "Home has no bills on Jan 1, 2027."), "{tree}");
    }
}

#[test]
fn overview_links_clear_hidden_filters_and_reveal_bills_or_the_summary() {
    use super::flow_scroll_tests::{assert_head_and_bills_in_view, in_page_view, sized_runtime};
    use crate::model::expenses::Scope;
    for (key, scope) in [("overview/all-bills", Scope::All), ("overview/spending", Scope::All), ("overview/utilities", Scope::Utilities)] {
        let mut app = App::scene(household(), Route::Overview);
        app.expenses.payee = Some(crate::model::payees::key("Costco"));
        app.expenses.payee_search = rune::TextEdit::new("Cost");
        app.set_lower_tab(2);
        app.expenses.tags.toggle("work");
        app.expenses.search = rune::TextEdit::new("water");
        app.set_expenses_flow(true);
        app.start_drill(None, Period::year(2025));
        app.expenses.linked_only = true;
        let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
        rt.update(move |_, tx| tx.scroll_center_in_instant("overview/page", key));
        frames(&mut rt, 2);
        rt.click(key);
        rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
        frames(&mut rt, 4);
        rt.settle_all();
        let ui = &rt.state.expenses;
        assert_eq!(rt.state.route, Route::Expenses);
        assert_eq!(ui.scope, scope);
        assert_eq!(ui.choice(rt.state.today), Choice::Year(2026));
        assert!(ui.lower != super::Lower::Payees && ui.lower != super::Lower::Grid && ui.payee.is_none() && ui.payee_search.text.is_empty());
        assert!(ui.drill.is_none() && !ui.linked_only && ui.category.is_none() && !ui.tags.is_active() && ui.search.text.is_empty());
        assert_eq!(rt.state.unlanded, 0);
        if key == "overview/all-bills" {
            assert_head_and_bills_in_view(&rt, key);
        } else {
            assert!(in_page_view(&rt, "expenses/figures"), "{key}");
        }
    }
}

#[test]
fn budget_drills_reveal_bills_and_restore_the_source_on_back_or_escape() {
    use super::budgets::BudgetView;
    use super::flow_scroll_tests::{assert_head_and_bills_in_view, in_page_view, rect_of, sized_runtime};
    use crate::ui::theme::TextSize;
    for (size, zoom, view, escape, keyboard) in [
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, BudgetView::Month, false, false),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, BudgetView::Month, true, true),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, BudgetView::Year, false, false),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, BudgetView::Year, true, true),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, BudgetView::Grid, false, false),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, BudgetView::Grid, true, true),
        (crate::shell::WINDOW_SIZE, TextSize::Default, BudgetView::Month, false, true),
        (crate::shell::WINDOW_SIZE, TextSize::Default, BudgetView::Year, true, false),
        (crate::shell::WINDOW_SIZE, TextSize::Default, BudgetView::Grid, false, true),
        ((1075.0, 700.0), TextSize::Largest, BudgetView::Month, true, false),
        ((1075.0, 700.0), TextSize::Largest, BudgetView::Year, false, true),
        ((1075.0, 700.0), TextSize::Largest, BudgetView::Grid, true, false),
        ((2316.0, 1417.0), TextSize::Default, BudgetView::Grid, true, true),
    ] {
        let mut app = App::scene(household(), Route::Expenses);
        app.text_size = zoom;
        app.set_expenses_view(super::View::Budgets);
        app.expenses.budget_view = view;
        let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        let (source, top) = match view {
            BudgetView::Grid => (format!("expenses/budget-grid-{gas}-11"), "expenses/budget-grid/head"),
            BudgetView::Month | BudgetView::Year => (format!("expenses/budget-monthly-{gas}"), "expenses/budget-figures"),
        };
        let mut rt = sized_runtime(app, size);
        let fits_first_screen = in_page_view(&rt, &source);
        if zoom == TextSize::Default {
            assert!(fits_first_screen, "{view:?} at {size:?}: {source} should fit on the first screen");
        }
        let fresh_top_y = rect_of(&rt, top)[1];
        let row = source.clone();
        rt.update(move |_, tx| {
            tx.scroll_center_in_instant("expenses/page", row.clone());
            if keyboard { tx.focus(row, true); }
        });
        frames(&mut rt, 3);
        if keyboard { rt.key(rune::Key::Enter.into()); } else { rt.click(&source); }
        rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
        frames(&mut rt, 4);
        rt.settle_all();
        assert_eq!(rt.state.expenses.category, Some(gas));
        assert_head_and_bills_in_view(&rt, &source);
        if size.0 > 1850.0 { assert!(in_page_view(&rt, "expenses/figures")); }
        if escape { rt.key(rune::Key::Escape.into()); } else { rt.click("expenses/budget-back"); }
        rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
        frames(&mut rt, 4);
        rt.settle_all();
        assert_eq!(rt.state.expenses.view, super::View::Budgets);
        assert!(in_page_view(&rt, &source));
        if fits_first_screen {
            let y = rect_of(&rt, top)[1];
            assert!((y - fresh_top_y).abs() <= 0.5, "{view:?} at {size:?} (zoom {zoom:?}, escape {escape}): {top} y={y}, expected {fresh_top_y}");
        }
        if keyboard { assert_eq!(crate::testutil::focused_key(&rt).as_ref(), Some(&source)); }
        assert_eq!(rt.state.unlanded, 0);
    }
}

#[test]
fn back_reveals_a_budget_below_the_fold_even_when_it_has_no_bills() {
    use super::budgets::BudgetView;
    use super::flow_scroll_tests::{in_page_view, rect_of, sized_runtime};
    for view in [BudgetView::Month, BudgetView::Year, BudgetView::Grid] {
        // First row fits on the first screenful: returning keeps the page's top in view.
        let mut app = App::scene(household(), Route::Expenses);
        let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == "expenses-budget-long").unwrap();
        setup(&mut app);
        app.expenses.budget_view = view;
        let first_id = app.data.budget_categories(2026)[0];
        let (first_key, top) = match view {
            BudgetView::Grid => (format!("expenses/budget-grid-{first_id}-11"), "expenses/budget-grid/head"),
            BudgetView::Month | BudgetView::Year => (format!("expenses/budget-monthly-{first_id}"), "expenses/budget-figures"),
        };
        let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
        assert!(in_page_view(&rt, &first_key), "{view:?}: first row starts in view");
        let fresh_top_y = rect_of(&rt, top)[1];
        rt.click(&first_key);
        frames(&mut rt, 4);
        rt.settle_all();
        assert!(in_page_view(&rt, "expenses/lower/head"));
        if view == BudgetView::Grid { rt.click("expenses/budget-back"); } else { rt.key(rune::Key::Escape.into()); }
        frames(&mut rt, 4);
        rt.settle_all();
        assert!(in_page_view(&rt, &first_key), "{view:?}: first row back in view");
        let y = rect_of(&rt, top)[1];
        assert!((y - fresh_top_y).abs() <= 0.5, "{view:?}: page top {top} y={y}, expected {fresh_top_y}");
        assert_eq!(rt.state.unlanded, 0);

        // Last row sits below the fold: returning reveals it.
        let mut app = App::scene(household(), Route::Expenses);
        setup(&mut app);
        app.expenses.budget_view = view;
        let id = app.data.categories.last().unwrap().id;
        let key = match view {
            BudgetView::Grid => format!("expenses/budget-grid-{id}-11"),
            BudgetView::Month | BudgetView::Year => format!("expenses/budget-monthly-{id}"),
        };
        let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
        assert!(!in_page_view(&rt, &key));
        let row = key.clone();
        rt.update(move |_, tx| tx.scroll_center_in_instant("expenses/page", row));
        frames(&mut rt, 3);
        rt.click(&key);
        frames(&mut rt, 3);
        rt.settle_all();
        assert!(in_page_view(&rt, "expenses/lower/head"));
        assert!(in_page_view(&rt, "expenses/bills/none"));
        if view == BudgetView::Grid { rt.click("expenses/budget-back"); } else { rt.key(rune::Key::Escape.into()); }
        frames(&mut rt, 4);
        rt.settle_all();
        assert!(in_page_view(&rt, &key));
        assert_eq!(rt.state.unlanded, 0);
    }
}

#[test]
fn cashflow_month_links_reveal_the_bill_list_at_the_smallest_window() {
    use super::flow_scroll_tests::{assert_head_and_bills_in_view, sized_runtime};
    for (key, linked) in [("cashflow/month-detail/bills", false), ("cashflow/month-detail/linked", true)] {
        let mut app = App::scene(household(), Route::CashFlow);
        app.cashflow.month = Some(day(11, 1));
        let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
        rt.update(move |_, tx| tx.scroll_into_view_in("cashflow/month-dialog", key));
        frames(&mut rt, 3);
        rt.click(key);
        rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
        frames(&mut rt, 4);
        rt.settle_all();
        assert_eq!(rt.state.route, Route::Expenses);
        assert_eq!(rt.state.expenses.linked_only, linked);
        assert!(rt.state.expenses.drill.is_some());
        assert_head_and_bills_in_view(&rt, key);
        assert_eq!(rt.state.unlanded, 0);
    }
}

#[test]
fn outside_bill_from_budget_grid_and_cashflow_reveals_notice_and_show_bill() {
    use super::budgets::BudgetView;
    use super::flow_scroll_tests::{assert_head_and_bills_in_view, in_page_view, sized_runtime};
    // 1. From Budgets > Grid October Gas cell, ⌘N, save outside bill via Add bill button.
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Budgets);
    app.expenses.budget_view = BudgetView::Grid;
    let gas = app.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
    let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
    rt.click(&format!("expenses/budget-grid-{gas}-10"));
    frames(&mut rt, 4);
    rt.settle_all();
    assert_head_and_bills_in_view(&rt, "budget grid Oct Gas");
    rt.key(rune::KeyEvent { key: rune::Key::Command('n'), mods: rune::Mods::CMD });
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_some());
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    type_text(&mut rt, "8");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 4);
    rt.settle_all();
    let id = rt.state.expenses.outside.expect("outside notice set");
    assert_eq!(rt.state.expenses.category, Some(gas));
    assert!(rt.state.expenses.drill.is_some());
    assert!(in_page_view(&rt, "expenses/page-top") && in_page_view(&rt, "expenses/outside") && in_page_view(&rt, "expenses/outside/show"));
    rt.click("expenses/outside/show");
    rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
    frames(&mut rt, 4);
    rt.settle_all();
    assert_eq!(rt.state.expenses.choice(rt.state.today), Choice::Year(2026));
    assert!(rt.state.expenses.drill.is_none() && rt.state.expenses.outside.is_none());
    assert!(rt.state.expenses.bills.is_selected(&super::bills::row_id(id)));
    assert_eq!(rt.state.unlanded, 0);

    // 2. From a Cash flow month, Add bill button, save outside bill via Return in amount.
    let mut app = App::scene(household(), Route::CashFlow);
    app.cashflow.month = Some(day(10, 1));
    let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
    rt.update(|_, tx| tx.scroll_into_view_in("cashflow/month-dialog", "cashflow/month-detail/bills"));
    frames(&mut rt, 3);
    rt.click("cashflow/month-detail/bills");
    frames(&mut rt, 4);
    rt.settle_all();
    assert_head_and_bills_in_view(&rt, "cashflow Oct bills");
    rt.click("expenses/add-bill");
    frames(&mut rt, 3);
    rt.update(move |s, tx| {
        if let Some(f) = &mut s.expenses.form { f.category = Some(gas); }
        tx.focus("expenses/bill/amount", false);
    });
    frames(&mut rt, 2);
    type_text(&mut rt, "8");
    rt.key(rune::Key::Enter.into());
    frames(&mut rt, 4);
    rt.settle_all();
    let id = rt.state.expenses.outside.expect("outside notice set from cashflow");
    assert!(rt.state.expenses.drill.is_some());
    assert!(in_page_view(&rt, "expenses/outside") && in_page_view(&rt, "expenses/outside/show"));
    rt.click("expenses/outside/show");
    rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
    frames(&mut rt, 4);
    rt.settle_all();
    assert_eq!(rt.state.expenses.choice(rt.state.today), Choice::Year(2026));
    assert!(rt.state.expenses.bills.is_selected(&super::bills::row_id(id)));
    assert_eq!(rt.state.unlanded, 0);
}

#[test]
fn outside_bill_in_period_stays_put_and_second_date_add_another_and_question_reveal() {
    use super::budgets::BudgetView;
    use super::flow_scroll_tests::{assert_head_and_bills_in_view, in_page_view, rect_of, sized_runtime};
    let mut d = household();
    let gas = d.categories.iter().find(|c| c.name == "Gas").unwrap().id;
    let mortgage = d.accounts.iter().find(|a| a.name == "Mortgage").unwrap().id;
    let sep = d.snapshot_on(day(9, 1)).unwrap().id;
    let oct = d.snapshot_on(day(10, 1)).unwrap().id;
    d.bills.retain(|b| !(b.debt == Some(mortgage) && b.date >= day(9, 1) && b.date < day(10, 1)));
    d.set_paid_in(mortgage, sep, oct, Some(Money::from_units(2000)), None);
    let mut app = App::scene(d, Route::Expenses);
    app.set_expenses_view(super::View::Budgets);
    app.expenses.budget_view = BudgetView::Grid;
    let mut rt = sized_runtime(app, crate::shell::MIN_WINDOW_SIZE);
    rt.click(&format!("expenses/budget-grid-{gas}-10"));
    frames(&mut rt, 4);
    rt.settle_all();
    let head_y = rect_of(&rt, "expenses/lower/head")[1];

    // 1. A bill inside the period does not move the page.
    rt.click("expenses/add-bill");
    frames(&mut rt, 3);
    rt.update(|s, tx| {
        if let Some(f) = &mut s.expenses.form { f.date = crate::ui::DateDraft::new(day(10, 15)); }
        tx.focus("expenses/bill/amount", false);
    });
    frames(&mut rt, 2);
    type_text(&mut rt, "15");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 4);
    rt.settle_all();
    assert!(rt.state.expenses.outside.is_none());
    assert!((rect_of(&rt, "expenses/lower/head")[1] - head_y).abs() <= 1.0, "in-period bill moved page");

    // 2. Date field's own Return submit reveals the notice.
    rt.click("expenses/add-bill");
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    type_text(&mut rt, "9");
    rt.update(|_, tx| tx.focus("expenses/bill/date-month", true));
    frames(&mut rt, 2);
    rt.key(rune::Key::Enter.into());
    frames(&mut rt, 4);
    rt.settle_all();
    let first_outside = rt.state.expenses.outside.expect("date submit sets outside");
    assert!(rt.state.expenses.form.is_none());
    assert!(in_page_view(&rt, "expenses/outside") && in_page_view(&rt, "expenses/outside/show"));

    let reopen_at_list = |rt: &mut rune::Runtime<App>, amount: &str| {
        rt.update(|_, tx| super::reveal_list(tx));
        frames(rt, 4);
        rt.settle_all();
        assert!(!in_page_view(rt, "expenses/outside"));
        rt.click("expenses/add-bill");
        frames(rt, 3);
        rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
        type_text(rt, amount);
    };

    // 3. Second outside bill while a notice is already showing reveals it again.
    reopen_at_list(&mut rt, "11");
    rt.click("expenses/bill/submit");
    frames(&mut rt, 4);
    rt.settle_all();
    assert_ne!(rt.state.expenses.outside, Some(first_outside));
    assert!(in_page_view(&rt, "expenses/outside") && in_page_view(&rt, "expenses/outside/show"));

    // 4. Add another followed by Done reveals the notice.
    reopen_at_list(&mut rt, "12");
    rt.click("expenses/bill/secondary");
    frames(&mut rt, 3);
    assert!(rt.state.expenses.form.is_some());
    rt.click("expenses/bill/cancel");
    frames(&mut rt, 4);
    rt.settle_all();
    assert!(in_page_view(&rt, "expenses/outside") && in_page_view(&rt, "expenses/outside/show"));

    // 5. Save going through link_question reveals the notice.
    reopen_at_list(&mut rt, "50");
    rt.update(move |s, _| {
        if let Some(f) = &mut s.expenses.form {
            f.date = crate::ui::DateDraft::new(day(9, 15));
            f.debt = Some(mortgage);
        }
    });
    frames(&mut rt, 2);
    rt.click("expenses/bill/submit");
    frames(&mut rt, 3);
    assert!(rt.state.networth.link_question.is_some());
    rt.click("networth/link-question/confirm");
    frames(&mut rt, 4);
    rt.settle_all();
    assert!(rt.state.networth.link_question.is_none());
    assert!(in_page_view(&rt, "expenses/outside") && in_page_view(&rt, "expenses/outside/show"));

    // 6. Returning via Overview's All bills with an old notice still lands on the bill list.
    rt.update(|s, tx| { s.navigate(Route::Overview); s.land_switch(tx); });
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.scroll_center_in_instant("overview/page", "overview/all-bills"));
    frames(&mut rt, 2);
    rt.click("overview/all-bills");
    frames(&mut rt, 4);
    rt.settle_all();
    assert_head_and_bills_in_view(&rt, "overview/all-bills after old outside notice");
    assert_eq!(rt.state.unlanded, 0);
}
