//! This session's keys: the keys of the books unlocked since the app started, by file, shared
//! by the store's thread (which encrypts every save of such a book) and `main` (which opens the
//! first book before the event loop). With each key go when its book was unlocked and for how
//! long, so a book that was switched away from still asks again when its time is up; which
//! book is on screen (its key is the app's to give up, on its own timer); and which files this
//! session has known as encrypted, so none of them is ever written readable by a save.
//!
//! See `ENCRYPTION.md` beside this file for what is kept where and why.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::crypt::Lock;
use super::vault::{LockAfter, locks_at};

/// A key, with when its book was unlocked (seconds since 1970) and the window it was given.
struct Held {
    lock: Lock,
    at: u64,
    window: u64,
}

#[derive(Default)]
struct State {
    held: HashMap<PathBuf, Held>,
    /// The book on screen.
    open: Option<PathBuf>,
    /// The files this session has known as encrypted books.
    sealed: HashSet<PathBuf>,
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

    /// The key with when its book was unlocked and the window it was given then.
    pub fn held(&self, path: &Path) -> Option<(Lock, u64, u64)> {
        self.state().held.get(path).map(|h| (h.lock.clone(), h.at, h.window))
    }

    /// Keeps the key of the book at `path`, unlocked at `at` for `window` seconds (0: until
    /// the app quits). The file is an encrypted book from now on.
    pub fn put(&self, path: &Path, lock: Lock, at: u64, window: u64) {
        let mut s = self.state();
        s.sealed.insert(path.to_path_buf());
        s.held.insert(path.to_path_buf(), Held { lock, at, window });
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

    /// Whether another book than the one at `path` is known to be on screen.
    pub fn is_elsewhere(&self, path: &Path) -> bool {
        self.state().open.as_deref().is_some_and(|open| open != path)
    }

    /// Drops the keys whose time is up at `now` under `policy` and returns them: those books
    /// ask again, and are listed as locked. Never the key of the book on screen: the app
    /// locks that one itself (after saving it), so a save for it always finds its key.
    pub fn expire(&self, now: u64, policy: LockAfter) -> Vec<Lock> {
        let mut s = self.state();
        let open = s.open.clone();
        let up: Vec<PathBuf> = s.held.iter().filter(|(path, h)| Some(*path) != open.as_ref() && locks_at(h.at, h.window, policy).is_some_and(|t| now >= t)).map(|(path, _)| path.clone()).collect();
        up.iter().filter_map(|path| s.held.remove(path)).map(|h| h.lock).collect()
    }
}
