//! Headless: a correctly grouped number that arrives in one edit (a paste, a drop,
//! accessibility's SetValue) has its commas taken out of the text, so it looks the same (the
//! commas are drawn now) and keeps regrouping; anything typed by hand, anything misplaced and
//! any undo or redo is left exactly as it is (`model::grouping::without_commas`).

use rune::rune_a11y::{Action, ActionData};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::tests::{add_account, balance, cmd, keys, reads, refused};
use crate::app::{App, Route};
use crate::model::holdings::Quantity;
use crate::model::{AccountId, Money, demo, demo_more};
use crate::testutil::{boxed_runtime, frames, press, runtime, type_text};

const BALANCE: &str = "networth/add/balance";

fn paste(rt: &mut Runtime<App>, text: &str) {
    rt.paste(text);
    frames(rt, 1);
}

fn undo(rt: &mut Runtime<App>) {
    keys(rt, cmd('z'));
}

fn redo(rt: &mut Runtime<App>) {
    keys(rt, KeyEvent { key: Key::Command('z'), mods: Mods { cmd: true, shift: true, ..Mods::default() } });
}

fn value(rt: &mut Runtime<App>) -> Option<Money> {
    let sym = rt.state.currency_symbol().to_owned();
    rt.state.networth.add.as_mut().and_then(|f| f.balance.validate(&sym, true))
}

fn account(s: &App, name: &str) -> AccountId {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

#[test]
fn a_grouped_number_pasted_loses_its_commas_and_keeps_regrouping() {
    let mut rt = add_account("");
    paste(&mut rt, "1,234,567.50");
    reads(&rt, "1234567.50", "1,234,567.50");
    assert_eq!(balance(&rt).focus, 10, "the caret after what was pasted");
    assert_eq!(value(&mut rt), Some(Money::from_cents(123_456_750)));
    // A digit typed in the whole part regroups it.
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right); // 1,|234,567.50
    type_text(&mut rt, "8");
    reads(&rt, "18234567.50", "18,234,567.50");
    assert_eq!(value(&mut rt), Some(Money::from_cents(1_823_456_750)));
    // ⌘Z takes the digit away, a second ⌘Z the paste: one step, back to the empty field.
    undo(&mut rt);
    reads(&rt, "1234567.50", "1,234,567.50");
    undo(&mut rt);
    reads(&rt, "", "");
}

#[test]
fn one_undo_after_the_paste_restores_the_field_as_it_was() {
    let mut rt = add_account("");
    type_text(&mut rt, "98.5");
    keys(&mut rt, cmd('a'));
    paste(&mut rt, "1,234,567.50");
    reads(&rt, "1234567.50", "1,234,567.50");
    undo(&mut rt);
    reads(&rt, "98.5", "98.5");
}

#[test]
fn pasted_over_a_prefilled_amount_and_with_signs_and_symbols() {
    let prefilled = crate::ui::AmountDraft::new(Some(Money::from_cents(9_850))).edit.text.clone();
    let mut rt = add_account(&prefilled);
    keys(&mut rt, cmd('a'));
    paste(&mut rt, "12,000.00");
    reads(&rt, "12000.00", "12,000.00");
    assert!(!balance(&rt).is_pristine());
    for (pasted, text, cents) in [
        ("$1,234.50", "$1234.50", Some(123_450)),
        ("-1,234", "-1234", Some(-123_400)),
        ("(1,234.50)", "(1234.50)", Some(-123_450)),
        ("\u{20ac}1,234", "\u{20ac}1234", None),
    ] {
        let mut rt = add_account("");
        paste(&mut rt, pasted);
        reads(&rt, text, pasted);
        assert_eq!(value(&mut rt), cents.map(Money::from_cents), "{pasted}");
    }
}

#[test]
fn a_drop_and_accessibilitys_set_value_lose_the_commas_too() {
    let mut rt = add_account("");
    let at = rt.find(BALANCE);
    rt.drop_text("1,234,567", at);
    frames(&mut rt, 2);
    reads(&rt, "1234567", "1,234,567");
    let mut rt = add_account("1000");
    assert_eq!(rt.accessibility_action_by_role("text-input", "Current balance", Action::SetValue, Some(ActionData::Value("1,000,000".into()))), Ok(true));
    frames(&mut rt, 1);
    reads(&rt, "1000000", "1,000,000");
    assert_eq!(value(&mut rt), Some(Money::from_cents(100_000_000)));
}

#[test]
fn typed_by_hand_a_comma_is_never_taken_out() {
    // 2,500 then 0: the person's comma, refused as a decimal comma.
    let mut rt = add_account("");
    type_text(&mut rt, "2,500");
    reads(&rt, "2,500", "2,500");
    type_text(&mut rt, "0");
    reads(&rt, "2,5000", "2,5000");
    assert!(refused(&mut rt));
    // 1234 then a comma.
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    type_text(&mut rt, ",");
    reads(&rt, "1234,", "1234,");
    // A comma typed into 1234 exactly where grouping draws one: one character, the person's.
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Right);
    type_text(&mut rt, ",");
    reads(&rt, "1,234", "1,234");
    press(&mut rt, Key::End);
    type_text(&mut rt, "5");
    reads(&rt, "1,2345", "1,2345");
    assert!(refused(&mut rt));
}

#[test]
fn misplaced_commas_pasted_are_left_as_pasted() {
    for (pasted, accepted) in [("12,34", false), ("1,5", false), ("0,05", false), ("1,23,456", false), ("1,234,5", false), (",", false), (",5", false)] {
        let mut rt = add_account("");
        paste(&mut rt, pasted);
        reads(&rt, pasted, pasted);
        assert_eq!(!refused(&mut rt), accepted, "{pasted}");
    }
    // `,5` pasted after digits: `1234,5`, as pasted.
    let mut rt = add_account("");
    type_text(&mut rt, "1234");
    paste(&mut rt, ",5");
    reads(&rt, "1234,5", "1234,5");
    assert!(refused(&mut rt));
    // Into a field that already holds a comma: left as it is, read as the number it is.
    let mut rt = add_account("");
    type_text(&mut rt, "1,2");
    paste(&mut rt, "34,567");
    reads(&rt, "1,234,567", "1,234,567");
    assert_eq!(value(&mut rt), Some(Money::from_cents(123_456_700)));
}

#[test]
fn undo_and_redo_never_take_a_persons_comma_out() {
    // 2,500 by hand, ⌘A, paste 6, ⌘Z: 2,500 is still the person's.
    let mut rt = add_account("");
    type_text(&mut rt, "2,500");
    keys(&mut rt, cmd('a'));
    paste(&mut rt, "6");
    reads(&rt, "6", "6");
    undo(&mut rt);
    reads(&rt, "2,500", "2,500");
    press(&mut rt, Key::End);
    type_text(&mut rt, "0");
    reads(&rt, "2,5000", "2,5000");
    assert!(refused(&mut rt));
    // 2,500 by hand, ⌘Z, ⇧⌘Z, then 0.
    let mut rt = add_account("");
    type_text(&mut rt, "2,500");
    undo(&mut rt);
    redo(&mut rt);
    reads(&rt, "2,500", "2,500");
    press(&mut rt, Key::End);
    type_text(&mut rt, "0");
    reads(&rt, "2,5000", "2,5000");
    assert!(refused(&mut rt));
    // 1,234 pasted, ⌘Z, ⇧⌘Z: the redo brings back the paste as it was amended.
    let mut rt = add_account("");
    paste(&mut rt, "1,234");
    reads(&rt, "1234", "1,234");
    undo(&mut rt);
    reads(&rt, "", "");
    redo(&mut rt);
    reads(&rt, "1234", "1,234");
    assert_eq!(value(&mut rt), Some(Money::from_cents(123_400)));
}

#[test]
fn shares_lose_a_pasted_grouping_and_keep_a_typed_comma() {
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
    let drawn = |rt: &Runtime<App>| super::tests::shown(rt, "networth/holding/shares");
    type_text(&mut rt, "2,500");
    type_text(&mut rt, "0");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("2,5000", Some("2,5000")));
    assert!(Quantity::parse(&shares(&rt)).is_err());
    // Pasted over the person's comma: left as pasted.
    keys(&mut rt, cmd('a'));
    paste(&mut rt, "12,345.678");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("12,345.678", Some("12,345.678")));
    // Pasted over text without a comma: taken out.
    keys(&mut rt, cmd('a'));
    type_text(&mut rt, "7");
    keys(&mut rt, cmd('a'));
    paste(&mut rt, "12,345.678");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("12345.678", Some("12,345.678")));
    press(&mut rt, Key::Home);
    type_text(&mut rt, "9");
    assert_eq!((shares(&rt).as_str(), drawn(&rt).as_deref()), ("912345.678", Some("912,345.678")));
    assert_eq!(Quantity::parse(&shares(&rt)).map(|q| q.plain()), Ok("912345.678".to_owned()));
}

#[test]
fn a_text_field_keeps_a_pasted_grouped_number() {
    let mut rt = add_account("");
    rt.update(|_, tx| tx.focus("networth/add/name", true));
    frames(&mut rt, 2);
    paste(&mut rt, "1,234");
    let name = rt.state.networth.add.as_ref().map(|f| f.name.edit.text.clone());
    assert_eq!(name.as_deref(), Some("1,234"));
}

#[test]
fn update_balances_kept_and_typed_with_a_paste() {
    use crate::model::prices::By;
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    let (checking, savings) = (account(&rt.state, "Everyday Checking"), account(&rt.state, "High-Yield Savings"));
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    let line = |rt: &Runtime<App>, id: AccountId| {
        rt.state.networth.update.as_ref().and_then(|f| f.lines.iter().find(|l| l.account == id)).map(|l| (l.amount.edit.text.clone(), l.amount.edit.is_pristine())).unwrap_or_default()
    };
    assert!(line(&rt, savings).1, "a prefilled line is pristine");
    // The first line is focused with its text selected: a grouped number pasted over it.
    paste(&mut rt, "4,321.09");
    assert_eq!(line(&rt, checking), ("4321.09".to_owned(), false));
    press(&mut rt, Key::Tab);
    assert!(line(&rt, savings).1, "tabbed past: still pristine");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_none(), "saved");
    let snap = rt.state.data.snapshot_on(demo::today()).cloned().unwrap_or_else(|| panic!("today's snapshot"));
    assert_eq!(snap.by(checking), Some(By::Typed), "pasted over: typed");
    assert_eq!(snap.by(savings), Some(By::Kept), "never touched: kept");
    assert_eq!(rt.state.data.latest_balance(checking), Some(Money::from_cents(432_109)));
}

/// `draw` without a runtime: a `Prior` out of date (the text replaced some other way, or more
/// than one edit since it was kept) takes nothing out.
#[test]
fn a_prior_out_of_date_takes_nothing_out() {
    use super::{Prior, draw, edit};
    use rune::TextEdit;
    // One edit since the prior was kept: taken out.
    let (mut e, mut prior) = edit("");
    e.insert("1,234");
    draw(&mut e, &mut prior);
    assert_eq!(e.text, "1234");
    assert_eq!(e.history_len(), (1, 0), "one step with the insert");
    e.undo();
    assert_eq!(e.text, "");
    // The text replaced without `draw`: no undo step leads back to the prior's text.
    let (_, mut prior) = edit("");
    let mut e = TextEdit::new("1,234");
    draw(&mut e, &mut prior);
    assert_eq!(e.text, "1,234");
    // Replaced, then one edit: the undo leads back to the replaced text, not the prior's.
    let (_, mut prior) = edit("98");
    let mut e = TextEdit::new("");
    e.insert("1,234");
    draw(&mut e, &mut prior);
    assert_eq!(e.text, "1,234");
    // Two edits since the prior was kept.
    let (mut e, mut prior) = edit("");
    e.insert("12");
    e.insert(",345");
    assert_eq!(e.history_len().0, 2);
    draw(&mut e, &mut prior);
    assert_eq!(e.text, "12,345");
    // A default prior on a field built some other way: nothing until the next edit.
    let mut prior = Prior::default();
    let mut e = TextEdit::new("1,234");
    draw(&mut e, &mut prior);
    assert_eq!(e.text, "1,234");
}

/// Every field built by hand takes a pasted grouping out as `AmountField` does.
#[test]
fn hand_built_amount_fields_lose_a_pasted_grouping() {
    type Text = fn(&App) -> String;
    let bill: Text = |s| s.expenses.form.as_ref().map(|f| f.amount.edit.text.clone()).unwrap_or_default();
    let receipt: Text = |s| s.cashflow.form.as_ref().map(|f| f.amount.edit.text.clone()).unwrap_or_default();
    let what_if: Text = |s| s.pay.what_if.edit.text.clone();
    let invest: Text = |s| s.projections.invest.amount.as_ref().map(|c| c.edit.text.clone()).unwrap_or_default();
    let spend: Text =
        |s| s.retirement.cells.iter().find(|(i, _)| *i == crate::retirement::Input::Spend).map(|(_, c)| c.edit.text.clone()).unwrap_or_default();
    let mut cases: Vec<(Box<Runtime<App>>, String, Text)> = Vec::new();
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.open_add_bill();
    cases.push((boxed_runtime(app), "expenses/bill/amount".into(), bill));
    let mut rt = boxed_runtime(App::scene(demo::data(), Route::CashFlow));
    rt.frame(0.0);
    rt.update(|s, tx| s.open_receipt_form(tx));
    cases.push((rt, "cashflow/receipt/amount".into(), receipt));
    cases.push((boxed_runtime(App::scene(demo_more::paid(), Route::Pay)), "pay/what-if".into(), what_if));
    let mut app = App::scene(demo::data(), Route::Projections);
    app.projections.view = crate::projections::View::Invest;
    cases.push((boxed_runtime(app), "projections/invest/amount".into(), invest));
    cases.push((boxed_runtime(App::scene(demo_more::retiring(), Route::Retirement)), "retirement/in/spend".into(), spend));
    for (mut rt, key, text) in cases {
        rt.frame(0.0);
        frames(&mut rt, 2);
        let focus = key.clone();
        rt.update(move |_, tx| tx.focus(focus, true));
        frames(&mut rt, 2);
        keys(&mut rt, cmd('a'));
        paste(&mut rt, "12,345.67");
        assert_eq!(text(&rt.state), "12345.67", "{key}");
        assert_eq!(super::tests::shown(&rt, &key).as_deref(), Some("12,345.67"), "{key}");
    }
    // Projections' monthly cell.
    let mut rt = boxed_runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    frames(&mut rt, 2);
    let brokerage = account(&rt.state, "Brokerage");
    let key = format!("projections/monthly-{brokerage}");
    rt.click(&key);
    frames(&mut rt, 2);
    keys(&mut rt, cmd('a'));
    paste(&mut rt, "1,250");
    let cell = rt.state.assumption_cell(brokerage, crate::projections::Field::Monthly).map(|c| c.edit.text.clone());
    assert_eq!(cell.as_deref(), Some("1250"));
    assert_eq!(super::tests::shown(&rt, &key).as_deref(), Some("1,250"));
    assert_eq!(rt.state.current_assumption(brokerage).map(|a| a.monthly), Some(Money::from_cents(125_000)));
}
