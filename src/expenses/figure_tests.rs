//! Build 317: exact detail for rounded figures, including negative and tiny amounts.

use rune::{Key, Runtime};

use super::{View, budgets::BudgetView, scenes::cents};
use crate::app::App;
use crate::model::{Date, Money};
use crate::testutil::{frames, node, press, runtime, shows_text};

fn drawn(rt: &Runtime<App>, key: &str) -> String {
    let cell = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
    assert!(!cell.text_cut);
    cell.text.unwrap()
}

#[test]
fn whole_headlines_and_grid_show_exact_figures_on_the_keyboard() {
    let mut app = cents();
    app.expenses.lower = super::Lower::Grid;
    let mut rt = runtime(app);
    rt.set_full_keyboard_access(true);
    frames(&mut rt, 2);
    for (key, rounded, exact) in [
        ("expenses/total/amount", "$1,501", "$1,500.65"),
        ("expenses/average/amount", "$125", "$125.05"),
    ] {
        assert_eq!(drawn(&rt, key), rounded);
        rt.update(|_, tx| tx.focus(key, true));
        frames(&mut rt, 2);
        assert_eq!(drawn(&rt, key), exact);
    }
    rt.update(|_, tx| tx.focus("expenses/grid/table", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::End);
    frames(&mut rt, 2);
    let detail = drawn(&rt, "expenses/grid/detail");
    for words in ["Total $1,500.65", "Jan $200.40", "Mar $1,150.25", "Jun −$20.00"] {
        assert!(detail.contains(words), "{detail}");
    }
}

#[test]
fn refunds_and_overages_are_never_displayed_as_zero() {
    let mut refund = cents();
    refund.data.bills.retain(|b| b.amount.is_negative());
    refund.data.bills[0].amount = Money::from_units(-5);
    refund.data.bills[0].date = Date::new(2025, 1, 5).unwrap();
    let mut rt = runtime(refund);
    frames(&mut rt, 2);
    assert_eq!(drawn(&rt, "expenses/average/amount"), "−$0.42");

    let mut app = cents();
    app.set_expenses_view(View::Budgets);
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    assert_eq!(drawn(&rt, "expenses/budget-figure-2/amount"), "$0.40");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Over budget") && shows_text(&tree, "$19.60 under"));
    rt.update(|s, _| s.expenses.budget_view = BudgetView::Grid);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Jan – Jun 2025"));
    rt.click("expenses/budget-grid/next");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Jul – Dec 2025"));
}

#[test]
fn monthly_breakdown_is_clear_of_the_plot_and_follows_hover_and_arrows() {
    let mut rt = runtime(cents());
    rt.set_full_keyboard_access(true);
    frames(&mut rt, 2);
    let (x, y) = rt.find("expenses/monthly-band-0").unwrap();
    rt.pointer_move(x, y);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let readout = node(&tree, "expenses/monthly/readout").unwrap();
    for words in ["January 2025", "Utilities", "$120.00", "Other spending", "$80.40", "Total", "$200.40", "Last year", "$100.00"] {
        assert!(shows_text(readout, words), "{words} missing from {readout}");
    }
    let rect = |key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
    let [_, top, _, height] = rect("expenses/monthly/readout");
    assert!(top + height <= rect("expenses/monthly-plot")[1]);
    rt.update(|_, tx| tx.focus("expenses/monthly-band-1", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Right);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let readout = node(&tree, "expenses/monthly/readout").unwrap();
    for words in ["March 2025", "$0.00", "$1,150.25", "$200.00"] {
        assert!(shows_text(readout, words), "{words} missing from {readout}");
    }
}
