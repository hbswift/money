//! Encrypted books and time: a background book that locked stays locked when the setting is
//! lengthened, a refused lock is asked for again, and which refused saves hold the app in its
//! book. Same in-memory Keychain and test clock as `lock_tests.rs`.

use super::crypt::{Cost, Lock, seal};
use super::folder::{self, book_path};
use super::lock::{LOCK_RETRY, PasswordStep};
use super::lock_edge_tests::{WAIT, ask};
use super::lock_tests::{HOUR, launch, opens_with, with_private};
use super::vault::{LockAfter, Vault};
use crate::app::App;
use crate::model::{BookColor, Data};
use crate::store::{Job, Reply, Store};
use crate::testutil::{TempDir, settle, trash_of};
use crate::ui::PasswordDraft;

fn switch(rt: &mut rune::Runtime<App>, name: &'static str) {
    rt.update(move |s, _| s.switch_book(name));
    settle(rt);
}

fn private_is_listed_locked(rt: &mut rune::Runtime<App>) -> bool {
    rt.update(|s, _| s.refresh_books());
    settle(rt);
    super::switcher::entries(&rt.state).into_iter().find(|e| e.name == "Private").is_some_and(|e| e.protection == Some(super::switcher::Protection::Locked))
}

// ---- R3 ----

#[test]
fn a_plain_book_whose_file_was_replaced_by_an_encrypted_one_keeps_the_app_in_it() {
    let dir = TempDir::new("replaced");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let store = Store::with_vault(dir.0.clone(), trash_of(&dir.0), Vault::scripted(false));
    assert!(matches!(ask(&store, Job::Open { name: "Home".into() }).first(), Some(Reply::Opened { result: Ok(_), .. })));
    // Someone puts an encrypted file where the open, plain Home is.
    let home = book_path(&dir.0, "Home");
    let other = Lock::with_cost("other", Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    let put = seal(&folder::to_bytes(&Data::new_file()).unwrap_or_default(), &other, BookColor::Teal, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&home, &put).unwrap_or_else(|e| panic!("{e}"));
    // An edit to Home can't be saved over it. The app still holds that edit, so it must not
    // be let go of: switching away is refused, as after any failed save.
    let mut edited = Data::new_file();
    edited.settings.currency_symbol = "€".into();
    store.save(home.clone(), edited);
    let replies = ask(&store, Job::Open { name: "Nora".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { name, result: Err(e) }) if name == "Nora" && e.contains("stayed")), "{replies:?}");
    assert!(store.error().is_some_and(|e| e.contains("the book is locked")));
    assert_eq!(std::fs::read(&home).ok(), Some(put), "and the file put there is untouched");
    assert!(!store.flush(WAIT));
}

// ---- R4 ----

#[test]
fn a_background_book_that_locked_stays_locked_when_the_time_is_made_longer_again() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    switch(&mut rt, "Home");
    // Two hours on the time-to-lock is shortened to an hour: Private, in the background, locks.
    vault.set_now(t0 + 2 * HOUR);
    rt.update(|s, _| s.set_lock_after(LockAfter::Hour1));
    assert!(private_is_listed_locked(&mut rt));
    // Back to twelve hours. The book had locked: it asks for its password, here and after a
    // relaunch (its Keychain window went with its key).
    rt.update(|s, _| s.set_lock_after(LockAfter::Hours12));
    assert!(private_is_listed_locked(&mut rt));
    switch(&mut rt, "Private");
    assert!(rt.state.is_locked(), "locked stays locked");
    drop(rt);
    let rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
}

// ---- R5 ----

#[test]
fn a_refused_lock_is_asked_for_again_a_minute_on_and_forgotten_with_a_new_window() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let outside = TempDir::new("lock-retry");
    let (path, away) = (book_path(&dir.0, "Private"), outside.0.join("Private.json"));
    let mut rt = launch(&dir, Some("Private"), &vault);
    // (b) The file is moved away and the book's time runs out: the lock is refused.
    std::fs::rename(&path, &away).unwrap_or_else(|e| panic!("{e}"));
    let at = rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)).unwrap_or_else(|| panic!("on a timer"));
    vault.set_now(at);
    settle(&mut rt);
    assert!(!rt.state.is_locked() && rt.state.books.lock_refused.is_some());
    // The file comes back (in Finder: nothing is written by the app, so nothing wakes it).
    std::fs::rename(&away, &path).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    assert!(!rt.state.is_locked(), "not asked again every frame");
    // A minute after the refusal it is asked again, and the book locks.
    vault.set_now(at + LOCK_RETRY);
    settle(&mut rt);
    assert!(rt.state.is_locked(), "asked again without waiting for a save");

    // (a) Refused again for a moved-away file; then the password is changed, which rewrites
    // the file and starts a new window: the refusal is over, and the book locks on time.
    super::lock_edge_tests::unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked());
    std::fs::rename(&path, &away).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(!rt.state.is_locked() && rt.state.books.lock_refused.is_some());
    rt.update(|s, _| {
        s.open_password_form(PasswordStep::Change);
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("hunter2");
            f.new = PasswordDraft::holding("second");
            f.again = PasswordDraft::holding("second");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(!path.exists(), "a password change cannot revive a missing book");
    assert!(rt.state.books.password_form.as_ref().and_then(|f| f.error.as_ref()).is_some_and(|e| e.contains("outside Money")));
    std::fs::rename(&away, &path).unwrap();
    rt.update(|s, _| s.submit_password_form());
    settle(&mut rt);
    assert!(rt.state.books.password_form.is_none() && opens_with(&dir, "Private", "second").is_ok());
    assert_eq!(rt.state.books.lock_refused, None, "a new window: the old refusal no longer holds the timer");
    let at = rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)).unwrap_or_else(|| panic!("on a timer"));
    vault.set_now(at);
    settle(&mut rt);
    assert!(rt.state.is_locked(), "it locks when its time is up");
}

// ---- S5 ----

#[test]
fn a_timed_lock_that_is_refused_again_doesnt_close_the_switcher() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let outside = TempDir::new("lock-switcher");
    let mut rt = launch(&dir, Some("Private"), &vault);
    std::fs::rename(book_path(&dir.0, "Private"), outside.0.join("Private.json")).unwrap_or_else(|e| panic!("{e}"));
    let at = rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)).unwrap_or_else(|| panic!("on a timer"));
    vault.set_now(at);
    settle(&mut rt);
    assert!(!rt.state.is_locked() && rt.state.books.lock_refused.is_some());
    // The switcher is opened; a minute on the timer asks again (and is refused again).
    rt.update(|s, _| s.toggle_switcher());
    settle(&mut rt);
    assert!(rt.state.books.switcher_open);
    let first = rt.state.books.lock_refused;
    vault.set_now(at + LOCK_RETRY);
    settle(&mut rt);
    assert_ne!(rt.state.books.lock_refused, first, "it was asked again");
    assert!(rt.state.books.switcher_open, "and the menu wasn't closed under the pointer");
    // "Lock now" from the menu does close it.
    rt.update(|s, _| s.lock_now());
    assert!(!rt.state.books.switcher_open);
}

#[test]
fn deleting_the_last_book_leaves_no_lock_to_ask_for() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.books.security.is_some(), "Private is open, inside its window");
    for name in ["Home", "Private"] {
        rt.update(move |s, _| {
            s.open_delete_book(name);
            s.confirm_delete_book();
        });
        settle(&mut rt);
    }
    assert_eq!(rt.state.book, None, "the first-launch screen");
    assert!(rt.state.books.security.is_none(), "nothing of the deleted book's lock is left");
    // Its time comes: there is no book to lock, so nothing is asked of the store.
    vault.set_now(t0 + 13 * HOUR);
    rt.update(|s, _| s.notice = None);
    for _ in 0..5 {
        rt.frame(0.0);
        settle(&mut rt);
    }
    assert!(!rt.state.lock_if_time_is_up());
    assert_eq!(rt.state.notice, None, "{:?}", rt.state.notice);
    assert!(rt.state.books.unopenable.is_empty(), "{:?}", rt.state.books.unopenable);
    assert!(!rt.state.books_busy());
}

#[test]
fn a_rename_dialog_left_open_goes_when_the_book_locks() {
    // Left open, it would rename the file under the lock screen, which would then ask for
    // the book by its old name.
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    let name = app.book_name().to_owned();
    app.open_rename_book(&name);
    assert!(app.books.rename.is_some());
    app.handle_reply(Reply::Locked { name, color: BookColor::default(), icon: Default::default(), touch_id: false });
    assert!(app.is_locked());
    assert!(app.books.rename.is_none());
}

#[test]
fn an_import_preview_left_open_goes_when_the_book_locks() {
    // It may show what an encrypted file holds, and it carries the password typed for it.
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    let name = app.book_name().to_owned();
    let mut preview = crate::books::forms::ImportBook::new("/tmp/Export.json".into(), "Export".into());
    preview.file_password = crate::ui::PasswordDraft::holding("hunter2");
    app.books.import = Some(preview);
    app.handle_reply(Reply::Locked { name, color: BookColor::default(), icon: Default::default(), touch_id: false });
    assert!(app.is_locked());
    assert!(app.books.import.is_none());
    // The file's late answer finds no preview and opens none.
    app.import_inspected("/tmp/Export.json".into(), Err(crate::books::folder::ReadError::NotMoney));
    assert!(app.books.import.is_none());
}

#[test]
fn a_shorter_time_locks_a_background_book_though_it_is_made_longer_again_at_once() {
    // Both changes in one visit to Settings, with nothing in between that lists the folder.
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    switch(&mut rt, "Home");
    vault.set_now(t0 + 2 * HOUR);
    rt.update(|s, _| {
        s.set_lock_after(LockAfter::Hour1);
        s.set_lock_after(LockAfter::Hours12);
    });
    settle(&mut rt);
    switch(&mut rt, "Private");
    assert!(rt.state.is_locked(), "locked stays locked");
}

#[test]
fn a_file_picked_after_the_book_locked_opens_no_preview() {
    let app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    let name = app.book_name().to_owned();
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    rt.update(|s, tx| s.open_import(tx));
    crate::testutil::frames(&mut rt, 2);
    rt.update(move |s, _| s.handle_reply(Reply::Locked { name, color: BookColor::default(), icon: Default::default(), touch_id: false }));
    rt.resolve_file_dialog(Some("/tmp/Export.json".into())).unwrap_or_else(|e| panic!("{e:?}"));
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.state.is_locked() && rt.state.books.import.is_none());
    // Asked for from the lock screen itself (its switcher offers it), an import goes ahead.
    rt.update(|s, tx| s.open_import(tx));
    crate::testutil::frames(&mut rt, 2);
    rt.resolve_file_dialog(Some("/tmp/Export.json".into())).unwrap_or_else(|e| panic!("{e:?}"));
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.state.is_locked() && rt.state.books.import.is_some());
}

#[test]
fn locking_a_book_clears_cached_plot_data() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    rt.update(|s, _| s.navigate(crate::app::Route::Projections));
    rt.frame(0.0);
    assert_eq!(crate::ui::plot::caches_populated(), (true, true), "Projections populated both plot caches");
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    rt.frame(0.0);
    assert!(rt.state.is_locked());
    assert_eq!(crate::ui::plot::caches_populated(), (false, false), "locking clears both plot caches");
}
