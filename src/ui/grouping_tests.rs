//! Headless: amounts and quantities group their thousands as they are typed, in an amount
//! field in a dialog, Projections' cells, Retirement's dials and a holding's shares.

use rune::{Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::app::{App, Route};
use crate::model::{AccountId, Money, demo, demo_more};
use crate::testutil::{frames, node, press, runtime, shows_text, type_text};

fn cmd(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods::CMD }
}

/// Add account open with its balance focused.
fn add_account() -> Runtime<App> {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/add-account");
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("networth/add/balance", true));
    frames(&mut rt, 2);
    rt
}

fn balance(rt: &Runtime<App>) -> &TextEdit {
    &rt.state.networth.add.as_ref().expect("Add account is open").balance.edit
}

fn caret_left(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        press(rt, Key::Left);
    }
}

#[test]
fn an_amount_in_a_dialog_groups_as_it_is_typed() {
    let mut rt = add_account();
    type_text(&mut rt, "1234567.5");
    assert_eq!(balance(&rt).text, "1,234,567.5");
    assert_eq!(balance(&rt).focus, balance(&rt).text.len(), "the caret stays at the end");
    // On screen as well.
    let tree = rt.accessibility_json();
    let input = node(&tree, "networth/add/balance").and_then(|n| node(n, "input"));
    assert_eq!(input.and_then(|n| n["value"].as_str()), Some("1,234,567.5"));

    // A digit typed in the middle: the caret stays after it.
    caret_left(&mut rt, 5); // 1,234,|567.5
    let at = balance(&rt).focus;
    assert_eq!(&balance(&rt).text[..at], "1,234,", "the caret is after the second comma");
    type_text(&mut rt, "9");
    assert_eq!(balance(&rt).text, "12,349,567.5");
    assert_eq!(&balance(&rt).text[..balance(&rt).focus], "12,349", "the caret follows the 9");

    // Backspace just after a comma takes the digit before it, not the comma.
    caret_left(&mut rt, 3); // 12,|349,567.5 ← after "12,"
    assert_eq!(&balance(&rt).text[..balance(&rt).focus], "12,");
    press(&mut rt, Key::Backspace);
    assert_eq!(balance(&rt).text, "1,349,567.5");
    assert_eq!(&balance(&rt).text[..balance(&rt).focus], "1", "the caret stays after the 1");
    // Delete just before a comma takes the digit after it.
    press(&mut rt, Key::Delete);
    assert_eq!(balance(&rt).text, "149,567.5");
    assert_eq!(balance(&rt).focus, 1);

    // Undo goes back a step at a time, each step grouped.
    rt.key(cmd('z'));
    frames(&mut rt, 1);
    assert_eq!(balance(&rt).text, "1,349,567.5");

    // Select all, then type: the selection is replaced.
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    type_text(&mut rt, "-2500");
    assert_eq!(balance(&rt).text, "-2,500");

    // Paste: grouped as one edit.
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    rt.paste("$9876543.21");
    frames(&mut rt, 1);
    assert_eq!(balance(&rt).text, "$9,876,543.21");

    // Saved as the amount it reads.
    rt.update(|s, _| {
        if let Some(f) = s.networth.add.as_mut() {
            f.name.set_text("Grouped savings");
        }
    });
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none(), "saved and closed");
    let id = account(&rt.state, "Grouped savings");
    assert_eq!(rt.state.data.latest_balance(id), Some(Money::from_cents(987_654_321)));
}

#[test]
fn a_decimal_comma_is_left_as_typed_and_refused_as_before() {
    let mut rt = add_account();
    type_text(&mut rt, "0,05");
    assert_eq!(balance(&rt).text, "0,05");
    type_text(&mut rt, "0");
    assert_eq!(balance(&rt).text, "0,050", "the person's comma stays theirs");
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    type_text(&mut rt, "1234");
    assert_eq!(balance(&rt).text, "1,234");
    type_text(&mut rt, ",");
    assert_eq!(balance(&rt).text, "1234,", "the person's comma: grouping's commas go");
    assert_eq!(balance(&rt).focus, 5, "the caret after the comma");
    type_text(&mut rt, "567");
    assert_eq!(balance(&rt).text, "1234,567", "never made into 1,234,567");
    rt.update(|s, _| {
        let sym = s.symbol().to_owned();
        let parsed = s.networth.add.as_mut().map(|f| f.balance.validate(&sym, true));
        assert_eq!(parsed, Some(None), "refused");
    });
    frames(&mut rt, 1);
    assert!(shows_text(&rt.accessibility_json(), "Check the commas"), "says why");
}

#[test]
fn a_prefilled_amount_reads_grouped_and_stays_pristine_until_typed_in() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    let lines = &rt.state.networth.update.as_ref().expect("Update balances is open").lines;
    let line = lines.iter().find(|l| l.amount.edit.text.contains(',')).expect("a balance over a thousand");
    assert!(line.amount.edit.is_pristine());
    let id = line.account;
    rt.update(move |_, tx| tx.focus(format!("networth/update/amount-{id}"), true));
    frames(&mut rt, 2);
    let line = |rt: &Runtime<App>| rt.state.networth.update.as_ref().and_then(|u| u.lines.iter().find(|l| l.account == id)).map(|l| l.amount.clone()).expect("the line");
    assert!(line(&rt).edit.is_pristine(), "focusing it changes nothing");
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    type_text(&mut rt, "12345");
    assert_eq!(line(&rt).edit.text, "12,345");
    assert!(!line(&rt).edit.is_pristine(), "typed over: no longer the amount offered");
}

fn account(s: &App, name: &str) -> AccountId {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

#[test]
fn a_projections_cell_groups_and_applies_as_typed() {
    let mut rt = runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    frames(&mut rt, 2);
    let brokerage = account(&rt.state, "Brokerage");
    let key = format!("projections/monthly-{brokerage}");
    rt.click(&key);
    frames(&mut rt, 2);
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    type_text(&mut rt, "1250");
    let cell = |rt: &Runtime<App>| rt.state.assumption_cell(brokerage, crate::projections::Field::Monthly).map(|c| c.edit.text.clone());
    assert_eq!(cell(&rt).as_deref(), Some("1,250"));
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(125_000)), "applied as typed");
    type_text(&mut rt, "0");
    assert_eq!(cell(&rt).as_deref(), Some("12,500"));
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(1_250_000)));
    // Backspace just after the comma takes the 2 before it.
    caret_left(&mut rt, 3); // 12,|500
    press(&mut rt, Key::Backspace);
    assert_eq!(cell(&rt).as_deref(), Some("1,500"));
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(150_000)));
}

#[test]
fn a_retirement_dial_groups_and_applies_as_typed() {
    let app = App::scene(demo_more::retiring(), Route::Retirement);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 2600.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt.click("retirement/in/spend");
    frames(&mut rt, 2);
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    type_text(&mut rt, "8500");
    let cell = |rt: &Runtime<App>| rt.state.retirement.cells.iter().find(|(i, _)| *i == crate::retirement::Input::Spend).map(|(_, c)| c.edit.text.clone());
    assert_eq!(cell(&rt).as_deref(), Some("8,500"));
    assert_eq!(rt.state.data.retire.monthly_spend, Money::from_cents(850_000), "applied with the grouped text");
}

#[test]
fn a_holdings_shares_group_and_keep_eight_decimals() {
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
    type_text(&mut rt, "1234567.12345678");
    let shares = |rt: &Runtime<App>| rt.state.networth.holding.as_ref().map(|f| f.shares.edit.text.clone());
    assert_eq!(shares(&rt).as_deref(), Some("1,234,567.12345678"));
    assert_eq!(crate::model::holdings::Quantity::parse(&shares(&rt).unwrap_or_default()), crate::model::holdings::Quantity::parse("1234567.12345678"));
    // A decimal comma stays as typed and is refused as before.
    rt.key(cmd('a'));
    frames(&mut rt, 1);
    type_text(&mut rt, "0,05");
    assert_eq!(shares(&rt).as_deref(), Some("0,05"));
    assert!(crate::model::holdings::Quantity::parse("0,05").is_err());
}

#[test]
fn the_bill_and_income_amounts_group_too() {
    let mut rt = runtime(App::scene(demo::data(), Route::Expenses));
    rt.frame(0.0);
    rt.key(cmd('n'));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/amount", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "2450.75");
    assert_eq!(rt.state.expenses.form.as_ref().map(|f| f.amount.edit.text.as_str()), Some("2,450.75"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);

    let mut rt = runtime(App::scene(crate::model::household::household(), Route::CashFlow));
    rt.frame(0.0);
    rt.key(cmd('i'));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("cashflow/receipt/amount", true));
    frames(&mut rt, 2);
    type_text(&mut rt, "\u{2212}12000");
    assert_eq!(rt.state.cashflow.form.as_ref().map(|f| f.amount.edit.text.as_str()), Some("\u{2212}12,000"));
}
