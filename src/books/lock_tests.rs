//! Encrypted books end to end, headlessly: a password set when a book is made, the lock
//! screen, the unlock window across "quitting", Lock now, Touch ID (scripted), changing and
//! removing a password, a damaged file, import and export. The Keychain is an in-memory
//! stand-in and the clock is the test's; nothing here touches the real one.

use rune::{Key, Runtime};

use super::crypt::{Envelope, WrongKey};
use super::folder::{self, book_path};
use super::lock::PasswordStep;
use super::vault::{LockAfter, Vault};
use crate::app::App;
use crate::model::{AccountCategory, Data, Money};
use crate::testutil::{TempDir, frames, node, press, runtime, settle, shows_text, start_with_vault, type_text};
use crate::ui::PasswordDraft;

pub(super) const HOUR: u64 = 3_600;

pub(super) fn launch(dir: &TempDir, last: Option<&str>, vault: &Vault) -> Runtime<App> {
    let mut rt = runtime(start_with_vault(&dir.0, last, vault));
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

/// A folder with a plain "Home" and an encrypted "Private" (password `hunter2`) holding one
/// account, made through the app.
pub(super) fn with_private(vault: &Vault) -> TempDir {
    let dir = TempDir::new("lock");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = launch(&dir, Some("Home"), vault);
    rt.update(|s, _| {
        s.open_new_book();
        if let Some(f) = &mut s.books.new_book {
            f.name.edit = rune::TextEdit::new("Private");
            f.password = PasswordDraft::holding("hunter2");
            f.again = PasswordDraft::holding("hunter2");
        }
        s.submit_new_book();
    });
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Private"));
    rt.update(|s, _| {
        s.edit(|d| {
            let a = d.add_account("Secret stash", AccountCategory::Cash);
            d.record_balance(crate::model::demo::today(), a, Money::from_cents(1_234_500));
        });
        s.answer_touch_id_offer(false);
    });
    rt.state.flush();
    dir
}

/// The file names in the Books folder, sorted.
pub(super) fn books_in(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.0.join("Books")).map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    names.sort();
    names
}

pub(super) fn file(dir: &TempDir, name: &str) -> Vec<u8> {
    std::fs::read(book_path(&dir.0, name)).unwrap_or_else(|e| panic!("{e}"))
}

pub(super) fn opens_with(dir: &TempDir, name: &str, password: &str) -> Result<Data, WrongKey> {
    let e = Envelope::parse(&file(dir, name)).unwrap_or_else(|e| panic!("not an intact envelope: {e:?}"));
    e.open(password).map(|(plain, _)| folder::parse(&plain).unwrap_or_else(|e| panic!("{e:?}")))
}

#[test]
fn a_book_made_with_a_password_is_encrypted_on_disk_and_every_save_stays_so() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let on_disk = String::from_utf8_lossy(&file(&dir, "Private")).into_owned();
    assert!(on_disk.contains("money_encrypted") && !on_disk.contains("Secret stash") && !on_disk.contains("accounts"), "nothing readable");
    let d = opens_with(&dir, "Private", "hunter2").unwrap_or_else(|_| panic!("its password opens it"));
    assert_eq!(d.accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Secret stash"], "the edit was saved, encrypted");
    assert_eq!(opens_with(&dir, "Private", "hunter3").err(), Some(WrongKey));
    // The book without a password is a plain file, as before.
    assert!(folder::read(&book_path(&dir.0, "Home")).is_ok());
    // No temp file or readable copy is left beside it.
    assert_eq!(books_in(&dir), ["Home.json", "Private.json"]);
}

#[test]
fn it_opens_without_asking_within_the_set_time_and_asks_again_after() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    // "Quit and reopen" eleven hours later: still unlocked, and Settings says until when.
    vault.set_now(t0 + 11 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.data.accounts.len(), 1);
    assert_eq!(rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)), Some(t0 + 12 * HOUR));
    rt.update(|s, _| s.navigate(crate::app::Route::Settings));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Encrypted. Unlocked on this Mac until"));
    drop(rt);
    // Thirteen hours after the unlock: locked. Nothing of the book is in memory.
    vault.set_now(t0 + 13 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked() && rt.state.data.accounts.is_empty());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Locked") && shows_text(&tree, "A forgotten password cannot be recovered"));
    assert!(node(&tree, "books/lock/touch-id").is_none());
    assert!(crate::menu::dialog_open(&rt.state), "menu commands wait while it's locked");
    // A wrong password: said under the field; the file is untouched and not renamed.
    let before = file(&dir, "Private");
    type_text(&mut rt, "hunter3");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert!(shows_text(&rt.accessibility_json(), "That isn't this book's password."));
    assert_eq!(file(&dir, "Private"), before);
    assert_eq!(books_in(&dir), ["Home.json", "Private.json"], "nothing was set aside");
    // The right one, by keyboard alone: the field still has the focus (select all, type over).
    rt.key(rune::KeyEvent { key: Key::Command('a'), mods: rune::Mods::CMD });
    frames(&mut rt, 1);
    type_text(&mut rt, "hunter2");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.data.accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Secret stash"]);
    assert_eq!(rt.state.security().map(|s| s.unlocked_at), Some(t0 + 13 * HOUR), "a new window starts");
    // Nothing was saved while it was locked: the file changed only if the app edits it.
    assert!(rt.state.saves());
}

#[test]
fn lock_now_needs_the_password_and_the_time_running_out_locks_the_open_book() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(!rt.state.is_locked());
    // An unsaved edit is written (encrypted) before the key is dropped.
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Second", AccountCategory::Cash));
        s.lock_now();
    });
    settle(&mut rt);
    assert!(rt.state.is_locked() && rt.state.data.accounts.is_empty());
    assert_eq!(opens_with(&dir, "Private", "hunter2").map(|d| d.accounts.len()).ok(), Some(2));
    // Even a relaunch within the window asks: Lock now removed the Keychain's key.
    drop(rt);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
    rt.update(|s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = PasswordDraft::holding("hunter2");
        }
        s.submit_unlock();
    });
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    // The set time runs out while the book is open: it asks again at the next frame.
    let at = rt.state.security().and_then(|s| s.locks_at(LockAfter::Hours12)).unwrap_or_else(|| panic!("on a timer"));
    vault.set_now(at - 1);
    frames(&mut rt, 2);
    assert!(!rt.state.is_locked());
    vault.set_now(at);
    settle(&mut rt);
    assert!(rt.state.is_locked(), "locked when its time was up");
    // Switching to the plain book and back: still locked; the other book is unaffected.
    rt.update(|s, _| s.switch_book("Home"));
    settle(&mut rt);
    assert_eq!((rt.state.book.as_deref(), rt.state.is_locked()), (Some("Home"), false));
    rt.update(|s, _| s.switch_book("Private"));
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn shortening_the_setting_locks_at_once_and_every_time_keeps_nothing() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let t0 = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    vault.set_now(t0 + HOUR);
    rt.update(|s, _| s.set_lock_after(LockAfter::Minutes15));
    settle(&mut rt);
    assert!(rt.state.is_locked(), "an hour in, fifteen minutes is already over");
    // "Every time the app opens": unlocked for this run, and nothing kept for the next.
    rt.update(|s, _| {
        s.set_lock_after(LockAfter::EveryTime);
        if let Some(l) = &mut s.books.locked {
            l.password = PasswordDraft::holding("hunter2");
        }
        s.submit_unlock();
    });
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.security().and_then(|s| s.locks_at(LockAfter::EveryTime)), None);
    vault.set_now(t0 + 100 * HOUR);
    frames(&mut rt, 3);
    assert!(!rt.state.is_locked(), "not on a timer while the app runs");
    rt.update(|s, _| s.navigate(crate::app::Route::Settings));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Asks for its password every time the app opens."));
    drop(rt);
    let rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
}

/// Types the password on the lock screen and waits for the book.
fn unlock(rt: &mut Runtime<App>, password: &'static str) {
    rt.update(move |s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = PasswordDraft::holding(password);
        }
        s.submit_unlock();
    });
    settle(rt);
}

/// "Quits" and opens the app again at `now`, carrying this Mac's preferences over (which
/// books the Touch ID offer has been made for), as the real app's do.
fn relaunch(rt: Runtime<App>, dir: &TempDir, vault: &Vault, now: u64) -> Runtime<App> {
    let asked = rt.state.books.touch_id_asked.clone();
    drop(rt);
    vault.set_now(now);
    let mut rt = launch(dir, Some("Private"), vault);
    rt.update(move |s, _| s.books.touch_id_asked = asked);
    rt
}

#[test]
fn touch_id_is_offered_once_and_then_a_fingerprint_opens_the_book() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault); // (the offer made at creation was declined in another "session")
    let t0 = vault.now();
    vault.set_now(t0 + 13 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
    assert!(node(&rt.accessibility_json(), "books/lock/touch-id").is_none(), "not until it's turned on");
    type_text(&mut rt, "hunter2");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    // Straight after the password: the offer, once per book per Mac. It counts as made the
    // moment it is shown, whatever is answered.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Use Touch ID to unlock “Private” on this Mac?"));
    assert_eq!(rt.state.books.touch_id_asked.len(), 1);
    // "Use Touch ID" asks for a fingerprint, and with it given Touch ID is on.
    vault.script_fingerprints(&[true]);
    rt.click("books/touch-id-offer/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(true));
    assert!(rt.state.books.touch_id_offer.is_none() && rt.state.books.touch_id_asked.len() == 1 && rt.state.notice.is_none());
    assert!(!rt.state.books_busy());
    // The time is up again: a fingerprint is asked for instead of the password.
    let mut rt = relaunch(rt, &dir, &vault, t0 + 30 * HOUR);
    assert!(rt.state.is_locked());
    assert!(node(&rt.accessibility_json(), "books/lock/touch-id").is_some());
    vault.script_fingerprints(&[false, true]);
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(rt.state.is_locked(), "no fingerprint, no book");
    assert!(shows_text(&rt.accessibility_json(), "No fingerprint was given. Use the password instead."));
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.data.accounts.len(), 1);
    assert!(rt.state.books.touch_id_offer.is_none(), "not offered twice");
    // Turning it on sticks: after Lock now a fingerprint still opens the book, and the
    // password does too, with no offer.
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert!(node(&rt.accessibility_json(), "books/lock/touch-id").is_some(), "Lock now leaves Touch ID on");
    vault.script_fingerprints(&[true]);
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(!rt.state.is_locked() && rt.state.security().map(|s| s.touch_id) == Some(true));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked() && rt.state.books.touch_id_offer.is_none());
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(true), "still on after the password opened it");
}

#[test]
fn the_touch_id_offer_never_comes_back_whatever_was_answered() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let t0 = vault.now();
    vault.set_now(t0 + 13 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    unlock(&mut rt, "hunter2");
    assert!(rt.state.books.touch_id_offer.is_some());
    // "Not now".
    rt.click("books/touch-id-offer/cancel");
    settle(&mut rt);
    assert!(rt.state.books.touch_id_offer.is_none());
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(false), "declined");
    // Not after Lock now and the password…
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked() && node(&rt.accessibility_json(), "books/lock/touch-id").is_none());
    unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked() && rt.state.books.touch_id_offer.is_none(), "Lock now doesn't bring the offer back");
    // …not after quitting, when the time is up…
    let mut rt = relaunch(rt, &dir, &vault, t0 + 60 * HOUR);
    unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked() && rt.state.books.touch_id_offer.is_none());
    // …and not after the password is changed (the same book under a new key).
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
    assert!(rt.state.books.password_form.is_none() && opens_with(&dir, "Private", "second").is_ok());
    assert!(rt.state.books.touch_id_offer.is_none() && rt.state.books.touch_id_asked.len() == 2, "settled for the new key too");
    // Settings has the switch: on asks for a fingerprint, and says why when it stays off.
    rt.update(|s, _| s.navigate(crate::app::Route::Settings));
    settle(&mut rt);
    let tree = rt.accessibility_json();
    let switch = node(&tree, "settings/touch-id").unwrap_or_else(|| panic!("the Touch ID switch"));
    assert!(!crate::testutil::has_state(switch, "checked"), "{switch}");
    rt.click("settings/touch-id");
    settle(&mut rt);
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(false), "no fingerprint was given");
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("Touch ID wasn't turned on for “Private”: no fingerprint was given"), "{notice}");
    assert!(shows_text(&rt.accessibility_json(), "Touch ID wasn't turned on"), "said on screen");
    rt.update(|s, tx| s.dismiss_notice(tx));
    vault.script_fingerprints(&[true]);
    rt.click("settings/touch-id");
    settle(&mut rt);
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(true));
    assert!(rt.state.notice.is_none() && !rt.state.books_busy());
    // A changed password keeps Touch ID on, under the new key.
    rt.update(|s, _| {
        s.open_password_form(PasswordStep::Change);
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("second");
            f.new = PasswordDraft::holding("third");
            f.again = PasswordDraft::holding("third");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(opens_with(&dir, "Private", "third").is_ok());
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(true), "Touch ID stays on through a change of password");
    // Off in Settings: the key for it is gone, and Lock now shows no fingerprint button.
    rt.click("settings/touch-id");
    settle(&mut rt);
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(false));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked() && node(&rt.accessibility_json(), "books/lock/touch-id").is_none());
}

#[test]
fn an_offer_accepted_that_cant_be_carried_out_says_why_once_and_isnt_repeated() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let t0 = vault.now();
    vault.set_now(t0 + 13 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    unlock(&mut rt, "hunter2");
    assert!(rt.state.books.touch_id_offer.is_some());
    // "Use Touch ID", and then no fingerprint (the sheet was cancelled).
    rt.click("books/touch-id-offer/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(false));
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Touch ID wasn't turned on for “Private”:") && notice.contains("Settings"), "{notice}");
    rt.update(|s, tx| s.dismiss_notice(tx));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    unlock(&mut rt, "hunter2");
    assert!(rt.state.books.touch_id_offer.is_none() && rt.state.notice.is_none(), "neither the offer nor the complaint again");
    // The log says what happened.
    let log = rt.state.log.recent_text();
    assert!(log.contains("turn Touch ID on for “Private”") && log.contains("Touch ID on for “Private”: failed: no fingerprint was given"), "{log}");
    // A Mac without Touch ID is never offered it, and Settings says so.
    let plain = Vault::scripted(false);
    let dir = with_private(&plain);
    plain.set_now(plain.now() + 13 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &plain);
    unlock(&mut rt, "hunter2");
    assert!(rt.state.books.touch_id_offer.is_none() && rt.state.books.touch_id_asked.is_empty());
    rt.update(|s, _| s.navigate(crate::app::Route::Settings));
    settle(&mut rt);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "settings/touch-id").is_none() && shows_text(&tree, "Touch ID isn't available on this Mac."));
}

#[test]
fn a_password_is_set_changed_and_removed_in_settings() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Home"), &vault);
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Checking", AccountCategory::Cash));
        s.navigate(crate::app::Route::Settings);
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "None: the file isn't encrypted."));
    // Set: typed twice; a mismatch is refused under the second field.
    rt.click("settings/set-password");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "A forgotten password cannot be recovered"));
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.password_form {
            f.new = PasswordDraft::holding("first");
            f.again = PasswordDraft::holding("frist");
        }
        s.submit_password_form();
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "The two passwords are not the same."));
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.password_form {
            f.again = PasswordDraft::holding("first");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(rt.state.books.password_form.is_none() && rt.state.security().is_some());
    assert_eq!(opens_with(&dir, "Home", "first").map(|d| d.accounts.len()).ok(), Some(1), "the unsaved edit went in with it");
    assert_eq!(books_in(&dir), ["Home.json", "Private.json"], "no readable copy left behind");
    let old_salt = rt.state.security().map(|s| s.id.clone());
    // Change: the current password must be right; the dialog warns about older copies.
    rt.update(|s, _| s.open_password_form(PasswordStep::Change));
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "still open with the old password"));
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("wrong");
            f.new = PasswordDraft::holding("second");
            f.again = PasswordDraft::holding("second");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(rt.state.books.password_form.is_some());
    assert!(shows_text(&rt.accessibility_json(), "That isn't this book's password."));
    assert!(opens_with(&dir, "Home", "first").is_ok(), "nothing changed");
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("first");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(opens_with(&dir, "Home", "second").is_ok() && opens_with(&dir, "Home", "first").is_err());
    assert_ne!(rt.state.security().map(|s| s.id.clone()), old_salt, "a new salt and key: the old Keychain items open nothing");
    // The book stays open and keeps saving under the new key.
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Savings", AccountCategory::Cash));
    });
    rt.state.flush();
    assert_eq!(opens_with(&dir, "Home", "second").map(|d| d.accounts.len()).ok(), Some(2));
    // Remove: the file is readable again, and the app says what that means first.
    rt.update(|s, _| s.open_password_form(PasswordStep::Remove));
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "anyone who can read the file can read the book"));
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("second");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(rt.state.security().is_none());
    assert_eq!(folder::read(&book_path(&dir.0, "Home")).map(|d| d.accounts.len()).ok(), Some(2));
}

#[test]
fn a_damaged_encrypted_book_is_kept_aside_and_never_called_a_wrong_password() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let path = book_path(&dir.0, "Private");
    let mut bytes = file(&dir, "Private");
    let cut = bytes.len() - 200;
    bytes.truncate(cut);
    std::fs::write(&path, &bytes).unwrap_or_else(|e| panic!("{e}"));
    let rt = launch(&dir, Some("Private"), &vault);
    // The existing rule: a .corrupt copy, a notice, and another book opens.
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("Private") && notice.contains(".corrupt-"), "{notice}");
    assert!(!notice.to_lowercase().contains("password"));
    let files = books_in(&dir);
    assert!(files.iter().any(|f| f.starts_with("Private.json.corrupt-")) && !files.contains(&"Private.json".to_owned()));

    // Damage found only once the password is given (what is inside isn't a book): the same.
    let dir = with_private(&vault);
    let lock = super::crypt::Lock::with_cost("hunter2", super::crypt::Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    let junk = super::crypt::seal(b"not a book at all", &lock, crate::model::BookColor::Blue, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(book_path(&dir.0, "Private"), junk).unwrap_or_else(|e| panic!("{e}"));
    vault.set_now(vault.now() + 100 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
    rt.update(|s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = PasswordDraft::holding("hunter2");
        }
        s.submit_unlock();
    });
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.book.as_deref(), Some("Home"), "the next book opened");
    assert!(rt.state.notice.clone().unwrap_or_default().contains(".corrupt-"));
}

#[test]
fn an_encrypted_file_is_imported_with_its_password_and_an_export_is_encrypted() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let outside = TempDir::new("lock-out");
    let mut rt = launch(&dir, Some("Private"), &vault);
    // Export: an encrypted copy with the same password.
    let dest = outside.0.join("Private backup.json");
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    let copy = std::fs::read(&dest).unwrap_or_else(|e| panic!("{e}"));
    assert!(!String::from_utf8_lossy(&copy).contains("Secret stash"));
    let e = Envelope::parse(&copy).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(e.open("hunter2").is_ok());
    // Import it: the password is asked for before anything in it is shown.
    rt.update(|s, _| s.inspect_import(dest.clone()));
    settle(&mut rt);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "books/import/file-password").is_some() && !shows_text(&tree, "net worth"));
    assert!(shows_text(&tree, "Will be imported as"), "the name it will get is known from the file's name");
    assert!(rt.state.books.import.as_ref().is_some_and(|f| f.file_locked() && !f.importable()));
    // The button unlocks; with nothing typed it says so.
    rt.click("books/import/submit");
    settle(&mut rt);
    assert!(shows_text(&rt.accessibility_json(), "Enter the file's password."));
    rt.update(|_, tx| tx.focus("books/import/file-password", false));
    type_text(&mut rt, "nope");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(shows_text(&rt.accessibility_json(), "That isn't this file's password."));
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.import {
            f.file_password = PasswordDraft::holding("hunter2");
        }
        s.submit_import();
    });
    settle(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "An encrypted Money file") && shows_text(&tree, "it keeps its password"));
    assert_eq!(rt.state.books.import.as_ref().map(|f| f.name.as_str()), Some("Private backup"));
    std::fs::rename(&dest, outside.0.join("Copy.json")).unwrap_or_else(|e| panic!("{e}"));
    let dest = outside.0.join("Copy.json");
    rt.update(|s, _| {
        s.cancel_import();
        s.inspect_import(dest.clone());
    });
    settle(&mut rt);
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.import {
            f.file_password = PasswordDraft::holding("hunter2");
        }
        s.submit_import();
    });
    settle(&mut rt);
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Copy"));
    assert!(rt.state.security().is_some());
    assert_eq!(opens_with(&dir, "Copy", "hunter2").map(|d| d.accounts.len()).ok(), Some(1), "it kept its own password");
    assert_eq!(std::fs::read(&dest).ok(), Some(copy), "the source is never changed");
}

#[test]
fn a_locked_book_shows_as_locked_in_the_switcher_and_isnt_counted() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    folder::create(&dir.0, "Kids", &crate::model::demo::data()).unwrap_or_else(|e| panic!("{e}"));
    vault.set_now(vault.now() + 100 * HOUR);
    let mut rt = launch(&dir, Some("Home"), &vault);
    rt.update(|s, _| s.refresh_books());
    settle(&mut rt);
    let list = super::switcher::entries(&rt.state);
    let private = list.iter().find(|e| e.name == "Private").unwrap_or_else(|| panic!("listed"));
    assert!(private.locked && private.net_worth.is_none());
    assert_eq!(private.color, crate::model::BookColor::suggest(&[crate::model::BookColor::Blue]), "its colour is readable without the password");
    let (words, total, _) = super::switcher::together(&list).unwrap_or_else(|| panic!("a total"));
    assert_eq!(words, "2 open books together · 1 locked, not counted");
    assert_eq!(total, crate::model::demo::data().current_totals().net_worth);
    rt.update(|s, _| s.toggle_switcher());
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 locked, not counted"), "the total line says what it leaves out");
    assert!(node(&tree, "books/menu/lock").is_none(), "nothing to lock: the open book has no password");
}

/// Whatever the app does, the store never replaces an encrypted file with a readable one: a
/// save for a book whose key it doesn't hold is refused and reported.
#[test]
fn the_store_refuses_to_write_a_locked_book_in_the_clear() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let before = file(&dir, "Private");
    let store = crate::store::Store::with_vault(dir.0.clone(), crate::testutil::trash_of(&dir.0), Vault::scripted(false));
    store.save(book_path(&dir.0, "Private"), Data::new_file());
    assert!(store.flush(std::time::Duration::from_secs(5)));
    assert_eq!(file(&dir, "Private"), before, "untouched");
    assert!(store.error().is_some_and(|e| e.contains("the book is locked")), "{:?}", store.error());
    assert_eq!(books_in(&dir), ["Home.json", "Private.json"]);
}
