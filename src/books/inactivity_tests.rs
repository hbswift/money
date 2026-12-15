//! A controlled clock, real disposable files and an in-memory Keychain.

use rune::{PowerEvent, Runtime};
use crate::app::App;
use crate::books::lock::{LOCK_RETRY, PasswordStep};
use crate::books::lock_edge_tests::{block_saves, salt_of, unlock};
use crate::books::lock_tests::{launch, opens_with, with_private};
use crate::books::switcher::{Protection, entries};
use crate::books::vault::{LockAfter, Vault};
use crate::model::AccountCategory;
use crate::testutil::settle;
use crate::ui::PasswordDraft;

fn change_book(rt: &mut Runtime<App>, name: &'static str) {
    rt.update(move |s, _| s.switch_book(name));
    settle(rt);
}

fn protect_home(rt: &mut Runtime<App>) {
    change_book(rt, "Home");
    rt.update(|s, _| {
        s.open_password_form(PasswordStep::Set);
        let f = s.books.password_form.as_mut().unwrap();
        f.new = PasswordDraft::holding("other");
        f.again = PasswordDraft::holding("other");
        s.submit_password_form();
    });
    settle(rt);
    assert!(rt.state.security().is_some());
}

fn power(rt: &mut Runtime<App>, event: PowerEvent) {
    rt.update(move |s, _| s.power_changed(event));
    settle(rt);
}

#[test]
fn activity_survives_quit_but_relaunch_and_autosaves_never_extend_it() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let start = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    let writes = || vault.log().recent_text().matches("wrote the unlock-window item").count();
    let before = writes();
    for minute in 1..=14 {
        vault.set_now(start + minute * 60);
        rt.update(|s, _| assert!(!s.record_activity()));
    }
    vault.set_now(start + 16 * 60);
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Autosave", AccountCategory::Cash));
        s.refresh_books();
    });
    settle(&mut rt);
    assert_eq!(writes(), before);
    assert_eq!(rt.state.books.lock_wake, Some(start + 29 * 60));
    rt.state.flush();
    drop(rt);
    assert_eq!(writes(), before + 1);
    vault.set_now(start + 28 * 60);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.books.lock_wake, Some(start + 29 * 60));
    let log = vault.log().recent_text();
    assert_eq!(log.matches("opened a book with its remembered unlock").count(), 2);
    assert!(!log.contains("hunter2") && !log.contains("Autosave") && !log.contains(&salt_of(&dir, "Private")));
    vault.set_now(start + 29 * 60);
    rt.update(|s, _| assert!(s.record_activity(), "input at the deadline is consumed"));
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert!(vault.log().has("automatic lock after inactivity"));
}

#[test]
fn independent_deadlines_update_the_visible_list_and_relaunch_keeps_only_the_time_left() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let start = vault.now();
    let mut rt = launch(&dir, Some("Private"), &vault);
    vault.set_now(start + 5 * 60);
    rt.update(|s, _| assert!(!s.record_activity()));
    vault.set_now(start + 6 * 60);
    protect_home(&mut rt);
    vault.set_now(start + 19 * 60);
    rt.update(|s, _| assert!(!s.record_activity()));
    change_book(&mut rt, "Private");
    assert_eq!(rt.state.books.lock_wake, Some(start + 20 * 60));
    change_book(&mut rt, "Home");
    assert_eq!(rt.state.books.lock_wake, Some(start + 34 * 60));
    assert_eq!(rt.next_wake().map(|d| d.as_secs()), Some(60), "the earlier background deadline");
    let private = |rt: &Runtime<App>| entries(&rt.state).into_iter().find(|e| e.name == "Private").unwrap();
    assert!(private(&rt).net_worth.is_some());
    vault.set_now(start + 20 * 60);
    settle(&mut rt);
    assert_eq!(private(&rt).protection, Some(Protection::Locked));
    assert!(private(&rt).net_worth.is_none());
    assert!(!rt.state.is_locked());
    drop(rt);
    vault.set_now(start + 32 * 60);
    let mut rt = launch(&dir, Some("Home"), &vault);
    assert_eq!(rt.state.books.lock_wake, Some(start + 34 * 60));
    change_book(&mut rt, "Private");
    assert!(rt.state.is_locked());
}

#[test]
fn changing_from_every_launch_arms_the_current_book_and_cannot_revive_it_after_expiry() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::EveryTime);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    unlock(&mut rt, "hunter2");
    assert_eq!(rt.state.books.lock_wake, None);
    let start = vault.now() + 10_000;
    vault.set_now(start);
    rt.update(|s, _| {
        assert!(!s.record_activity());
        s.set_lock_after(LockAfter::Minutes15);
    });
    settle(&mut rt);
    assert_eq!(rt.state.books.lock_wake, Some(start + 900));
    vault.set_now(start + 600);
    rt.update(|s, _| s.set_lock_after(LockAfter::Hour1));
    settle(&mut rt);
    assert_eq!(rt.state.books.lock_wake, Some(start + 3600));
    drop(rt);
    vault.set_now(start + 1036);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert_eq!(rt.state.books.lock_wake, Some(start + 3600));
    vault.set_now(start + 3600);
    rt.update(|s, _| s.set_lock_after(LockAfter::Week1));
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn screen_lock_revokes_background_and_foreground_windows_but_touch_id_still_works() {
    let vault = Vault::scripted(true);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    protect_home(&mut rt);
    vault.script_fingerprints(&[true, true]);
    rt.update(|s, _| s.set_touch_id(true));
    settle(&mut rt);
    assert!(rt.state.security().is_some_and(|s| s.touch_id));
    rt.update(|s, _| {
        s.power_changed(PowerEvent::ScreenLocked);
        assert!(s.cover_book() && s.record_activity());
    });
    settle(&mut rt);
    power(&mut rt, PowerEvent::ScreenUnlocked);
    assert!(rt.state.is_locked() && rt.state.data.accounts.is_empty());
    assert!(rt.state.books.locked.as_ref().is_some_and(|l| l.touch_id));
    rt.update(|s, _| s.unlock_with_touch_id());
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    change_book(&mut rt, "Private");
    assert!(rt.state.is_locked());
    drop(rt);
    assert!(launch(&dir, Some("Private"), &vault).state.is_locked());
}

#[test]
fn sleep_in_a_plain_book_also_revokes_a_window_never_loaded_this_session() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Home"), &vault);
    vault.refuse_deletes();
    power(&mut rt, PowerEvent::WillSleep);
    power(&mut rt, PowerEvent::DidWake { user: true });
    assert!(!rt.state.is_locked());
    let private = entries(&rt.state).into_iter().find(|e| e.name == "Private").unwrap();
    assert_eq!(private.protection, Some(Protection::Locked));
    let prefs = crate::view_prefs::ViewPrefs::capture(&rt.state);
    assert_ne!(prefs.window_guard, Default::default());
    drop(rt);
    vault.apply_guard(prefs.window_guard);
    assert!(launch(&dir, Some("Private"), &vault).state.is_locked());
}

#[test]
fn sleep_during_an_open_locks_the_result_without_waiting_for_input() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Home"), &vault);
    rt.update(|s, _| {
        s.switch_book("Private");
        s.power_changed(PowerEvent::WillSleep);
        assert!(s.cover_book());
    });
    settle(&mut rt);
    power(&mut rt, PowerEvent::DidWake { user: true });
    assert_eq!(rt.state.book_name(), "Private");
    assert!(rt.state.is_locked() && !rt.state.cover_book());
}

#[test]
fn a_failed_save_on_sleep_retains_edits_and_retries_even_without_an_idle_timer() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    rt.update(|s, _| s.set_lock_after(LockAfter::EveryTime));
    settle(&mut rt);
    let blocker = block_saves(&dir, "Private");
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Retain", AccountCategory::Cash));
        s.power_changed(PowerEvent::WillSleep);
    });
    settle(&mut rt);
    assert!(rt.state.books.lock_refused.is_some() && !rt.state.cover_book());
    assert!(rt.state.notice.as_deref().is_some_and(|n| n.contains("wasn't locked")));
    assert_eq!(rt.state.data.accounts.len(), 2);
    std::fs::remove_dir(blocker).unwrap();
    vault.set_now(vault.now() + LOCK_RETRY);
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert_eq!(opens_with(&dir, "Private", "hunter2").unwrap().accounts.len(), 2);
}

#[test]
fn a_short_policy_cannot_be_undone_for_an_unseen_book_by_choosing_a_longer_one() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Home"), &vault);
    vault.set_now(vault.now() + 3600);
    rt.update(|s, _| {
        s.set_lock_after(LockAfter::Minutes15);
        s.set_lock_after(LockAfter::Hours12);
    });
    settle(&mut rt);
    change_book(&mut rt, "Private");
    assert!(rt.state.is_locked());
    unlock(&mut rt, "hunter2");
    drop(rt);
    assert!(!launch(&dir, Some("Private"), &vault).state.is_locked());
}

#[test]
fn the_fifteen_minute_setting_locks_an_already_open_session_only_book() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::EveryTime);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    unlock(&mut rt, "hunter2");
    rt.update(|s, _| s.set_lock_after(LockAfter::Minutes15));
    settle(&mut rt);
    vault.set_now(vault.now() + 15 * 60);
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn delayed_security_replies_keep_the_current_duration_and_latest_input() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::EveryTime);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    unlock(&mut rt, "hunter2");
    let start = vault.now();
    change_book(&mut rt, "Home");
    rt.update(|s, _| {
        s.switch_book("Private");
        s.set_lock_after(LockAfter::Minutes15);
    });
    settle(&mut rt);
    assert_eq!(rt.state.books.lock_wake, Some(start + 900));
    rt.update(|s, _| {
        s.set_touch_id(false);
        vault.set_now(start + 100);
        assert!(!s.record_activity());
        s.set_lock_after(LockAfter::Hour1);
    });
    settle(&mut rt);
    assert_eq!(rt.state.books.lock_wake, Some(start + 100 + 3600));
    vault.set_now(start + 100 + 3600);
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn a_busy_book_still_has_a_rune_wake_and_hides_its_contents_at_expiry() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let start = vault.now();
    rt.update(|s, _| s.books.busy = Some(crate::books::Busy::Exporting));
    rt.frame(0.0);
    assert_eq!(rt.next_wake().map(|d| d.as_secs()), Some(900));
    vault.set_now(start + 100);
    rt.update(|s, _| assert!(!s.record_activity()));
    rt.frame(0.0);
    assert_eq!(rt.state.books.lock_wake, Some(start + 1000));
    vault.set_now(start + 1000);
    rt.frame(0.0);
    assert!(rt.state.cover_book() && rt.state.books_busy());
    assert!(rt.find("books/locking").is_some());
    assert_eq!(rt.next_wake(), None);
    rt.update(|s, _| s.books.busy = None);
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn a_failed_idle_lock_still_retries_after_turning_off_the_timer() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let start = vault.now();
    let blocker = block_saves(&dir, "Private");
    rt.update(|s, _| s.edit(|d| { d.add_account("Retain", AccountCategory::Cash); }));
    vault.set_now(start + 900);
    settle(&mut rt);
    assert!(rt.state.books.lock_refused.is_some());
    assert_eq!(rt.next_wake().map(|d| d.as_secs()), Some(LOCK_RETRY));
    vault.set_now(start + 910);
    rt.update(|s, _| {
        s.set_lock_after(LockAfter::EveryTime);
        assert!(!s.record_activity());
    });
    settle(&mut rt);
    assert_eq!(rt.state.security().unwrap().last_active, start);
    std::fs::remove_dir(blocker).unwrap();
    vault.set_now(start + 900 + LOCK_RETRY);
    settle(&mut rt);
    assert!(rt.state.is_locked());
    assert_eq!(opens_with(&dir, "Private", "hunter2").unwrap().accounts.len(), 2);
}

#[test]
fn switching_to_a_plain_book_replaces_an_expired_background_balance() {
    use crate::books::lock_edge_tests::ask;
    use crate::store::{Job, Reply};
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    crate::books::folder::create(&dir.0, "Third", &crate::model::Data::new_file()).unwrap();
    let mut rt = launch(&dir, Some("Private"), &vault);
    change_book(&mut rt, "Home");
    let private = |rt: &Runtime<App>| entries(&rt.state).into_iter().find(|e| e.name == "Private").unwrap();
    assert!(private(&rt).net_worth.is_some());
    vault.set_now(vault.now() + 900);
    // Let Open win the race with the next frame's background-expiry poll.
    let replies = ask(rt.state.store.as_ref().unwrap(), Job::Open { name: "Third".into() });
    assert!(replies.iter().any(|r| matches!(r, Reply::Listed(_))));
    for reply in replies {
        rt.state.handle_reply(reply);
    }
    assert_eq!(private(&rt).protection, Some(Protection::Locked));
    assert!(private(&rt).net_worth.is_none());
}

#[test]
fn an_open_that_asks_for_authentication_confirms_the_lock_after_leaving() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    vault.set_now(vault.now() + 13 * 3600);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
    change_book(&mut rt, "Home");
    let private = entries(&rt.state).into_iter().find(|e| e.name == "Private").unwrap();
    assert_eq!(private.protection, Some(Protection::Locked));
}

#[test]
fn a_clock_before_the_last_input_expires_a_timed_background_book() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    change_book(&mut rt, "Home");
    assert_eq!(rt.next_wake().map(|d| d.as_secs()), Some(12 * 3600));
    vault.set_now(vault.now() - 1);
    settle(&mut rt);
    let private = entries(&rt.state).into_iter().find(|e| e.name == "Private").unwrap();
    assert_eq!(private.protection, Some(Protection::Locked));
    change_book(&mut rt, "Private");
    assert!(rt.state.is_locked());
}

#[test]
fn a_duration_change_before_the_open_reply_cannot_hide_an_expiry() {
    use crate::books::lock_edge_tests::WAIT;
    for (initial, change_at, policies, locked) in [
        (LockAfter::Minutes15, 900, vec![LockAfter::EveryTime], true),
        (LockAfter::Minutes15, 900, vec![LockAfter::Hours12], true),
        (LockAfter::Hour1, 900, vec![LockAfter::Minutes15, LockAfter::Hour1], true),
        (LockAfter::Minutes15, 899, vec![LockAfter::Hour1], false),
    ] {
        let vault = Vault::scripted(false);
        vault.set_policy(initial);
        let dir = with_private(&vault);
        let start = vault.now();
        let mut rt = launch(&dir, Some("Home"), &vault);
        vault.set_now(start + 899);
        rt.update(|s, _| {
            s.switch_book("Private");
            // The worker has opened Private, but the app is still showing Home.
            assert!(s.store.as_ref().unwrap().flush(WAIT));
            vault.set_now(start + change_at);
            for policy in policies {
                s.set_lock_after(policy);
            }
            vault.set_now(start + 901);
        });
        settle(&mut rt);
        assert_eq!(rt.state.book_name(), "Private");
        assert_eq!(rt.state.is_locked(), locked);
        assert!(rt.state.books.pending_durations.is_empty());
        if !locked {
            assert_eq!(rt.state.books.lock_wake, Some(start + 3600));
        }
    }
}
