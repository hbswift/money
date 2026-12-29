//! A book shown locked stays locked until its password or a fingerprint opens it, across a
//! relaunch that carries this Mac's preferences over through their file, as the real app's do.

use rune::{CloseResponse, QuitReason, QuitResponse, Runtime};

use super::lock_edge_tests::{salt_of, unlock};
use super::lock_tests::{HOUR, launch, with_private};
use super::vault::Vault;
use crate::app::App;
use crate::testutil::{TempDir, settle};
use crate::view_prefs::ViewPrefs;

/// Quits, and gives `vault` as the next launch has it: with the blocks read back from the
/// preferences file.
fn quit(mut rt: Box<Runtime<App>>, vault: &Vault, closing_the_window: bool) -> Vault {
    if closing_the_window {
        assert_eq!(rt.request_close(), CloseResponse::Close);
    } else {
        assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Quit);
    }
    rt.state.finish_quit();
    let folder = TempDir::new("stays-locked-prefs");
    let file = folder.0.join("prefs.json");
    rune::prefs::Prefs::at(&file).set("view", &ViewPrefs::capture(&rt.state)).unwrap();
    let saved: ViewPrefs = rune::prefs::Prefs::at(&file).get("view").unwrap();
    vault.clone().with_blocked_windows(&saved.blocked_windows)
}

/// `vault` as a launch with no blocks would have it: what the Keychain alone would open.
fn unblocked(vault: &Vault) -> Vault {
    vault.clone().with_blocked_windows(&[])
}

#[test]
fn a_book_shown_locked_because_its_window_couldnt_be_used_stays_locked_after_a_relaunch() {
    type Session = fn(&Vault) -> Vault;
    let sessions: [Session; 2] = [Vault::without_this_macs_id, Vault::with_unreadable_items];
    for (session, closing_the_window) in sessions.into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let vault = Vault::scripted(false);
        let dir = with_private(&vault);
        let rt = launch(&dir, Some("Private"), &session(&vault));
        assert!(rt.state.is_locked());
        // The window is still running, and its item was kept: only the block stops it.
        let next = quit(rt, &vault, closing_the_window);
        assert!(!launch(&dir, Some("Private"), &unblocked(&vault)).state.is_locked());
        let mut rt = launch(&dir, Some("Private"), &next);
        assert!(rt.state.is_locked(), "it was shown locked, so it asks");
        // However many times it is reopened, or left for another book and come back to.
        rt.update(|s, _| s.switch_book("Home"));
        settle(&mut rt);
        rt.update(|s, _| s.switch_book("Private"));
        settle(&mut rt);
        assert!(rt.state.is_locked());
        let next = quit(rt, &next, closing_the_window);
        let mut rt = launch(&dir, Some("Private"), &next);
        assert!(rt.state.is_locked());
        // Unlocked properly, the window works as before.
        next.set_now(next.now() + HOUR);
        unlock(&mut rt, "hunter2");
        assert!(!rt.state.is_locked());
        let next = quit(rt, &next, closing_the_window);
        assert!(next.blocked_windows().is_empty());
        next.set_now(next.now() + 11 * HOUR);
        let rt = launch(&dir, Some("Private"), &next);
        assert!(!rt.state.is_locked(), "inside its new window");
        let next = quit(rt, &next, closing_the_window);
        next.set_now(next.now() + 2 * HOUR);
        assert!(launch(&dir, Some("Private"), &next).state.is_locked(), "and it runs out");
    }
}

#[test]
fn a_fingerprint_still_opens_a_book_that_was_shown_locked() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    vault.script_fingerprints(&[true]);
    rt.update(|s, _| s.set_touch_id(true));
    settle(&mut rt);
    let next = quit(rt, &vault, false);
    let rt = launch(&dir, Some("Private"), &next.without_this_macs_id());
    assert!(rt.state.is_locked());
    let next = quit(rt, &vault, false);
    // The launch asks for a fingerprint. Without one the book stays locked.
    next.script_fingerprints(&[false, true]);
    let mut rt = launch(&dir, Some("Private"), &next);
    assert!(rt.state.is_locked());
    rt.click("books/lock/touch-id");
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    let next = quit(rt, &next, false);
    assert!(!launch(&dir, Some("Private"), &next).state.is_locked(), "its window started again");
}

#[test]
fn a_book_only_listed_as_protected_keeps_its_remembered_unlock() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    // A session on Home that couldn't have used the window, and never tried to.
    let rt = launch(&dir, Some("Home"), &vault.without_this_macs_id());
    let next = quit(rt, &vault, false);
    assert!(next.blocked_windows().is_empty());
    assert!(!launch(&dir, Some("Private"), &next).state.is_locked());
}

#[test]
fn lock_now_without_this_macs_id_removes_the_window() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let unknown = vault.without_this_macs_id();
    let mut rt = launch(&dir, Some("Private"), &unknown);
    unlock(&mut rt, "hunter2");
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked());
    drop(rt);
    // Even with no preferences carried over: the item itself is gone.
    assert!(launch(&dir, Some("Private"), &unblocked(&vault)).state.is_locked());
}

#[test]
fn a_file_put_back_under_the_lock_screen_is_blocked_by_a_wrong_password() {
    refused_after_being_put_back(|rt| unlock(rt, "hunter3"));
}

#[test]
fn a_file_put_back_under_the_lock_screen_is_blocked_by_a_cancelled_fingerprint() {
    refused_after_being_put_back(|rt| {
        rt.update(|s, _| s.unlock_with_touch_id());
        settle(rt);
        let locked = rt.state.books.locked.as_ref();
        assert!(locked.is_some_and(|l| l.touch_id_note.is_some()), "it was asked for");
    });
}

fn refused_after_being_put_back(refuse: impl Fn(&mut Runtime<App>)) {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    vault.script_fingerprints(&[true]); // the one that turns Touch ID on; none after it
    rt.update(|s, _| s.set_touch_id(true));
    settle(&mut rt);
    quit(rt, &vault, false);
    let file = super::folder::book_path(&dir.0, "Private");
    let remembered = std::fs::read(&file).unwrap();
    // Another file with a password in its place, never unlocked on this Mac.
    let other = with_private(&Vault::scripted(false));
    std::fs::copy(super::folder::book_path(&other.0, "Private"), &file).unwrap();
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
    std::fs::write(&file, remembered).unwrap();
    refuse(&mut rt);
    assert!(rt.state.is_locked());
    let next = quit(rt, &vault, false);
    assert!(!launch(&dir, Some("Private"), &unblocked(&vault)).state.is_locked(), "only the block stops it");
    assert!(launch(&dir, Some("Private"), &next).state.is_locked());
}

/// A copy made in Finder has the same salt, and so the same unlock-window item.
#[test]
fn a_book_locked_beside_its_open_finder_copy_stays_locked_after_a_relaunch() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let books = dir.0.join("Books");
    std::fs::copy(books.join("Private.json"), books.join("Twin.json")).unwrap();
    assert_eq!(salt_of(&dir, "Private"), salt_of(&dir, "Twin"));
    let mut rt = launch(&dir, Some("Private"), &vault);
    rt.update(|s, _| s.switch_book("Twin"));
    settle(&mut rt);
    rt.update(|s, _| s.switch_book("Private"));
    settle(&mut rt);
    rt.update(|s, _| s.lock_now());
    settle(&mut rt);
    assert!(rt.state.is_locked());
    // Using the copy, still open, writes the shared item again.
    rt.update(|s, _| s.switch_book("Twin"));
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    vault.set_now(vault.now() + HOUR);
    rt.state.record_activity();
    let next = quit(rt, &vault, false);
    assert!(!launch(&dir, Some("Private"), &unblocked(&vault)).state.is_locked(), "it was written");
    assert!(launch(&dir, Some("Private"), &next).state.is_locked());
}
