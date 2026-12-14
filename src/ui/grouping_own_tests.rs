//! Headless, through real fields: a comma the person supplies is never taken for grouping
//! (typed or pasted, over a selection or not), a selection inside the digits regroups, a field
//! whose text the app replaced groups the next keystroke, and Backspace or Delete beside a
//! grouping comma takes a digit in every hand-built field.

use rune::{Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::app::{App, Route};
use crate::model::holdings::Quantity;
use crate::model::{AccountId, Money, demo, demo_more};
use crate::testutil::{frames, press, runtime, type_text};

fn cmd(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods::CMD }
}

fn shift_left(rt: &mut Runtime<App>) {
    rt.key(KeyEvent { key: Key::Left, mods: Mods::SHIFT });
    frames(rt, 1);
}

fn select_all(rt: &mut Runtime<App>) {
    rt.key(cmd('a'));
    frames(rt, 1);
}

fn paste(rt: &mut Runtime<App>, text: &str) {
    rt.paste(text);
    frames(rt, 1);
}

/// Add account open with its balance focused, showing `text` as if prefilled.
fn add_account(text: &str) -> Runtime<App> {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/add-account");
    frames(&mut rt, 3);
    let text = text.to_owned();
    rt.update(move |s, tx| {
        if let Some(f) = s.networth.add.as_mut() {
            f.balance.set_text(text);
        }
        tx.focus("networth/add/balance", true);
    });
    frames(&mut rt, 2);
    rt
}

fn balance(rt: &Runtime<App>) -> &TextEdit {
    &rt.state.networth.add.as_ref().expect("Add account is open").balance.edit
}

fn refused(rt: &mut Runtime<App>) -> bool {
    let sym = rt.state.symbol().to_owned();
    rt.state.networth.add.as_mut().is_some_and(|f| f.balance.validate(&sym, true).is_none())
}

fn account(s: &App, name: &str) -> AccountId {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

#[test]
fn a_comma_pasted_over_a_prefilled_amount_is_never_read_as_grouping() {
    for (prefilled, pasted) in [("12,000.00", "12,34"), ("1,000.00", "1,50"), ("10,000.00", "10,5")] {
        let mut rt = add_account(prefilled);
        select_all(&mut rt);
        paste(&mut rt, pasted);
        assert_eq!(balance(&rt).text, pasted, "{pasted} over {prefilled} stays as pasted");
        assert!(refused(&mut rt), "{pasted} is refused, as it always was");
    }
}

#[test]
fn a_comma_typed_by_the_person_stays_theirs() {
    for typed in ["1,2345", "1234,567"] {
        let mut rt = add_account("");
        type_text(&mut rt, typed);
        assert_eq!(balance(&rt).text, typed);
        assert!(refused(&mut rt), "{typed} is refused");
    }
    // Typed in grouping's places by hand: kept, and saved as the number it reads.
    let mut rt = add_account("");
    type_text(&mut rt, "1,234");
    assert_eq!(balance(&rt).text, "1,234");
    rt.update(|s, _| {
        if let Some(f) = s.networth.add.as_mut() {
            f.name.set_text("Typed by hand");
        }
    });
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let id = account(&rt.state, "Typed by hand");
    assert_eq!(rt.state.data.latest_balance(id), Some(Money::from_cents(123_400)));
}

#[test]
fn a_shares_comma_stays_and_is_refused() {
    let mut rt = runtime(App::scene(demo_more::held(), Route::NetWorth));
    rt.frame(0.0);
    let a = account(&rt.state, "Brokerage");
    rt.update(move |s, tx| {
        s.open_account(a);
        s.open_add_holding(a, tx);
    });
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("networth/holding/shares", true));
    frames(&mut rt, 2);
    let shares = |rt: &Runtime<App>| rt.state.networth.holding.as_ref().map(|f| f.shares.edit.text.clone()).unwrap_or_default();
    type_text(&mut rt, "2,5000");
    assert_eq!(shares(&rt), "2,5000", "never made into 25,000");
    assert!(Quantity::parse(&shares(&rt)).is_err());
    select_all(&mut rt);
    type_text(&mut rt, "0,05");
    assert_eq!(shares(&rt), "0,05");
    let why = Quantity::parse(&shares(&rt)).err().unwrap_or_default();
    assert!(why.contains("Use a point for decimals"), "{why}");
}

#[test]
fn a_selection_inside_the_digits_replaced_regroups() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567");
    assert_eq!(balance(&rt).text, "1,234,567");
    for _ in 0..4 {
        press(&mut rt, Key::Left);
    }
    assert_eq!(balance(&rt).focus, 5, "after 1,234");
    shift_left(&mut rt);
    shift_left(&mut rt);
    assert_eq!((balance(&rt).anchor, balance(&rt).focus), (5, 3), "34 selected");
    type_text(&mut rt, "9");
    assert_eq!(balance(&rt).text, "129,567");
    assert_eq!(balance(&rt).focus, 3, "the caret after the 9");
    // A whole group selected and replaced: never stuck.
    for _ in 0..3 {
        shift_left(&mut rt);
    }
    type_text(&mut rt, "4");
    assert_eq!(balance(&rt).text, "4,567");
    type_text(&mut rt, "8");
    assert_eq!(balance(&rt).text, "48,567");
}

#[test]
fn the_persons_field_groups_again_once_its_comma_goes() {
    let mut rt = add_account("");
    type_text(&mut rt, "0,05");
    select_all(&mut rt);
    paste(&mut rt, "9876543.21");
    assert_eq!(balance(&rt).text, "9,876,543.21");

    select_all(&mut rt);
    type_text(&mut rt, "12,34");
    for _ in 0..2 {
        press(&mut rt, Key::Left);
    }
    press(&mut rt, Key::Backspace);
    assert_eq!(balance(&rt).text, "1,234", "the stray comma deleted: grouped again");
    press(&mut rt, Key::End);
    type_text(&mut rt, "5");
    assert_eq!(balance(&rt).text, "12,345");

    // A whole grouped number pasted stays grouped, and typing on from there groups.
    select_all(&mut rt);
    paste(&mut rt, "1,234.56");
    assert_eq!(balance(&rt).text, "1,234.56");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    type_text(&mut rt, "9");
    assert_eq!(balance(&rt).text, "19,234.56");
    // Digits pasted at the end of a grouped number.
    select_all(&mut rt);
    type_text(&mut rt, "1234");
    paste(&mut rt, "567");
    assert_eq!(balance(&rt).text, "1,234,567");
}

#[test]
fn a_budget_target_set_whole_groups_the_next_keystroke() {
    let mut app = App::scene(crate::model::household::household(), Route::Expenses);
    let year = app.today.year();
    let housing = app.data.categories.iter().find(|c| c.name == "Housing").map(|c| c.id).expect("Housing");
    app.edit(|d| d.set_targets(year, &[(housing, Some((Money::from_cents(120_000), crate::model::budgets::Cadence::Monthly)))]));
    app.set_expenses_view(crate::expenses::View::Budgets);
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.open_budget_editor());
    frames(&mut rt, 3);
    let text = |rt: &Runtime<App>| {
        rt.state.expenses.budget_editor.as_ref().and_then(|e| e.rows.iter().find(|r| r.category == housing)).map(|r| r.amount.edit.text.clone()).unwrap_or_default()
    };
    assert_eq!(text(&rt), "1,200", "a whole amount without cents");
    rt.update(move |_, tx| tx.focus(format!("expenses/budget-editor/amount-{housing}"), true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right); // 1,|200
    type_text(&mut rt, "5");
    assert_eq!(text(&rt), "15,200");
}

#[test]
fn a_monthly_cell_stepped_with_the_arrow_groups_the_next_keystroke() {
    let mut rt = runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    frames(&mut rt, 2);
    let brokerage = account(&rt.state, "Brokerage");
    rt.click(&format!("projections/monthly-{brokerage}"));
    frames(&mut rt, 2);
    select_all(&mut rt);
    type_text(&mut rt, "950");
    press(&mut rt, Key::Up);
    let cell = |rt: &Runtime<App>| rt.state.assumption_cell(brokerage, crate::projections::Field::Monthly).map(|c| c.edit.text.clone()).unwrap_or_default();
    assert_eq!(cell(&rt), "1,000");
    type_text(&mut rt, "0");
    assert_eq!(cell(&rt), "10,000");
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(1_000_000)));
}

#[test]
fn the_regular_investments_amount_takes_a_digit_beside_a_comma() {
    let mut rt = runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    rt.update(|s, _| s.projections.view = crate::projections::View::Invest);
    frames(&mut rt, 2);
    rt.click("projections/invest/amount");
    frames(&mut rt, 2);
    select_all(&mut rt);
    type_text(&mut rt, "1500");
    let amount = |rt: &Runtime<App>| rt.state.projections.invest.amount.as_ref().map(|c| (c.edit.text.clone(), c.edit.focus)).unwrap_or_default();
    assert_eq!(amount(&rt), ("1,500".to_owned(), 5));
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right); // 1|,500
    press(&mut rt, Key::Delete);
    assert_eq!(amount(&rt), ("100".to_owned(), 1), "Delete takes the 5 after the comma");
    select_all(&mut rt);
    type_text(&mut rt, "1500");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right); // 1,|500
    press(&mut rt, Key::Backspace);
    assert_eq!(amount(&rt), ("500".to_owned(), 0), "Backspace takes the 1 before the comma");
}
