//! The store's thread and receipts (`books::receipts`): which files each book's file lists,
//! taking away those it no longer does, and the jobs about them. Part of `store.rs`'s worker.
//! A receipt's name, its bytes and its key are never logged.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::sync::Arc;

use super::{Exported, Job, Picked, PickedFile, ReceiptSource, Refile, Reply, Worker};
use crate::books::crypt::Lock;
use crate::books::receipts::{self, Lost};
use crate::books::{folder, receipt_change, write};
use crate::model::Data;
use crate::model::attachments::{FileKind, MAX_BYTES, Refused, check, is_readable_name};
use crate::model::receipt_export::{Outcome, Row, list, numbered};

fn name_of(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Worker {
    /// The receipts the book's file at `target` lists: as this session last wrote it, or read
    /// from it now.
    pub(super) fn files_listed(&mut self, target: &Path) -> BTreeSet<String> {
        if let Some(files) = self.listed.get(target) {
            return files.clone();
        }
        let files = folder::read_keyed(target, &self.keys).map(|d| d.stored_files()).unwrap_or_default();
        self.listed.insert(target.to_owned(), files.clone());
        files
    }

    /// The book at `target` has just been saved as `data`: the files it listed before and
    /// doesn't now leave its folder.
    pub(super) fn files_saved(&mut self, target: &Path, data: &Data) {
        let now = data.stored_files();
        let before = self.listed.insert(target.to_owned(), now.clone()).unwrap_or_default();
        let gone: BTreeSet<String> = before.difference(&now).cloned().collect();
        if gone.is_empty() {
            return;
        }
        let done = crate::backups::receipts::release(&self.root, &name_of(target), &gone, &receipts::dir_of(target), self.local_now());
        let left = if done.left > 0 { format!("; {} couldn\u{2019}t be removed yet", done.left) } else { String::new() };
        self.log().line("receipts", format!("{} file(s) no longer on a bill left the folder{left}", done.removed));
    }

    /// Saves the book at `path` under `lock`, its receipts written again to match: readable
    /// without one, encrypted with one. On an error nothing has changed.
    pub(super) fn save_in_form(&mut self, path: &Path, data: &Data, lock: Option<&Lock>, always: bool) -> Result<Refile, String> {
        let dir = receipts::dir_of(path);
        let change = receipt_change::prepare(&dir, data, lock.is_some())?;
        let mut data = data.clone();
        data.refile(&change.refiled);
        let saved = change.note(&dir).and_then(|()| self.replace_book(path, &data, lock, always));
        let kept = match saved {
            Ok(kept) => kept,
            Err(e) => {
                change.undo(&dir);
                return Err(format!("Money couldn't rewrite the book's file ({e})"));
            }
        };
        if kept {
            self.after_keep();
        }
        let left = receipt_change::finish(&self.root, path, self.local_now());
        Ok(Refile { changes: change.refiled, missing: change.missing, left })
    }

    /// Whether files written for the book at `path` must be encrypted; `Err` when they must
    /// and there is no key to keep theirs under.
    fn sealed(&self, path: &Path) -> Result<bool, String> {
        if self.locked_out(path) {
            return Err("The book is locked.".into());
        }
        Ok(self.keys.get(path).is_some())
    }

    fn add_receipts(&mut self, book: &str, files: &[(Arc<[u8]>, FileKind)]) -> Result<Vec<receipts::Stored>, String> {
        let path = folder::book_path(&self.root, book);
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
        Ok(done)
    }

    /// The jobs about receipts.
    pub(super) fn receipt_job(&mut self, job: Job) -> Vec<Reply> {
        match job {
            Job::ReadFiles { request, paths } => {
                let files = paths.iter().map(|p| PickedFile { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), result: pick(p) }).collect();
                vec![Reply::FilesRead { request, files }]
            }
            Job::AddReceipts { book, request, files } => vec![Reply::ReceiptsAdded { request, result: self.add_receipts(&book, &files) }],
            Job::DropReceipts { book, files } => {
                let path = folder::book_path(&self.root, &book);
                let listed = self.files_listed(&path);
                receipts::remove(&receipts::dir_of(&path), files.iter().filter(|f| !listed.contains(*f)));
                Vec::new()
            }
            Job::LookReceipts { book, files } => {
                let path = folder::book_path(&self.root, &book);
                let dir = receipts::dir_of(&path);
                let lost = files.iter().filter_map(|(name, size)| Some((name.clone(), receipts::look_at(&dir.join(name), *size).err()?))).collect::<std::collections::HashMap<String, Lost>>();
                let listed: BTreeSet<&String> = files.iter().map(|(n, _)| n).collect();
                let unlisted = receipts::stored_in(&dir).iter().filter(|n| !listed.contains(n)).count();
                if unlisted > 0 {
                    self.log().line("receipts", format!("{unlisted} file(s) in the receipts folder of \u{201c}{book}\u{201d} are on no bill; left alone"));
                }
                let readable = self.keys.get(&path).is_some() && self.owns_folder && files.iter().any(|(n, _)| is_readable_name(n) && lost.get(n) != Some(&Lost::Missing));
                vec![Reply::ReceiptsLooked { book, lost, readable }]
            }
            Job::ReadReceipt { book, file } => {
                let dir = receipts::dir(&self.root, &book);
                let result = receipts::read(&dir, &file).map(Arc::from);
                vec![Reply::ReceiptRead { file: file.stored_name().unwrap_or_default(), result }]
            }
            Job::SaveReceipt { book, from, dest } => {
                let bytes = match &from {
                    ReceiptSource::Form(b) => Ok(b.clone()),
                    ReceiptSource::Book(a) => receipts::read(&receipts::dir(&self.root, &book), a).map(Arc::from),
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
                    export(&receipts::dir(&self.root, &book), &dest, &rows, &list, &code)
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
    let file = std::fs::File::open(path).map_err(|_| Refused::Unreadable)?;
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
