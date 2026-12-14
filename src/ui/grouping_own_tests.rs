//! Headless: a comma in the text is always the person's own, typed, pasted or set, so it is
//! never read as grouping and never stuck. Every sequence the reviews of the earlier design
//! (commas written into the text) found breaking it is here, each now harmless: the text is
//! only ever what was typed, and the drawing follows it.

use rune::accesskit::{Action, ActionData};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::tests::{add_account, balance, cmd, keys, reads, refused, shift, shown};
use crate::app::{App, Route};
use crate::model::holdings::Quantity;
use crate::model::{AccountId, Money, demo, demo_more};
use crate::testutil::{frames, press, runtime, type_text};

fn select_all(rt: &mut Runtime<App>) {
    keys(rt, cmd('a'));
}

fn paste(rt: &mut Runtime<App>, text: &str) {
    rt.paste(text);
    frames(rt, 1);
}

fn undo(rt: &mut Runtime<App>) {
    keys(rt, cmd('z'));
}

fn account(s: &App, name: &str) -> AccountId {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn set_value(rt: &mut Runtime<App>, value: &str) {
    assert_eq!(rt.accessibility_action_by_role("text-input", "Current balance", Action::SetValue, Some(ActionData::Value(value.into()))), Ok(true));
    frames(rt, 1);
}

fn saved_as(rt: &mut Runtime<App>, name: &str) -> Option<Money> {
    let owned = name.to_owned();
    rt.update(move |s, _| {
        if let Some(f) = s.networth.add.as_mut() {
            f.name.set_text(owned);
        }
    });
    frames(rt, 1);
    press(rt, Key::Enter);
    frames(rt, 2);
    assert!(rt.state.networth.add.is_none(), "saved and closed");
    let id = account(&rt.state, name);
    rt.state.data.latest_balance(id)
}

#[test]
fn a_comma_pasted_over_a_prefilled_amount_is_never_read_as_grouping() {
    for (prefilled, pasted) in [("12000.00", "12,34"), ("1000.00", "1,50"), ("10000.00", "10,5")] {
        let mut rt = add_account(prefilled);
        assert_eq!(shown(&rt, "networth/add/balance").as_deref(), Some(crate::model::grouping::drawn(prefilled).as_str()));
        select_all(&mut rt);
        paste(&mut rt, pasted);
        reads(&rt, pasted, pasted);
        assert!(refused(&mut rt), "{pasted} is refused, as it always was");
    }
    // The same over part of it (12,000.0|0| selected).
    let mut rt = add_account("12000.00");
    keys(&mut rt, shift(Key::Left));
    paste(&mut rt, "5,0");
    reads(&rt, "12000.05,0", "12000.05,0");
    assert!(refused(&mut rt));
}

#[test]
fn a_comma_typed_by_the_person_is_shown_as_typed() {
    for typed in ["1,2345", "1234,567", "0,05"] {
        let mut rt = add_account("");
        type_text(&mut rt, typed);
        reads(&rt, typed, typed);
        assert!(refused(&mut rt), "{typed} is refused");
    }
    // `1234` then `,`: the field shows exactly that; delete the comma and grouping is back.
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    reads(&rt, "1234", "1,234");
    type_text(&mut rt, ",");
    reads(&rt, "1234,", "1234,");
    press(&mut rt, Key::Backspace);
    reads(&rt, "1234", "1,234");
    // Typed in grouping's places by hand: kept, and saved as the number it reads.
    let mut rt = add_account("");
    type_text(&mut rt, "1,234");
    reads(&rt, "1,234", "1,234");
    assert_eq!(saved_as(&mut rt, "Typed by hand"), Some(Money::from_cents(123_400)));
}

#[test]
fn undo_and_redo_never_turn_a_persons_comma_into_grouping() {
    // `2,500` by hand, ⌘A, paste 6, ⌘Z, type 0: never 25,000.
    let mut rt = add_account("");
    type_text(&mut rt, "2,500");
    select_all(&mut rt);
    paste(&mut rt, "6");
    reads(&rt, "6", "6");
    undo(&mut rt);
    reads(&rt, "2,500", "2,500");
    type_text(&mut rt, "0");
    let text = balance(&rt).text.clone();
    assert!(text == "2,5000" || text == "0", "{text}");
    if text.contains(',') {
        reads(&rt, &text, &text);
        assert!(refused(&mut rt), "a decimal comma stays refused");
    }
    // `1234`, paste `,`, ⌘Z, type 5: never stuck on a comma nobody typed.
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    paste(&mut rt, ",");
    reads(&rt, "1234,", "1234,");
    undo(&mut rt);
    reads(&rt, "1234", "1,234");
    press(&mut rt, Key::End);
    type_text(&mut rt, "5");
    reads(&rt, "12345", "12,345");
    assert!(!refused(&mut rt));
    // Redo brings the comma back as it was, and undo takes it away again.
    undo(&mut rt);
    keys(&mut rt, KeyEvent { key: Key::Command('z'), mods: Mods { cmd: true, shift: true, ..Mods::default() } });
    reads(&rt, "12345", "12,345");
}

#[test]
fn accessibilitys_set_value_keeps_a_persons_comma_and_draws_a_grouped_number() {
    let mut rt = add_account("1000");
    // A grouped number set whole loses its commas (`grouping_paste_tests`): the same look.
    set_value(&mut rt, "1,000,000");
    reads(&rt, "1000000", "1,000,000");
    assert!(!refused(&mut rt), "a grouped number set whole is the number it reads");
    set_value(&mut rt, "1000000");
    reads(&rt, "1000000", "1,000,000");
    // Set over the person's comma, it is left exactly as set.
    set_value(&mut rt, "1,5");
    set_value(&mut rt, "1,000,000");
    reads(&rt, "1,000,000", "1,000,000");
    assert!(!refused(&mut rt));
    // Over a part selected: the whole value is replaced.
    keys(&mut rt, shift(Key::Left));
    keys(&mut rt, shift(Key::Left));
    set_value(&mut rt, "12,34");
    reads(&rt, "12,34", "12,34");
    assert!(refused(&mut rt));
}

#[test]
fn a_comma_typed_over_a_drawn_comma_is_the_persons() {
    // 1|,234: shift-→ selects the unit drawn ",2" (the 2); a comma typed over it replaces the 2.
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    keys(&mut rt, shift(Key::Right));
    let e = balance(&rt);
    assert_eq!((e.anchor.min(e.focus), e.anchor.max(e.focus)), (1, 2));
    type_text(&mut rt, ",");
    reads(&rt, "1,34", "1,34");
    assert!(refused(&mut rt));
}

#[test]
fn a_point_typed_inside_the_digits_makes_decimals() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right); // 1|,234
    type_text(&mut rt, ".");
    reads(&rt, "1.234", "1.234");
    // Refused as money (three decimals), as it always was; Shares below takes it.
    assert!(refused(&mut rt));
}

#[test]
fn a_selection_inside_the_digits_replaced_draws_right() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567");
    for _ in 0..3 {
        press(&mut rt, Key::Left);
    }
    keys(&mut rt, shift(Key::Left));
    keys(&mut rt, shift(Key::Left)); // 12|34|567 selected
    type_text(&mut rt, "9");
    reads(&rt, "129567", "129,567");
    assert_eq!(balance(&rt).focus, 3, "the caret after the 9");
    for _ in 0..3 {
        keys(&mut rt, shift(Key::Left));
    }
    type_text(&mut rt, "4");
    reads(&rt, "4567", "4,567");
    type_text(&mut rt, "8");
    reads(&rt, "48567", "48,567");
}

#[test]
fn a_grouped_number_pasted_is_kept_as_pasted_and_never_stuck() {
    let mut rt = add_account("");
    type_text(&mut rt, "0,05");
    select_all(&mut rt);
    paste(&mut rt, "1,234.56");
    reads(&rt, "1,234.56", "1,234.56");
    assert!(!refused(&mut rt), "accepted as 1,234.56");
    // Pasted over the person's own comma, it stays theirs: a digit added isn't regrouped.
    press(&mut rt, Key::Home);
    type_text(&mut rt, "9");
    reads(&rt, "91,234.56", "91,234.56");
    // Backspace after a hand-typed comma takes the comma, and grouping is drawn again.
    select_all(&mut rt);
    type_text(&mut rt, "12345,");
    press(&mut rt, Key::Backspace);
    reads(&rt, "12345", "12,345");
    // A drop into a field leaves its text and drawing in step, whatever is selected after.
    rt.drop_text("6", rt.find("networth/add/balance"));
    frames(&mut rt, 2);
    type_text(&mut rt, "7");
    let text = balance(&rt).text.clone();
    assert!(!text.contains(','), "{text}");
    assert_eq!(shown(&rt, "networth/add/balance"), Some(crate::model::grouping::drawn(&text)));
}

#[test]
fn signs_symbols_and_parentheses_are_drawn_around_the_grouping() {
    for (typed, drawn, cents) in [
        ("-1234.50", "-1,234.50", Some(-123_450)),
        ("\u{2212}$1234.50", "\u{2212}$1,234.50", Some(-123_450)),
        ("(1234.50)", "(1,234.50)", Some(-123_450)),
        ("$1234567", "$1,234,567", Some(123_456_700)),
        ("\u{20ac}1234567", "\u{20ac}1,234,567", None),
        ("kr1234", "kr1,234", None),
    ] {
        let mut rt = add_account("");
        type_text(&mut rt, typed);
        reads(&rt, typed, drawn);
        if let Some(c) = cents {
            let sym = rt.state.symbol().to_owned();
            let parsed = rt.state.networth.add.as_mut().and_then(|f| f.balance.validate(&sym, true));
            assert_eq!(parsed, Some(Money::from_cents(c)), "{typed}");
        }
    }
}

#[test]
fn shares_keep_the_persons_comma_and_take_a_point() {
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
    let drawn = |rt: &Runtime<App>| shown(rt, "networth/holding/shares");
    type_text(&mut rt, "2,5000");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("2,5000", Some("2,5000")), "never 25,000");
    assert!(Quantity::parse(&shares(&rt)).is_err());
    select_all(&mut rt);
    type_text(&mut rt, "0,05");
    let why = Quantity::parse(&shares(&rt)).err().unwrap_or_default();
    assert!(why.contains("Use a point for decimals"), "{why}");
    // `.` after the first digit of 1234: 1.234 shares.
    select_all(&mut rt);
    type_text(&mut rt, "1234");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("1234", Some("1,234")));
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    type_text(&mut rt, ".");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("1.234", Some("1.234")));
    assert_eq!(Quantity::parse(&shares(&rt)).map(|q| q.plain()), Ok("1.234".to_owned()));
}

#[test]
fn add_another_leaves_a_field_that_draws_its_grouping() {
    let mut rt = add_account("");
    type_text(&mut rt, "2500");
    rt.update(|s, _| {
        if let Some(f) = s.networth.add.as_mut() {
            f.name.set_text("First");
        }
    });
    frames(&mut rt, 1);
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::CMD });
    frames(&mut rt, 3);
    assert!(rt.state.networth.add.is_some(), "still open");
    rt.update(|_, tx| tx.focus("networth/add/balance", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "36950");
    reads(&rt, "36950", "36,950");
}

#[test]
fn a_budget_target_set_whole_is_drawn_grouped_and_typed_into() {
    let mut app = App::scene(crate::model::household::household(), Route::Expenses);
    let year = app.today.year();
    let housing = app.data.categories.iter().find(|c| c.name == "Housing").map(|c| c.id).expect("Housing");
    app.edit(|d| d.set_targets(year, &[(housing, Some((Money::from_cents(120_000), crate::model::budgets::Cadence::Monthly)))]));
    app.set_expenses_view(crate::expenses::View::Budgets);
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.open_budget_editor());
    frames(&mut rt, 3);
    let key = format!("expenses/budget-editor/amount-{housing}");
    let text = |rt: &Runtime<App>| {
        rt.state.expenses.budget_editor.as_ref().and_then(|e| e.rows.iter().find(|r| r.category == housing)).map(|r| r.amount.edit.text.clone()).unwrap_or_default()
    };
    assert_eq!(text(&rt), "1200", "a whole amount without cents, no comma in the text");
    assert_eq!(shown(&rt, &key).as_deref(), Some("1,200"));
    let focus = key.clone();
    rt.update(move |_, tx| tx.focus(focus, true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right); // 1|,200
    type_text(&mut rt, "5");
    assert_eq!(text(&rt), "15200");
    assert_eq!(shown(&rt, &key).as_deref(), Some("15,200"));
}

#[test]
fn a_monthly_cell_stepped_with_the_arrow_then_typed_draws_right() {
    let mut rt = runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    frames(&mut rt, 2);
    let brokerage = account(&rt.state, "Brokerage");
    let key = format!("projections/monthly-{brokerage}");
    rt.click(&key);
    frames(&mut rt, 2);
    select_all(&mut rt);
    type_text(&mut rt, "950");
    press(&mut rt, Key::Up);
    let cell = |rt: &Runtime<App>| rt.state.assumption_cell(brokerage, crate::projections::Field::Monthly).map(|c| c.edit.text.clone()).unwrap_or_default();
    assert_eq!(cell(&rt), "1000");
    assert_eq!(shown(&rt, &key).as_deref(), Some("1,000"));
    type_text(&mut rt, "0");
    assert_eq!(cell(&rt), "10000");
    assert_eq!(shown(&rt, &key).as_deref(), Some("10,000"));
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(1_000_000)));
}

#[test]
fn the_regular_investments_amount_takes_one_digit_beside_a_comma() {
    let mut rt = runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    rt.update(|s, _| s.projections.view = crate::projections::View::Invest);
    frames(&mut rt, 2);
    rt.click("projections/invest/amount");
    frames(&mut rt, 2);
    select_all(&mut rt);
    type_text(&mut rt, "1500");
    let amount = |rt: &Runtime<App>| rt.state.projections.invest.amount.as_ref().map(|c| (c.edit.text.clone(), c.edit.focus)).unwrap_or_default();
    assert_eq!(amount(&rt), ("1500".to_owned(), 4));
    assert_eq!(shown(&rt, "projections/invest/amount").as_deref(), Some("1,500"));
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right); // 1|,500
    press(&mut rt, Key::Delete);
    assert_eq!(amount(&rt), ("100".to_owned(), 1), "Delete takes the 5 after the comma");
    select_all(&mut rt);
    type_text(&mut rt, "1500");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right); // 1,5|00
    press(&mut rt, Key::Backspace);
    assert_eq!(amount(&rt), ("100".to_owned(), 1), "Backspace takes the 5");
}
