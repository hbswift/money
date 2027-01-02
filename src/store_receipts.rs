//! The store's thread and receipts (`books::receipts`): which files each book's file lists,
//! taking away those it no longer does, and the jobs about them. Part of `store.rs`'s worker.
//! A receipt's name, its bytes and its key are never logged.

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{Exported, Job, Picked, PickedFile, ReceiptSource, Refile, Reply, Worker};
use crate::books::crypt::Lock;
use crate::books::vault::Keys;
use crate::books::receipts::{self, Lost};
use crate::books::{folder, receipt_change, strays, write};
use crate::model::Data;
use crate::model::attachments::{FileKind, MAX_BYTES, Refiled, Refused, check, is_readable_name};
use crate::model::receipt_export::{Outcome, Row, list, numbered};

fn name_of(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What the store knows of the books' receipts.
#[derive(Default)]
pub(super) struct Known {
    /// The files each book's file lists, as last read or written here.
    pub(super) listed: HashMap<PathBuf, BTreeSet<String>>,
    /// The files written in this session that no backup can list yet.
    pub(super) fresh: BTreeSet<String>,
    /// Those of them written for a bill and not in a saved book yet: on their way to it.
    pub(super) coming: BTreeSet<String>,
    /// Those that were on a bill, whether or not a book with them was ever saved: one that
    /// isn't any more when a book is goes.
    was_listed: BTreeSet<String>,
    /// What took the place of each readable file encrypted unasked, by the old stored name. The
    /// app is told, but a save can be on its way with the old names already.
    replaced: HashMap<String, (PathBuf, Refiled)>,
}

impl Known {
    /// No key of a receipt is kept longer than its book's, however that went: locked, by itself or
    /// not, or deleted.
    pub(super) fn forget_keys(&mut self, keys: &Keys) {
        self.replaced.retain(|_, (book, _)| keys.get(book).is_some());
    }

    /// Gives `data`, as the app handed it over for the book at `target`, the names of the files
    /// that are there now.
    pub(super) fn follow(&self, target: &Path, data: &mut Data) {
        if self.replaced.is_empty() {
            return;
        }
        let dir = receipts::dir_of(target);
        let there = |n: &str| std::fs::symlink_metadata(dir.join(n)).is_ok();
        // (Also while the old file is still there: it waits only to be taken away.)
        let now: Vec<Refiled> = data.attachments().filter_map(|(_, a)| {
            let old = a.stored_name()?;
            let (_, new) = self.replaced.get(&old)?;
            Some(Refiled { id: a.id, ..new.clone() })
        }).filter(|r| there(&receipts::name_for(&r.file, FileKind::Pdf, r.key.is_some()))).collect();
        data.refile(&now);
    }

    /// The app holds the book as `data`, to be saved.
    pub(super) fn arrived(&mut self, data: &Data) {
        if self.coming.is_empty() {
            return;
        }
        let listed = data.stored_files();
        let (here, coming) = std::mem::take(&mut self.coming).into_iter().partition(|n| listed.contains(n));
        self.coming = coming;
        self.was_listed.extend::<BTreeSet<String>>(here);
    }
}

impl Worker {
    /// The receipts the book's file at `target` lists: as this session last read or wrote it,
    /// or read from it now. `None` when that can't be told, which is never "none".
    pub(super) fn files_listed(&self, target: &Path) -> Option<BTreeSet<String>> {
        self.files.listed.get(target).cloned().or_else(|| folder::read_keyed(target, &self.keys).ok().map(|d| d.stored_files()))
    }

    /// The app handed over the book at `path` as `data`: to be saved, or for a job.
    pub(super) fn take_over(&mut self, path: &Path, data: &mut Data) {
        if let Some(now) = self.target(path) {
            self.files.follow(&now, data);
        }
        self.files.arrived(data);
    }

    /// The book at `target` was read as `data`: what it lists now is what counts, and a change
    /// of password cut short is settled.
    pub(super) fn files_opened(&mut self, target: &Path, data: &Data) {
        let listed = data.stored_files();
        if self.owns_folder {
            receipt_change::settle(&self.root, target, Some(&listed), &self.files.fresh, self.local_now());
        }
        self.files.listed.insert(target.to_owned(), listed);
    }

    /// The book at `target` has just been saved as `data`: the files it listed `before` and
    /// doesn't now leave its folder, and so does what an earlier change of password left.
    pub(super) fn files_saved(&mut self, target: &Path, before: Option<BTreeSet<String>>, data: &Data) {
        let now = data.stored_files();
        let (dir, at) = (receipts::dir_of(target), self.local_now());
        let here = |n: &String| std::fs::symlink_metadata(dir.join(n)).is_ok();
        let (ours, others) = std::mem::take(&mut self.files.was_listed).into_iter().partition(here);
        self.files.was_listed = others;
        let before: BTreeSet<String> = before.unwrap_or_default().union(&ours).cloned().collect();
        let gone: BTreeSet<String> = before.difference(&now).cloned().collect();
        receipt_change::settle(&self.root, target, Some(&now), &self.files.fresh, at);
        self.files.coming.retain(|n| !now.contains(n));
        self.files.listed.insert(target.to_owned(), now);
        if gone.is_empty() {
            return;
        }
        let done = crate::backups::receipts::release(&self.root, &name_of(target), &gone, &dir, at, &self.files.fresh);
        // One that couldn't go is tried again with the next save.
        self.files.was_listed.extend(gone.into_iter().filter(|n| std::fs::symlink_metadata(dir.join(n)).is_ok()));
        let left = if done.left > 0 { format!("; {} couldn\u{2019}t be removed yet", done.left) } else { String::new() };
        self.log().line("receipts", format!("{} file(s) no longer on a bill left the folder{left}", done.removed));
        // One the history took only now goes on to the extra folder.
        self.send_copies();
    }

    /// Saves the book at `path` under `lock`, its receipts written again to match: readable
    /// without one, encrypted with one. `always`: even when none has to be.
    pub(super) fn save_in_form(&mut self, path: &Path, data: &Data, lock: Option<&Lock>, always: bool) -> Result<Refile, String> {
        let unwritten = |e: &io::Error| format!("Money couldn't rewrite the book's file ({e})");
        // What is known of the book is of the file opened here, so it has to be that file still.
        let as_it_is = self.revisions.get(path).ok_or_else(|| io::Error::other(crate::books::revision::CONFLICT)).and_then(|r| r.check(path)).map_err(|e| unwritten(&e))?;
        let listed = self.files_listed(path).ok_or("Money couldn\u{2019}t read which receipts the book lists")?;
        receipt_change::settle(&self.root, path, Some(&listed), &self.files.fresh, self.local_now());
        if lock.is_some() {
            // What was put back under a duplicate's name is given to the backups that list it
            // first. (Without a password the duplicates stay as they are.)
            let dir = receipts::dir_of(path);
            receipt_change::strays_can_be_read(&dir)?;
            crate::backups::receipts::hold_strays(&self.root, &name_of(path), &dir, self.local_now())
                .map_err(|e| format!("Money couldn\u{2019}t keep a receipt in the folder with the book\u{2019}s backups ({e})"))?;
        }
        let change = receipt_change::prepare(path, data, lock.is_some(), &listed, &self.files.coming)?;
        let mut data = data.clone();
        data.refile(&change.refiled);
        if always || !change.refiled.is_empty() {
            match self.replace_book(path, &data, lock, always, Some(&change)) {
                Ok(true) => self.after_keep(),
                Ok(false) => {}
                Err(e) => {
                    change.undo();
                    return Err(unwritten(&e));
                }
            }
        } else {
            // Only readable files no bill lists: nothing in the book changes for them, so the
            // book as it is counts as the new one.
            change.note(&[], &as_it_is).inspect_err(|_| change.undo()).map_err(|e| format!("Money couldn\u{2019}t look after the book\u{2019}s receipts ({e})"))?;
        }
        let now = self.files_listed(path);
        let left = receipt_change::settle(&self.root, path, now.as_ref(), &self.files.fresh, self.local_now());
        self.send_copies();
        Ok(Refile { changes: change.refiled, missing: change.missing, left })
    }

    /// The book at `path` is the one on screen now. Only now is the one before it done with: had
    /// this one not opened, the app would go on with that one as it has it, and a receipt
    /// encrypted behind its back would be lost at the next save.
    pub(super) fn now_open(&mut self, path: &Path) {
        if let Some(before) = self.keys.open_path().filter(|p| p != path) {
            self.protect_returned(&before);
        }
        self.keys.set_open(Some(path));
    }

    /// Money is quitting. (Asked before it does, so that what can't be done is said.)
    pub(super) fn leave_for_good(&mut self) {
        if let Some(open) = self.keys.open_path() {
            self.protect_returned(&open);
        }
        self.checkpoint_windows();
    }

    /// The unlocked book at `path` is being left: a readable receipt that came back to it and
    /// hasn't been encrypted (something was open on screen) is now.
    pub(super) fn protect_returned(&mut self, path: &Path) {
        let Some(lock) = self.keys.get(path).filter(|_| self.owns_folder) else { return };
        if !strays::any_readable(&receipts::dir_of(path)) {
            return;
        }
        // This saves the book as it is on disk. What the app has and couldn't save isn't in it, and
        // isn't removed for that.
        let unsaved = std::mem::take(&mut self.files.was_listed);
        let done = folder::read_keyed(path, &self.keys).map_err(|e| e.to_string()).and_then(|d| {
            if d.is_newer() {
                return Ok(Refile::default());
            }
            let r = self.save_in_form(path, &d, Some(&lock), false)?;
            let old = |c: &Refiled| d.attachment(c.id).and_then(|(_, a)| a.stored_name());
            self.files.replaced.extend(r.changes.iter().filter_map(|c| Some((old(c)?, (path.to_owned(), c.clone())))));
            Ok(r)
        });
        self.files.was_listed.extend(unsaved);
        let said = match &done {
            Ok(r) => format!("encrypted {} receipt(s) that had come back; {} readable file(s) still in the folder", r.changes.len(), r.left),
            Err(why) => format!("couldn\u{2019}t encrypt receipts that had come back: {why}"),
        };
        self.log().line("receipts", said);
        // The app is told in any case: should it stay in the book after all, it has to know
        // what the book lists now.
        self.lock().replies.push(Reply::ReceiptsProtected { name: name_of(path), result: done });
    }

    /// Whether files written for the book at `path` must be encrypted; `Err` when they must
    /// and there is no key to keep theirs under.
    fn sealed(&self, path: &Path) -> Result<bool, String> {
        if self.locked_out(path) {
            return Err("The book is locked.".into());
        }
        Ok(self.keys.get(path).is_some())
    }

    /// The file of the book called `book` when this was asked, wherever it is now.
    fn book_now(&self, book: &str) -> Option<PathBuf> {
        self.target(&folder::book_path(&self.root, book))
    }

    /// Its receipts folder.
    fn folder_now(&self, book: &str) -> PathBuf {
        self.book_now(book).map_or_else(|| receipts::dir(&self.root, book), |p| receipts::dir_of(&p))
    }

    fn add_receipts(&mut self, book: &str, files: &[(Arc<[u8]>, FileKind)]) -> Result<Vec<receipts::Stored>, String> {
        let path = self.book_now(book).ok_or("The book was moved to the Trash.")?;
        let sealed = self.sealed(&path)?;
        let dir = receipts::dir_of(&path);
        let mut done: Vec<receipts::Stored> = Vec::new();
        for (bytes, kind) in files {
            match receipts::store(&dir, bytes, *kind, sealed) {
                Ok(s) => done.push(s),
                Err(e) => {
                    receipts::remove(&dir, done.iter().map(|s| &s.name));
                    return Err(match e.kind() {
                        io::ErrorKind::StorageFull => "There isn\u{2019}t enough space for the receipt. Free some space and try again.".into(),
                        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => "Money can\u{2019}t write to the book\u{2019}s receipts folder. Check its permissions and try again.".into(),
                        _ => format!("Money couldn\u{2019}t save the receipt ({e})."),
                    });
                }
            }
        }
        self.files.fresh.extend(done.iter().map(|s| s.name.clone()));
        self.files.coming.extend(done.iter().map(|s| s.name.clone()));
        Ok(done)
    }

    /// The jobs about receipts.
    pub(super) fn receipt_job(&mut self, job: Job) -> Vec<Reply> {
        match job {
            Job::ReadFiles { request, paths } => {
                let files = paths.iter().map(|p| PickedFile { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), result: pick(p) }).collect();
                vec![Reply::FilesRead { request, files }]
            }
            Job::AddReceipts { book, request, files } => {
                let result = self.add_receipts(&book, &files);
                vec![Reply::ReceiptsAdded { book, request, result }]
            }
            Job::DropReceipts { book, files } => {
                // Only files written in this session, and only when the book is known not to list them.
                if let Some((path, listed)) = self.book_now(&book).and_then(|p| Some((self.files_listed(&p)?, p))).map(|(l, p)| (p, l)) {
                    receipts::remove(&receipts::dir_of(&path), files.iter().filter(|f| self.files.coming.contains(*f) && !listed.contains(*f)));
                }
                self.files.coming.retain(|n| !files.contains(n));
                Vec::new()
            }
            Job::LookReceipts { book, files } => {
                let dir = self.folder_now(&book);
                let path = self.book_now(&book).unwrap_or_else(|| folder::book_path(&self.root, &book));
                let lost = files.iter().filter_map(|(name, size)| Some((name.clone(), receipts::look_at(&dir.join(name), *size).err()?))).collect::<HashMap<String, Lost>>();
                let listed: BTreeSet<&String> = files.iter().map(|(n, _)| n).collect();
                let unlisted: Vec<String> = receipts::stored_in(&dir).into_iter().filter(|n| !listed.contains(n)).collect();
                if !unlisted.is_empty() {
                    self.log().line("receipts", format!("{} file(s) in the receipts folder of \u{201c}{book}\u{201d} are on no bill", unlisted.len()));
                }
                let in_the_open = files.iter().any(|(n, _)| is_readable_name(n) && lost.get(n) != Some(&Lost::Missing)) || unlisted.iter().any(|n| is_readable_name(n) && !self.files.coming.contains(n)) || strays::list(&dir).is_ok_and(|s| !s.is_empty());
                let readable = self.keys.get(&path).is_some() && self.owns_folder && in_the_open;
                vec![Reply::ReceiptsLooked { book, lost, readable }]
            }
            Job::ReadReceipt { book, file } => {
                let result = receipts::read(&self.folder_now(&book), &file).map(Arc::from);
                vec![Reply::ReceiptRead { file: file.stored_name().unwrap_or_default(), result }]
            }
            Job::SaveReceipt { book, from, dest } => {
                let bytes = match &from {
                    ReceiptSource::Form(b) => Ok(b.clone()),
                    ReceiptSource::Book(a) => receipts::read(&self.folder_now(&book), a).map(Arc::from),
                };
                let result = match bytes {
                    _ if folder::in_books(&self.root, &dest) || folder::in_history(&self.root, &dest) => Err(folder::MANAGED_EXPORT.to_owned()),
                    Ok(b) => folder::export_bytes(&dest, &b).map_err(|e| format!("Money couldn\u{2019}t save the copy ({e}).")),
                    Err(_) => Err("The receipt\u{2019}s file can\u{2019}t be read, so no copy was saved.".into()),
                };
                vec![Reply::ReceiptSaved { dest, result }]
            }
            Job::ProtectReceipts { name, data } => {
                let path = folder::book_path(&self.root, &name);
                let result = match self.keys.get(&path) {
                    Some(lock) => self.save_in_form(&path, &data, Some(&lock), false),
                    None => Err("The book is locked".into()),
                };
                vec![Reply::ReceiptsProtected { name, result }]
            }
            Job::ExportReceipts { book, dest, rows, list, code } => {
                let result = if folder::in_books(&self.root, &dest.join("x")) || folder::in_history(&self.root, &dest.join("x")) {
                    Err(folder::MANAGED_EXPORT.to_owned())
                } else {
                    export(&self.folder_now(&book), &dest, &rows, &list, &code)
                };
                vec![Reply::ReceiptsExported { dest, result }]
            }
            other => self.job(other),
        }
    }
}

/// Reads a file chosen for a bill, no further than the largest there may be.
fn pick(path: &Path) -> Result<Picked, Refused> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    // A pipe would hold up the store's thread for as long as nobody writes to it.
    let waits_for_nobody = rustix::fs::OFlags::NONBLOCK.bits() as i32;
    let file = std::fs::File::options().read(true).custom_flags(waits_for_nobody).open(path).map_err(|_| Refused::Unreadable)?;
    let meta = file.metadata().map_err(|_| Refused::Unreadable)?;
    if !meta.is_file() {
        return Err(if meta.is_dir() { Refused::WrongType } else { Refused::Unreadable });
    }
    if meta.len() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|_| Refused::Unreadable)?;
    let kind = check(&bytes)?;
    Ok(Picked { kind, sha256: receipts::checksum(&bytes), bytes: bytes.into() })
}

/// Writes `bytes` to the first free name of `name(1)`, `name(2)`… in `dir`, replacing nothing.
fn write_free(dir: &Path, bytes: &[u8], name: impl Fn(u32) -> String) -> io::Result<String> {
    for n in 1..10_000 {
        let name = name(n);
        match write::create_external_checked(&dir.join(&name), bytes, |tmp| if std::fs::read(tmp)? == bytes { Ok(()) } else { Err(io::Error::other("the copy didn't read back the same")) }) {
            Ok(()) => return Ok(name),
            Err(write::PlaceError::Exists) => continue,
            Err(write::PlaceError::Io(e)) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn export(from: &Path, dest: &Path, rows: &[Row], list_name: &str, code: &str) -> Result<Exported, String> {
    let mut done = Exported::default();
    let mut outcomes: Vec<Vec<Outcome>> = Vec::with_capacity(rows.len());
    let failed = |e: io::Error, files: usize| {
        let so_far = match files {
            0 => "Nothing was exported.".to_owned(),
            1 => "1 file was exported before that, without the list.".to_owned(),
            n => format!("{n} files were exported before that, without the list."),
        };
        match e.kind() {
            io::ErrorKind::StorageFull => format!("There isn\u{2019}t enough space on this disk. {so_far}"),
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => format!("Money can\u{2019}t write to this folder. {so_far}"),
            _ => format!("Money couldn\u{2019}t write a file ({e}). {so_far}"),
        }
    };
    for r in rows {
        let mut of_row = Vec::with_capacity(r.files.len());
        for a in &r.files {
            of_row.push(match receipts::read(from, a) {
                Ok(bytes) => {
                    let name = write_free(dest, &bytes, |n| numbered(&r.stem, a.kind.ending(), n)).map_err(|e| failed(e, done.files))?;
                    done.files += 1;
                    Outcome::Saved(name)
                }
                Err(Lost::Missing) => Outcome::Missing,
                Err(_) => Outcome::Unusable,
            });
        }
        done.missing += of_row.iter().filter(|o| !matches!(o, Outcome::Saved(_))).count();
        outcomes.push(of_row);
    }
    done.list = write_free(dest, list(rows, &outcomes, code).as_bytes(), |n| numbered(list_name, "csv", n)).map_err(|e| failed(e, done.files))?;
    Ok(done)
}

#[cfg(test)]
#[path = "store_receipts_tests.rs"]
mod tests;
