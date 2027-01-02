//! The store's thread and the backups (`crate::backups`): the copy kept before a save
//! replaces a book, the extra folder, and the jobs about them. Part of `store.rs`'s worker:
//! the history is only ever written from this thread, like the books.

use std::path::Path;

use chrono::{NaiveDate, NaiveDateTime, TimeZone};

use super::{Job, Reply, Worker};
use crate::backups::history::{self, Keep};
use crate::backups::{extra, readable};
use crate::books::crypt::Lock;
use crate::books::folder::{self, Access};
use crate::books::receipt_change::Change;
use crate::model::Data;
use crate::model::attachments::is_readable_name;

/// What came of a copy written at `dest`. Nothing there is ever removed, so an encrypted copy can
/// have the readable receipts of an earlier one beside it: counted, to be said.
pub(super) fn exported(dest: std::path::PathBuf, result: Result<usize, String>) -> Reply {
    let beside = crate::books::receipts::dir_of(&dest);
    let half = || crate::books::receipts::temps(&beside).iter().filter(|p| !p.file_name().unwrap_or_default().to_string_lossy().contains(".enc")).count();
    let count = || half() + crate::books::receipts::stored_in(&beside).iter().filter(|n| is_readable_name(n)).count() + crate::books::strays::list(&beside).map_or(0, |s| s.len());
    let readable = if result.is_ok() && folder::is_encrypted(&dest) { count() } else { 0 };
    Reply::Exported { dest, result, readable }
}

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

    /// The backups as they are now (what the folder thread last found filled in).
    pub(super) fn backups(&self) -> Reply {
        Reply::Backups(Box::new(self.state()))
    }

    fn state(&self) -> crate::backups::State {
        let mut state = history::list(&self.root, self.local_today());
        self.reads.set(self.reads.get() + 1);
        state.seq = self.reads.get();
        for u in &mut state.used {
            u.there = self.there.get(&u.path).copied().unwrap_or(true);
        }
        state
    }

    /// Hands the folder thread whatever waits for the extra folder (and isn't already on its
    /// way). Nothing here touches the extra folder. While another folder is being looked at
    /// to replace it nothing goes: what waits is forgotten if that folder is chosen, and sent
    /// here again if it isn't.
    pub(super) fn send_copies(&mut self) {
        if self.choosing.is_some() {
            return;
        }
        let Some(tx) = &self.folder else { return };
        match extra::prepare(&self.root, self.local_now(), &self.folder_busy, self.folder_gen.now()) {
            Ok(Some(ask)) => {
                if let extra::Ask::Copy { items, .. } = &ask {
                    self.folder_busy.extend(items.iter().map(|i| i.rel.clone()));
                }
                if tx.send(ask).is_ok() {
                    self.lock().in_flight += 1;
                }
            }
            Ok(None) => {}
            Err(e) => self.log().line("backups", format!("the extra folder's record couldn't be read: {e}")),
        }
    }

    /// Hands the folder thread `ask`. Whether it went.
    fn ask_folder(&mut self, ask: extra::Ask) -> bool {
        let sent = self.folder.as_ref().is_some_and(|tx| tx.send(ask).is_ok());
        if sent {
            self.lock().in_flight += 1;
        }
        sent
    }

    /// Asks the folder thread whether the extra folder, and every folder once chosen, is there.
    pub(super) fn send_probe(&mut self) {
        let Some(tx) = &self.folder else { return };
        let Ok(c) = history::Catalog::load(&self.root, self.local_today()) else { return };
        let mut folders: Vec<std::path::PathBuf> = c.used.clone();
        if let Some(x) = &c.extra
            && !folders.contains(&x.path)
        {
            folders.push(x.path.clone());
        }
        if !folders.is_empty() && tx.send(extra::Ask::Probe { folders, era: self.folder_gen.now() }).is_ok() {
            self.lock().in_flight += 1;
        }
    }

    /// What the folder thread found: recorded in the catalog (here, the only thread that
    /// writes it), and the app told.
    pub(super) fn folder_answer(&mut self, answer: extra::Answer) {
        let mut again;
        // Asked before the folder was last chosen or stopped: it changes nothing.
        let current = answer.era().is_none_or(|g| g == self.folder_gen.now());
        match &answer {
            extra::Answer::Copied { tried, failure, .. } => {
                self.folder_busy.retain(|r| !tried.contains(r));
                again = failure.is_none();
            }
            extra::Answer::Probed { there, .. } => {
                for (p, is) in there {
                    self.there.insert(p.clone(), *is);
                }
                // The folder is back: what waited goes now.
                again = true;
            }
            extra::Answer::Checked { path, result, choose, era } => {
                again = false;
                if *choose {
                    if self.choosing == Some(*era) {
                        self.choosing = None;
                    }
                    let done = match result {
                        _ if !current => Err("another choice was made meanwhile".to_owned()),
                        Ok(()) => extra::choose(&self.root, path, self.local_now()).map_err(|e| format!("Money couldn\u{2019}t record the folder ({e}).")),
                        Err(p) => Err(p.words().to_owned()),
                    };
                    match &done {
                        // Anything still asked for the folder chosen before (under the
                        // generation this choice started) writes nothing more there.
                        Ok(()) => { self.folder_gen.next(); }
                        // Not chosen: what waits for the folder before goes there again.
                        Err(_) => again = current,
                    }
                    if let Err(e) = &done {
                        self.log().line("backups", format!("the extra folder wasn't changed: {e}"));
                    }
                    // A choice overtaken by a newer one (or by Stop copying) is no failure to
                    // show: what came after it says how things stand.
                    let failed = done.err().filter(|_| current);
                    let state = self.backups();
                    self.lock().replies.extend([state, Reply::FolderDone { path: Some(path.clone()), failed }]);
                } else {
                    self.lock().replies.push(Reply::FolderChecked { path: path.clone(), result: *result });
                }
                self.wake();
            }
            extra::Answer::Settled => {
                again = false;
                let state = self.backups();
                self.lock().replies.extend([state, Reply::FolderDone { path: None, failed: None }]);
                self.wake();
            }
        }
        if let Err(e) = extra::record(&self.root, &answer, self.local_today(), self.folder_gen.now()) {
            self.log().line("backups", format!("the extra folder's record couldn't be written: {e}"));
        }
        if let extra::Answer::Copied { done, failure: Some(why), .. } = &answer {
            self.log().line("backups", format!("copying to the extra folder stopped ({why}) after {} copied", done.len()));
        }
        if again {
            self.send_copies();
        }
        self.push_backups();
    }

    /// Replaces the book at `target` with `data` (under `lock`), keeping the file it replaces
    /// in the history first when this is the day's first change. `always`: a change of
    /// password, kept even if the contents are the same. `change`: its receipts written again,
    /// noted just before the exchange. True when a copy was kept.
    pub(super) fn replace_book(&mut self, target: &Path, data: &Data, lock: Option<&Lock>, always: bool, change: Option<&Change>) -> std::io::Result<bool> {
        let name = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let now = self.local_now();
        let Some(previous) = self.revisions.get(target) else {
            if always || change.is_some() {
                return Err(std::io::Error::other(crate::books::revision::CONFLICT));
            }
            // A first save without an existing file can only create, never replace.
            let bytes = folder::file_bytes(data, lock)?;
            let next = crate::books::write::create_checked(target, &bytes, |tmp| crate::books::revision::verify(tmp, data, lock, &bytes))
                .map_err(std::io::Error::other)?;
            self.revisions.insert(target.to_owned(), next);
            self.files_saved(target, None, data);
            return Ok(false);
        };
        let mut files = self.files.listed.get(target).cloned();
        let key = self.keys.get(target);
        let (next, kept) = crate::books::revision::replace(target, previous, data, lock, |old, new| {
            // From the very bytes being replaced, the first time.
            if files.is_none() {
                files = folder::parse_with(old, key.as_ref().map_or(Access::None, Access::Key)).ok().map(|(d, _)| d.stored_files());
            }
            let pending = history::stage(&self.root, &name, old, files.as_ref(), data, (!always).then_some(lock), now)?;
            change.map_or(Ok(()), |c| c.note(old, new))?;
            Ok(pending)
        })?;
        self.revisions.insert(target.to_owned(), next);
        let kept = matches!(kept, Keep::Copy(_));
        if kept {
            self.files.fresh.retain(|f| files.as_ref().is_some_and(|l| !l.contains(f)));
        }
        self.files_saved(target, files, data);
        if kept {
            // A receipt removed while the history couldn't take it, and left as Money quit. (One
            // just written for a bill isn't that.)
            let listed = data.stored_files().union(&self.files.coming).cloned().collect();
            crate::backups::receipts::hold_all(&self.root, &name, &crate::books::receipts::dir_of(target), &listed, now);
        }
        Ok(kept)
    }

    /// At quit, a save that failed only because no backup could be kept: the book is written
    /// without one (the edits outrank the history), read back as always, and that is logged
    /// and told to the next launch. Any other failure stands.
    pub(super) fn unkept_at_quit(&mut self, target: &Path, data: &Data, e: std::io::Error) -> std::io::Result<bool> {
        let unkept = e.get_ref().is_some_and(|r| r.is::<history::KeepFailed>());
        if !self.quitting || !unkept || self.locked_out(target) {
            return Err(e);
        }
        let Some(previous) = self.revisions.get(target) else { return Err(e) };
        let (next, _) = crate::books::revision::replace(target, previous, data, self.keys.get(target).as_ref(), |_, _| Ok(None))?;
        self.revisions.insert(target.to_owned(), next);
        let files = self.files.listed.get(target).cloned();
        self.files_saved(target, files, data);
        let name = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.log().line("save", format!("saved \u{201c}{name}\u{201d} at quit without a backup of the version it replaced ({e})"));
        self.lock().unkept.push(name);
        Ok(false)
    }

    /// After a copy was kept: it goes on to the extra folder (a folder that isn't there
    /// only waits), and the app is told how the backups stand.
    pub(super) fn after_keep(&mut self) {
        self.log().line("backups", "a backup was kept");
        self.send_copies();
        self.push_backups();
    }

    /// Tells the app how the backups stand, unasked.
    pub(super) fn push_backups(&self) {
        let state = self.state();
        self.lock().backups = Some(state);
        self.wake();
    }

    /// Any job.
    pub(super) fn carry_out(&mut self, mut job: Job) -> Vec<Reply> {
        if let Job::SetPassword { name, data, .. } | Job::ProtectReceipts { name, data } | Job::Export { book: name, data, .. } = &mut job {
            let path = folder::book_path(&self.root, name);
            self.take_over(&path, data);
        }
        let replies = self.backup_job(job);
        self.files.forget_keys(&self.keys);
        replies
    }

    /// The jobs about backups.
    pub(super) fn backup_job(&mut self, job: Job) -> Vec<Reply> {
        let now = self.local_now();
        match job {
            Job::Backups => {
                self.send_probe();
                vec![self.backups()]
            }
            // Looking at a folder offered as the extra folder happens on the folder thread;
            // its answer comes as a reply of its own.
            Job::CheckFolder { path } => {
                let era = self.folder_gen.now();
                self.ask_folder(extra::Ask::Check { root: self.root.clone(), path, choose: false, era });
                Vec::new()
            }
            // A new generation: copies already asked for stop before their next write, and
            // an answer about an earlier choice changes nothing.
            Job::SetFolder { path: Some(p) } => {
                let era = self.folder_gen.next();
                if self.ask_folder(extra::Ask::Check { root: self.root.clone(), path: p.clone(), choose: true, era }) {
                    self.choosing = Some(era);
                    Vec::new()
                } else {
                    vec![self.backups(), Reply::FolderDone { path: Some(p), failed: Some("Money couldn\u{2019}t look at the folder.".into()) }]
                }
            }
            Job::SetFolder { path: None } => {
                self.folder_gen.next();
                self.choosing = None;
                if let Err(e) = extra::stop(&self.root, now) {
                    self.log().line("backups", format!("the extra folder wasn't changed: {e}"));
                }
                vec![self.backups()]
            }
            // "Checking folder…" stays until the folder thread has answered everything asked
            // here (`extra::Ask::Settle` comes back last).
            Job::RetryFolder => {
                self.send_probe();
                self.send_copies();
                if self.ask_folder(extra::Ask::Settle) {
                    Vec::new()
                } else {
                    vec![self.backups(), Reply::FolderDone { path: None, failed: None }]
                }
            }
            Job::CheckReadable { name } => vec![self.readable_left(name), self.backups()],
            Job::RemoveReadable { name } => {
                let path = folder::book_path(&self.root, &name);
                let live = crate::books::receipts::dir_of(&path);
                let lost = self.files_listed(&path).map(|l| l.into_iter().filter(|n| std::fs::symlink_metadata(live.join(n)).is_err()).collect());
                let reply = match readable::remove(&self.root, &name, lost.as_ref(), now.date()) {
                    Ok((removed, failed)) => Reply::ReadableRemoved { name, removed, failed },
                    Err(_) => Reply::ReadableBackups { name, count: None },
                };
                vec![reply, self.backups()]
            }
            Job::ExportRaw { book, dest } => {
                let path = folder::book_path(&self.root, &book);
                let result = if folder::in_books(&self.root, &dest) || folder::in_history(&self.root, &dest) {
                    Err(folder::MANAGED_EXPORT.into())
                } else {
                    // Its receipts are copied by what is in the folder: this build may not know
                    // how a newer Money lists them.
                    let receipts = crate::books::receipts::dir_of(&path);
                    let names = crate::books::receipts::stored_in(&receipts);
                    std::fs::read(&path)
                        .and_then(|bytes| {
                            let sealed = folder::is_encrypted_bytes(&bytes);
                            let there = crate::books::receipts::copy_out(&receipts, &crate::books::receipts::dir_of(&dest), &names, sealed)?;
                            folder::export_bytes(&dest, &bytes)?;
                            Ok(there.len())
                        })
                        .map(|there| names.len() - there)
                        .map_err(|e| format!("Money couldn't write the copy ({e})."))
                };
                vec![exported(dest, result)]
            }
            other => self.job(other),
        }
    }

    /// A failed inspection must never be mistaken for an empty history.
    pub(super) fn readable_left(&self, name: String) -> Reply {
        let count = readable::count(&self.root, &name, self.local_today()).ok();
        Reply::ReadableBackups { name, count }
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
