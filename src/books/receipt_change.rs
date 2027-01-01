//! Setting or removing a password, for a book's receipts: every file written again in its new
//! form under a new name, so that at every moment the book on disk lists files that exist
//! (`docs/choices/receipts.md` has the table of crashes). In order:
//!
//! 1. [`prepare`] chooses the new files' names and writes a note of them in the folder, then
//!    the files, beside the old ones. The note is first: while a password is being removed the
//!    new files are readable, and a crash must not leave one that nobody knows of.
//! 2. [`Change::note`]: the note again, with exactly what was written and what it replaces.
//! 3. The store saves the book with [`Change::refiled`] in one exchange.
//! 4. [`finish`]: the files the book no longer lists go, then the note.
//!
//! [`finish`] runs again at every start while a note is there. It looks at what the book's
//! file is now, encrypted or not, to know whether step 3 happened, so it needs no password.

use std::collections::BTreeSet;
use std::path::Path;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::receipts::{self, Lost};
use super::{crypt, folder, write};
use crate::model::Data;
use crate::model::attachments::{Attachment, Refiled, is_stored_name};

/// The note's file in the receipts folder.
const NOTE: &str = ".changing.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// The book is to be encrypted (else: readable).
    sealed: bool,
    old: Vec<String>,
    new: Vec<String>,
}

/// What a change of form needs of the book.
#[derive(Debug, Default)]
pub struct Change {
    pub refiled: Vec<Refiled>,
    /// The entries left as they were because their files weren't there.
    pub missing: usize,
    note: Note,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        self.refiled.is_empty()
    }

    /// Step 2. An entry whose file was missing or didn't decrypt stays, so its file must not be
    /// on the list of old ones. With nothing to replace the note goes.
    pub fn note(&self, dir: &Path) -> std::io::Result<()> {
        if self.is_empty() {
            std::fs::remove_file(dir.join(NOTE)).ok();
            return Ok(());
        }
        self.write(dir)
    }

    fn write(&self, dir: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(&self.note).map_err(std::io::Error::other)?;
        write::export_bytes(&dir.join(NOTE), &bytes)
    }

    /// The book wasn't saved: the new files go, and the note.
    pub fn undo(&self, dir: &Path) {
        receipts::remove(dir, &self.note.new);
        std::fs::remove_file(dir.join(NOTE)).ok();
    }
}

/// Step 1: writes `data`'s files in `dir` again, encrypted (`sealed`) or readable. On an error
/// what was written goes, and the words say why.
pub fn prepare(dir: &Path, data: &Data, sealed: bool) -> Result<Change, String> {
    // Removing a password touches only what is encrypted; setting one gives every file a new
    // key (one left from before is in readable backups of the book).
    let files: Vec<(&Attachment, String)> = data.attachments().filter_map(|(_, a)| Some((a, a.stored_name()?))).filter(|(a, _)| sealed || a.key.is_some()).collect();
    if files.is_empty() || !receipts::real_dir(dir) {
        return Ok(Change { missing: files.len(), ..Change::default() });
    }
    let unwritten = |e: &dyn std::fmt::Display| format!("Money couldn\u{2019}t write the book\u{2019}s receipts again ({e})");
    let digits = files.iter().map(|_| crypt::file_digits()).collect::<Result<Vec<String>, String>>().map_err(|e| unwritten(&e))?;
    let planned = files.iter().zip(&digits).map(|((a, _), d)| receipts::name_for(d, a.kind, sealed)).collect();
    let mut change = Change { note: Note { sealed, old: Vec::new(), new: planned }, ..Change::default() };
    change.write(dir).map_err(|e| unwritten(&e))?;
    let mut written = Vec::new();
    for ((a, name), digits) in files.into_iter().zip(digits) {
        let bytes = match receipts::raw(&dir.join(&name)) {
            Ok(b) => b,
            Err(Lost::Missing) => {
                change.missing += 1;
                continue;
            }
            Err(_) => {
                change.undo(dir);
                let so = if sealed { "so it can\u{2019}t be protected" } else { "so it would stay encrypted" };
                return Err(format!("Money couldn\u{2019}t read one of the book\u{2019}s receipts, {so}. Check the receipts folder\u{2019}s permissions"));
            }
        };
        // A damaged readable file is carried over as it is: it must not stay readable, and it
        // still reads as damaged. One that doesn't decrypt is no one's to read: it stays.
        let plain = match &a.key {
            Some(key) => match crypt::open_file(&bytes, key, &a.file) {
                Some(plain) => plain,
                None => continue,
            },
            None => bytes,
        };
        match receipts::store_as(dir, digits, &plain, a.kind, sealed) {
            Ok(s) => {
                change.refiled.push(Refiled { id: a.id, file: s.file, key: s.key });
                change.note.old.push(name);
                written.push(s.name);
            }
            Err(e) => {
                change.undo(dir);
                return Err(unwritten(&e));
            }
        }
    }
    change.note.new = written;
    Ok(change)
}

/// Step 4, and every start: with the note of the book at `path`, the files it no longer lists
/// leave the folder (the history keeps what its copies need first). How many are still there,
/// and whether they are readable.
pub fn finish(root: &Path, path: &Path, now: NaiveDateTime) -> usize {
    let dir = receipts::dir_of(path);
    let note_at = dir.join(NOTE);
    let Ok(bytes) = std::fs::read(&note_at) else { return 0 };
    let Ok(note) = serde_json::from_slice::<Note>(&bytes) else { return 0 };
    // Without the book's file there is no telling which files it needs.
    if !receipts::real_dir(&dir) || !path.is_file() {
        return 0;
    }
    let ours = |names: &[String]| -> BTreeSet<String> { names.iter().filter(|n| is_stored_name(n)).cloned().collect() };
    let left = if folder::is_encrypted(path) == note.sealed {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        crate::backups::receipts::release(root, &name, &ours(&note.old), &dir, now).left
    } else {
        receipts::remove(&dir, &ours(&note.new))
    };
    if left == 0 {
        std::fs::remove_file(&note_at).ok();
        // The folder is empty once the book's last file has gone.
        std::fs::remove_dir(&dir).ok();
    }
    left
}

/// At start, before any book opens: what a crash left of renames and password changes.
pub fn recover(root: &Path, now: NaiveDateTime) {
    receipts::finish_rename(root);
    for (book, dir) in receipts::folders(root) {
        receipts::sweep_temps(&dir);
        finish(root, &folder::book_path(root, &book), now);
    }
}
