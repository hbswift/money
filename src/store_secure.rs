//! The store's thread and encrypted books: opening one (with a password, a fingerprint, or
//! what this Mac already holds), writing one, and setting, changing or removing a password.
//! Part of `store.rs`'s worker; see `books/ENCRYPTION.md`.

use std::path::Path;

use super::{How, Reply, Worker};
use crate::books::crypt::{Envelope, Lock, Secret};
use crate::books::folder::{self, Access, Opened};
use crate::books::vault::Security;
use crate::model::Data;

impl Worker {
    /// Writes a book's file: encrypted under its key when it has one. A file that is encrypted
    /// on disk is never replaced by a readable one from here (only [`Job::SetPassword`] removes
    /// a password): without its key the save is refused.
    pub(super) fn write_book(&self, target: &Path, data: &Data) -> std::io::Result<()> {
        let lock = self.keys.get(target);
        if lock.is_none() && folder::is_encrypted(target) {
            return Err(std::io::Error::other("the book is locked"));
        }
        folder::write_with(target, data, lock.as_ref())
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
        let path = folder::book_path(&self.root, &name);
        let envelope = Self::envelope(&path);
        // The key from this session, else the Keychain's while its window runs.
        let mut security = None;
        let mut held = self.keys.get(&path);
        if let Some((lock, s)) = envelope.as_ref().and_then(|e| self.vault.recall(e)) {
            held = held.or(Some(lock));
            security = Some(s);
        }
        if matches!(how, How::TouchId) {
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
        let (opened, lock) = folder::open_with(&path, access);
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
                    self.keys.put(&path, lock.clone());
                    match how {
                        How::Held => security.unwrap_or_else(|| self.vault.security(&lock.salt_id(), self.vault.now(), 0)),
                        _ => self.vault.remember(&lock),
                    }
                });
                if security.is_none() {
                    self.keys.remove(&path);
                }
                changed = !matches!(how, How::Held);
                replies.push(Reply::Opened { name: name.clone(), result: Ok(*data) });
                replies.push(self.secured(&name, security));
            }
            Opened::Locked { .. } if matches!(how, How::Password(_)) => replies.push(Reply::WrongPassword { name }),
            Opened::Locked { color } => {
                // A key that no longer fits (the file was replaced) is dropped.
                self.keys.remove(&path);
                let touch_id = envelope.as_ref().is_some_and(|e| self.vault.touch_id_on(&e.salt_id())) && self.vault.presence.available();
                replies.push(Reply::Locked { name, color, touch_id });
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

    /// Sets, changes or removes a book's password, rewriting its file whole.
    pub(super) fn set_password(&mut self, name: &str, data: &Data, current: Option<&Secret>, new: Option<&Secret>) -> Result<bool, Option<String>> {
        let path = folder::book_path(&self.root, name);
        if let Some(lock) = self.keys.get(&path) {
            // It has a password: the current one must be given, and be right.
            if !current.is_some_and(|c| lock.is_password(c.as_str())) {
                return Err(None);
            }
            // The old key opens nothing from now on: both Keychain items go.
            self.vault.forget(&lock.salt_id());
        } else if folder::is_encrypted(&path) {
            return Err(Some("the book is locked".into()));
        }
        let lock = match new {
            Some(p) => Some(Lock::new(p.as_str()).map_err(Some)?),
            None => None,
        };
        // A temp file renamed over the old one: no readable copy is left beside an encrypted
        // book, and no half-written one in either direction.
        folder::write_with(&path, data, lock.as_ref()).map_err(|e| Some(format!("Money couldn't rewrite the book's file ({e})")))?;
        match lock {
            Some(lock) => {
                self.keys.put(&path, lock);
                Ok(true)
            }
            None => {
                self.keys.remove(&path);
                Ok(false)
            }
        }
    }
}
