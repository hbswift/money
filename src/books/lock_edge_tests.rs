//! Encrypted books where things go wrong or happen out of order: a lock while the book can't
//! be saved, a file moved away, a save arriving after the lock, a book left unlocked in the
//! background, a password change that fails, an imported copy, a locked book deleted. Same
//! in-memory Keychain and test clock as `lock_tests.rs`.

use std::time::Duration;

use super::crypt::Envelope;
use super::folder::book_path;
use super::lock::PasswordStep;
use super::lock_tests::{HOUR, books_in, file, launch, opens_with, with_private};
use super::vault::{LockAfter, Vault};
use crate::model::{AccountCategory, Data};
use crate::store::{Job, Reply, Store};
use crate::testutil::{TempDir, frames, settle, trash_of};
use crate::ui::PasswordDraft;

pub(super) const WAIT: Duration = Duration::from_secs(10);

/// Runs `job` on `store` and waits for its replies.
pub(super) fn ask(store: &Store, job: Job) -> Vec<Reply> {
    store.run(job);
    assert!(store.flush(WAIT));
    store.take_replies()
}

pub(super) fn salt_of(dir: &TempDir, name: &str) -> String {
    Envelope::parse(&file(dir, name)).unwrap_or_else(|e| panic!("{e:?}")).salt_id()
}

pub(super) fn unlock(rt: &mut rune::Runtime<crate::app::App>, password: &'static str) {
    rt.update(move |s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = PasswordDraft::holding(password);
        }
        s.submit_unlock();
    });
    settle(rt);
}

/// A folder where the temp file of `name` would go: its saves fail until it is removed.
pub(super) fn block_saves(dir: &TempDir, name: &str) -> std::path::PathBuf {
    let blocker = std::path::PathBuf::from(format!("{}.tmp", book_path(&dir.0, name).display()));
    std::fs::create_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    blocker
}

// ---- A1 ----

#[test]
fn a_book_that_cant_be_saved_isnt_locked_until_it_has_been() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let blocker = block_saves(&dir, "Private");
    // An edit that can't be saved, then Lock now: locking would drop the only copy of it.
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Second", AccountCategory::Cash));
        s.lock_now();
    });
    settle(&mut rt);
    assert!(!rt.state.is_locked(), "the book stays open");
    assert_eq!(rt.state.data.accounts.len(), 2, "with the edit");
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("Couldn't save") && notice.contains("wasn't locked"), "{notice}");
    // Its time runs out: the lock is asked for once, refused, and not asked for every frame.
    let at = rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)).unwrap_or_else(|| panic!("on a timer"));
    vault.set_now(at + 1);
    settle(&mut rt);
    frames(&mut rt, 5);
    assert!(!rt.state.is_locked() && !rt.state.books_busy());
    let mut asked_again = true;
    rt.update(|s, _| asked_again = s.lock_if_time_is_up());
    assert!(!asked_again, "no spinning while the save failure stands");
    assert_eq!(rt.state.data.accounts.len(), 2);
    // The folder in the way goes, and a change is saved: now it locks, with everything in it.
    std::fs::remove_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Third", AccountCategory::Cash));
    });
    frames(&mut rt, 1);
    // The store writes after its pause (and wakes the window, in the app).
    assert!(rt.state.store.as_ref().is_some_and(|s| s.flush(WAIT)));
    settle(&mut rt);
    assert!(rt.state.is_locked(), "locked once the save went through");
    assert_eq!(opens_with(&dir, "Private", "hunter2").map(|d| d.accounts.len()).ok(), Some(3));
    // And the password opens it: nobody is locked out.
    unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked());
    assert_eq!((rt.state.book.as_deref(), rt.state.data.accounts.len()), (Some("Private"), 3));
}

// ---- A2 ----

#[test]
fn lock_now_with_the_file_moved_away_keeps_the_key_and_nothing_is_written_readable() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let outside = TempDir::new("lock-away");
    let mut rt = launch(&dir, Some("Private"), &vault);
    // The file is moved away in Finder while the book is open.
    let path = book_path(&dir.0, "Private");
    std::fs::rename(&path, outside.0.join("Private.json")).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(!rt.state.is_locked(), "there is no file to show a lock screen for: it stays open");
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("couldn't lock") && notice.contains("Private"), "{notice}");
    // The next change writes the book there again: encrypted, under the key that was kept.
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Second", AccountCategory::Cash));
    });
    rt.state.flush();
    let on_disk = String::from_utf8_lossy(&file(&dir, "Private")).into_owned();
    assert!(on_disk.contains("money_encrypted") && !on_disk.contains("Second") && !on_disk.contains("accounts"), "never readable");
    assert_eq!(opens_with(&dir, "Private", "hunter2").map(|d| d.accounts.len()).ok(), Some(2));
    // An export in that state is encrypted too.
    let dest = outside.0.join("copy.json");
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    let copy = std::fs::read(&dest).unwrap_or_else(|e| panic!("{e}"));
    assert!(Envelope::parse(&copy).is_ok_and(|e| e.open("hunter2").is_ok()));
}

// ---- A3, and the store's side of A2 and A4 ----

#[test]
fn a_save_that_arrives_after_the_lock_is_refused_but_doesnt_hold_the_book_shut() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let before = file(&dir, "Private");
    let path = book_path(&dir.0, "Private");
    let store = Store::with_vault(dir.0.clone(), trash_of(&dir.0), vault.clone());
    assert!(matches!(ask(&store, Job::Open { name: "Private".into() }).first(), Some(Reply::Opened { result: Ok(_), .. })), "within its window");
    // The order forced: the lock, then a save for that book, then the right password.
    store.run(Job::Lock { name: "Private".into() });
    store.save(path.clone(), Data::new_file());
    let replies = ask(&store, Job::Unlock { name: "Private".into(), password: super::crypt::Secret::new("hunter2") });
    assert!(replies.iter().any(|r| matches!(r, Reply::Locked { name, .. } if name == "Private")), "{replies:?}");
    assert!(replies.iter().any(|r| matches!(r, Reply::Opened { name, result: Ok(d) } if name == "Private" && d.accounts.len() == 1)), "the password opens it: {replies:?}");
    // The late save was refused and reported, and changed nothing.
    assert!(store.error().is_some_and(|e| e.contains("the book is locked")), "{:?}", store.error());
    assert_eq!(opens_with(&dir, "Private", "hunter2").map(|d| d.accounts.len()).ok(), Some(1));
    assert_ne!(file(&dir, "Private"), Vec::<u8>::new());
    // Locked again, and its file gone from the folder: a save still isn't written (it would
    // be the book in plain text, since no key is held and no file says "encrypted").
    assert!(matches!(ask(&store, Job::Lock { name: "Private".into() }).first(), Some(Reply::Locked { .. })));
    std::fs::remove_file(&path).unwrap_or_else(|e| panic!("{e}"));
    store.save(path.clone(), Data::new_file());
    assert!(store.flush(WAIT));
    assert!(!path.exists(), "nothing readable was written where the encrypted book was");
    assert!(store.error().is_some_and(|e| e.contains("the book is locked")));
    assert!(!before.is_empty());
}

#[test]
fn a_late_save_that_fails_for_a_book_left_behind_doesnt_hold_a_locked_book_shut() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let store = Store::with_vault(dir.0.clone(), trash_of(&dir.0), vault.clone());
    assert!(matches!(ask(&store, Job::Open { name: "Private".into() }).first(), Some(Reply::Opened { result: Ok(_), .. })));
    assert!(matches!(ask(&store, Job::Lock { name: "Private".into() }).first(), Some(Reply::Locked { .. })));
    // Private's lock screen is up. A save for another book, left a moment ago, arrives now
    // and can't be written (a folder is in the way of its file).
    let home = book_path(&dir.0, "Elsewhere");
    std::fs::create_dir_all(home.join("in the way")).unwrap_or_else(|e| panic!("{e}"));
    store.save(home, Data::new_file());
    assert!(store.flush(WAIT));
    assert!(store.error().is_some_and(|e| e.contains("Couldn't save")), "it is reported: {:?}", store.error());
    // The right password still opens the book on screen.
    let replies = ask(&store, Job::Unlock { name: "Private".into(), password: super::crypt::Secret::new("hunter2") });
    assert!(replies.iter().any(|r| matches!(r, Reply::Opened { name, result: Ok(_) } if name == "Private")), "{replies:?}");
}

#[test]
fn the_store_never_drops_the_key_of_the_book_on_screen_but_does_one_left_behind() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let path = book_path(&dir.0, "Private");
    let store = Store::with_vault(dir.0.clone(), trash_of(&dir.0), vault.clone());
    let replies = ask(&store, Job::Open { name: "Private".into() });
    let Some(Reply::Opened { result: Ok(data), .. }) = replies.first() else { panic!("{replies:?}") };
    let listed = |store: &Store| -> Option<bool> {
        ask(store, Job::List).into_iter().find_map(|r| match r {
            Reply::Listed(list) => list.iter().find(|b| b.name == "Private").map(|b| b.summary.is_ok()),
            _ => None,
        })
    };
    // Its time is up while it is on screen: the app locks it, not the store. Until then it
    // is listed, and a save for it is written.
    vault.set_now(t0 + 13 * HOUR);
    assert_eq!(listed(&store), Some(true));
    let mut edited = data.clone();
    edited.add_account("Second", AccountCategory::Cash);
    store.save(path, edited);
    assert!(store.flush(WAIT));
    assert_eq!(store.error(), None);
    assert_eq!(opens_with(&dir, "Private", "hunter2").map(|d| d.accounts.len()).ok(), Some(2));
    // The app moves to another book: now it is one left behind, past its time.
    assert!(matches!(ask(&store, Job::Open { name: "Home".into() }).first(), Some(Reply::Opened { result: Ok(_), .. })));
    assert_eq!(listed(&store), Some(false), "listed as locked");
    let replies = ask(&store, Job::Open { name: "Private".into() });
    assert!(matches!(replies.first(), Some(Reply::Locked { .. })), "{replies:?}");
}

// ---- A4 ----

#[test]
fn a_book_left_in_the_background_asks_again_when_its_time_is_up() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(!rt.state.is_locked());
    let private = |rt: &rune::Runtime<crate::app::App>| super::switcher::entries(&rt.state).into_iter().find(|e| e.name == "Private").unwrap_or_else(|| panic!("listed"));
    let switch = |rt: &mut rune::Runtime<crate::app::App>, name: &'static str| {
        rt.update(move |s, _| s.switch_book(name));
        settle(rt);
    };
    switch(&mut rt, "Home");
    // Back inside the window: it opens, and locks when it would have.
    vault.set_now(t0 + HOUR);
    switch(&mut rt, "Private");
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.security().map(|s| (s.last_active, s.window)), Some((t0, 12 * HOUR)), "the unlock it had, not a new or an endless one");
    assert_eq!(rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)), Some(t0 + 12 * HOUR));
    switch(&mut rt, "Home");
    // Past the window, with Home on screen: the switcher lists it as locked.
    vault.set_now(t0 + 13 * HOUR);
    rt.update(|s, _| s.toggle_switcher());
    settle(&mut rt);
    let e = private(&rt);
    assert!(e.protection == Some(super::switcher::Protection::Locked) && e.net_worth.is_none(), "locked, not counted");
    rt.update(|s, _| s.toggle_switcher());
    switch(&mut rt, "Private");
    assert!(rt.state.is_locked() && rt.state.data.accounts.is_empty(), "switching to it gives the lock screen");
    // Under "every time the app opens" a key lasts the session, wherever the app is.
    rt.update(|s, _| s.set_lock_after(LockAfter::EveryTime));
    unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked());
    switch(&mut rt, "Home");
    vault.set_now(t0 + 500 * HOUR);
    rt.update(|s, _| s.refresh_books());
    settle(&mut rt);
    assert!(private(&rt).protection.is_none());
    switch(&mut rt, "Private");
    assert!(!rt.state.is_locked());
}

// ---- A5 ----

#[test]
fn a_shorter_time_to_lock_sets_the_wake_up_again() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    rt.update(|s, _| s.set_lock_after(LockAfter::Hour1));
    assert_eq!(rt.state.books.lock_wake, Some(t0 + HOUR), "not left waiting for the twelve hours it was set for");
    rt.update(|s, _| s.set_lock_after(LockAfter::EveryTime));
    assert_eq!(rt.state.books.lock_wake, None);
}

// ---- A6 ----

#[test]
fn a_password_change_that_fails_leaves_the_window_and_touch_id_as_they_were() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let id = salt_of(&dir, "Private");
    let mut rt = launch(&dir, Some("Private"), &vault);
    vault.script_fingerprints(&[true]);
    rt.update(|s, _| s.set_touch_id(true));
    settle(&mut rt);
    assert!(vault.touch_id_on(&id));
    let change = |rt: &mut rune::Runtime<crate::app::App>, current: &'static str| {
        rt.update(move |s, _| {
            s.open_password_form(PasswordStep::Change);
            if let Some(f) = &mut s.books.password_form {
                f.current = PasswordDraft::holding(current);
                f.new = PasswordDraft::holding("second");
                f.again = PasswordDraft::holding("second");
            }
            s.submit_password_form();
        });
        settle(rt);
    };
    // A wrong current password an hour in: the unlock window isn't started again.
    vault.set_now(t0 + HOUR);
    change(&mut rt, "wrong");
    assert!(rt.state.books.password_form.as_ref().is_some_and(|f| f.current.error.is_some()));
    assert_eq!(rt.state.security().map(|s| s.last_active), Some(t0));
    let e = Envelope::parse(&file(&dir, "Private")).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(vault.recall(&e).map(|(_, s)| s.last_active), Some(t0), "nor in the Keychain");
    // The right one, but the file can't be rewritten: the password didn't change, so Touch
    // ID and the window are still there.
    let blocker = block_saves(&dir, "Private");
    change(&mut rt, "hunter2");
    assert!(rt.state.books.password_form.as_ref().is_some_and(|f| f.error.as_deref().is_some_and(|e| e.contains("wasn't changed"))));
    assert!(opens_with(&dir, "Private", "hunter2").is_ok() && salt_of(&dir, "Private") == id);
    assert!(vault.touch_id_on(&id), "Touch ID wasn't lost");
    assert_eq!(vault.recall(&e).map(|(_, s)| s.last_active), Some(t0));
    assert_eq!(rt.state.security().map(|s| (s.last_active, s.touch_id)), Some((t0, true)));
    // Once it can be written the change goes through, and the old key's items go.
    std::fs::remove_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    change(&mut rt, "hunter2");
    assert!(rt.state.books.password_form.is_none());
    assert!(opens_with(&dir, "Private", "second").is_ok());
    assert!(!vault.touch_id_on(&id) && vault.recall(&e).is_none());
    // Touch ID went over to the new key with the change.
    assert!(vault.touch_id_on(&salt_of(&dir, "Private")) && rt.state.security().map(|s| s.touch_id) == Some(true));
    assert_eq!(books_in(&dir), ["Home.json", "Private.json"]);
}

// ---- A8 ----

#[test]
fn an_imported_copy_has_a_key_of_its_own_so_locking_it_leaves_the_original_alone() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let outside = TempDir::new("lock-copy");
    let dest = outside.0.join("Copy.json");
    let mut rt = launch(&dir, Some("Private"), &vault);
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    rt.update(|s, _| s.inspect_import(dest.clone()));
    settle(&mut rt);
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.import {
            f.file_password = PasswordDraft::holding("hunter2");
        }
        s.submit_import();
    });
    settle(&mut rt);
    rt.update(|s, _| s.submit_import());
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Copy"));
    assert!(opens_with(&dir, "Copy", "hunter2").is_ok(), "the same password");
    assert_ne!(salt_of(&dir, "Copy"), salt_of(&dir, "Private"), "a salt (and so a key) of its own");
    // "Lock now" on the copy forgets the copy's key on this Mac, not the original's.
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked());
    drop(rt);
    let rt = launch(&dir, Some("Private"), &vault);
    assert!(!rt.state.is_locked(), "the original is still inside its unlock window");
    drop(rt);
    let rt = launch(&dir, Some("Copy"), &vault);
    assert!(rt.state.is_locked());
}

// ---- A9 ----

#[test]
fn deleting_a_locked_book_takes_its_keychain_items_with_it() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let id = salt_of(&dir, "Private");
    let mut rt = launch(&dir, Some("Private"), &vault);
    vault.script_fingerprints(&[true]);
    rt.update(|s, _| s.set_touch_id(true));
    settle(&mut rt);
    drop(rt);
    // Another day: the app opens on Home, and Private is locked (nothing of it in memory).
    vault.set_now(t0 + 30 * HOUR);
    let mut rt = launch(&dir, Some("Home"), &vault);
    assert!(vault.touch_id_on(&id), "its Touch ID key is still in the Keychain");
    rt.update(|s, _| {
        s.open_delete_book("Private");
        s.confirm_delete_book();
    });
    settle(&mut rt);
    assert_eq!(books_in(&dir), ["Home.json"]);
    assert!(!vault.touch_id_on(&id), "and went with the book");
}

// ---- C1, C2 ----

#[test]
fn a_locked_book_reads_locked_in_settings_and_opens_to_its_lock_screen() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    rt.update(|s, _| s.switch_book("Home"));
    settle(&mut rt);
    rt.update(|s, _| s.navigate(crate::app::Route::Settings));
    settle(&mut rt);
    rt.update(|_, tx| tx.scroll_center_in_instant("settings/page", "settings/books/Private"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let row = crate::testutil::node(&tree, "settings/books/Private").unwrap_or_else(|| panic!("listed"));
    assert!(crate::testutil::shows_text(row, "Locked"), "{row}");
    assert!(!crate::testutil::shows_text(&tree, "Can't be read"), "nothing is wrong with it");
    // It has an Open button, which goes to its lock screen.
    rt.click("settings/books/Private/open");
    settle(&mut rt);
    assert_eq!((rt.state.book.as_deref(), rt.state.is_locked()), (Some("Private"), true));
    // Its colour is known without the password: a new book isn't offered the same one, and
    // the Delete dialog shows it among what stays.
    rt.update(|s, _| s.switch_book("Home"));
    settle(&mut rt);
    let private = rt.state.books.list.iter().find(|b| b.name == "Private").and_then(|b| b.color()).unwrap_or_else(|| panic!("a colour"));
    assert_ne!(private, crate::model::BookColor::Blue, "it was given the next colour after Home's");
    rt.update(|s, _| s.open_new_book());
    let offered = rt.state.books.new_book.as_ref().map(|f| f.color);
    assert!(offered != Some(private) && offered != Some(crate::model::BookColor::Blue), "{offered:?}");
}

#[test]
fn a_keychain_that_keeps_the_window_key_is_said_when_the_book_is_locked() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let store = Store::with_vault(dir.0.clone(), trash_of(&dir.0), vault.clone());
    assert!(matches!(ask(&store, Job::Open { name: "Private".into() }).first(), Some(Reply::Opened { result: Ok(_), .. })));
    // "Lock now", well within the window, and the Keychain won't delete its key: the book is
    // locked here, and the app is told that the key is still there.
    vault.refuse_deletes();
    let replies = ask(&store, Job::Lock { name: "Private".into() });
    assert!(matches!(replies.first(), Some(Reply::Locked { .. })), "{replies:?}");
    assert!(replies.iter().any(|r| matches!(r, Reply::KeyKept { name, .. } if name == "Private")), "{replies:?}");
    let mut app = crate::app::App::scene(Data::new_file(), crate::app::Route::Overview);
    for r in replies {
        app.handle_reply(r);
    }
    assert!(app.is_locked());
    assert!(app.notice.as_deref().is_some_and(|n| n.contains("couldn't remove its key from the Keychain")), "{:?}", app.notice);
    // "Locked here" is locked: left for another book and come back to, it asks, though its
    // key is still in the Keychain. Only its password opens it.
    let replies = ask(&store, Job::Open { name: "Private".into() });
    assert!(matches!(replies.first(), Some(Reply::Locked { .. })), "{replies:?}");
    assert!(vault.log().has("it isn't used"));
    let replies = ask(&store, Job::Unlock { name: "Private".into(), password: super::crypt::Secret::new("hunter2") });
    assert!(matches!(replies.first(), Some(Reply::Opened { result: Ok(_), .. })), "{replies:?}");
    // Locked once its time is up: a key that has run out opens nothing, so nothing is said.
    vault.set_now(vault.now() + 13 * HOUR);
    let replies = ask(&store, Job::Lock { name: "Private".into() });
    assert!(matches!(replies.first(), Some(Reply::Locked { .. })), "{replies:?}");
    assert!(!replies.iter().any(|r| matches!(r, Reply::KeyKept { .. })), "{replies:?}");
}
