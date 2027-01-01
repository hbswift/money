//! Session keys by file. The store encrypts every save with the current key. The
//! app reads only the next background deadline. Keep track of encrypted files
//! even after a lock so a late save can never write one in the clear.
//!
//! See `ENCRYPTION.md` beside this file for what is kept where and why.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::crypt::Lock;
use super::vault::{LockAfter, locks_at};

/// A key, its last activity in seconds since 1970 and the current duration.
struct Held {
    lock: Lock,
    at: u64,
    window: u64,
    /// New activity is checkpointed in the Keychain at flush, never per keystroke.
    changed: bool,
    /// Kept only to save the book while Money locks it.
    revoked: bool,
}

#[derive(Default)]
struct State {
    held: HashMap<PathBuf, Held>,
    /// The book on screen.
    open: Option<PathBuf>,
    /// The files this session has known as encrypted books.
    sealed: HashSet<PathBuf>,
    /// No window from before this session can still open an unchecked book.
    windows_cleared: bool,
}

/// The keys of the books unlocked in this session, by the book's file.
#[derive(Clone, Default)]
pub struct Keys(Arc<Mutex<State>>);

impl Keys {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, path: &Path) -> Option<Lock> {
        self.state().held.get(path).map(|h| h.lock.clone())
    }

    /// The key with its last activity and current duration.
    pub fn held(&self, path: &Path) -> Option<(Lock, u64, u64)> {
        self.state().held.get(path).map(|h| (h.lock.clone(), h.at, h.window))
    }

    /// Keep this key and its last activity. A zero duration is session-only.
    pub fn put(&self, path: &Path, lock: Lock, at: u64, window: u64) {
        let mut s = self.state();
        s.sealed.insert(path.to_path_buf());
        s.held.insert(path.to_path_buf(), Held { lock, at, window, changed: false, revoked: false });
    }

    /// Forgets a book's key (it was locked). Its file is still an encrypted book.
    pub fn remove(&self, path: &Path) -> Option<Lock> {
        self.state().held.remove(path).map(|h| h.lock)
    }

    /// The book at `path` has no password (it was removed, or the file there is a plain one).
    pub fn unseal(&self, path: &Path) {
        let mut s = self.state();
        s.held.remove(path);
        s.sealed.remove(path);
    }

    /// The file at `path` went to the Trash: nothing is known of it any more.
    pub fn trashed(&self, path: &Path) {
        self.unseal(path);
        let mut s = self.state();
        if s.open.as_deref() == Some(path) {
            s.open = None;
        }
    }

    /// Whether this session has known the file at `path` as an encrypted book.
    pub fn sealed(&self, path: &Path) -> bool {
        self.state().sealed.contains(path)
    }

    /// An attempted open confirmed that this encrypted book needs authentication.
    pub fn mark_locked(&self, path: &Path) {
        let mut s = self.state();
        s.held.remove(path);
        s.sealed.insert(path.to_path_buf());
    }

    /// Only for an encrypted file for which we have no usable session key.
    pub fn known_locked(&self, path: &Path) -> bool {
        let s = self.state();
        s.windows_cleared || s.sealed.contains(path)
    }

    /// The key, and what is known of the file, follow a renamed book to its new file.
    pub fn rename(&self, from: &Path, to: &Path) {
        let mut s = self.state();
        s.held.remove(to);
        s.sealed.remove(to);
        if let Some(held) = s.held.remove(from) {
            s.held.insert(to.to_path_buf(), held);
        }
        if s.sealed.remove(from) {
            s.sealed.insert(to.to_path_buf());
        }
        if s.open.as_deref() == Some(from) {
            s.open = Some(to.to_path_buf());
        }
    }

    /// Which book is on screen.
    pub fn set_open(&self, path: Option<&Path>) {
        self.state().open = path.map(Path::to_path_buf);
    }

    pub fn open_path(&self) -> Option<PathBuf> {
        self.state().open.clone()
    }

    /// Whether another book than the one at `path` is known to be on screen.
    pub fn is_elsewhere(&self, path: &Path) -> bool {
        self.state().open.as_deref().is_some_and(|open| open != path)
    }

    /// Called by the worker in input order, before any switch, rename or lock it triggered.
    pub fn activity(&self, id: &str, at: u64, policy: LockAfter) {
        let mut s = self.state();
        let Some(path) = s.open.clone() else { return };
        if let Some(h) = s.held.get_mut(&path)
            && !h.revoked && h.lock.salt_id() == id && at > h.at
        {
            h.at = at;
            h.window = policy.seconds();
            h.changed = h.window != 0;
        }
    }

    /// The earliest wake needed even if the book on screen is plain.
    pub fn next_background_lock(&self, now: u64) -> Option<u64> {
        let s = self.state();
        s.held.iter().filter(|(path, _)| Some(*path) != s.open.as_ref()).filter_map(|(_, h)| {
            if h.revoked || (h.window > 0 && now < h.at) { Some(0) } else { (h.window > 0).then(|| h.at.saturating_add(h.window)) }
        }).min()
    }

    /// A system lock forgets every background key. Keep only the key needed to save
    /// the book on screen, and never checkpoint it again, even if that save fails.
    pub fn revoke(&self) {
        let mut s = self.state();
        s.windows_cleared = true;
        let open = s.open.clone();
        s.held.retain(|path, h| {
            h.revoked = true;
            h.window = 0;
            h.changed = false;
            Some(path) == open.as_ref()
        });
    }

    /// Apply a new duration to still-live books, after expiring the old deadlines.
    pub fn change_duration(&self, policy: LockAfter, at: u64, now: u64) {
        let mut s = self.state();
        s.windows_cleared |= policy == LockAfter::EveryTime;
        for h in s.held.values_mut().filter(|h| !h.revoked) {
            let window = policy.changed_window(h.at, h.window, at, now);
            h.revoked = window.is_none();
            h.window = window.unwrap_or_default();
            h.changed = true;
        }
    }

    /// Take copies only long enough to write them. No Keychain call holds the mutex.
    pub fn changed_windows(&self) -> Vec<(Lock, u64, u64)> {
        self.state().held.values_mut().filter_map(|h| {
            std::mem::take(&mut h.changed).then(|| (h.lock.clone(), h.at, if h.revoked { 0 } else { h.window }))
        }).collect()
    }

    /// Drops the keys whose time is up at `now` under `policy` and returns them: those books
    /// ask again, and are listed as locked. Never the key of the book on screen: the app
    /// locks that one itself (after saving it), so a save for it always finds its key.
    pub fn expire(&self, now: u64, policy: LockAfter) -> Vec<Lock> {
        let mut s = self.state();
        let open = s.open.clone();
        let up: Vec<PathBuf> = s.held.iter()
            .filter(|(path, h)| Some(*path) != open.as_ref() && (h.revoked || locks_at(h.at, h.window, policy).is_some_and(|t| now < h.at || now >= t)))
            .map(|(path, _)| path.clone())
            .collect();
        up.iter().filter_map(|path| s.held.remove(path)).map(|h| h.lock).collect()
    }
}
