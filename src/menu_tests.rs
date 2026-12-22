//! The menu commands: each shortcut does what its menu item says, from any screen, and waits
//! while a dialog is open. (The native menu bar itself only exists on a Mac; these drive the
//! same commands through the window's key handler.)

use rune::{Key, KeyEvent, Mods};

use super::{COMMANDS, items};
use crate::app::{App, Route};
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
        assert_eq!(ids.iter().filter(|i| **i == c.id).count(), 1, "{}", c.id);
        if c.key == super::NO_KEY {
            assert!(c.shortcut().is_empty(), "{}", c.id);
            continue;
        }
        assert!(c.shortcut().parse::<rune::Shortcut>().is_ok(), "{}: {}", c.id, c.shortcut());
        let same = COMMANDS.iter().filter(|o| o.key == c.key && o.shift == c.shift && o.ctrl == c.ctrl).count();
        assert_eq!(same, 1, "{} shares its shortcut", c.id);
    }
    // About, then one item per command.
    assert_eq!(items().len(), COMMANDS.len() + 1);
}

#[test]
fn about_gives_the_version_and_a_build_number() {
    let (version, build) = super::about_version();
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
    assert!(!build.is_empty() && build.bytes().all(|b| b.is_ascii_digit()), "{build}");
    assert_eq!(super::build_number("96"), "96");
    assert_eq!(super::build_number(" 96\n"), "96");
    // Never empty (AppKit would then leave the brackets out) and never words.
    assert_eq!(super::build_number(""), "0");
    assert_eq!(super::build_number("unknown"), "0");
    assert_eq!(super::build_number("9a"), "0");
}

#[test]
fn number_shortcuts_switch_screens_and_comma_opens_settings() {
    let mut rt = runtime(App::scene(demo::data(), Route::Settings));
    rt.frame(0.0);
    press(&mut rt, '2');
    assert_eq!(rt.state.route, Route::NetWorth);
    press(&mut rt, '3');
    assert_eq!(rt.state.route, Route::Expenses);
    press(&mut rt, '4');
    assert_eq!(rt.state.route, Route::CashFlow);
    press(&mut rt, '5');
    assert_eq!(rt.state.route, Route::Projections);
    press(&mut rt, '7');
    assert_eq!(rt.state.route, Route::Retirement);
    press(&mut rt, ',');
    assert_eq!(rt.state.route, Route::Settings);
}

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

#[test]
fn the_book_commands_open_their_dialogs_and_wait_for_them() {
    let mut rt = runtime(crate::books::scenes::family(Route::NetWorth));
    rt.frame(0.0);
    let run = |rt: &mut rune::Runtime<App>, id: &str| {
        let id = id.to_owned();
        rt.update(move |s, tx| {
            if let Some(c) = COMMANDS.iter().find(|c| c.id == id) {
                super::run(s, c, tx);
            }
        });
        frames(rt, 2);
    };
    run(&mut rt, "new-book");
    assert!(rt.state.books.new_book.is_some(), "New Book… opens the dialog");
    // While it's open, other commands wait.
    press(&mut rt, '3');
    assert_eq!(rt.state.route, Route::NetWorth);
    rt.update(|s, _| s.books.new_book = None);
    frames(&mut rt, 1);
    run(&mut rt, "manage-books");
    assert_eq!(rt.state.route, Route::Settings, "Manage Books… is Settings");
    // With no book (the first-launch screen) the other commands wait too.
    rt.update(|s, _| s.book = None);
    frames(&mut rt, 1);
    press(&mut rt, '2');
    assert_eq!(rt.state.route, Route::Settings);
}


#[test]
fn shift_command_l_locks_a_book_with_a_password_and_does_nothing_without_one() {
    use crate::books::lock_tests::{launch, with_private};
    use crate::testutil::settle;
    let vault = crate::books::vault::Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(!rt.state.is_locked());
    // Not while a dialog is open, like the menu item.
    rt.update(|s, _| s.open_add_account());
    frames(&mut rt, 2);
    rt.key(chord('l', true));
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    rt.update(|s, _| s.cancel_add_account());
    rt.key(chord('l', true));
    settle(&mut rt);
    assert!(rt.state.is_locked());
    let mut rt = launch(&dir, Some("Home"), &vault);
    let route = rt.state.route;
    rt.key(chord('l', true));
    settle(&mut rt);
    assert!(!rt.state.is_locked() && rt.state.book.as_deref() == Some("Home"));
    assert_eq!((rt.state.route, rt.state.notice.clone()), (route, None));
}
