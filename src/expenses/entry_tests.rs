//! Mac build 317. Exercise Rune's real segment, popup and Tab routing.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::bill_form::FIRST_FIELD;
use crate::app::{App, Route};
use crate::model::{AccountCategory, Data, Date, Money, demo};
use crate::testutil::{focused_key, frames, press, runtime, type_text};

fn open(full_keyboard: bool) -> Runtime<App> {
    let mut data = Data::new_file();
    data.add_account("Loan", AccountCategory::Loan);
    let mut rt = runtime(App::scene(data, Route::Expenses));
    rt.set_full_keyboard_access(full_keyboard);
    rt.frame(0.0);
    rt.key(KeyEvent { key: Key::Command('n'), mods: Mods::CMD });
    frames(&mut rt, 25);
    assert_eq!(focused_key(&rt).as_deref(), Some(FIRST_FIELD));
    rt
}

#[test]
fn typed_category_survives_scrolling_under_a_stationary_pointer() {
    for navigation in [false, true] {
        let mut rt = open(navigation);
        press(&mut rt, Key::Down);
        frames(&mut rt, 20);
        let gas = rt.state.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
        let (x, y) = rt.find(&format!("expenses/bill/category-option-{gas}")).unwrap();
        rt.pointer_move(x, y);
        frames(&mut rt, 5);
        assert_eq!(focused_key(&rt), Some(format!("expenses/bill/category-option-{gas}")));
        // The last option needs to scroll into view. A different option will slide
        // under the pointer as that happens.
        type_text(&mut rt, "o");
        frames(&mut rt, 45);
        press(&mut rt, Key::Enter);
        let f = rt.state.expenses.form.as_ref().unwrap();
        assert_eq!(f.category.and_then(|id| rt.state.data.category(id)).map(|c| c.name.as_str()), Some("Other"));
    }
}

#[test]
fn category_click_still_works_after_a_keyboard_choice() {
    let mut rt = open(true);
    press(&mut rt, Key::Down);
    type_text(&mut rt, "wat");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 20);
    let gas = rt.state.data.categories.iter().find(|c| c.name == "Gas").unwrap().id;
    rt.click(FIRST_FIELD);
    frames(&mut rt, 10);
    rt.click(&format!("expenses/bill/category-option-{gas}"));
    frames(&mut rt, 3);
    let f = rt.state.expenses.form.as_ref().unwrap();
    assert_eq!(f.category, Some(gas));
    assert!(!f.category_menu.is_open());
}

#[test]
fn bills_start_on_category_and_submit_from_date_with_either_tab_policy() {
    for navigation in [false, true] {
        let mut rt = open(navigation);
        let before = rt.state.data.bills.len();
        press(&mut rt, Key::Down);
        type_text(&mut rt, "wat");
        press(&mut rt, Key::Enter);
        for (i, amount) in ["120", "80.40"].into_iter().enumerate() {
            assert_eq!(focused_key(&rt).as_deref(), Some(FIRST_FIELD));
            press(&mut rt, Key::Tab);
            type_text(&mut rt, amount);
            press(&mut rt, Key::Tab);
            type_text(&mut rt, "City");
            press(&mut rt, Key::Tab);
            if navigation {
                assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/split"));
                press(&mut rt, Key::Tab);
                assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/debt-trigger"));
                press(&mut rt, Key::Tab);
            }
            assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/date-month"));
            press(&mut rt, Key::Backspace);
            press(&mut rt, Key::Enter);
            assert!(rt.state.expenses.form.as_ref().unwrap().date.error.is_some());
            assert_eq!(rt.state.data.bills.len(), before + i);
            type_text(&mut rt, "01152025");
            rt.key(KeyEvent { key: Key::Enter, mods: if i == 0 { Mods::CMD } else { Mods::NONE } });
            frames(&mut rt, 25);
            assert_eq!(rt.state.data.bills.len(), before + i + 1);
            let bill = rt.state.data.bills.last().unwrap();
            assert_eq!(Some(bill.date), Date::new(2025, 1, 15));
            assert_eq!(bill.amount, Money::from_cents([12000, 8040][i]));
            assert_eq!(bill.payee, "City");
            assert_eq!(rt.state.data.category(bill.category).unwrap().name, "Water");
        }
        assert!(rt.state.expenses.form.is_none());
    }
}

#[test]
fn calendar_uses_return_to_select_a_day_without_submitting_the_bill() {
    let mut rt = open(true);
    let before = rt.state.data.bills.len();
    rt.update(|s, tx| {
        let f = s.expenses.form.as_mut().unwrap();
        f.category = Some(s.data.categories[0].id);
        f.amount.set_text("35");
        tx.focus("expenses/bill/date-month", true);
    });
    frames(&mut rt, 3);
    rt.key(KeyEvent { key: Key::Down, mods: Mods { alt: true, ..Mods::NONE } });
    frames(&mut rt, 25);
    assert!(rt.state.expenses.form.as_ref().unwrap().date.state.is_picker_open());
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 5);
    let f = rt.state.expenses.form.as_ref().unwrap();
    assert!(!f.date.state.is_picker_open());
    assert_eq!(f.date.date(), Some(demo::today().add_days(-1)));
    assert_eq!(rt.state.data.bills.len(), before);
}

#[test]
fn bill_fields_and_buttons_follow_the_system_tab_policy() {
    fn stop(rt: &Runtime<App>) -> String {
        let f = rt.state.expenses.form.as_ref().unwrap();
        for (focused, name) in [
            (f.amount.edit.focused, "amount"), (f.payee.edit.focused, "payee"),
            (f.tags.typing.edit.focused, "tags"), (f.note.edit.focused, "note"),
        ] {
            if focused { return format!("expenses/bill/{name}"); }
        }
        focused_key(rt).unwrap()
    }
    for navigation in [false, true] {
        let mut rt = open(navigation);
        let mut order = vec!["amount", "payee"];
        if navigation { order.extend(["split", "debt-trigger"]); }
        order.extend(["date-month", "date-day", "date-year"]);
        if navigation { order.push("date-picker"); }
        order.extend(["tags", "note"]);
        if navigation { order.extend(["receipts/attach", "cancel", "secondary", "submit", "category-trigger"]); }

        for id in &order {
            press(&mut rt, Key::Tab);
            assert_eq!(stop(&rt), format!("expenses/bill/{id}"));
        }
        press(&mut rt, Key::Tab);
        assert_eq!(stop(&rt), "expenses/bill/amount");
        rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::NONE } });
        frames(&mut rt, 2);
        assert_eq!(stop(&rt), format!("expenses/bill/{}", order.last().unwrap()));
    }
}
