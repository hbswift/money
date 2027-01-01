//! One inactivity clock per protected book. The foreground book belongs to the app until
//! its save succeeds. The store can drop a background key as soon as its deadline passes.

use rune::{PowerEvent, Tx, WakeKey};
use std::time::Duration;

use super::Busy;
use super::lock::LOCK_RETRY;
use super::vault::LockAfter;
use crate::app::App;
use crate::store::Job;

const BOOK_TIMER: WakeKey = WakeKey::new(1);

impl App {
    /// True means the input must not reach the old page. The first input after expiry
    /// cannot buy more time, even if the timer wake hasn't run yet.
    pub fn record_activity(&mut self) -> bool {
        if self.exit.pending() {
            // Keep the recovery dialog operable on the very first click
            // after expiry, without counting it as activity in the book.
            self.lock_if_time_is_up();
            return false;
        }
        if self.cover_book() {
            return true;
        }
        let Some(sec) = self.security() else { return false };
        // A failed save needs the owner's attention. Leave the warning and retry intact.
        let now = self.vault_now();
        if self.books.lock_refused.is_some() && (self.books.system_lock || self.books.idle_due || sec.expired(now, self.books.lock_after)) {
            return false;
        }
        if sec.expired(now, self.books.lock_after) {
            self.lock_if_time_is_up();
            return true;
        }
        if sec.last_active == now {
            return false;
        }
        if let Some(sec) = &mut self.books.security {
            sec.last_active = now;
            sec.window = self.books.lock_after.seconds();
            if let Some(store) = &self.store {
                store.activity(sec.id.clone(), now);
            }
        }
        self.arm_lock_timer();
        false
    }

    pub fn cover_book(&self) -> bool {
        self.books.busy == Some(Busy::Locking)
            || self.books.clearing_windows.is_some()
            || ((self.books.system_lock || self.books.idle_due) && self.books.lock_refused.is_none())
            || self.books.locked.as_ref().is_some_and(|l| l.at_launch)
    }

    pub fn lock_now(&mut self) {
        self.books.switcher_open = false;
        // What is under way finishes first, and then it locks as when its time is up.
        if !self.lock_book("Lock now") && self.books_busy() && self.security().is_some() && !self.is_locked() {
            self.books.idle_due = true;
        }
    }

    fn lock_book(&mut self, reason: &str) -> bool {
        if self.book.is_none() || self.security().is_none() || self.is_locked() || self.books_busy() {
            return false;
        }
        self.books.lock_refused = None;
        let name = self.book_name().to_owned();
        let requested = self.send_job(Job::Lock { name }, Busy::Locking);
        if requested {
            self.log.line("lock", reason);
        }
        requested
    }

    /// Cover the book immediately. Invalidate windows even when the active book is
    /// plain, including those left in the Keychain by an earlier run. The worker
    /// receives this after any in-flight unlock and before the next open.
    pub fn power_changed(&mut self, event: PowerEvent) {
        if !matches!(event, PowerEvent::ScreenLocked | PowerEvent::WillSleep | PowerEvent::SessionInactive) {
            return;
        }
        self.books.window_guard.invalidate();
        self.remember_view_now();
        if let Some(store) = &self.store {
            self.books.clearing_windows = Some(self.books.window_guard);
            store.run(Job::SecureSession { guard: self.books.window_guard });
        }
        self.books.system_lock = true;
        self.books.lock_refused = None;
        self.lock_if_time_is_up();
    }

    pub fn lock_if_time_is_up(&mut self) -> bool {
        self.lock_if_due_at(self.vault_now())
    }

    fn lock_if_due_at(&mut self, now: u64) -> bool {
        // Never wait for a slow operation to hide the page. Only the store job must
        // wait, so it runs against the correct book, after any pending save.
        let newly_due = !self.books.idle_due && self.security().is_some_and(|s| s.expired(now, self.books.lock_after));
        self.books.idle_due |= newly_due;
        if self.books_busy() {
            return newly_due;
        }
        if self.security().is_none() {
            self.books.system_lock = false;
            self.books.idle_due = false;
            return false;
        }
        if !self.books.system_lock && !self.books.idle_due {
            return false;
        }
        if let (Some((writes, retry)), Some(store)) = (self.books.lock_refused, &self.store) {
            if store.writes() == writes && now < retry {
                return false;
            }
            return self.lock_book("retry after a refused lock");
        }
        if self.books.system_lock {
            return self.lock_book("automatic lock after Mac lock or sleep");
        }
        self.lock_book("automatic lock after inactivity")
    }

    pub fn lock_was_refused(&mut self, why: String, writes: u64) {
        self.books.busy = None;
        self.books.lock_refused = Some((writes, self.vault_now().saturating_add(LOCK_RETRY)));
        self.notice = Some(why);
    }

    /// Replies arrive in job order. Replay only choices queued after this open,
    /// checking the old deadline before each change. A later choice, including
    /// every launch, cannot bring an expired book back.
    pub(super) fn reconcile_timer(&mut self, security: &mut Option<super::vault::Security>) {
        if let (Some(old), Some(new)) = (self.security(), security.as_mut())
            && old.id == new.id
        {
            // A Touch ID reply can predate input or a duration change. Keep
            // the live clock and any retry.
            new.last_active = old.last_active;
            new.window = old.window;
            return;
        }
        self.books.lock_refused = None;
        self.books.idle_due = false;
        let Some(new) = security else { return };
        let now = self.vault_now();
        for &(at, policy) in &self.books.pending_durations {
            let Some(window) = policy.changed_window(new.last_active, new.window, at, now) else {
                self.books.idle_due = true;
                break;
            };
            new.window = window;
        }
    }

    pub fn arm_lock_timer(&mut self) {
        self.books.lock_wake = self.security().and_then(|s| s.locks_at(self.books.lock_after));
    }

    /// Refresh an already visible switcher or Settings list at background expiry.
    pub fn check_background_locks(&self) {
        if let Some(store) = &self.store
            && store.next_background_lock().is_some_and(|at| self.vault_now() >= at)
        {
            store.run(Job::List);
        }
    }

    /// One replaceable Rune wake, independent of frame frequency. A running operation
    /// will wake the app with its reply. No sleeping threads accumulate as the user types.
    pub fn schedule_lock_wake(&mut self, tx: &mut Tx) {
        self.arm_lock_timer();
        let Some(store) = &self.store else { return };
        let now = self.vault_now();
        let foreground = if self.books.system_lock || self.books.idle_due {
            // The reply itself wakes the app. Don't keep scheduling a past deadline.
            self.books.lock_refused.map(|(_, retry)| retry).filter(|_| !self.books_busy())
        } else {
            self.books.lock_wake
        };
        let background = store.next_background_lock();
        match foreground.into_iter().chain(background).min() {
            Some(at) => tx.wake_after_key(BOOK_TIMER, Duration::from_secs(at.saturating_sub(now))),
            None => tx.cancel_wake(BOOK_TIMER),
        }
    }

    pub fn set_lock_after(&mut self, policy: LockAfter) {
        if policy == self.books.lock_after {
            return;
        }
        // Check both deadlines at the same instant the worker will use.
        let at = self.vault_now();
        self.lock_if_due_at(at);
        self.books.window_guard.change(self.books.lock_after, policy, at);
        self.books.lock_after = policy;
        if !self.books.idle_due && !self.books.system_lock && let Some(sec) = &mut self.books.security {
            sec.window = policy.seconds();
        }
        if let Some(store) = &self.store {
            self.books.pending_durations.push_back((at, policy));
            store.run(Job::Expire { policy, at, guard: self.books.window_guard });
        }
        self.arm_lock_timer();
        self.lock_if_due_at(at);
        self.remember_view_now();
    }
}

#[cfg(test)]
#[path = "inactivity_tests.rs"]
mod tests;
