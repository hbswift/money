//! Budgets (B1) end to end: the figures, the drill to a category's bills and back, the
//! editor's save and its errors.

use crate::app::{App, Route};
use crate::model::budgets::Cadence;
use crate::model::household::household;
use crate::testutil::{frames, node, runtime, shows_text};

fn budgets_runtime() -> rune::Runtime<App> {
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Budgets);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

fn category(app: &App, name: &str) -> crate::model::CategoryId {
    app.data.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn this_month_shows_the_designs_figures_and_a_row_opens_its_bills() {
    let mut rt = budgets_runtime();
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Spent on monthly budgets: $4,192.90"));
    assert!(shows_text(&tree, "Budget for November: $4,470.00"));
    assert!(shows_text(&tree, "$13.16 over"));
    let gas = category(&rt.state, "Gas");
    rt.click(&format!("expenses/budget-monthly-{gas}"));
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.view, super::View::Spending);
    assert_eq!(rt.state.expenses.category, Some(gas));
    let tree = rt.accessibility_json();
    assert!(node(&tree, "expenses/budget-chip").is_some(), "the Gas chip");
    assert!(shows_text(&tree, "1 bill"));
    assert!(shows_text(&tree, "$93.16"));
    // The Budgets segment comes back to November, and Spending's own filter is restored.
    rt.update(|s, _| s.set_expenses_view(super::View::Budgets));
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.category, None);
    assert_eq!(rt.state.budget_place().month, 11);
}

#[test]
fn the_editor_saves_every_row_together_and_refuses_zero() {
    let mut rt = budgets_runtime();
    rt.update(|s, _| s.open_budget_editor());
    frames(&mut rt, 3);
    let gas = category(&rt.state, "Gas");
    let other = category(&rt.state, "Other");
    rt.update(move |s, _| {
        if let Some(e) = &mut s.expenses.budget_editor {
            for r in &mut e.rows {
                if r.category == gas { r.amount.edit = rune::TextEdit::new("0"); }
                if r.category == other { r.amount.edit = rune::TextEdit::new("450"); r.cadence = Cadence::Monthly; }
            }
        }
    });
    rt.click("expenses/budget-editor/submit");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.budget_editor.is_some(), "a zero target keeps the editor open");
    assert!(shows_text(&rt.accessibility_json(), "Enter a positive amount."));
    assert_eq!(rt.state.data.target(other, 2026), None, "nothing saved yet");
    rt.update(move |s, _| {
        if let Some(e) = &mut s.expenses.budget_editor {
            for r in &mut e.rows {
                if r.category == gas { r.amount.edit = rune::TextEdit::new("95"); }
            }
        }
    });
    rt.click("expenses/budget-editor/submit");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.budget_editor.is_none());
    let cents = crate::model::Money::from_cents;
    assert_eq!(rt.state.data.target(other, 2026), Some((cents(45_000), Cadence::Monthly)));
    assert_eq!(rt.state.data.target(gas, 2026), Some((cents(9_500), Cadence::Monthly)));
    assert_eq!(rt.state.data.target(gas, 2025), None, "earlier years stay as they were");
}

#[test]
fn a_first_setup_needs_one_target() {
    let mut app = App::scene(household(), Route::Expenses);
    app.data.budgets.clear();
    app.set_expenses_view(super::View::Budgets);
    let mut rt = runtime(app);
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "No budgets yet"));
    rt.click("expenses/budgets-empty-set");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Set budgets"));
    let submit = node(&tree, "expenses/budget-editor/submit");
    assert!(submit.is_some_and(|n| crate::testutil::has_state(n, "disabled")), "Save budgets is off until something is typed");
}
