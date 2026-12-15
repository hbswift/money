//! The inactivity policy on this Mac and the deadlines of protected books.

use serde::{Deserialize, Serialize};

/// How long a protected book may sit idle. One setting per Mac, one clock per book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LockAfter {
    /// Ask every time the app opens: nothing is kept for the window.
    EveryTime,
    Minutes15,
    Hour1,
    Hours4,
    #[default]
    Hours12,
    Day1,
    Week1,
}

impl LockAfter {
    pub const ALL: [LockAfter; 7] =
        [LockAfter::EveryTime, LockAfter::Minutes15, LockAfter::Hour1, LockAfter::Hours4, LockAfter::Hours12, LockAfter::Day1, LockAfter::Week1];

    pub fn seconds(self) -> u64 {
        match self {
            LockAfter::EveryTime => 0,
            LockAfter::Minutes15 => 15 * 60,
            LockAfter::Hour1 => 3_600,
            LockAfter::Hours4 => 4 * 3_600,
            LockAfter::Hours12 => 12 * 3_600,
            LockAfter::Day1 => 24 * 3_600,
            LockAfter::Week1 => 7 * 24 * 3_600,
        }
    }

    /// Apply a duration at the time it was chosen, even if an open held up the
    /// worker. An explicit unlock can finish after the choice. A clock that is
    /// still behind the last activity is a rollback. None means already expired.
    pub fn changed_window(self, last_active: u64, previous: u64, at: u64, now: u64) -> Option<u64> {
        let expired = |duration| duration > 0 && (now < last_active || at >= last_active.saturating_add(duration));
        if expired(previous) || expired(self.seconds()) { None } else { Some(self.seconds()) }
    }

    pub fn label(self) -> &'static str {
        match self {
            LockAfter::EveryTime => "Every time the app opens",
            LockAfter::Minutes15 => "After 15 minutes",
            LockAfter::Hour1 => "After 1 hour",
            LockAfter::Hours4 => "After 4 hours",
            LockAfter::Hours12 => "After 12 hours",
            LockAfter::Day1 => "After 1 day",
            LockAfter::Week1 => "After 1 week",
        }
    }

    /// The name it is remembered under in this Mac's preferences.
    pub fn id(self) -> &'static str {
        match self {
            LockAfter::EveryTime => "every-time",
            LockAfter::Minutes15 => "15m",
            LockAfter::Hour1 => "1h",
            LockAfter::Hours4 => "4h",
            LockAfter::Hours12 => "12h",
            LockAfter::Day1 => "1d",
            LockAfter::Week1 => "1w",
        }
    }

    pub fn from_id(id: &str) -> Option<LockAfter> {
        LockAfter::ALL.into_iter().find(|x| x.id() == id)
    }
}

/// Applied even to windows we haven't read yet. A lock increments the generation.
/// A shorter duration followed by a longer one must not resurrect an expired item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGuard {
    pub(super) generation: u64,
    pub(super) expired_through: u64,
}

impl WindowGuard {
    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.expired_through = 0;
    }

    pub fn change(&mut self, old: LockAfter, new: LockAfter, now: u64) {
        if new == LockAfter::EveryTime {
            self.invalidate();
        } else if old != LockAfter::EveryTime {
            self.expired_through = self.expired_through.max(now.saturating_sub(old.seconds().min(new.seconds())));
        }
    }
}

/// What the app is told about the open book's lock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Security {
    /// The book's salt: what names it in this Mac's preferences.
    pub id: String,
    /// Last interaction or explicit unlock, in seconds since 1970, and its duration.
    pub last_active: u64,
    pub window: u64,
    /// A fingerprint unlocks it on this Mac.
    pub touch_id: bool,
    /// This Mac can ask for a fingerprint.
    pub can_touch_id: bool,
}

/// An existing window is an upper bound until explicitly updated for a new policy.
/// Merely finding a key in the Keychain must never revive a window that ran out.
pub fn locks_at(at: u64, window: u64, policy: LockAfter) -> Option<u64> {
    let window = window.min(policy.seconds());
    (window > 0).then(|| at.saturating_add(window))
}

impl Security {
    pub fn expired(&self, now: u64, policy: LockAfter) -> bool {
        self.locks_at(policy).is_some_and(|at| now < self.last_active || now >= at)
    }

    /// When the book asks again under `policy` now ([`locks_at`]).
    pub fn locks_at(&self, policy: LockAfter) -> Option<u64> {
        locks_at(self.last_active, self.window, policy)
    }
}
