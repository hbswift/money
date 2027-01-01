//! Receipts in the history on this Mac: each file once, for as long as a copy may need it.
//! Synchronous, on the store's thread, like `history.rs`; the design is in
//! `docs/choices/receipts.md`.
//!
//! - `Backups/<Book>/Receipts/<stored name>`, a hard link to the book's own file where the
//!   volume allows (stored files never change), a copy where it doesn't. They go in as the
//!   copy that lists them is kept ([`hold`]).
//! - Once the book no longer lists a file its name here gains `.removed-<when>` ([`release`]),
//!   and it goes when no copy made by then is left ([`prune`]). Only dates are compared, so
//!   copies Money has no password for count too.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::history::{self, Catalog, Entry, STAMP, backups_dir, copies_in};
use crate::books::{receipts, write};
use crate::model::attachments::{is_readable_name, is_stored_name};

/// The folder in a book's history.
pub const DIR: &str = "Receipts";
const REMOVED: &str = ".removed-";

/// Whether `source` is a copy as Money files them, here or in an extra folder: in a folder
/// named for when it was made (`2026-11-20 090000`, or that and a number).
pub fn is_copy(source: &Path) -> bool {
    source.parent().and_then(Path::file_name).and_then(|n| n.to_str()).and_then(|n| n.get(..17)).is_some_and(|n| NaiveDateTime::parse_from_str(n, STAMP).is_ok())
}

/// A file in the history.
#[derive(Debug)]
pub struct Held {
    pub name: String,
    pub path: PathBuf,
    pub removed: Option<NaiveDateTime>,
}

/// The files in the history folder `book`.
pub fn held(book: &Path) -> Vec<Held> {
    let dir = book.join(DIR);
    if !receipts::real_dir(book) || !receipts::real_dir(&dir) {
        return Vec::new();
    }
    let entries = std::fs::read_dir(&dir).into_iter().flatten().filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|t| t.is_file()));
    entries
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let (name, removed) = match file.split_once(REMOVED) {
                Some((name, when)) => (name, Some(NaiveDateTime::parse_from_str(when, STAMP).ok()?)),
                None => (file.as_str(), None),
            };
            is_stored_name(name).then(|| Held { name: name.to_owned(), path: e.path(), removed })
        })
        .collect()
}

/// Puts the book's file `name` in the history folder `book`.
fn put(live: &Path, name: &str, book: &Path) -> io::Result<()> {
    let (from, dir) = (live.join(name), book.join(DIR));
    if !receipts::real_dir(live) || !std::fs::symlink_metadata(&from)?.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    std::fs::create_dir_all(&dir)?;
    if !receipts::real_dir(&dir) {
        return Err(io::Error::other("the history's receipts folder isn't a folder"));
    }
    let to = dir.join(name);
    #[cfg(test)]
    let linked = if dir.join(".no-links").exists() { Err(io::ErrorKind::Unsupported.into()) } else { std::fs::hard_link(&from, &to) };
    #[cfg(not(test))]
    let linked = std::fs::hard_link(&from, &to);
    if linked.is_err() {
        let bytes = receipts::raw(&from).map_err(|_| io::Error::other("the receipt couldn't be read"))?;
        write::create_external_checked(&to, &bytes, |tmp| if std::fs::read(tmp)? == bytes { Ok(()) } else { Err(io::Error::other("the receipt didn't read back the same")) }).map_err(io::Error::other)?;
    }
    Ok(())
}

/// Marks a held file as no longer the book's: when it was removed, or the newest copy's time
/// if the clock is behind that copy (which may list it).
fn mark(h: &Held, newest: Option<NaiveDateTime>, now: NaiveDateTime) -> bool {
    let when = newest.map_or(now, |n| n.max(now));
    std::fs::rename(&h.path, h.path.with_file_name(format!("{}{REMOVED}{}", h.name, when.format(STAMP)))).is_ok()
}

/// As a copy of the book is kept that lists `files`: each goes into the history folder `book`
/// once, and waits for the extra folder. One that can't be held is remembered in `entry`, so
/// that removing it from the bill later leaves it in the book's folder; one that isn't there is
/// missing from the copy too. Nothing here stops a save.
pub fn hold(live: &Path, files: &BTreeSet<String>, book: &Path, entry: &mut Entry, now: NaiveDateTime) {
    let here = held(book);
    let newest = copies_in(book).last().map(|(at, _)| *at);
    // Left unmarked by a crash between a save and what follows it.
    for h in here.iter().filter(|h| h.removed.is_none() && !files.contains(&h.name)) {
        mark(h, newest, now);
    }
    for name in files.iter().filter(|n| !here.iter().any(|h| h.name == **n)) {
        let failed = put(live, name, book).is_err_and(|e| e.kind() != io::ErrorKind::NotFound);
        entry.unheld.retain(|u| u != name);
        if failed {
            entry.unheld.push(name.clone());
        }
    }
    if receipts::real_dir(&book.join(DIR)) {
        write::sync_dir(&book.join(DIR));
    }
}

/// What came of taking files from a book's folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Released {
    pub removed: usize,
    /// Still in the folder, unlisted.
    pub left: usize,
}

/// The book `name` was saved without `gone`: what its copies need is marked as removed in the
/// history, and then the files leave the book's folder `live`.
pub fn release(root: &Path, name: &str, gone: &BTreeSet<String>, live: &Path, now: NaiveDateTime) -> Released {
    let mut keep = 0;
    let mut go: Vec<&String> = gone.iter().collect();
    match Catalog::load(root, now.date()) {
        Ok(mut c) => {
            if let Some(at) = c.books.iter().position(|b| b.is(name)) {
                let book = backups_dir(root).join(&c.books[at].folder);
                let newest = copies_in(&book).last().map(|(t, _)| *t);
                // A copy lists these and the history hasn't got them: they stay unless it can now.
                let stuck: Vec<String> = c.books[at].unheld.iter().filter(|u| gone.contains(*u) && newest.is_some()).filter(|u| put(live, u, &book).is_err()).cloned().collect();
                go.retain(|n| !stuck.contains(n));
                keep = stuck.len();
                // One that can't be marked is kept, and marked when the next copy is.
                held(&book).iter().filter(|h| h.removed.is_none() && gone.contains(&h.name)).for_each(|h| {
                    mark(h, newest, now);
                });
                let before = c.books[at].unheld.len();
                c.books[at].unheld.retain(|u| !gone.contains(u) || stuck.contains(u));
                if before != c.books[at].unheld.len() {
                    c.save(root).ok();
                }
                prune(&book);
            }
        }
        // Not knowing what the history needs, nothing goes.
        Err(_) => {
            keep = go.len();
            go.clear();
        }
    }
    let left = receipts::remove(live, go.iter().copied());
    Released { removed: go.len() - left, left: keep + left }
}

/// Before the book `name` goes to the Trash: everything in its folder is held, since a book
/// that is locked can't say which files its copies list.
pub fn hold_all(root: &Path, name: &str, live: &Path, now: NaiveDateTime) {
    let files: BTreeSet<String> = receipts::stored_in(live).into_iter().collect();
    if files.is_empty() {
        return;
    }
    let Ok(mut c) = Catalog::load(root, now.date()) else { return };
    let Some(entry) = c.books.iter_mut().find(|b| b.is(name)) else { return };
    let book = backups_dir(root).join(&entry.folder);
    if copies_in(&book).is_empty() {
        return;
    }
    let here: BTreeSet<String> = held(&book).into_iter().map(|h| h.name).collect();
    for name in files.difference(&here) {
        put(live, name, &book).ok();
    }
}

/// Removes what no copy left in the history folder `book` can need: a file removed before the
/// oldest of them was made.
pub fn prune(book: &Path) {
    let files = held(book);
    if files.is_empty() {
        return;
    }
    let oldest = copies_in(book).first().map(|(at, _)| *at);
    for h in files {
        if h.removed.is_some_and(|t| oldest.is_none_or(|at| at > t)) {
            std::fs::remove_file(&h.path).ok();
        }
    }
    std::fs::remove_dir(book.join(DIR)).ok();
}

/// Removes every receipt in the history folder `book` (its copies have gone).
pub fn clear(book: &Path) {
    for h in held(book) {
        std::fs::remove_file(&h.path).ok();
    }
    std::fs::remove_dir(book.join(DIR)).ok();
}

/// The receipts in the history folder `book` anyone can read.
pub fn readable(book: &Path) -> Vec<PathBuf> {
    held(book).into_iter().filter(|h| is_readable_name(&h.name)).map(|h| h.path).collect()
}

// ---- The extra folder ----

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

/// Where the receipt `rel` waits for is in the history now, removed since or not.
pub fn waiting_at(root: &Path, rel: &str) -> Option<PathBuf> {
    let (book, name) = parts(rel)?;
    held(&backups_dir(root).join(book)).into_iter().find(|h| h.name == name).map(|h| h.path)
}

/// Writes a receipt into the extra folder's `to` unless it is there already. What is there
/// under its name with other bytes (cut short by a crash) is left, and it goes beside it.
pub fn place(to: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    for n in 1..10 {
        let path = to.join(if n == 1 { name.to_owned() } else { format!("{name} {n}") });
        match std::fs::read(&path) {
            Ok(there) if there == bytes => return Ok(()),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        return write::create_external_checked(&path, bytes, |tmp| if std::fs::read(tmp)? == bytes { Ok(()) } else { Err(io::Error::other("the receipt didn't read back the same")) }).map_err(io::Error::other);
    }
    Err(io::Error::other("no free name"))
}
