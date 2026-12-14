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
    // On the Payees tab too.
    rt.update(|s, _| { s.expenses.outside = Some(id); s.set_lower_tab(2); });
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
    assert!(node(&tree, "expenses/period-empty-add").is_some(), "Add bill… in the empty list: {tree}");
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
