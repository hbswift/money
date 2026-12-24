//! What stands between "Restart and install" and the installer: typed work, the save, the lock,
//! and every way of quitting that isn't it.

use std::time::{Duration, Instant};

use rune::{QuitReason, QuitResponse};

use super::scenes::offer;
use super::tests::{Bench, Say, help};
use super::*;
use crate::books::folder;
use crate::books::lock_tests::with_private;
use crate::books::vault::Vault;
use crate::exit::Purpose;
use crate::model::{AccountCategory, Data, demo};
use crate::testutil::{TempDir, focused_key, frames, saved, store, type_text};

#[test]
fn an_ordinary_quit_never_installs() {
    for close in [false, true] {
        let mut bench = Bench::offered().ready();
        if close {
            assert_eq!(bench.rt.request_close(), rune::CloseResponse::Close);
        } else {
            assert_eq!(bench.rt.request_quit(QuitReason::User), QuitResponse::Quit);
        }
        assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
        assert_eq!(bench.rt.state.updates.installing, None);
    }
}

#[test]
fn moving_the_app_quits_it_and_installs_nothing() {
    let mut bench = Bench::offered();
    bench.click("updates/button");
    bench.say(Say::Download(Event::Failed(Trouble::WrongPlace)));
    bench.click("updates/button");
    assert!(!bench.rt.state.exit.approved);
    bench.click("updates/dialog/confirm");
    assert!(bench.rt.state.exit.approved);
    assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
}

#[test]
fn quitting_to_move_the_app_waits_for_an_open_bill() {
    let mut bench = Bench::offered();
    bench.click("updates/button");
    bench.say(Say::Download(Event::Failed(Trouble::WrongPlace)));
    bench.rt.update(crate::menu::add_bill);
    frames(&mut bench.rt, 30);
    bench.menu();
    bench.say(Say::Check(Ok(Some(offer()))));
    bench.click("updates/dialog/confirm");
    bench.say(Say::Download(Event::Failed(Trouble::WrongPlace)));
    bench.click("updates/dialog/confirm");
    assert!(bench.shows("Finish or cancel the open bill before quitting Money."));
    assert!(bench.rt.state.expenses.form.is_some());
    assert!(!bench.rt.state.exit.approved);
}

#[test]
fn an_install_that_cant_start_opens_the_window_again() {
    for (why, title, next) in [
        (Trouble::NotWritable, "Money couldn’t install the update", Action::Confirm),
        (Trouble::Lost, "The update didn’t install", Action::Download),
        (Trouble::Replaced, "Money was moved or replaced while it was open", Action::Explain),
    ] {
        let mut bench = Bench::offered().ready();
        bench.click("updates/button");
        bench.click("updates/dialog/confirm");
        bench.say(Say::Install(Err(why)));
        assert!(!bench.handed_over());
        assert!(bench.shows(title), "{title}");
        assert_eq!(bench.phase().action(), Some(next));
        assert_eq!(bench.rt.state.exit.purpose, Purpose::Quit);
        assert!(!bench.rt.state.exit.pending());
        if next == Action::Confirm {
            // Asked again before the next try.
            bench.click("updates/dialog/confirm");
            assert_eq!(bench.asked().iter().filter(|a| *a == "install").count(), 1);
            assert!(bench.shows("Install update 0.2.0 and restart Money?"));
            // Or dismissed, and taken up later from the button.
            bench.click("updates/dialog/confirm");
            bench.say(Say::Install(Err(why)));
            bench.click("updates/dialog/cancel");
            bench.click("updates/button");
            assert!(bench.shows("Install update 0.2.0 and restart Money?"));
        }
    }
}

#[test]
fn an_open_bill_comes_first_and_keeps_its_text() {
    let mut bench = Bench::offered().ready();
    bench.rt.update(crate::menu::add_bill);
    frames(&mut bench.rt, 30);
    bench.rt.update(|_, tx| tx.focus("expenses/bill/amount", false));
    frames(&mut bench.rt, 2);
    let field = focused_key(&bench.rt);
    type_text(&mut bench.rt, "2.99");
    bench.menu();
    bench.click("updates/dialog/confirm");
    assert!(bench.shows("Finish or cancel the open bill before restarting Money."));
    assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
    bench.click("updates/dialog/cancel");
    assert_eq!(focused_key(&bench.rt), field, "back where it was typed");
    assert_eq!(bench.rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "2.99");
    assert_eq!(*bench.phase(), Phase::Ready(offer()));
}

#[test]
fn a_first_book_being_named_comes_first() {
    let mut app = App::scene(Data::new_file(), Route::Overview);
    app.book = None;
    let mut bench = Bench::new(app);
    bench.say(Say::Check(Ok(Some(offer()))));
    assert_eq!((bench.rt.state.updates.strip, bench.rt.state.updates.dialog), (None, None));
    bench.menu();
    // The launch check's offer is checked again before it is shown.
    bench.say(Say::Check(Ok(Some(offer()))));
    bench.click("updates/dialog/confirm");
    bench.say(Say::Download(Event::Staged));
    assert!(bench.shows("You’ll return to this screen."));
    bench.click("updates/dialog/cancel");
    bench.rt.update(|_, tx| tx.focus("first/name", false));
    frames(&mut bench.rt, 2);
    type_text(&mut bench.rt, "Family");
    bench.menu();
    bench.click("updates/dialog/confirm");
    assert!(bench.shows("Finish your edit first"));
    bench.click("updates/dialog/cancel");
    assert_eq!(focused_key(&bench.rt).as_deref(), Some("input"));
    assert!(bench.rt.state.books.first.name.value().contains("Family"));
    assert!(!bench.asked().contains(&"install".to_owned()));
    // Cleared, as it was told to be, it is no longer in the way.
    bench.rt.update(|s, _| s.books.first.name.set_text(""));
    bench.menu();
    bench.click("updates/dialog/confirm");
    assert!(bench.shows("Installing Money 0.2.0…"));
}

#[test]
fn a_password_being_typed_gets_the_rest_of_it() {
    let mut app = App::scene(Data::new_file(), Route::Overview);
    app.book = None;
    app.updates.phase = Phase::Ready(offer());
    let mut bench = Bench::new(app);
    for field in ["first/password", "first/again"] {
        bench.rt.update(move |_, tx| tx.focus(field, false));
        frames(&mut bench.rt, 2);
        type_text(&mut bench.rt, "tulip");
        bench.menu();
        bench.click("updates/dialog/confirm");
        bench.click("updates/dialog/cancel");
        type_text(&mut bench.rt, "-58");
    }
    let first = &bench.rt.state.books.first;
    assert_eq!((first.password.text(), first.again.text()), ("tulip-58", "tulip-58"));
    assert_eq!(first.name.value(), "Home", "none of it where it can be read");
}

#[test]
fn a_new_book_over_the_first_launch_or_a_lock_screen_comes_first() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    vault.set_now(vault.now() + 60 * 60 * 24 * 30);
    let locked = crate::testutil::start_with_vault(&dir.0, Some("Private"), &vault);
    let mut first = App::scene(Data::new_file(), Route::Overview);
    first.book = None;
    for mut app in [locked, first] {
        app.updates.phase = Phase::Ready(offer());
        let mut bench = Bench::new(app);
        crate::testutil::settle(&mut bench.rt);
        bench.rt.update(|s, _| {
            s.books.new_book = Some(crate::books::forms::NewBook::new("Cabin", Default::default()));
        });
        bench.menu();
        bench.click("updates/dialog/confirm");
        assert!(bench.shows("Finish or cancel the open edit before restarting Money."));
        assert!(bench.rt.state.books.new_book.is_some());
        assert!(bench.asked().is_empty());
    }
}

#[test]
fn a_locked_book_stays_locked_and_a_typed_password_comes_first() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    vault.set_now(vault.now() + 60 * 60 * 24 * 30);
    let mut app = crate::testutil::start_with_vault(&dir.0, Some("Private"), &vault);
    app.updates.phase = Phase::Ready(offer());
    let mut bench = Bench::new(app);
    crate::testutil::settle(&mut bench.rt);
    bench.click("updates/button");
    assert!(bench.shows("This book will stay locked."));
    bench.click("updates/dialog/cancel");
    bench.rt.update(|_, tx| tx.focus("books/lock/password", false));
    frames(&mut bench.rt, 2);
    type_text(&mut bench.rt, "hunt");
    bench.click("updates/button");
    bench.click("updates/dialog/confirm");
    assert!(bench.shows("Unlock the book, or clear the password, before restarting Money."));
    assert!(bench.rt.state.is_locked());
}

/// "This book will stay locked" holds although its remembered unlock could be used again.
#[test]
fn a_book_shown_locked_is_still_locked_after_the_restart() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut app = crate::testutil::start_with_vault(&dir.0, Some("Private"), &vault.without_this_macs_id());
    app.updates.phase = Phase::Ready(offer());
    let mut bench = Bench::new(app);
    crate::testutil::settle(&mut bench.rt);
    bench.click("updates/button");
    assert!(bench.shows("This book will stay locked."));
    bench.click("updates/dialog/confirm");
    bench.say(Say::Install(Ok(())));
    assert!(bench.handed_over());
    bench.rt.state.finish_quit();
    let saved = crate::view_prefs::ViewPrefs::capture(&bench.rt.state);
    let next = vault.clone().with_blocked_windows(&saved.blocked_windows);
    assert!(crate::books::lock_tests::launch(&dir, Some("Private"), &next).state.is_locked());
}

#[test]
fn a_failed_save_stops_the_restart_until_a_retry_saves() {
    let dir = TempDir::new("update-save");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap();
    let blocker = format!("{}.tmp", folder::book_path(&dir.0, "Home").display());
    let mut bench = Bench::new(App::new(Data::new_file(), Some(store(&dir.0)), demo::today()));
    bench.say(Say::Check(Ok(Some(offer()))));
    let mut bench = bench.ready();
    let fail = |bench: &mut Bench, name: &'static str| {
        std::fs::create_dir(&blocker).unwrap();
        bench.rt.update(move |s, _| { s.edit(|d| d.add_account(name, AccountCategory::Cash)); });
        bench.click("updates/button");
        bench.click("updates/dialog/confirm");
        assert!(bench.shows("Money couldn’t confirm the save"));
        assert!(bench.shows("Quitting this way won’t install the update."));
        assert!(!bench.asked().contains(&"install".to_owned()));
    };
    fail(&mut bench, "First");
    bench.click("exit/failed/cancel");
    assert_eq!((bench.rt.state.exit.purpose, bench.phase()), (Purpose::Quit, &Phase::Ready(offer())));
    std::fs::remove_dir(&blocker).unwrap();
    // Cancelled, the next quit is only a quit.
    frames(&mut bench.rt, 30);
    fail(&mut bench, "Second");
    std::fs::remove_dir(&blocker).unwrap();
    bench.click("exit/failed/submit");
    assert!(bench.shows("Installing Money 0.2.0…"));
    assert!(saved(&dir.0, "Home").accounts.iter().any(|a| a.name == "Second"));
    bench.say(Say::Install(Ok(())));
    assert!(bench.handed_over());
}

#[test]
fn a_recovery_copy_quits_without_installing() {
    let dir = TempDir::new("update-recovery");
    let out = TempDir::new("update-recovered");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap();
    let mut bench = Bench::new(App::new(Data::new_file(), Some(store(&dir.0)), demo::today()));
    bench.say(Say::Check(Ok(Some(offer()))));
    let mut bench = bench.ready();
    std::fs::create_dir(format!("{}.tmp", folder::book_path(&dir.0, "Home").display())).unwrap();
    bench.rt.update(|s, _| { s.edit(|d| d.add_account("Kept", AccountCategory::Cash)); });
    bench.click("updates/button");
    bench.click("updates/dialog/confirm");
    bench.click("exit/failed/secondary");
    bench.rt.resolve_file_dialog(Some(out.0.join("Saved.json"))).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while !bench.rt.state.exit.approved && Instant::now() < until {
        frames(&mut bench.rt, 1);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(bench.rt.state.exit.approved);
    assert_eq!(bench.asked(), ["check", "download 0.2.0"]);
    assert!(!bench.handed_over());
}

#[test]
fn the_next_launch_says_whether_it_took() {
    let scene = || App::scene(demo::data(), Route::Overview);
    let mut updated = Bench::installing(scene(), Some("0.1.0"));
    updated.say(Say::Check(Ok(None)));
    assert!(updated.shows("Money was updated to 0.1.0."));
    assert_eq!(updated.rt.state.updates.installing, None, "said once");
    updated.click("updates/strip/dismiss");
    assert!(!updated.shows("Money was updated to"));

    let mut same = Bench::installing(scene(), Some("0.2.0"));
    same.say(Say::Check(Ok(Some(offer()))));
    assert_eq!(help(&same), "Update 0.2.0 didn’t install. Click to download again.");
    same.click("updates/button");
    assert_eq!(same.asked(), ["check", "download 0.2.0"]);
}
