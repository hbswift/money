//! Instant-switch tests for Spending Flow (Bars/Flow, Utilities drill, More categories) and
//! picking a Month from the period submenu.

use rune::{Mods, PhysicalInput};

use super::tests::{assert_lands, click_once, click_then_release, start_with};
use crate::app::{App, Route};
use crate::model::expenses::{BillInput, Scope};
use crate::model::periods::{Choice, whole_month};
use crate::model::{Date, Money, demo};
use crate::testutil::{DT, frames};

#[test]
fn spending_flow_and_month_switches_land_at_once() {
    let mut d = demo::data();
    for i in 1..=12 {
        let id = d.add_category(&format!("Extra {i:02}"), false);
        d.add_bill(BillInput {
            date: Date::new(2026, 11, 5).unwrap(),
            category: id,
            amount: Money::from_cents(500 + i * 50),
            payee: "Shop".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None,
        });
    }
    let mut rt = start_with(App::scene(d, Route::Expenses));

    // Bars -> Flow (real click, then move pointer off the spot where the Utilities row mounts
    // so settling doesn't fire a fresh hover on it).
    let (x, y) = rt.find("expenses/by-category-mode/segment1").expect("Flow segment");
    rt.pointer_move(x, y);
    frames(&mut rt, 30);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.pointer_move(0.0, 0.0);
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(DT);
    assert!(rt.state.expenses.flow.on);
    assert_lands(&mut rt, "Bars to Flow");

    // Utilities drill inside Flow, then back to All spending.
    click_then_release(&mut rt, "expenses/flow/utilities");
    assert_eq!(rt.state.expenses.scope, Scope::Utilities);
    assert_lands(&mut rt, "Flow Utilities drill");
    click_then_release(&mut rt, "expenses/scope/segment0");
    assert_eq!(rt.state.expenses.scope, Scope::All);
    assert_lands(&mut rt, "Flow back to All spending");

    // Overflow ("More categories") open and back.
    click_then_release(&mut rt, "expenses/flow/more");
    assert!(rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "Flow More categories");
    click_then_release(&mut rt, "expenses/flow/back");
    assert!(!rt.state.expenses.flow.overflow);
    assert_lands(&mut rt, "Flow back from More categories");

    // Month pick from the period menu's Month submenu.
    click_once(&mut rt, "expenses/period-button");
    frames(&mut rt, 25);
    click_once(&mut rt, "expenses/period-month");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/period-month-2026-11");
    let nov = whole_month(Date::new(2026, 11, 1).unwrap());
    assert_eq!(rt.state.expenses.period, Some(Choice::Dates(nov)));
    assert_lands(&mut rt, "Month submenu pick");

    // Month back to Calendar year 2026.
    click_once(&mut rt, "expenses/period-button");
    frames(&mut rt, 25);
    rt.state.unlanded = 0;
    click_then_release(&mut rt, "expenses/period-2026");
    assert_eq!(rt.state.expenses.period, Some(Choice::Year(2026)));
    assert_lands(&mut rt, "Month back to 2026");

    // Flow -> Bars.
    click_then_release(&mut rt, "expenses/by-category-mode/segment0");
    assert!(!rt.state.expenses.flow.on);
    assert_lands(&mut rt, "Flow to Bars");
}
