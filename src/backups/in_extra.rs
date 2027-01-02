//! Receipts on their way to the extra folder: what a copy there needs, what is there, and how one
//! waits and is written. Each goes once to `<folder>/<Book>/Receipts/`. What is read here is the
//! history (`receipts.rs`), on the store's thread; only [`all_there`] and [`place`] touch the extra
//! folder, on its own.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::history::{self, backups_dir};
use super::receipts::{DIR, every_held, held, with_twins, write_new};
use crate::books::receipts;
use crate::model::attachments::{is_readable_name, is_stored_name};

/// The held receipts of `files` the extra folder hasn't been given (`sent`), and the `new` ones
/// in any case. `sealed`: the copy that lists them is encrypted, so never a readable file.
pub fn to_send(book: &Path, files: Option<&BTreeSet<String>>, sealed: bool, new: &[String], sent: &[String]) -> BTreeSet<String> {
    let needed = files.map(with_twins);
    let held = held(book).into_iter().filter(|h| h.removed.is_none() && !(sealed && is_readable_name(&h.name)));
    held.map(|h| h.name).filter(|n| needed.as_ref().is_none_or(|f| f.contains(n)) && (new.contains(n) || !sent.contains(n))).collect()
}

/// The receipts `names` of a copy being made at `now` wait for the extra folder: before the copy
/// itself does, so a copy there always has them.
pub fn queue(x: &mut history::Extra, folder: &str, names: BTreeSet<String>, now: NaiveDateTime) {
    // (The copy goes there also when the clock was set back to before the folder was chosen.)
    x.since = x.since.min(history::stamp_of(now));
    x.pending.extend(names.iter().map(|n| waiting(folder, n)));
    x.receipts.extend(names);
}

/// What a copy made at `at` needs in the extra folder, by its name here and its size. `sealed`:
/// the copy is encrypted, so never a readable file. An error when that can't be told now.
pub fn needed_there(book: &Path, at: NaiveDateTime, sealed: bool) -> io::Result<Vec<(String, u64)>> {
    let needed = every_held(book)?.into_iter().filter(|h| h.removed.is_none_or(|t| t >= at) && !(sealed && is_readable_name(&h.name)));
    needed.map(|h| Ok((h.name, std::fs::metadata(&h.path)?.len()))).collect()
}

/// The receipts in the extra folder `dest`, whichever of its books' folders they are in.
pub fn all_there(dest: &Path) -> BTreeSet<(String, u64)> {
    let books = std::fs::read_dir(dest).into_iter().flatten().filter_map(Result::ok).map(|b| b.path().join(DIR)).filter(|d| receipts::real_dir(d));
    let files = books.filter_map(|d| std::fs::read_dir(d).ok()).flatten().filter_map(Result::ok);
    files.filter_map(|f| Some((receipts::holds(f.file_name().to_str()?)?.to_owned(), f.metadata().ok().filter(std::fs::Metadata::is_file)?.len()))).collect()
}

/// How a receipt is named in the extra folder's waiting list: `<Book's folder>/Receipts/<name>`.
pub fn waiting(folder: &str, name: &str) -> String {
    format!("{folder}/{DIR}/{name}")
}

/// The book's folder and the stored name of such an entry.
pub fn parts(rel: &str) -> Option<(&str, &str)> {
    match rel.split('/').collect::<Vec<_>>().as_slice() {
        [book, DIR, name] if history::plain_folder(book) && is_stored_name(name) => Some((book, name)),
        _ => None,
    }
}

/// The files in the history now that the receipt `rel` waits for, removed since or not: more
/// than one when one of them is damaged. An error when that can't be told.
pub fn waiting_at(root: &Path, rel: &str) -> io::Result<Vec<PathBuf>> {
    let Some((book, name)) = parts(rel) else { return Ok(Vec::new()) };
    Ok(every_held(&backups_dir(root).join(book))?.into_iter().filter(|h| h.name == name).map(|h| h.path).collect())
}

/// Writes a receipt into `to` unless it is there already (`same`, or the same bytes). What is
/// there under its name with other bytes (cut short by a crash) is left, and it goes beside it.
/// Where it was written, if it had to be.
pub fn place(to: &Path, name: &str, bytes: &[u8], same: impl Fn(&[u8]) -> bool) -> io::Result<Option<PathBuf>> {
    // (Nothing is written through a link in its place.)
    if !receipts::real_dir(to) && std::fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::other(format!("{} isn\u{2019}t a folder", to.display())));
    }
    for n in 1..10 {
        let path = to.join(if n == 1 { name.to_owned() } else { format!("{name} {n}") });
        // (A link to the very file isn't one of its own.)
        if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
            continue;
        }
        match std::fs::read(&path) {
            Ok(there) if there == bytes || same(&there) => return Ok(None),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        return write_new(&path, bytes).map(|()| Some(path));
    }
    Err(io::Error::other("no free name"))
}
