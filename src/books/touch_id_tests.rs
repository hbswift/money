//! Touch ID, headless, with a scripted fingerprint sensor: the offer made once per book per
//! Mac and never again, turning it on and off (the offer and Settings' switch), a fingerprint
//! opening the book after the time is up and after "Lock now", and what is said when it
//! can't be turned on.

use rune::{Key, Runtime};

use super::lock::PasswordStep;
use super::lock_tests::{HOUR, launch, opens_with, with_private};
use super::vault::Vault;
use crate::app::App;
use crate::testutil::{TempDir, node, press, settle, shows_text, type_text};
use crate::ui::PasswordDraft;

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
fn relaunch(rt: Box<Runtime<App>>, dir: &TempDir, vault: &Vault, now: u64) -> Box<Runtime<App>> {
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
    // The time is up again: opening the app asks for a fingerprint instead of the password,
    // without a press. None given (the sheet was cancelled): the lock screen, which says so.
    vault.script_fingerprints(&[false]);
    let mut rt = relaunch(rt, &dir, &vault, t0 + 30 * HOUR);
    assert!(rt.state.is_locked(), "no fingerprint, no book");
    assert!(node(&rt.accessibility_json(), "books/lock/touch-id").is_some());
    assert!(shows_text(&rt.accessibility_json(), "No fingerprint was given. Use the password instead."));
    assert!(!rt.state.books_busy());
    // The button asks again.
    vault.script_fingerprints(&[false, true]);
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(rt.state.is_locked());
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.data.accounts.len(), 1);
    assert!(rt.state.books.touch_id_offer.is_none(), "not offered twice");
    // Turning it on sticks: after Lock now a fingerprint still opens the book, and the
    // password does too, with no offer.
    // A book locked while the app is open waits for a press: the fingerprint that would be
    // given isn't asked for.
    vault.script_fingerprints(&[true]);
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked(), "Lock now doesn't ask for a fingerprint the moment it has locked");
    assert!(node(&rt.accessibility_json(), "books/lock/touch-id").is_some(), "Lock now leaves Touch ID on");
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(!rt.state.is_locked() && rt.state.security().map(|s| s.touch_id) == Some(true));
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    unlock(&mut rt, "hunter2");
    assert!(!rt.state.is_locked() && rt.state.books.touch_id_offer.is_none());
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(true), "still on after the password opened it");
}

/// How many times a fingerprint has been asked for to unlock a book, by the log.
fn asked_to_unlock(rt: &Runtime<App>) -> usize {
    rt.state.log.recent_text().matches("[touch-id] asked to unlock").count()
}

#[test]
fn opening_the_app_on_a_locked_book_asks_for_the_fingerprint_itself() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let t0 = vault.now();
    vault.set_now(t0 + 13 * HOUR);
    // Touch ID is off: the app starts on the lock screen and asks for nothing.
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked() && asked_to_unlock(&rt) == 0);
    unlock(&mut rt, "hunter2");
    vault.script_fingerprints(&[true]);
    rt.click("books/touch-id-offer/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(true));
    // Locked, quit, opened again: the fingerprint is asked for without a press, and opens
    // the book.
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked() && asked_to_unlock(&rt) == 0, "not on locking");
    vault.script_fingerprints(&[true]);
    let mut rt = relaunch(rt, &dir, &vault, t0 + 14 * HOUR);
    assert!(!rt.state.is_locked() && !rt.state.books_busy());
    assert_eq!(rt.state.data.accounts.len(), 1);
    assert_eq!(asked_to_unlock(&rt), 1, "{}", rt.state.log.recent_text());
    // Only the screen the app started on: the time running out with the app open locks the
    // book and waits.
    vault.script_fingerprints(&[true]);
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked() && asked_to_unlock(&rt) == 1);
    // And still within its unlock window it opens as before, with no fingerprint at all.
    unlock(&mut rt, "hunter2");
    let rt = relaunch(rt, &dir, &vault, t0 + 15 * HOUR);
    assert!(!rt.state.is_locked() && asked_to_unlock(&rt) == 1, "{}", rt.state.log.recent_text());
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
fn a_new_password_after_removal_keeps_the_offer_answer_but_not_the_fingerprint_key() {
    use crate::view_prefs::ViewPrefs;
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    vault.set_now(vault.now() + 13 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    unlock(&mut rt, "hunter2");
    vault.script_fingerprints(&[true]);
    rt.update(|s, _| s.answer_touch_id_offer(true));
    settle(&mut rt);
    let old = super::lock_edge_tests::salt_of(&dir, "Private");
    assert!(vault.touch_id_on(&old));
    rt.update(|s, _| {
        s.open_password_form(PasswordStep::Remove);
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("hunter2");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(rt.state.security().is_none() && !vault.touch_id_on(&old));
    rt.update(|s, _| {
        s.open_rename_book("Private");
        if let Some(f) = &mut s.books.rename {
            f.name.set_text("Renamed");
        }
        s.submit_rename_book();
    });
    settle(&mut rt);
    let json = serde_json::to_string(&ViewPrefs::capture(&rt.state)).unwrap_or_else(|e| panic!("{e}"));
    drop(rt);
    let prefs: ViewPrefs = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = launch(&dir, prefs.book.as_deref(), &vault);
    rt.update(move |s, _| {
        prefs.apply(s);
        s.open_password_form(PasswordStep::Set);
        if let Some(f) = &mut s.books.password_form {
            f.new = PasswordDraft::holding("new password");
            f.again = PasswordDraft::holding("new password");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    let new = super::lock_edge_tests::salt_of(&dir, "Renamed");
    assert_ne!(old, new);
    assert!(rt.state.books.touch_id_offer.is_none() && rt.state.books.touch_id_asked.contains(&new));
    assert!(rt.state.books.touch_id_asked_plain.is_empty());
    assert_eq!(rt.state.security().map(|s| s.touch_id), Some(false));
}

#[test]
fn a_new_book_at_a_reused_name_gets_its_own_offer() {
    use crate::store::Reply;
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    let name = "Private".to_owned();
    app.books.touch_id_asked_plain.insert(name.clone());
    app.handle_reply(Reply::Trashed { name: name.clone(), result: Ok("Trash/Private.json".into()) });
    assert!(app.books.touch_id_asked_plain.is_empty());
    // Even if the old file disappeared outside Money, creation and import start afresh.
    app.books.touch_id_asked_plain.insert(name.clone());
    app.handle_reply(Reply::Created { name: name.clone(), result: Ok(crate::model::Data::new_file()) });
    app.book_secured(&name, Some(super::vault::Security { id: "new".into(), last_active: 0, window: 0, touch_id: false, can_touch_id: true }));
    assert_eq!(app.books.touch_id_offer.as_deref(), Some("new"));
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
fn turning_touch_id_on_or_off_by_the_switch_settles_the_offer() {
    use super::vault::Security;
    let lock = |touch_id: bool, can_touch_id: bool| Some(Security { id: "salt".into(), last_active: 0, window: 0, touch_id, can_touch_id });
    // Unlocked while no fingerprint could be asked for (the lid shut): no offer was shown
    // and nothing recorded. Touch ID is turned on later by the switch, then off again: the
    // offer must not come up in answer to that.
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    let name = app.book_name().to_owned();
    app.book_secured(&name, lock(false, false));
    assert!(app.books.touch_id_offer.is_none() && app.books.touch_id_asked.is_empty());
    app.set_touch_id(true);
    assert_eq!(app.books.touch_id_asked, ["salt"], "using the switch answers the question");
    app.book_secured(&name, lock(true, true));
    app.set_touch_id(false);
    app.book_secured(&name, lock(false, true));
    assert!(app.books.touch_id_offer.is_none());
    // A book that already has Touch ID on (turned on by an earlier build that kept no
    // record) has had the question answered too.
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    app.book_secured(&name, lock(true, true));
    app.book_secured(&name, lock(false, true));
    assert!(app.books.touch_id_offer.is_none() && app.books.touch_id_asked == ["salt"]);
}

#[test]
fn the_switch_stays_while_touch_id_is_on_though_no_fingerprint_can_be_asked_for() {
    // Turning it off needs no fingerprint, and the switch is the only way to.
    let mut app = App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    let name = app.book_name().to_owned();
    app.book_secured(&name, Some(super::vault::Security { id: "salt".into(), last_active: 0, window: 0, touch_id: true, can_touch_id: false }));
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "settings/touch-id").is_some() && node(&tree, "settings/touch-id-unavailable").is_none());
    rt.update(|s, _| {
        let name = s.book_name().to_owned();
        s.book_secured(&name, Some(super::vault::Security { id: "salt".into(), last_active: 0, window: 0, touch_id: false, can_touch_id: false }));
    });
    crate::testutil::frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "settings/touch-id").is_none() && node(&tree, "settings/touch-id-unavailable").is_some());
}
