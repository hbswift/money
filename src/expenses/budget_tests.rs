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
                if r.category == gas { r.amount.set_text("0"); }
                if r.category == other { r.amount.set_text("450"); r.cadence = Cadence::Monthly; }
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
                if r.category == gas { r.amount.set_text("95"); }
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

/// Astra 11, Gemini 7: a drill sets aside the filters that could hide its bills and puts them
/// back when it ends; choosing a period ends it rather than being ignored; Cash flow's month is
/// a removable date chip over Spending's own period.
#[test]
fn drills_set_filters_aside_and_put_them_back() {
    use crate::model::expenses::{Period, Scope};
    use crate::model::Date;
    let mut app = App::scene(crate::model::household::household(), Route::Expenses);
    let housing = app.data.categories.iter().find(|c| c.name == "Housing").map(|c| c.id).unwrap_or_else(|| panic!("Housing"));
    app.set_expense_scope(Scope::Utilities);
    let nov = Period { from: Date::new(2026, 11, 1).unwrap_or_else(|| panic!()), to: Date::new(2026, 11, 30).unwrap_or_else(|| panic!()) };
    app.show_budget_bills(housing, nov);
    assert_eq!(app.expenses.scope, Scope::All, "Utilities only would hide Housing's bills");
    assert!(!app.data.matching_in(nov, app.expenses.scope, app.expenses.category, "").is_empty());
    app.set_expenses_view(crate::expenses::View::Budgets);
    assert_eq!(app.expenses.scope, Scope::Utilities, "put back");
    // A period chosen during a drill is the period shown.
    app.show_budget_bills(housing, nov);
    app.set_spending_period(crate::model::periods::Choice::Year(2025));
    assert!(app.expenses.drill.is_none());
    assert_eq!(app.expenses.choice(app.today), crate::model::periods::Choice::Year(2025));
    // Cash flow's month: Spending's own period stays underneath, back when the chip goes.
    let mut tx = rune::Tx::default();
    app.show_bills_for(nov, true, &mut tx);
    assert_eq!(app.expenses.choice(app.today), crate::model::periods::Choice::Dates(nov));
    assert_eq!(app.expenses.scope, Scope::All);
    app.end_drill();
    assert_eq!(app.expenses.choice(app.today), crate::model::periods::Choice::Year(2025));
    assert_eq!(app.expenses.scope, Scope::Utilities);
}

/// Astra 13: This year runs to the current month whatever month was last chosen under This
/// month (the design's $49,170 of monthly limits through November).
#[test]
fn this_year_runs_to_today_whatever_month_was_chosen() {
    let mut rt = budgets_runtime();
    rt.update(|s, _| {
        s.expenses.budget_place = Some(crate::expenses::budgets::Place { year: 2026, month: 3, grid_end: 3 });
        s.expenses.budget_view = crate::expenses::budgets::BudgetView::Year;
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$49,170.00"), "{tree}");
    assert!(shows_text(&tree, "Jan \u{2013} Nov"), "{tree}");
}

/// Astra minor (B10 workflow 7): a bill added outside the dates shown keeps the period, says
/// so, and Show bill goes to its year with it selected.
#[test]
fn a_bill_added_outside_the_period_says_so() {
    use crate::model::Date;
    let mut app = App::scene(household(), Route::Expenses);
    let sep = crate::model::expenses::Period { from: Date::new(2026, 9, 1).unwrap_or_else(|| panic!()), to: Date::new(2026, 9, 30).unwrap_or_else(|| panic!()) };
    app.set_spending_period(crate::model::periods::Choice::Dates(sep));
    let mut tx = rune::Tx::default();
    app.open_add_bill_focused(&mut tx);
    let other = category(&app, "Other");
    if let Some(f) = &mut app.expenses.form {
        f.category = Some(other);
        f.amount = crate::ui::AmountDraft::grouped(Some(crate::model::Money::from_cents(1_000)));
        f.date = crate::ui::DateDraft::new(Date::new(2026, 10, 2).unwrap_or_else(|| panic!()));
    }
    let id = app.submit_bill_form().unwrap_or_else(|| panic!("saved"));
    assert_eq!(app.expenses.outside, Some(id));
    assert_eq!(app.expenses.choice(app.today), crate::model::periods::Choice::Dates(sep), "the period stays");
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Bill added outside this period."));
    rt.click("expenses/outside/show");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.choice(rt.state.today), crate::model::periods::Choice::Year(2026));
    assert!(rt.state.expenses.bills.is_selected(&crate::expenses::bills::row_id(id)));
}

/// Gemini round 2, 10: each cell of the grid is a button keyed by its category and month.
#[test]
fn the_grids_cells_are_keyed_by_category_and_month() {
    let mut rt = budgets_runtime();
    rt.update(|s, _| s.expenses.budget_view = super::budgets::BudgetView::Grid);
    frames(&mut rt, 2);
    let gas = rt.state.data.categories.iter().find(|c| c.name == "Gas").map(|c| c.id).unwrap_or_else(|| panic!("gas"));
    let tree = rt.accessibility_json();
    let cell = node(&tree, &format!("expenses/budget-grid-{gas}-11")).unwrap_or_else(|| panic!("no November cell for Gas: {tree}"));
    assert!(cell.to_string().contains("Gas, Nov"), "{cell}");
}

/// Astra round 2, 14: a drill sets aside the bill search, the payee and the lower tab too,
/// and puts them back when it ends.
#[test]
fn a_drill_puts_back_the_search_the_payee_and_the_tab() {
    use crate::model::Date;
    let mut app = App::scene(household(), Route::Expenses);
    app.expenses.search = rune::TextEdit::new("cost");
    app.expenses.payee = Some("costco".into());
    app.expenses.lower = super::Lower::Payees;
    let nov = crate::model::expenses::Period { from: Date::new(2026, 11, 1).unwrap_or_else(|| panic!()), to: Date::new(2026, 11, 30).unwrap_or_else(|| panic!()) };
    let mut tx = rune::Tx::default();
    app.show_bills_for(nov, false, &mut tx);
    assert!(app.expenses.search.text.is_empty() && app.expenses.payee.is_none() && app.expenses.lower != super::Lower::Payees);
    app.end_drill();
    assert_eq!(app.expenses.search.text, "cost");
    assert_eq!(app.expenses.payee.as_deref(), Some("costco"));
    assert!(app.expenses.lower == super::Lower::Payees);
}

/// Astra round 2, 19: Show bill clears a filter that would hide the bill it selects.
#[test]
fn show_bill_clears_a_filter_that_would_hide_it() {
    use crate::model::Date;
    use crate::model::expenses::Scope;
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expense_scope(Scope::Utilities);
    let sep = crate::model::expenses::Period { from: Date::new(2026, 9, 1).unwrap_or_else(|| panic!()), to: Date::new(2026, 9, 30).unwrap_or_else(|| panic!()) };
    app.set_spending_period(crate::model::periods::Choice::Dates(sep));
    let mut tx = rune::Tx::default();
    app.open_add_bill_focused(&mut tx);
    let housing = category(&app, "Housing");
    if let Some(f) = &mut app.expenses.form {
        f.category = Some(housing);
        f.amount = crate::ui::AmountDraft::grouped(Some(crate::model::Money::from_cents(1_000)));
        f.date = crate::ui::DateDraft::new(Date::new(2026, 10, 2).unwrap_or_else(|| panic!()));
    }
    let id = app.submit_bill_form().unwrap_or_else(|| panic!("saved"));
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    rt.click("expenses/outside/show");
    frames(&mut rt, 3);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    let shown = rt.state.expenses.choice(rt.state.today).resolve(rt.state.today);
    assert!(rt.state.data.matching_in(shown, rt.state.expenses.scope, rt.state.expenses.category, "").contains(&id), "the selected bill is in the list");
    assert!(rt.state.expenses.bills.is_selected(&crate::expenses::bills::row_id(id)));
}

/// Astra round 3, 11: a book whose only bill is dated ahead shows this year's monthly budget
/// from January, not "Dec – Nov" and nothing.
#[test]
fn a_bill_dated_ahead_leaves_this_years_budget_from_january() {
    let mut d = crate::model::household::household();
    let mut bill = d.bills[0].clone();
    d.bills.clear();
    d.reminders.clear();
    bill.date = crate::model::Date::new(2026, 12, 1).unwrap_or_else(|| panic!("date"));
    d.bills.push(bill);
    let mut app = App::scene(d, Route::Expenses);
    app.expenses.view = super::View::Budgets;
    app.expenses.budget_view = super::budgets::BudgetView::Year;
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Budget for Jan \u{2013} Nov"), "{tree}");
    assert!(!crate::testutil::shows_text(&tree, "Dec \u{2013} Nov"), "{tree}");
    assert!(crate::testutil::shows_text(&tree, "$49,170"), "{tree}");
}

#[test]
fn long_categories_end_inside_their_budget_cells() {
    let name = "Household project with a very long descriptive name";
    for size in [crate::shell::MIN_WINDOW_SIZE, crate::shell::WINDOW_SIZE] {
        let mut app = App::scene(household(), Route::Expenses);
        app.set_expenses_view(super::View::Budgets);
        let gas = category(&app, "Gas");
        app.data.categories.iter_mut().find(|c| c.id == gas).unwrap().name = name.into();
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.frame(0.0);
        for view in ["month", "grid", "editor"] {
            rt.settle_all();
            let all = rt.elements();
            let label = all.iter().rfind(|e| e.text.as_deref() == Some(name) && !e.exiting).unwrap();
            assert!(label.text_cut, "{view} at {size:?}: {:?}", label.rect);
            match view {
                "month" => {
                    let tree = rt.accessibility_json();
                    assert!(shows_text(node(&tree, &format!("expenses/budget-monthly-{gas}")).unwrap(), name));
                    rt.click("expenses/budget-view/segment2");
                }
                "grid" => {
                    assert!(rt.find("expenses/budget-grid").is_some());
                    rt.click("expenses/edit-budgets");
                }
                _ => assert!(rt.state.expenses.budget_editor.is_some()),
            }
            frames(&mut rt, 3);
        }
    }
}

#[test]
fn save_reveals_the_first_bad_budget_and_keeps_drafts_and_tab_order() {
    use crate::testutil::{press, type_text};
    use crate::ui::theme::TextSize;
    for (size, zoom) in [
        (crate::shell::WINDOW_SIZE, TextSize::Default),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default),
        ((1075.0, 700.0), TextSize::Largest),
    ] {
        let mut app = App::scene(household(), Route::Expenses);
        app.text_size = zoom;
        app.set_expenses_view(super::View::Budgets);
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.frame(0.0);
        rt.click("expenses/edit-budgets");
        frames(&mut rt, 4);
        let ids: Vec<_> = rt.state.expenses.budget_editor.as_ref().unwrap().rows.iter().map(|r| r.category).collect();
        let field = |id| format!("expenses/budget-editor/amount-{id}");
        let gas = category(&rt.state, "Gas");
        let index = ids.iter().position(|c| *c == gas).unwrap();
        let last = *ids.last().unwrap();
        for (id, words) in [(gas, "0"), (last, "oops"), (ids[0], "123")] {
            let key = field(id);
            rt.update(move |_, tx| tx.focus(key, false));
            frames(&mut rt, 2);
            type_text(&mut rt, words);
        }
        for id in [gas, last] {
            rt.click("expenses/budget-editor/submit");
            frames(&mut rt, 24);
            let editor = rt.state.expenses.budget_editor.as_ref().unwrap();
            assert_eq!(editor.rows[0].amount.edit.text, "123");
            assert_eq!(editor.rows.last().unwrap().amount.edit.text, "oops");
            let bad = editor.rows.iter().find(|r| r.category == id).unwrap();
            assert!(bad.amount.edit.focused, "{size:?}: {id}");
            let all = rt.elements();
            let error = all.iter().find(|e| e.text.as_ref() == bad.amount.error.as_ref() && e.text.is_some()).unwrap();
            let input = all.iter().find(|e| e.key.as_ref() == Some(&field(id))).unwrap();
            let row = all.iter().find(|e| e.key.as_ref() == Some(&format!("expenses/budget-editor/row-{id}"))).unwrap();
            assert!((input.rect[0] - error.rect[0]).abs() <= 1.0, "input {:?}, error {:?}", input.rect, error.rect);
            for e in [row, input, error] {
                assert!(e.visible[3] >= e.rect[3] - 1.0, "{size:?}: {:?} visible {:?}", e.rect, e.visible);
            }
            type_text(&mut rt, "95");
            if id == gas {
                press(&mut rt, rune::Key::Tab);
                assert_eq!(crate::testutil::focused_key(&rt), Some(format!("expenses/budget-editor/often-{gas}-trigger")));
                press(&mut rt, rune::Key::Tab);
                let next = rt.state.expenses.budget_editor.as_ref().unwrap().rows.iter().find(|r| r.amount.edit.focused);
                assert_eq!(next.map(|r| r.category), Some(ids[index + 1]));
            }
        }
    }
}

#[test]
fn budget_editor_hint_matches_tab_order_and_stays_one_line() {
    use crate::testutil::{focused_key, press};
    let mut app = App::scene(household(), Route::Expenses);
    app.set_expenses_view(super::View::Budgets);
    let mut rt = crate::rune_app().init(move || app).headless_runtime(crate::shell::WINDOW_SIZE, rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.click("expenses/edit-budgets");
    frames(&mut rt, 4);
    let tree = rt.accessibility_json();
    let expected = "Tab moves to the next field. Clear an amount to remove its target.";
    assert!(!shows_text(&tree, "Tab moves to the next amount."), "stale hint still shown: {tree}");
    assert!(shows_text(&tree, expected), "expected hint missing: {tree}");
    let hint = rt.elements().into_iter().find(|e| e.text.as_deref() == Some(expected) && !e.exiting).expect("hint element");
    assert!(hint.rect[3] <= 18.0, "hint wrapped past one line at default size: {:?}", hint.rect);

    let ids: Vec<_> = rt.state.expenses.budget_editor.as_ref().unwrap().rows.iter().map(|r| r.category).collect();
    assert!(rt.state.expenses.budget_editor.as_ref().unwrap().rows[0].amount.edit.focused);
    press(&mut rt, rune::Key::Tab);
    assert_eq!(focused_key(&rt), Some(format!("expenses/budget-editor/often-{}-trigger", ids[0])));
    press(&mut rt, rune::Key::Tab);
    assert!(rt.state.expenses.budget_editor.as_ref().unwrap().rows[1].amount.edit.focused);
}
