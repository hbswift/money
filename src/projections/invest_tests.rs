//! Headless tests for "A regular investment": the owner's example typed in by keyboard, the
//! compounding switch, bad input, and that the inputs are saved with the book.

use rune::{Key, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::invest::{Cadence, Compounding, InvestPlan};
use crate::model::{Data, Money, demo};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, saved, shows_text, store, type_text};

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

#[test]
fn the_owners_example_typed_in_gives_both_figures_and_is_saved_with_the_book() {
    let dir = TempDir::new("invest");
    let mut app = App::new(Data::new_file(), Some(store(&dir.0)), demo::today());
    app.route = Route::Projections;
    let mut rt = runtime(app);
    rt.frame(0.0);
    // The view is there even with no accounts: it doesn't start from the book's balances.
    rt.click("projections/view/segment2");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.view, View::Invest);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Type an amount to see what it grows to"));
    assert!(node(&tree, "projections/invest/answer").is_none());

    // $1,500 at the beginning of each month, 10% a year, 20 years (the defaults but the amount).
    rt.update(|_, tx| tx.focus("projections/invest/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "1,500");
    assert_eq!(name_of(&rt, "projections/invest/answer"), "In 20 years: $1,085,980.09");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$360,000.00, paid in · 240 deposits"));
    assert!(shows_text(&tree, "compounded yearly. Compounded monthly instead, the same plan gives $1,148,545."));
    assert!(shows_text(&tree, "10% is the growth over a full year. One month earns 0.797%."));
    assert_eq!(name_of(&rt, "projections/invest/after-5"), "After 5 years: $115,757.61");

    // The switch: monthly compounding is now in use, and the other answer is the yearly one.
    rt.click("projections/invest/compounding/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.invest.compounding, Compounding::Monthly);
    assert_eq!(name_of(&rt, "projections/invest/answer"), "In 20 years: $1,148,545.36");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "compounded monthly. Compounded yearly instead, the same plan gives $1,085,980."));
    assert!(shows_text(&tree, "10% ÷ 12 is added each month: 10.47% over a year."));

    // Tab walks amount → how often → when → rate → years; typing replaces what a field holds.
    rt.update(|_, tx| tx.focus("projections/invest/rate", false));
    frames(&mut rt, 1);
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "30");
    assert_eq!(rt.state.invest_preview().years, 30);
    rt.click("projections/invest/when/segment1");
    frames(&mut rt, 2);
    assert!(!rt.state.data.invest.at_beginning);
    assert!(shows_text(&rt.accessibility_json(), "Of each month, starting Dec 20, 2026"));

    // Saved in the book's file, and there when it's opened again.
    rt.state.flush();
    let back = saved(&dir.0, "Home");
    let want = InvestPlan { start: Money::ZERO, amount: Money::from_cents(150_000), cadence: Cadence::Monthly, at_beginning: false, annual_rate_bp: 1_000, years: 30, compounding: Compounding::Monthly };
    assert_eq!(back.invest, want);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn input_that_cant_be_meant_is_refused_under_its_field_and_the_last_good_value_stands() {
    let mut app = App::scene(demo::data(), Route::Projections);
    app.projections.view = View::Invest;
    app.data.invest.amount = Money::from_cents(150_000);
    let mut rt = runtime(app);
    rt.frame(0.0);
    let before = name_of(&rt, "projections/invest/answer");
    rt.update(|_, tx| tx.focus("projections/invest/rate", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "120");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a rate between −50% and 50%."));
    let input = node(&tree, "projections/invest/rate").and_then(|n| node(n, "input"));
    assert!(input.is_some_and(|n| has_state(n, "invalid")));
    // "120" must not apply "12" to the book or the answer.
    assert_eq!(rt.state.data.invest.annual_rate_bp, 1_000);
    assert_eq!(name_of(&rt, "projections/invest/answer"), before);
    // Leaving the field keeps what was typed and its message until it's put right.
    press(&mut rt, Key::Tab);
    assert!(shows_text(&rt.accessibility_json(), "Enter a rate between −50% and 50%."));
    type_text(&mut rt, "abc");
    assert!(shows_text(&rt.accessibility_json(), "Enter a whole number of years from 1 to 60."));
    assert_eq!(rt.state.data.invest.years, 20);
    // An amount that isn't one, then cleared: back to the example, nothing panics.
    rt.update(|_, tx| tx.focus("projections/invest/amount", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "12.345");
    assert!(shows_text(&rt.accessibility_json(), "Use at most two decimal places."));
    rt.update(|s, _| {
        if let Some(c) = &mut s.projections.invest.amount {
            c.set_amount_text("");
        }
        s.invest_typed(super::invest::Input::Amount);
    });
    frames(&mut rt, 2);
    assert!(rt.state.invest_preview().amount.is_zero());
    assert!(shows_text(&rt.accessibility_json(), "Type an amount to see what it grows to"));
}

#[test]
fn every_cadence_is_offered_and_the_scenarios_view_is_untouched() {
    let mut app = App::scene(demo::data(), Route::Projections);
    app.projections.view = View::Invest;
    app.data.invest.amount = Money::from_cents(70_000);
    let mut rt = runtime(app);
    rt.frame(0.0);
    for c in Cadence::ALL {
        rt.update(move |s, _| s.set_invest(|p| p.cadence = c));
        frames(&mut rt, 2);
        let o = rt.state.data.invest.outcome();
        assert_eq!(o.deposits, c.per_year() * 20);
        assert_eq!(name_of(&rt, "projections/invest/answer"), format!("In 20 years: {}", o.value.format(crate::model::MoneyFmt::visible("$"))));
    }
    assert!(shows_text(&rt.accessibility_json(), "Of each year"));
    rt.update(|s, _| s.set_invest(|p| p.cadence = Cadence::Weekly));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Every two weeks counts as 26 deposits a year, weekly as 52."));
    // The plan is its own thing: the scenarios' projection doesn't move with it.
    let net = rt.state.data.project_all(10).first().map(|p| p.at_month(120).net_worth);
    rt.update(|s, _| s.set_invest(|p| p.amount = Money::from_cents(9_999_900)));
    assert_eq!(rt.state.data.project_all(10).first().map(|p| p.at_month(120).net_worth), net);
    rt.click("projections/view/segment0");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.view, View::Scenarios);
    assert!(node(&rt.accessibility_json(), "projections/new-scenario").is_some());
}

#[test]
fn a_starting_amount_typed_first_is_drawn_grouped_counted_everywhere_and_saved() {
    let dir = TempDir::new("invest-start");
    let mut app = App::new(Data::new_file(), Some(store(&dir.0)), demo::today());
    app.route = Route::Projections;
    app.projections.view = View::Invest;
    let mut rt = runtime(app);
    rt.frame(0.0);
    // First among the inputs: Tab from it reaches the amount.
    rt.update(|_, tx| tx.focus("projections/invest/start", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "25000");
    // Drawn grouped as typed; the text itself holds no comma.
    assert_eq!(rt.state.projections.invest.start.as_ref().map(|c| c.edit.text.as_str()), Some("25000"));
    let tree = rt.accessibility_json();
    let field = node(&tree, "projections/invest/start").and_then(|n| node(n, "input")).unwrap_or_else(|| panic!("start field"));
    assert_eq!(field["value"].as_str(), Some("25,000"));
    // A starting amount alone is a real answer, not the example: $25,000 at 10% for 20 years.
    assert!(!shows_text(&tree, "Type an amount to see what it grows to"));
    assert_eq!(name_of(&rt, "projections/invest/answer"), "In 20 years: $168,187.50");
    assert!(shows_text(&tree, "$25,000.00, paid in · to start"));
    // Nothing reaches the book until the field is left.
    assert!(rt.state.data.invest.start.is_zero());
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.data.invest.start, Money::from_units(25_000));
    // With the regular amount as well: both in paid in, the chart, the table, the other answer.
    type_text(&mut rt, "1,500");
    press(&mut rt, Key::Enter);
    let p = rt.state.data.invest;
    let o = p.outcome();
    assert_eq!(o.paid_in, Money::from_units(25_000 + 360_000));
    // Computed period by period, apart from the closed form.
    assert_eq!(o.value, Money::from_cents(125_416_759));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$385,000.00, paid in · $25,000 to start, 240 deposits"));
    assert!(shows_text(&tree, &format!("the same plan gives {}", p.other_outcome().value.format_whole(crate::model::MoneyFmt::visible("$")))));
    assert_eq!(name_of(&rt, "projections/invest/after-5"), format!("After 5 years: {}", p.after(5, 1_000, Compounding::Yearly).value.format(crate::model::MoneyFmt::visible("$"))));
    assert!(shows_text(&tree, "The starting amount grows from today and each deposit from the day it goes in"));
    // Escape while typing puts back what was there before.
    rt.update(|_, tx| tx.focus("projections/invest/start", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "9");
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.invest.start, Money::from_units(25_000));
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").invest.start, Money::from_units(25_000));
}

#[test]
fn the_todays_money_note_speaks_of_deposits_only_when_there_are_some() {
    // A starting amount and no regular amount, Today's money on: the note said "each deposit
    // counts at its value when it goes in" with no deposit at all.
    let note = |start: i64, amount: i64| {
        let mut app = App::scene(demo::data(), Route::Projections);
        app.projections.view = View::Invest;
        app.data.invest.start = Money::from_units(start);
        app.data.invest.amount = Money::from_units(amount);
        app.set_todays_money(true);
        let mut rt = runtime(app);
        rt.frame(0.0);
        frames(&mut rt, 2);
        name_of(&rt, "projections/invest/stated")
    };
    let only = note(25_000, 0);
    assert!(only.starts_with("In today\u{2019}s money, the starting amount counts at its value today. Before adjusting for inflation, you pay in $25,000 and end with"), "{only}");
    assert!(!only.contains("deposit"), "{only}");
    let both = note(25_000, 500);
    assert!(both.starts_with("In today\u{2019}s money, the starting amount counts at its value today and each deposit at its value when it goes in."), "{both}");
    let deposits = note(0, 500);
    assert!(deposits.starts_with("In today\u{2019}s money, each deposit counts at its value when it goes in."), "{deposits}");
}
