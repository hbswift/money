//! The readable backups of a book that now has a password: its copies anyone can read, and the
//! receipts kept with them. Counted before they are offered for removal, removed only then.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use super::history::{Catalog, backups_dir, copy_entries, remove_copy};
use super::receipts::{self, Held};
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

/// The book `name`'s history folder, its copies that anyone can read, each with what it lists,
/// and its readable receipts.
type Found = (PathBuf, Vec<(PathBuf, BTreeSet<String>)>, Vec<Held>);

/// The book `name`'s copies on this Mac that anyone can read: intact plain Money files (the
/// handoff counts "intact readable files"), then its readable receipts.
fn files(root: &Path, name: &str, today: NaiveDate) -> io::Result<Found> {
    let c = Catalog::known(root, name, today)?;
    let Some(e) = c.live(name) else { return Ok(Default::default()) };
    let book = backups_dir(root).join(&e.folder);
    // (A half-written receipt the last start couldn't remove is readable as much as a whole one.)
    let held_in = book.join(receipts::DIR);
    crate::books::receipts::sweep_temps(&held_in);
    if crate::books::receipts::any_temps(&held_in) {
        return Err(io::Error::other("a half-written receipt can't be removed"));
    }
    let mut copies = Vec::new();
    for copy in copy_entries(&book)? {
        let (_, path) = copy?;
        let bytes = std::fs::read(&path)?;
        if !folder::is_encrypted_bytes(&bytes) && let Ok((d, _)) = folder::parse_with(&bytes, folder::Access::None) {
            copies.push((path, d.stored_files()));
        }
    }
    copies.sort(); // The stamp folders sort oldest first.
    let held = receipts::readable(&book)?;
    Ok((book, copies, held))
}

pub fn count(root: &Path, name: &str, today: NaiveDate) -> io::Result<Left> {
    files(root, name, today).map(|(_, c, r)| Left { copies: c.len(), receipts: r.len() })
}

/// Removes the book `name`'s readable copies and receipts on this Mac (never an encrypted one,
/// never one elsewhere): what went, and what couldn't be removed. A copy that stays keeps its
/// receipts. `lost`: receipts the book lists whose files aren't in its folder, which may be only
/// here (`None`: any may be): they stay encrypted.
pub fn remove(root: &Path, name: &str, lost: Option<&BTreeSet<String>>, today: NaiveDate) -> io::Result<(Left, Left)> {
    // Complete the scan before removing anything. A failed inspection can
    // then be retried without losing track of a partial removal.
    let (book, copies, files) = files(root, name, today)?;
    let (mut gone, mut left) = (Left::default(), Left::default());
    let mut needed = BTreeSet::new();
    for (file, lists) in copies {
        if remove_copy(&file) {
            gone.copies += 1;
        } else {
            left.copies += 1;
            needed.extend(lists);
        }
    }
    for h in files {
        if !needed.contains(&h.name) && receipts::stop_reading(&book, &h, lost.is_none_or(|l| l.contains(&h.name))).is_ok() { gone.receipts += 1 } else { left.receipts += 1 }
    }
    Ok((gone, left))
}

/// The copies alone, as the history's own tests count them.
#[cfg(test)]
pub mod for_tests {
    use super::*;

    pub fn readable(root: &Path, name: &str, today: NaiveDate) -> io::Result<Vec<PathBuf>> {
        files(root, name, today).map(|(_, copies, _)| copies.into_iter().map(|(p, _)| p).collect())
    }

    pub fn remove_readable(root: &Path, name: &str, today: NaiveDate) -> io::Result<(usize, usize)> {
        remove(root, name, Some(&BTreeSet::new()), today).map(|(gone, left)| (gone.copies, left.copies))
    }
}
