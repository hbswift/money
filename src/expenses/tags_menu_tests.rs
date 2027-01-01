//! The Tags menu's open flag never outlives its control. Payees draws no Tags control while no
//! tag is chosen, so whatever takes the control away there shuts the menu too: a flag left set
//! would spring the menu open over the list at the next click on Bills.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::View;
use crate::app::{App, Route};
use crate::model::demo_more;
use crate::model::expenses::Period;
use crate::model::periods::Choice;
use crate::testutil::{frames, press, runtime};

const TRIGGER: &str = "expenses/tags-menu-trigger";
const PICK: &str = "expenses/tag-pick-reimbursable";

/// Spending on the lower tab at `tab` (Bills, Month by category, Payees), reached by a click.
fn spending(tab: usize) -> Runtime<App> {
    let mut rt = runtime(App::scene(demo_more::tagged(), Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 3);
    lower_tab(&mut rt, tab);
    rt
}

fn click(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.scroll_center_in_instant("expenses/page", key));
    frames(rt, 3);
    rt.click(key);
    frames(rt, 3);
}

fn lower_tab(rt: &mut Runtime<App>, tab: usize) {
    click(rt, ["expenses/lower-tabs/segment0", "expenses/lower-tabs/segment1", "expenses/lower-tabs/segment2"][tab]);
    let ui = &rt.state.expenses;
    assert_eq!((ui.lower == super::Lower::Grid, ui.lower == super::Lower::Payees), (tab == 1, tab == 2), "tab {tab} was clicked");
}

fn menu_open(rt: &Runtime<App>) -> bool {
    assert_eq!(rt.find(PICK).is_some(), rt.state.expenses.tags_menu, "the menu is drawn when its flag is set, and only then");
    rt.state.expenses.tags_menu
}

/// Bills is clicked and shows its list, with no menu over it.
fn bills_has_no_menu(rt: &mut Runtime<App>) {
    assert!(!rt.state.expenses.tags_menu, "no control, so no open menu");
    lower_tab(rt, 0);
    assert!(rt.find(TRIGGER).is_some() && !menu_open(rt), "the menu stays shut on Bills");
}

#[test]
fn unticking_the_last_tag_on_payees_shuts_the_menu() {
    let mut rt = spending(0);
    click(&mut rt, TRIGGER);
    rt.click(PICK);
    frames(&mut rt, 3);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    lower_tab(&mut rt, 2);
    // One tag chosen: the control is above the figures. Unticking it takes the control away.
    click(&mut rt, TRIGGER);
    assert!(menu_open(&rt));
    rt.click(PICK);
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.tags.is_active() && rt.find(TRIGGER).is_none());
    bills_has_no_menu(&mut rt);
}

#[test]
fn unticking_the_last_tag_on_bills_and_the_grid_leaves_the_menu_open() {
    for tab in [0, 1] {
        let mut rt = spending(tab);
        click(&mut rt, TRIGGER);
        for active in [true, false, true] {
            rt.click(PICK);
            frames(&mut rt, 3);
            assert_eq!(rt.state.expenses.tags.is_active(), active);
            assert!(menu_open(&rt), "tab {tab}: ticking and unticking leave the menu open");
        }
    }
}

/// Dates with no bill draw the control above the empty page whatever tab is chosen.
#[test]
fn unticking_the_last_tag_over_dates_with_no_bill_leaves_the_menu_open() {
    let mut rt = spending(2);
    rt.update(|s, _| s.set_expense_year(1999));
    frames(&mut rt, 3);
    rt.click(TRIGGER);
    frames(&mut rt, 3);
    assert!(menu_open_without_tags(&rt));
    rt.update(|s, _| s.toggle_tag_filter("reimbursable"));
    frames(&mut rt, 3);
    rt.click(PICK);
    frames(&mut rt, 3);
    assert!(!rt.state.expenses.tags.is_active() && menu_open_without_tags(&rt));
}

/// Open over dates with no tagged bill: "No tagged bills in 1999" in place of the tags.
fn menu_open_without_tags(rt: &Runtime<App>) -> bool {
    rt.state.expenses.tags_menu && rt.find("expenses/tags-none").is_some()
}

/// Choosing Payees with the menu open: the click outside its rows shuts the menu, and the next one lands.
#[test]
fn choosing_payees_with_the_menu_open_shuts_it() {
    let mut rt = spending(0);
    click(&mut rt, TRIGGER);
    assert!(menu_open(&rt));
    rt.click("expenses/lower-tabs/segment2");
    frames(&mut rt, 30);
    assert!(!rt.state.expenses.tags_menu);
    lower_tab(&mut rt, 2);
    bills_has_no_menu(&mut rt);
}

/// A shortcut works over an open menu. Command-3 ends a drill, which puts Payees back.
#[test]
fn a_shortcut_that_puts_payees_back_shuts_the_menu() {
    let mut rt = spending(2);
    rt.update(|s, _| {
        let category = s.data.bills[0].category;
        s.start_drill(Some(category), Period::year(2026));
    });
    frames(&mut rt, 3);
    click(&mut rt, TRIGGER);
    assert!(menu_open(&rt));
    rt.key(KeyEvent { key: Key::Command('3'), mods: Mods::CMD });
    frames(&mut rt, 3);
    let ui = &rt.state.expenses;
    assert!(ui.drill.is_none() && ui.lower == super::Lower::Payees && ui.view == View::Spending);
    bills_has_no_menu(&mut rt);
}

/// Command-N over the open menu, and the bill it logs is the first of the dates shown.
#[test]
fn logging_the_first_bill_of_the_dates_shown_shuts_the_menu() {
    let mut rt = spending(2);
    let day = crate::model::Date::new(2027, 3, 1).unwrap_or_else(|| panic!("a date"));
    rt.update(move |s, _| s.set_spending_period(Choice::Dates(Period { from: day, to: day })));
    frames(&mut rt, 3);
    rt.click(TRIGGER);
    frames(&mut rt, 3);
    assert!(menu_open_without_tags(&rt));
    rt.key(KeyEvent { key: Key::Command('n'), mods: Mods::CMD });
    frames(&mut rt, 3);
    rt.update(move |s, _| {
        let category = s.data.categories[0].id;
        if let Some(f) = &mut s.expenses.form {
            f.category = Some(category);
            f.amount.set_text("48.50");
            f.date = crate::ui::DateDraft::new(day);
        }
        assert!(s.submit_bill_form().is_some());
    });
    frames(&mut rt, 3);
    assert!(rt.state.expenses.lower == super::Lower::Payees && rt.find("expenses/lower-tabs").is_some());
    bills_has_no_menu(&mut rt);
}
