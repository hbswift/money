//! The store's thread and the backups (`crate::backups`): the copy kept before a save
//! replaces a book, the extra folder, and the jobs about them. Part of `store.rs`'s worker:
//! the history is only ever written from this thread, like the books.

use std::path::Path;

use chrono::{NaiveDate, NaiveDateTime, TimeZone};

use super::{Job, Reply, Worker};
use crate::backups::history::{self, Keep};
use crate::backups::extra;
use crate::books::crypt::Lock;
use crate::books::folder;
use crate::model::Data;

impl Worker {
    /// Now, on this Mac's calendar and clock (the vault's clock, which tests move).
    pub(super) fn local_now(&self) -> NaiveDateTime {
        chrono::Local
            .timestamp_opt(self.vault.now() as i64, 0)
            .single()
            .map(|t| t.naive_local())
            .unwrap_or_else(|| chrono::Local::now().naive_local())
    }

    pub(super) fn local_today(&self) -> NaiveDate {
        self.local_now().date()
    }

    /// The backups as they are now.
    pub(super) fn backups(&self) -> Reply {
        Reply::Backups(Box::new(history::list(&self.root, self.local_today())))
    }

    /// Replaces the book at `target` with `data` (under `lock`), keeping the file it replaces
    /// in the history first when this is the day's first change. `always`: a change of
    /// password, kept even if the contents are the same. True when a copy was kept.
    pub(super) fn replace_book(&self, target: &Path, data: &Data, lock: Option<&Lock>, always: Option<Option<&Lock>>) -> std::io::Result<bool> {
        let name = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let now = self.local_now();
        let mut kept = Keep::Nothing;
        crate::books::write::replace(target, data, lock, || {
            kept = match always {
                Some(old) => history::keep_any(&self.root, &name, target, data, old, now)?,
                None => history::keep(&self.root, &name, target, data, lock, now)?,
            };
            Ok(())
        })?;
        Ok(matches!(kept, Keep::Copy(_)))
    }

    /// At quit, a save that failed only because no backup could be kept: the book is written
    /// without one (the edits outrank the history), read back as always, and that is logged
    /// and told to the next launch. Any other failure stands.
    pub(super) fn unkept_at_quit(&self, target: &Path, data: &Data, e: std::io::Error) -> std::io::Result<bool> {
        let unkept = e.get_ref().is_some_and(|r| r.is::<history::KeepFailed>());
        if !self.quitting || !unkept || self.locked_out(target) {
            return Err(e);
        }
        crate::books::write::replace(target, data, self.keys.get(target).as_ref(), || Ok(()))?;
        let name = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.log().line("save", format!("saved \u{201c}{name}\u{201d} at quit without a backup of the version it replaced ({e})"));
        self.lock().unkept.push(name);
        Ok(false)
    }

    /// After a copy was kept: it goes on to the extra folder (a folder that isn't there
    /// only waits), and the app is told how the backups stand.
    pub(super) fn after_keep(&self) {
        if let Err(e) = extra::copy_pending(&self.root, self.local_now()) {
            self.log().line("backups", format!("the extra folder's record couldn't be written: {e}"));
        }
        self.log().line("backups", "a backup was kept");
        self.push_backups();
    }

    /// Tells the app how the backups stand, unasked.
    pub(super) fn push_backups(&self) {
        let state = history::list(&self.root, self.local_today());
        self.lock().backups = Some(state);
        self.wake();
    }

    /// The jobs about backups.
    pub(super) fn backup_job(&mut self, job: Job) -> Vec<Reply> {
        let now = self.local_now();
        match job {
            Job::Backups => vec![self.backups()],
            Job::CheckFolder { path } => {
                let result = extra::check(&self.root, &path);
                vec![Reply::FolderChecked { path, result }]
            }
            Job::SetFolder { path } => {
                let done = match &path {
                    Some(p) => extra::check(&self.root, p).map_err(|e| e.words().to_owned()).and_then(|()| extra::choose(&self.root, p, now).map_err(|e| e.to_string())),
                    None => extra::stop(&self.root, now).map_err(|e| e.to_string()),
                };
                if let Err(e) = &done {
                    self.log().line("backups", format!("the extra folder wasn't changed: {e}"));
                }
                vec![self.backups()]
            }
            Job::RetryFolder => {
                extra::copy_pending(&self.root, now).ok();
                vec![self.backups()]
            }
            Job::RemoveReadable { name } => {
                let (removed, failed) = history::remove_readable(&self.root, &name, now.date());
                vec![Reply::ReadableRemoved { name, removed, failed }, self.backups()]
            }
            Job::ExportRaw { book, dest } => {
                let path = folder::book_path(&self.root, &book);
                let result = if folder::in_books(&self.root, &dest) {
                    Err("Choose a place outside Money's Books folder: a file there would be a book.".into())
                } else {
                    std::fs::read(&path).and_then(|bytes| folder::export_bytes(&dest, &bytes)).map_err(|e| format!("Money couldn't write the copy ({e})."))
                };
                vec![Reply::Exported { dest, result }]
            }
            other => self.job(other),
        }
    }

    /// The book `name` has just been given a password: how many readable copies of it the
    /// history still holds, when there are any.
    pub(super) fn readable_left(&self, name: &str) -> Option<Reply> {
        let count = history::readable(&self.root, name, self.local_today()).len();
        (count > 0).then(|| Reply::ReadableBackups { name: name.to_owned(), count })
    }

    /// A book was renamed: its history follows it.
    pub(super) fn history_renamed(&self, from: &str, to: &str) {
        if let Err(e) = history::rename(&self.root, from, to, self.local_today()) {
            self.log().line("backups", format!("the history of \u{201c}{from}\u{201d} couldn't follow it to \u{201c}{to}\u{201d}: {e}"));
        }
        self.push_backups();
    }

    /// A book went to the Trash: its copies stay 60 days.
    pub(super) fn history_deleted(&self, name: &str) {
        if let Err(e) = history::deleted(&self.root, name, self.local_today()) {
            self.log().line("backups", format!("the history of \u{201c}{name}\u{201d} couldn't be marked deleted: {e}"));
        }
        self.push_backups();
    }
}
