//! Headless: a numeric field's grouping is drawn over its text, never put in it. The text holds
//! what was typed; the field shows (and says to accessibility) the grouped number; the caret,
//! Backspace, Delete, selection, copy, paste, cut, undo, a drop and accessibility's SetValue all
//! work on the text, each drawn comma a unit with the digit after it.

use rune::accesskit::{Action, ActionData};
use rune::{Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::app::{App, Route};
use crate::model::{AccountId, Money, demo};
use crate::testutil::{frames, node, press, runtime, type_text};

pub(super) fn cmd(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods::CMD }
}

pub(super) fn shift(key: Key) -> KeyEvent {
    KeyEvent { key, mods: Mods::SHIFT }
}

pub(super) fn keys(rt: &mut Runtime<App>, ev: KeyEvent) {
    rt.key(ev);
    frames(rt, 1);
}

/// Add account open with its balance focused, holding `text` as prefilled.
pub(super) fn add_account(text: &str) -> Runtime<App> {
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

pub(super) fn balance(rt: &Runtime<App>) -> &TextEdit {
    &rt.state.networth.add.as_ref().expect("Add account is open").balance.edit
}

/// What the field under `key` shows: its accessibility value (the drawn text).
pub(super) fn shown(rt: &Runtime<App>, key: &str) -> Option<String> {
    let tree = rt.accessibility_json();
    let field = node(&tree, key)?;
    let input = node(field, "input").unwrap_or(field);
    input["value"].as_str().map(str::to_owned)
}

pub(super) fn refused(rt: &mut Runtime<App>) -> bool {
    let sym = rt.state.symbol().to_owned();
    rt.state.networth.add.as_mut().is_some_and(|f| f.balance.validate(&sym, true).is_none())
}

fn account(s: &App, name: &str) -> AccountId {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

const BALANCE: &str = "networth/add/balance";

/// The text and what is drawn, together.
#[track_caller]
pub(super) fn reads(rt: &Runtime<App>, text: &str, drawn: &str) {
    assert_eq!(balance(rt).text, text, "the text");
    assert_eq!(shown(rt, BALANCE).as_deref(), Some(drawn), "what is drawn");
}

#[test]
fn typing_draws_the_grouping_and_leaves_the_text_as_typed() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567.5");
    reads(&rt, "1234567.5", "1,234,567.5");
    assert_eq!(balance(&rt).focus, 9, "the caret stays at the end");
    assert!(!balance(&rt).text.contains(','));
}

#[test]
fn the_arrows_step_digit_by_digit_and_never_between_a_comma_and_its_digit() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567.5");
    for at in (0..9).rev() {
        press(&mut rt, Key::Left);
        // Every offset in the text is a boundary of a drawn unit (`,2` is the `2`'s byte), so
        // the caret is drawn before a comma or after its digit, never between them.
        assert_eq!(balance(&rt).focus, at, "one character a press");
    }
    for at in 1..=9 {
        press(&mut rt, Key::Right);
        assert_eq!(balance(&rt).focus, at);
    }
}

#[test]
fn a_click_puts_the_caret_in_the_digits_in_order() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567.5");
    let rect = rt.elements().into_iter().find(|e| e.role == "textbox" && e.focused).map(|e| e.rect).expect("the focused input");
    let y = rect[1] + rect[3] / 2.0;
    let mut last = 0;
    for i in 0..=12 {
        let x = rect[0] + rect[2] * i as f32 / 12.0;
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(&mut rt, 2);
        let e = balance(&rt);
        assert_eq!(e.text, "1234567.5", "a click changes nothing");
        assert_eq!(e.anchor, e.focus);
        assert!(e.focus >= last, "left to right: {} after {last}", e.focus);
        last = e.focus;
    }
    assert_eq!(last, 9, "the far right is the end");
}

#[test]
fn backspace_and_delete_take_one_digit_a_press_beside_a_drawn_comma() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567");
    // 1|,234,567: Delete takes the 2 (drawn ",2"), Backspace the 1.
    for _ in 0..6 {
        press(&mut rt, Key::Left);
    }
    assert_eq!(balance(&rt).focus, 1);
    press(&mut rt, Key::Delete);
    reads(&rt, "134567", "134,567");
    assert_eq!(balance(&rt).focus, 1);
    // 1,3|4… is 13|4567 now: Backspace takes the 3.
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Backspace);
    reads(&rt, "14567", "14,567");
    assert_eq!(balance(&rt).focus, 1);
    // Backspace just after a drawn comma's digit (14,5|67) takes that digit.
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Backspace);
    reads(&rt, "1467", "1,467");
    press(&mut rt, Key::Backspace);
    reads(&rt, "167", "167");
}

#[test]
fn select_copy_cut_paste_undo_and_redo_work_on_the_text() {
    let mut rt = add_account("");
    type_text(&mut rt, "1234567");
    // Select the last four digits (drawn "4,567") and copy: the digits, no comma.
    for _ in 0..4 {
        keys(&mut rt, shift(Key::Left));
    }
    let e = balance(&rt);
    assert_eq!((e.anchor.min(e.focus), e.anchor.max(e.focus)), (3, 7));
    keys(&mut rt, cmd('c'));
    assert_eq!(rt.take_copy_request().as_deref(), Some("4567"));
    // Cut them.
    keys(&mut rt, cmd('x'));
    reads(&rt, "123", "123");
    // Paste them back, and a grouped number pasted over everything.
    rt.paste("4567");
    frames(&mut rt, 1);
    reads(&rt, "1234567", "1,234,567");
    keys(&mut rt, cmd('a'));
    rt.paste("98765.43");
    frames(&mut rt, 1);
    reads(&rt, "98765.43", "98,765.43");
    // Undo and redo step through the texts, each drawn grouped.
    keys(&mut rt, cmd('z'));
    reads(&rt, "1234567", "1,234,567");
    keys(&mut rt, KeyEvent { key: Key::Command('z'), mods: Mods { cmd: true, shift: true, ..Mods::default() } });
    reads(&rt, "98765.43", "98,765.43");
    // Select all and type.
    keys(&mut rt, cmd('a'));
    type_text(&mut rt, "-2500");
    reads(&rt, "-2500", "-2,500");
    // Saved as the amount the text is.
    rt.update(|s, _| {
        if let Some(f) = s.networth.add.as_mut() {
            f.name.set_text("Grouped savings");
        }
    });
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none(), "saved and closed");
    assert_eq!(rt.state.data.latest_balance(account(&rt.state, "Grouped savings")), Some(Money::from_cents(-250_000)));
}

#[test]
fn a_drop_and_accessibilitys_set_value_leave_text_and_drawing_right() {
    let mut rt = add_account("");
    type_text(&mut rt, "12");
    let at = rt.find(BALANCE);
    rt.drop_text("3456", at);
    frames(&mut rt, 2);
    assert!(!balance(&rt).text.contains(','));
    assert_eq!(shown(&rt, BALANCE), Some(crate::model::grouping::drawn(&balance(&rt).text)));
    assert_eq!(balance(&rt).text.len(), 6, "the drop went in: {:?}", balance(&rt).text);
    // Typing after the drop draws its grouping.
    keys(&mut rt, cmd('a'));
    type_text(&mut rt, "12000.00");
    reads(&rt, "12000.00", "12,000.00");
    // SetValue replaces the whole value, whatever was selected.
    keys(&mut rt, shift(Key::Left));
    assert_eq!(rt.accessibility_action_by_role("text-input", "Current balance", Action::SetValue, Some(ActionData::Value("1000000".into()))), Ok(true));
    frames(&mut rt, 1);
    reads(&rt, "1000000", "1,000,000");
    assert_eq!(rt.accessibility_action_by_role("text-input", "Current balance", Action::SetValue, Some(ActionData::Value("12,34".into()))), Ok(true));
    frames(&mut rt, 1);
    reads(&rt, "12,34", "12,34");
    assert!(refused(&mut rt), "a decimal comma set through accessibility is refused");
}

#[test]
fn a_prefilled_field_stays_pristine_while_drawn_grouped() {
    let prefilled = crate::ui::AmountDraft::new(Some(Money::from_cents(123_456_789))).edit.text.clone();
    let mut rt = add_account(&prefilled);
    reads(&rt, "1234567.89", "1,234,567.89");
    assert!(balance(&rt).is_pristine(), "drawing the grouping changes nothing");
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    assert!(balance(&rt).is_pristine(), "moving the caret neither");
    type_text(&mut rt, "1");
    reads(&rt, "1234567.891", "1,234,567.891");
    assert!(!balance(&rt).is_pristine(), "typing does");
}

/// Rune copies the draft's `TextEdit` into the field when focus reaches it, without running
/// the view: the draft carries the drawing too, so the field reached by Tab (its text
/// selected) still reads grouped.
#[test]
fn a_field_reached_by_tab_still_draws_its_grouping() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/add-account");
    frames(&mut rt, 3);
    rt.update(|s, _| {
        if let Some(f) = s.networth.add.as_mut() {
            f.balance.set_text("36950");
        }
    });
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.focus("networth/add/name", true));
    frames(&mut rt, 2);
    // Name, Category, then Current balance.
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    frames(&mut rt, 2);
    assert!(balance(&rt).focused, "Current balance has focus");
    reads(&rt, "36950", "36,950");
    assert!(balance(&rt).is_pristine());
}
