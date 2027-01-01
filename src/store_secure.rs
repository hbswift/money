//! The store's thread and encrypted books: opening one (with a password, a fingerprint, or
//! what this Mac already holds), writing one, and setting, changing or removing a password.
//! Part of `store.rs`'s worker; see `books/ENCRYPTION.md`.

use std::path::Path;

use super::{How, Refile, Reply, Worker};
use crate::books::crypt::{Envelope, Lock, Secret};
use crate::books::folder::{self, Access, Opened};
use crate::books::vault::Security;
use crate::model::Data;

impl Worker {
    /// Whether the book at `target` is encrypted and its key isn't held: nothing may be
    /// written there. "Encrypted" is what this session has known the book as (so a file moved
    /// away in Finder changes nothing), or what the file there says.
    pub(super) fn locked_out(&self, target: &Path) -> bool {
        self.keys.get(target).is_none() && (self.keys.sealed(target) || folder::is_encrypted(target))
    }

    /// Runs only on an explicit flush, policy change or shutdown. Quit never buys extra time.
    pub(super) fn checkpoint_windows(&self) {
        for (lock, at, window) in self.keys.changed_windows() {
            self.vault.save_window(&lock, at, window);
        }
    }

    /// Locks the books left in the background whose time is up: their session keys are
    /// dropped, and with each its unlock window in the Keychain. Locked stays locked: a
    /// longer time-to-lock set afterwards must not open the book again without asking.
    pub(super) fn expire_keys(&self) -> bool {
        let expired = self.keys.expire(self.vault.now(), self.vault.policy());
        for lock in &expired {
            // An item the Keychain keeps has run out all the same, and opens nothing.
            self.vault.forget_window(&lock.salt_id()).ok();
        }
        !expired.is_empty()
    }

    /// Writes a book's file: encrypted under its key when it has one. An encrypted book is
    /// never replaced by a readable file from here (only [`Job::SetPassword`] removes a
    /// password): without its key the save is refused.
    /// True when the file it replaced was kept in the history (the day's first change).
    pub(super) fn write_book(&mut self, target: &Path, data: &Data) -> std::io::Result<bool> {
        if self.locked_out(target) {
            return Err(std::io::Error::other("the book is locked"));
        }
        self.replace_book(target, data, self.keys.get(target).as_ref(), false, None)
    }

    /// The envelope of the encrypted book at `path`, if it is one and whole.
    pub(super) fn envelope(path: &Path) -> Option<Envelope> {
        let bytes = std::fs::read(path).ok()?;
        Envelope::parse(&bytes).ok()
    }

    /// What the app is told about the open book's lock.
    pub(super) fn secured(&self, name: &str, security: Option<Security>) -> Reply {
        Reply::Secured { name: name.to_owned(), security }
    }

    /// Opens `name`'s file and answers. `how`: with a password, with a fingerprint, or with
    /// what this Mac already holds (this session's key, then the Keychain's unlock window).
    pub(super) fn open_book(&mut self, name: String, how: How) -> Vec<Reply> {
        self.leave_open_book(&folder::book_path(&self.root, &name));
        let expired = self.expire_keys();
        let mut replies = self.try_open(name, how);
        // The dropped keys can no longer wake the UI. Replace stale summaries
        // even on a plain switch, a wrong password or a cancelled fingerprint.
        if expired && !matches!(replies.last(), Some(Reply::Listed(_))) {
            replies.push(self.listed());
        }
        replies
    }

    fn try_open(&mut self, name: String, how: How) -> Vec<Reply> {
        let path = folder::book_path(&self.root, &name);
        let envelope = Self::envelope(&path);
        // The key from this session while its time runs (a book left in the background
        // whose time is up asks again), else the Keychain's while its window runs. Either
        // way the book keeps its last activity and remaining time.
        let now = self.vault.now();
        let mut recalled = false;
        let mut security = None;
        let mut held = None;
        if let Some((lock, at, window)) = self.keys.held(&path) {
            security = Some(self.vault.security(&lock.salt_id(), at, window));
            held = Some(lock);
        } else if let Some((lock, s)) = envelope.as_ref().and_then(|e| self.vault.recall(e)) {
            recalled = true;
            held = Some(lock);
            security = Some(s);
        }
        if matches!(how, How::TouchId) {
            if let Some(e) = &envelope {
                // As for a wrong password below. A fingerprint given lifts it.
                self.vault.block_window(&e.salt_id());
            }
            match envelope.as_ref().map(|e| self.vault.fingerprint(e, &name)) {
                Some(Ok(Some(lock))) => held = Some(lock),
                Some(Ok(None)) => return vec![Reply::TouchIdFailed { name, why: "No fingerprint was given. Use the password instead.".into() }],
                Some(Err(why)) => return vec![Reply::TouchIdFailed { name, why: format!("{why}. Use the password instead.") }],
                None => {}
            }
        }
        let access = match (&how, &held) {
            (How::Password(p), _) => Access::Password(p.as_str()),
            (_, Some(k)) => Access::Key(k),
            (_, None) => Access::None,
        };
        let (opened, lock) = folder::open_with(&path, access, self.owns_folder, &mut self.revisions);
        let mut changed = false;
        let mut replies = Vec::new();
        match opened {
            Opened::Ok(data) => {
                // Whatever was renamed away from or trashed at this name earlier, the file
                // here now (put back in Finder, say) is the book being opened: its saves
                // go to it, not to where the old one went.
                self.revive(&path);
                // A password or a fingerprint starts the window; a key already held keeps
                // the window it was unlocked for.
                let security = lock.map(|lock| {
                    let s = match how {
                        How::Held => security.unwrap_or_else(|| self.vault.security(&lock.salt_id(), now, 0)),
                        _ => self.vault.remember(&lock),
                    };
                    if recalled && matches!(how, How::Held) {
                        self.log().line("keychain", "opened a book with its remembered unlock");
                    }
                    if recalled || !matches!(how, How::Held) {
                        self.keys.put(&path, lock, s.last_active, s.window);
                    }
                    s
                });
                if security.is_none() {
                    // The file here is a plain book.
                    self.keys.unseal(&path);
                }
                self.keys.set_open(Some(&path));
                self.files_opened(&path, &data);
                changed = recalled || !matches!(how, How::Held);
                replies.push(Reply::Opened { name: name.clone(), result: Ok(*data) });
                replies.push(self.secured(&name, security));
            }
            Opened::Locked { salt, .. } if matches!(how, How::Password(_)) => {
                // Another file may have been put here since the lock screen appeared.
                self.vault.block_window(&salt);
                replies.push(Reply::WrongPassword { name });
            }
            Opened::Newer { color, icon } => {
                // Shown as it is: nothing can be done to it here, and it is never set aside.
                self.keys.remove(&path);
                self.keys.set_open(Some(&path));
                replies.push(Reply::Newer { name, color, icon });
            }
            Opened::Locked { color, icon, salt } => {
                // A key that no longer fits (the file was replaced) is dropped.
                self.keys.mark_locked(&path);
                changed = true;
                self.keys.set_open(Some(&path));
                self.vault.block_window(&salt);
                let touch_id = self.vault.touch_id_on(&salt) && self.vault.can_touch_id();
                replies.push(Reply::Locked { name, color, icon, touch_id });
            }
            Opened::SetAside { reason, kept } => {
                changed = true;
                self.keys.remove(&path);
                replies.push(Reply::Opened { name: name.clone(), result: Err(crate::books::migrate::set_aside_notice(&name, &reason.detail(), &kept)) });
            }
            Opened::Failed(message) => {
                changed = true;
                replies.push(Reply::Opened { name, result: Err(message) });
            }
        }
        if changed {
            replies.push(self.listed());
        }
        replies
    }

    /// Sets, changes or removes a book's password, rewriting its file whole. `Ok`: the new
    /// lock (`None`: no password now). On any failure nothing has changed: the file, this
    /// session's key, and what the Keychain holds (the unlock window, Touch ID) are as they
    /// were.
    pub(super) fn set_password(&mut self, name: &str, data: &Data, current: Option<&Secret>, new: Option<&Secret>) -> Result<(Option<Security>, Refile), Option<String>> {
        let path = folder::book_path(&self.root, name);
        let old = self.keys.get(&path);
        match &old {
            // It has a password: the current one must be given, and be right.
            Some(lock) if !current.is_some_and(|c| lock.is_password(c.as_str())) => return Err(None),
            Some(_) => {}
            None if self.locked_out(&path) => return Err(Some("the book is locked".into())),
            None => {}
        }
        let lock = match new {
            Some(p) => Some(Lock::new(p.as_str()).map_err(Some)?),
            None => None,
        };
        // Touch ID, once on for a book, stays on through a change of password (the current
        // one has just been given): the new key takes the old one's place.
        let touch_id = old.as_ref().is_some_and(|old| self.vault.touch_id_on(&old.salt_id()));
        // A temp file renamed over the old one: no readable copy is left beside an encrypted
        // book, and no half-written one in either direction.
        // A change of password replaces the file like any save: the day's first keeps the
        // file as it was (with its old password, or readable) in the history.
        // The receipts are written again in the same form, unless only the password changes:
        // their keys are inside the book.
        let refile = if old.is_some() && lock.is_some() {
            let kept = self.replace_book(&path, data, lock.as_ref(), true, None).map_err(|e| Some(format!("Money couldn't rewrite the book's file ({e})")))?;
            if kept {
                self.after_keep();
            }
            Refile::default()
        } else {
            self.save_in_form(&path, data, lock.as_ref(), true).map_err(Some)?
        };
        // The file is rewritten: the old key opens nothing from now on, so both its Keychain
        // items go.
        if let Some(old) = old {
            self.vault.forget(&old.salt_id());
        }
        let security = match lock {
            Some(lock) => {
                if touch_id {
                    self.vault.carry_touch_id(&lock);
                }
                let security = self.vault.remember(&lock);
                self.keys.put(&path, lock, security.last_active, security.window);
                Some(security)
            }
            None => {
                self.keys.unseal(&path);
                None
            }
        };
        Ok((security, refile))
    }

    /// "Lock now", or the set time running out: gives up the book's key and its unlock window.
    /// Touch ID, where it is on for the book, stays on: a fingerprint opens it again.
    /// Only when its file is there to show a lock screen for. A missing book stays open
    /// with its key so the owner can recover an encrypted copy.
    pub(super) fn lock_book(&mut self, name: String) -> Vec<Reply> {
        let path = folder::book_path(&self.root, &name);
        let Some(lock) = self.keys.get(&path) else {
            // No key to give up: say what the file is now.
            let mut replies = self.open_book(name, How::Held);
            replies.push(self.listed());
            return replies;
        };
        let Some(envelope) = Self::envelope(&path) else {
            let why = format!(
                "Money couldn't lock \u{201c}{name}\u{201d}: its file can't be read where it was ({}). The book stays open. You can export an encrypted copy.",
                path.display()
            );
            return vec![Reply::LockRefused { name, why, writes: self.lock().writes }];
        };
        self.protect_returned(&path);
        // A window that hasn't run out and can't be taken out of the Keychain is said: the
        // book is locked here all the same (a window that has run out opens nothing).
        let running = self.keys.held(&path).is_some_and(|(_, at, window)| window > 0 && self.vault.now() < at.saturating_add(window));
        self.keys.remove(&path);
        let kept = self.vault.forget_window(&lock.salt_id()).err().filter(|_| running);
        // A copy made in Finder shares the salt: left open, it can write the item again.
        self.vault.block_window(&envelope.salt_id());
        let touch_id = self.vault.touch_id_on(&envelope.salt_id()) && self.vault.can_touch_id();
        let mut replies = vec![Reply::Locked { name: name.clone(), color: envelope.color, icon: envelope.icon, touch_id }, self.listed()];
        replies.extend(kept.map(|why| Reply::KeyKept { name, why }));
        replies
    }
}
