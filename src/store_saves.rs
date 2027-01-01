//! Save and file ownership checks, run on the store thread before processing a job.

use std::path::{Path, PathBuf};

use super::{Job, Reply, Worker, was_failing_before};
use crate::books::folder;
use crate::model::Data;

impl Worker {
    /// Where a save for `path` goes now (following renames), or `None` if its book is gone.
    pub(super) fn target(&self, path: &Path) -> Option<PathBuf> {
        let mut p = path.to_path_buf();
        let mut hops = 0;
        while let Some(next) = self.moved.get(&p) {
            p = next.clone();
            hops += 1;
            if hops > 64 {
                break;
            }
        }
        (!self.gone.contains(&p)).then_some(p)
    }

    /// A book now lives at `path` (made or renamed there): saves for it go there again.
    pub(super) fn revive(&mut self, path: &Path) {
        self.gone.retain(|g| g != path);
        self.moved.remove(path);
    }

    /// Opening another book replaces the one in the app. If that one's latest save failed, its
    /// newest edits are only in memory, so the job is refused and the app stays where it is.
    pub(super) fn refusal(&self, job: &Job) -> Option<Reply> {
        // Even listing the backup history can rebuild its catalog and expire copies.
        // Fail closed for any new job until it has been checked for writes.
        if !self.owns_folder && !matches!(job,
            Job::List | Job::Open { .. } | Job::Unlock { .. } | Job::UnlockWithTouchId { .. }
            | Job::Lock { .. } | Job::Expire { .. } | Job::SecureSession { .. } | Job::Inspect { .. }
            // These only read the book's folder (a saved copy goes outside it).
            | Job::LookReceipts { .. } | Job::ReadReceipt { .. } | Job::SaveReceipt { .. } | Job::ExportReceipts { .. }
        ) {
            return Some(Reply::ReadOnly);
        }
        // Neither rename nor Trash should operate on a replacement under the
        // open book's old name. A newer read-only book can still be renamed.
        let moving = match job {
            Job::Rename { from, .. } => Some(from),
            Job::Trash { name } => Some(name),
            _ => None,
        };
        if let Some(name) = moving {
            let path = folder::book_path(&self.root, name);
            if !self.keys.is_elsewhere(&path) && let Some(rev) = self.revisions.get(&path)
                && let Err(e) = rev.check(&path)
            {
                return match job {
                    Job::Rename { from, to } => Some(Reply::Renamed { from: from.clone(), to: to.clone(), result: Err(e.to_string()) }),
                    _ => Some(Reply::Trashed { name: name.clone(), result: Err(e.to_string()) }),
                };
            }
        }
        let (unsaved, why) = self.unsaved.as_ref()?;
        let stayed = format!("{why}. Money stayed in this book so your changes aren't lost; fix that, then try again.");
        match job {
            Job::SetPassword { name, .. } => Some(Reply::PasswordSet { name: name.clone(), result: Err(Some(why.clone())) }),
            Job::Open { name } | Job::Unlock { name, .. } | Job::UnlockWithTouchId { name } => Some(Reply::Opened { name: name.clone(), result: Err(stayed) }),
            Job::Create { name, .. } | Job::Import { name, .. } => Some(Reply::Created { name: name.clone(), result: Err(stayed) }),
            // Locking drops the book from the app: the edits that couldn't be saved would go
            // with it. It stays open, and locks once it has been saved.
            Job::Lock { name } if folder::book_path(&self.root, name) == *unsaved => Some(Reply::LockRefused {
                name: name.clone(),
                why: format!("{why}. \u{201c}{name}\u{201d} wasn't locked, so your changes aren't lost; it can be locked once it has been saved."),
                writes: self.lock().writes,
            }),
            // The file that would go to the Trash is older than the book on screen, so putting
            // it back wouldn't bring the book back "as it was".
            Job::Trash { name } if folder::book_path(&self.root, name) == *unsaved => Some(Reply::Trashed {
                name: name.clone(),
                result: Err(format!("its latest changes aren't saved yet ({why}), so the file in the Trash would be out of date")),
            }),
            _ => None,
        }
    }

    pub(super) fn write_pending(&mut self, pending: &mut Option<(PathBuf, Box<Data>)>) {
        let Some((path, data)) = pending.take() else { return };
        let result = match self.target(&path) {
            _ if !self.owns_folder => Err(crate::books::migrate::NOT_ALONE.into()),
            // A save that arrives after its book was locked (an edit made in the moment the
            // lock took): refused and reported, but the app no longer holds that book, so
            // there is nothing to keep it in and nothing to try again with. Not `unsaved`.
            // Only a book this session has known as encrypted and holds no key for: a plain
            // book whose file was replaced by an encrypted one is still on screen with its
            // edits, and its refused save is recorded like any other failed save (below).
            Some(target) if self.keys.sealed(&target) && self.keys.get(&target).is_none() => Err(format!("Couldn't save to {}: the book is locked", target.display())),
            Some(target) => match self.write_book(&target, &data).or_else(|e| self.unkept_at_quit(&target, &data, e)) {
                Ok(kept) => {
                    if kept {
                        self.after_keep();
                    }
                    // The app only ever saves the open book. If this is the book that failed, it
                    // is saved now; if it is another, the app has moved on from the one that
                    // failed (an edit made while a switch was under way) and holds nothing more
                    // of it to save. Either way there is no longer a reason to refuse a switch.
                    self.unsaved = None;
                    Ok(())
                }
                Err(e) => {
                    // A copy that couldn't be kept is said in its own words (the book was left
                    // as it was, and the edits are still in the app).
                    let why = match e.get_ref().and_then(|r| r.downcast_ref::<crate::backups::history::KeepFailed>()) {
                        Some(kept) => kept.to_string(),
                        None => format!("Couldn't save to {}: {e}", target.display()),
                    };
                    // Recorded only for the book on screen. A late save for a book the app
                    // has already left (an edit made while a switch was under way) is
                    // reported, but the app holds nothing more of that book to save, so it
                    // must not hold the app out of the one it is in now (a locked book on
                    // screen sends no save that could clear the record).
                    if !self.keys.is_elsewhere(&target) {
                        self.unsaved = Some((target, why.clone()));
                    }
                    Err(why)
                }
            },
            None => Err(format!("Couldn't save: {} was moved to the Trash.", path.display())),
        };
        let changed = {
            let mut s = self.lock();
            let was_failing = s.error.is_some();
            match result {
                Ok(()) => {
                    s.writes += 1;
                    s.error = None;
                }
                Err(e) => {
                    // Each failure once, not once per retry of the same one.
                    if s.error.as_deref() != Some(e.as_str()) {
                        self.vault.log().line("save", &e);
                    }
                    s.error = Some(e);
                }
            }
            was_failing != s.error.is_some()
        };
        if was_failing_before(changed, &self.shared) {
            self.vault.log().line("save", "saving works again");
        }
        if changed {
            self.wake();
        }
    }
}
