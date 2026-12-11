//! The menu commands: each shortcut does what its menu item says, from any screen, and waits
//! while a dialog is open. (The native menu bar itself only exists on a Mac; these drive the
//! same commands through the window's key handler.)

use rune::{Key, KeyEvent, Mods};

use super::{COMMANDS, items};
use crate::app::{App, Route};
#[allow(unused_imports)] // feature-gate: some tests are compiled out with their screens
use crate::model::{Data, demo};
use crate::testutil::{frames, runtime};

fn chord(key: char, shift: bool) -> KeyEvent {
    let mods = if shift { Mods::CMD.union(Mods::SHIFT) } else { Mods::CMD };
    KeyEvent { key: Key::Command(key), mods }
}

fn press(rt: &mut rune::Runtime<App>, key: char) {
    rt.key(chord(key, false));
    frames(rt, 2);
}

#[test]
fn every_command_has_a_menu_item_and_a_parseable_unique_shortcut() {
    let ids: Vec<&str> = COMMANDS.iter().map(|c| c.id).collect();
    for c in COMMANDS {
        assert!(c.shortcut().parse::<rune::Shortcut>().is_ok(), "{}: {}", c.id, c.shortcut());
        assert_eq!(ids.iter().filter(|i| **i == c.id).count(), 1, "{}", c.id);
        let same = COMMANDS.iter().filter(|o| o.key == c.key && o.shift == c.shift && o.ctrl == c.ctrl).count();
        assert_eq!(same, 1, "{} shares its shortcut", c.id);
    }
    // About, then one item per command.
    assert_eq!(items().len(), COMMANDS.len() + 1);
}

#[cfg(all(feature = "networth", feature = "expenses", feature = "projections"))] // feature-gate: remove when screens merge
#[test]
fn number_shortcuts_switch_screens_and_comma_opens_settings() {
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    press(&mut rt, '2');
    assert_eq!(rt.state.route, Route::NetWorth);
    press(&mut rt, '3');
    assert_eq!(rt.state.route, Route::Expenses);
    press(&mut rt, '4');
    assert_eq!(rt.state.route, Route::Projections);
    press(&mut rt, ',');
    assert_eq!(rt.state.route, Route::Settings);
}

#[cfg(feature = "expenses")] // feature-gate: remove when screens merge
#[test]
fn add_bill_works_from_any_screen_with_focus_on_the_category() {
    let mut rt = runtime(App::scene(demo::data(), Route::Projections));
    rt.frame(0.0);
    press(&mut rt, 'n');
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.form.as_ref().is_some_and(|f| f.editing.is_none()), "the Add bill dialog is open");
    frames(&mut rt, 4);
    let focused = crate::testutil::focused_key(&rt);
    assert_eq!(focused.as_deref(), Some("expenses/bill/category-trigger"), "category has focus");
}

#[cfg(feature = "networth")] // feature-gate: remove when screens merge
#[test]
fn update_balances_works_from_any_screen() {
    let mut rt = runtime(App::scene(demo::data(), Route::Expenses));
    rt.frame(0.0);
    press(&mut rt, 'u');
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.as_ref().is_some_and(|f| f.editing.is_none()));

    // With no accounts yet it goes to Net worth, whose empty state says what to do.
    let mut rt = runtime(App::scene(Data::new_file(), Route::Expenses));
    rt.frame(0.0);
    press(&mut rt, 'u');
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.is_none());
}

#[cfg(all(feature = "networth", feature = "expenses"))] // feature-gate: remove when screens merge
#[test]
fn commands_wait_while_a_dialog_is_open() {
    let mut rt = runtime(App::scene(demo::data(), Route::Expenses));
    rt.frame(0.0);
    press(&mut rt, 'n');
    assert!(rt.state.expenses.form.is_some());
    // ⌘U and ⌘2 do nothing under the open dialog: no second dialog, no switch away from it.
    press(&mut rt, 'u');
    press(&mut rt, '2');
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.networth.update.is_none());
    assert!(rt.state.expenses.form.is_some(), "the bill dialog is still open");
}

#[test]
fn sidebar_toggles_from_the_keyboard() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    let open = rt.state.sidebar.is_open();
    rt.key(chord('b', true));
    frames(&mut rt, 2);
    assert_ne!(rt.state.sidebar.is_open(), open);
}
