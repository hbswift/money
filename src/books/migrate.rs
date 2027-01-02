//! The first launch after updating to books, and every launch's start: the old single
//! `money.json` becomes the first book, then the book to show is opened. Runs in `main`, before
//! the event loop.
//!
//! The move is built so the user's data can't be lost at any point:
//!
//! 1. `money.json` is read and parsed. If it can't be parsed (or is from a newer Money), the
//!    corrupt-file rule applies, as it always did: it is renamed to `money.json.corrupt-<time>`,
//!    unchanged, and the user is told. No book is made from it.
//! 2. Its exact bytes are written to `Books/Home.json` as a new file (a temp file, then a link
//!    that can't overwrite anything). If `Books/Home.json` is already there with different
//!    contents, the copy goes to `Home 2.json` (and so on): no book is ever replaced. If it is
//!    there with the same bytes (a move interrupted after this step), it is used as it is.
//! 3. The copy is read back and compared with the original, byte for byte.
//! 4. Only then is `money.json` renamed to `money.json.before-books`, kept as a backup, so the
//!    next launch doesn't move it again. If that rename fails, both copies stay, and a small
//!    marker in Books (`.money-json-moved`, holding the old file's fingerprint) records that
//!    this `money.json` already has its book: later launches only retry the rename, however
//!    much the book has been edited since. Without the marker (it couldn't be written either)
//!    the next launch finds the identical book and finishes the job.
//!
//! An interruption anywhere leaves `money.json` where it was, or a full copy in Books, or both.

use std::path::{Path, PathBuf};

use super::folder::{self, BookFile, LEGACY_FILE, Opened};
use super::vault::Keys;
use crate::model::Data;
use crate::model::book::free_name;

/// The name the old file's book gets.
pub const FIRST_BOOK: &str = "Home";
/// What `money.json` is renamed to once its book is safely in Books.
pub const BACKUP_FILE: &str = "money.json.before-books";

/// What [`migrate`] did.
#[derive(Debug, PartialEq)]
pub enum Migration {
    /// There was no `money.json`.
    Nothing,
    /// `money.json` is now the book `name` (the one-time note says so).
    Moved { name: String, backup: Option<PathBuf>, warning: Option<String> },
    /// `money.json` couldn't be parsed and was kept aside as `kept`; no book was made.
    SetAside { kept: PathBuf, reason: String },
    /// Something went wrong before the book was safely written: `money.json` is untouched and
    /// the next launch tries again.
    Failed(String),
}

/// Moves `root/money.json` into `root/Books` as described in the module docs.
pub fn migrate(root: &Path) -> Migration {
    let legacy = root.join(LEGACY_FILE);
    let bytes = match std::fs::read(&legacy) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Migration::Nothing,
        Err(e) => {
            return Migration::Failed(format!(
                "Money couldn't open your data file at {} ({e}). It hasn't been changed; Money will try again next time it opens.",
                legacy.display()
            ));
        }
    };
    if let Err(reason) = folder::parse(&bytes) {
        return match folder::set_aside(&legacy) {
            Ok(kept) => Migration::SetAside { kept, reason: reason.detail() },
            Err(e) => Migration::Failed(format!(
                "Money couldn't read your data file ({}) or move it aside ({e}). It hasn't been changed.",
                reason.detail()
            )),
        };
    }
    let marker = folder::books_dir(root).join(MOVED_MARKER);
    let mark = fingerprint(&bytes);
    if std::fs::read_to_string(&marker).is_ok_and(|m| m.trim() == mark) {
        // This very file became a book on an earlier launch; only its rename is outstanding.
        // Copying it again would make a stale duplicate of a book that has moved on since.
        if move_to_backup(root, &legacy).is_ok() {
            std::fs::remove_file(&marker).ok();
        }
        return Migration::Nothing;
    }
    let taken = folder::names(root);
    // A move cut short after the copy: the book is already there, byte for byte.
    let finished = taken.iter().find(|n| std::fs::read(folder::book_path(root, n)).is_ok_and(|b| b == bytes)).cloned();
    let name = match finished {
        Some(n) => n,
        None => {
            let name = free_name(FIRST_BOOK, &taken);
            let path = folder::book_path(root, &name);
            if let Err(e) = folder::create_bytes(&path, &bytes) {
                return Migration::Failed(format!(
                    "Money couldn't copy your data into its Books folder ({e}). Your data file hasn't been changed; Money will try again next time it opens."
                ));
            }
            if std::fs::read(&path).ok().as_deref() != Some(&bytes[..]) {
                // Our own copy, just made, is wrong: remove it; the original is untouched.
                std::fs::remove_file(&path).ok();
                return Migration::Failed(
                    "Money couldn't check the copy of your data in its Books folder. Your data file hasn't been changed; Money will try again next time it opens.".into(),
                );
            }
            name
        }
    };
    match move_to_backup(root, &legacy) {
        Ok(backup) => {
            std::fs::remove_file(&marker).ok();
            Migration::Moved { name, backup: Some(backup), warning: None }
        }
        Err(e) => {
            // Remember that this file has its book, so it isn't copied in again next time.
            std::fs::write(&marker, &mark).ok();
            Migration::Moved {
                name,
                backup: None,
                warning: Some(format!(
                    "Your data is now in its Books folder, but Money couldn't rename the old {LEGACY_FILE} ({e}). It's unchanged; you can delete it."
                )),
            }
        }
    }
}

/// In Books when `money.json` was copied in but couldn't be renamed: that file's fingerprint.
/// Not a book (no `.json`, a leading dot), so it is never listed.
pub const MOVED_MARKER: &str = ".money-json-moved";

/// A file's length and FNV-1a hash: enough to know the same `money.json` again.
fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{}-{hash:016x}", bytes.len())
}

/// Moves `money.json` to `money.json.before-books` (or `-2`, `-3`… if taken), claiming the
/// name in the same step, so nothing that appears there meanwhile is written over.
fn move_to_backup(root: &Path, legacy: &Path) -> std::io::Result<PathBuf> {
    folder::claim_free(legacy, |n| if n == 1 { root.join(BACKUP_FILE) } else { root.join(format!("{BACKUP_FILE}-{n}")) })
}

/// Everything `main` needs to start: the books, the one to open, what to tell the user.
#[derive(Debug)]
pub struct Startup {
    pub owns_folder: bool,
    pub revisions: super::revision::Revisions,
    pub books: Vec<BookFile>,
    /// The book to open and its data; `None` when there are no books (the first-launch screen).
    pub open: Option<(String, Data)>,
    /// The book to start on is encrypted and locked: its name, colour and icon (then `open`
    /// is `None`).
    pub locked: Option<(String, crate::model::BookColor, crate::model::BookIcon)>,
    /// The book to start on was saved by a newer Money in a form this build can't read: its
    /// name, colour and icon (then `open` is `None`).
    pub newer: Option<(String, crate::model::BookColor, crate::model::BookIcon)>,
    /// Problems to show in the notice banner.
    pub notices: Vec<String>,
    /// The book the old file became this launch (the one-time note).
    pub migrated: Option<String>,
}

#[cfg(test)]
/// Migrates, lists the books and opens one: `last` (the book open when the app last quit) if
/// it's still there, else the first by name. A book that can't be opened is set aside (or left
/// alone) with a notice, and the next one is tried: one bad book never keeps the others shut.
pub fn startup(root: &Path, last: Option<&str>) -> Startup {
    startup_with(root, last, &Keys::default())
}

/// [`startup`] with this session's keys: an encrypted book whose key is there opens; one
/// without stays locked, and the app starts on its lock screen.
#[cfg(test)]
pub fn startup_with(root: &Path, last: Option<&str>, keys: &Keys) -> Startup {
    startup_owning(root, last, keys, true)
}

/// What the notice says when the data folder's lock couldn't be taken.
pub const NOT_ALONE: &str = "Money couldn’t lock the data folder. Books are read-only. Check the folder’s permissions, then reopen Money.";

/// [`startup_with`]; `owns`: this process holds the data folder's lock. Without it, nothing
/// that assumes no other copy is at work runs (sweeping temp files, putting back books set
/// aside), and a notice says so.
pub fn startup_owning(root: &Path, last: Option<&str>, keys: &Keys, owns: bool) -> Startup {
    let mut revisions = super::revision::Revisions::new();
    let mut notices = Vec::new();
    if !owns {
        notices.push(NOT_ALONE.to_owned());
    }
    let mut migrated = None;
    match if owns { migrate(root) } else { Migration::Nothing } {
        Migration::Nothing => {}
        Migration::Moved { name, warning, .. } => {
            notices.extend(warning);
            migrated = Some(name);
        }
        Migration::SetAside { kept, reason } => notices.push(format!(
            "Money couldn't read your data file ({reason}). It has been kept, unchanged, as {}.",
            kept.display()
        )),
        Migration::Failed(message) => notices.push(message),
    }
    // Writes cut short by a crash leave temp files; this process holds the folder now, so
    // none of them is a write under way.
    if owns {
        super::write::sweep_temps(&folder::books_dir(root));
        notices.extend(super::revision::interrupted(&folder::books_dir(root)));
        // (The history first: what a first backup cut short left there is told by the book's own
        // files, before a password change's old ones go.)
        crate::backups::history::sweep_temps(root);
        super::receipt_change::recover(root, chrono::Local::now().naive_local());
        // Books an older Money set aside as "from a newer Money" are books again.
        notices.extend(super::recover::put_back(root).iter().map(super::recover::Recovered::words));
    }
    let mut books = folder::list(root, keys);
    let mut order: Vec<String> = Vec::new();
    order.extend(migrated.clone());
    order.extend(last.map(str::to_owned));
    order.extend(books.iter().map(|b| b.name.clone()));
    let mut open = None;
    let mut locked = None;
    let mut newer = None;
    let mut tried: Vec<String> = Vec::new();
    let mut changed = false;
    for name in order {
        if tried.contains(&name) || !books.iter().any(|b| b.name == name) {
            continue;
        }
        tried.push(name.clone());
        let path = folder::book_path(root, &name);
        let key = keys.get(&path);
        match folder::open_with(&path, key.as_ref().map_or(folder::Access::None, folder::Access::Key), owns, &mut revisions).0 {
            Opened::Ok(data) => {
                open = Some((name, *data));
                break;
            }
            Opened::Locked { color, icon, .. } => {
                // The book to open is encrypted and not unlocked: start on its lock screen.
                locked = Some((name, color, icon));
                break;
            }
            Opened::Newer { color, icon } => {
                // Shown as it is (nothing can be done to it here), never set aside.
                newer = Some((name, color, icon));
                break;
            }
            Opened::SetAside { reason, kept } => {
                changed = true;
                notices.push(set_aside_notice(&name, &reason.detail(), &kept));
            }
            Opened::Failed(message) => notices.push(message),
        }
    }
    if changed {
        // Something was set aside: list again so the switcher shows the folder as it is.
        books = folder::list(root, keys);
    }
    Startup { owns_folder: owns, revisions, books, open, locked, newer, notices, migrated }
}

/// The notice for a book whose file couldn't be read and was kept aside.
pub fn set_aside_notice(name: &str, reason: &str, kept: &Path) -> String {
    format!(
        "Money couldn't read the book \u{201c}{name}\u{201d} ({reason}). Its file has been kept, unchanged, as {}.",
        kept.display()
    )
}

#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;
