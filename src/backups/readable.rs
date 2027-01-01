//! The readable backups of a book that now has a password: its copies anyone can read, and the
//! receipts kept with them. Counted before they are offered for removal, removed only then.

use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use super::history::{Catalog, backups_dir, copy_entries, remove_copy};
use super::receipts;
use crate::books::folder;

/// What anyone can read of a book's history on this Mac.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Left {
    pub copies: usize,
    pub receipts: usize,
}

impl Left {
    pub fn is_none(self) -> bool {
        self == Left::default()
    }
}

/// The book `name`'s copies on this Mac that anyone can read: intact plain Money files (the
/// handoff counts "intact readable files"), then its readable receipts.
pub fn files(root: &Path, name: &str, today: NaiveDate) -> io::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let c = Catalog::known(root, name, today)?;
    let Some(e) = c.live(name) else { return Ok(Default::default()) };
    let book = backups_dir(root).join(&e.folder);
    let mut copies = Vec::new();
    for copy in copy_entries(&book)? {
        let (_, path) = copy?;
        let bytes = std::fs::read(&path)?;
        if !folder::is_encrypted_bytes(&bytes) && folder::parse_with(&bytes, folder::Access::None).is_ok() {
            copies.push(path);
        }
    }
    copies.sort(); // The stamp folders sort oldest first.
    Ok((copies, receipts::readable(&book)))
}

pub fn count(root: &Path, name: &str, today: NaiveDate) -> io::Result<Left> {
    files(root, name, today).map(|(c, r)| Left { copies: c.len(), receipts: r.len() })
}

/// Removes the book `name`'s readable copies and receipts on this Mac (never an encrypted one,
/// never one elsewhere): what went, and what couldn't be removed.
pub fn remove(root: &Path, name: &str, today: NaiveDate) -> io::Result<(Left, Left)> {
    // Complete the scan before removing anything. A failed inspection can
    // then be retried without losing track of a partial removal.
    let (copies, files) = files(root, name, today)?;
    let (mut gone, mut left) = (Left::default(), Left::default());
    for file in copies {
        if remove_copy(&file) { gone.copies += 1 } else { left.copies += 1 }
    }
    for file in files {
        std::fs::remove_file(&file).ok();
        if std::fs::symlink_metadata(&file).is_ok() { left.receipts += 1 } else { gone.receipts += 1 }
    }
    Ok((gone, left))
}

/// The copies alone, as the history's own tests count them.
#[cfg(test)]
pub mod for_tests {
    use super::*;

    /// A book that lists no receipts.
    pub static NONE: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    pub fn readable(root: &Path, name: &str, today: NaiveDate) -> io::Result<Vec<PathBuf>> {
        files(root, name, today).map(|(copies, _)| copies)
    }

    pub fn remove_readable(root: &Path, name: &str, today: NaiveDate) -> io::Result<(usize, usize)> {
        remove(root, name, today).map(|(gone, left)| (gone.copies, left.copies))
    }
}
