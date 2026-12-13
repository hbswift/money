//! A newer Money's book on screen: nothing in it can appear to change (`ui::edits`).

use rune::{Key, KeyEvent, Mods};

use crate::app::{App, Route};
use crate::model::{AccountCategory, BookColor, LEVEL, demo_more};
use crate::testutil::{frames, has_state, node, runtime, shows_text};

/// The demo couple's Pay page (a section's "Add bonus" on the page itself), saved by a newer
/// Money.
fn newer(route: Route) -> App {
    let mut d = demo_more::paid();
    d.level = LEVEL + 1;
    App::scene(d, route)
}

#[test]
fn page_buttons_and_dialogs_are_off_and_say_why() {
    let mut rt = runtime(newer(Route::Pay));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let add = node(&tree, "pay/bonuses/add").unwrap_or_else(|| panic!("no Add bonus: {tree}"));
    assert!(has_state(add, "disabled"), "{add}");
    // The toolbar's actions are gone.
    assert!(node(&tree, "pay/add-line").is_none());
    // A dialog reached anyway (a row's edit) can't be submitted, and says why.
    rt.update(|s, _| s.open_add_bonus());
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, crate::ui::edits::WHY), "{tree}");
    let submit = node(&tree, "pay/bonus-form/submit").unwrap_or_else(|| panic!("no submit: {tree}"));
    assert!(has_state(submit, "disabled"), "{submit}");
}

#[test]
fn settings_choices_that_change_the_book_are_off() {
    let mut rt = runtime(newer(Route::Settings));
    frames(&mut rt, 2);
    let colour = rt.state.data.settings.color;
    rt.click("settings/color/violet");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.settings.color, colour);
    let tree = rt.accessibility_json();
    let violet = node(&tree, "settings/color/violet").unwrap_or_else(|| panic!("no swatch: {tree}"));
    assert!(has_state(violet, "disabled"), "{violet}");
    assert!(rt.state.data.settings.color != BookColor::Violet || colour == BookColor::Violet);
}

#[test]
fn menu_commands_and_shortcuts_open_no_form_and_edits_change_nothing() {
    let mut rt = runtime(newer(Route::Overview));
    frames(&mut rt, 2);
    let bills = rt.state.data.bills.len();
    // ⌘N (Add Bill…) and ⇧⌘N (Add Account…): the screen, no form.
    rt.key(KeyEvent { key: Key::Command('n'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.form.is_none());
    rt.update(|s, tx| crate::menu::add_account(s, tx));
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none());
    // The backstop: an edit made anyway changes nothing that is shown.
    let accounts = rt.state.data.accounts.len();
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Nope", AccountCategory::Cash));
    });
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.accounts.len(), accounts);
    assert_eq!(rt.state.data.bills.len(), bills);
    assert!(!rt.state.is_dirty());
}
