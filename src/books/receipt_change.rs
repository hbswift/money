//! Setting or removing a password, for a book's receipts: every file written again in its new
//! form under a new name, so that at every moment the book on disk lists files that exist
//! (`docs/choices/receipts.md` has the table of crashes). In order:
//!
//! 1. [`prepare`] chooses the new files' names and writes a note of them in the folder, then
//!    the files, beside the old ones. The note is first: while a password is being removed the
//!    new files are readable, and a crash must not leave one that nobody knows of.
//! 2. [`Change::note`]: the note again, with exactly what replaces what, and which book file
//!    (by its SHA-256) is replaced by which.
//! 3. The store saves the book with [`Change::refiled`] in one exchange.
//! 4. [`settle`]: the files the book no longer lists go, then the note.
//!
//! [`settle`] runs again at every start, as the book opens and after each save while a note is
//! there. Which of the two book files is on disk says whether step 3 happened, without a
//! password; so does what the book lists, when that is known. When neither tells, nothing goes.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::receipts::{self, Lost};
use super::{crypt, folder, strays, write};
use crate::model::AttachmentId;
use crate::model::Data;
use crate::model::attachments::{Attachment, Refiled, is_readable_name, is_stored_name};

/// The note's file in the receipts folder.
const NOTE: &str = ".changing.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// The SHA-256 of the book's file before the exchange, and after it. Without the second
    /// the exchange was never reached.
    before: String,
    after: Option<String>,
    /// What only the first lists, and what only the second does.
    old: Vec<String>,
    new: Vec<String>,
    /// Readable with no bill to its name: goes with the old ones.
    neither: Vec<String>,
    /// What an earlier change couldn't take away: goes either way.
    earlier: Vec<String>,
}

impl Note {
    fn of(dir: &Path) -> Option<Note> {
        serde_json::from_slice(&std::fs::read(dir.join(NOTE)).ok()?).ok()
    }

    fn write(&self, dir: &Path) -> std::io::Result<()> {
        write::export_bytes(&dir.join(NOTE), &serde_json::to_vec(self).map_err(std::io::Error::other)?)
    }
}

/// The SHA-256 of the book's file at `path`, if it can be read.
fn digest(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| receipts::checksum(&b))
}

/// What a change of form needs of the book.
#[derive(Debug, Default)]
pub struct Change {
    pub refiled: Vec<Refiled>,
    /// The entries left as they were because their files weren't there.
    pub missing: usize,
    path: PathBuf,
    note: Note,
    /// Readable files given a stored file's name for it.
    renamed: strays::Renamed,
}

impl Change {
    /// Step 2, with the book's bytes as they are and as they will be.
    pub fn note(&self, before: &[u8], after: &[u8]) -> std::io::Result<()> {
        let dir = receipts::dir_of(&self.path);
        let n = &self.note;
        // Nothing of a folder that isn't there, or is a link.
        if !receipts::real_dir(&dir) {
            return Ok(());
        }
        if [&n.old, &n.new, &n.neither, &n.earlier].iter().all(|l| l.is_empty()) {
            std::fs::remove_file(dir.join(NOTE)).ok();
            return Ok(());
        }
        Note { before: receipts::checksum(before), after: Some(receipts::checksum(after)), old: n.old.clone(), new: n.new.clone(), neither: n.neither.clone(), earlier: n.earlier.clone() }.write(&dir)
    }

    /// The save failed. If the book is still the one from before, the new files go. If it
    /// isn't (the exchange can have happened all the same) the note stays for [`settle`].
    pub fn undo(&self) {
        let dir = receipts::dir_of(&self.path);
        if !receipts::real_dir(&dir) || digest(&self.path).as_ref() != Some(&self.note.before) {
            return;
        }
        receipts::remove(&dir, &self.note.new);
        let there = |names: &[String]| -> Vec<String> { names.iter().filter(|n| std::fs::symlink_metadata(dir.join(n)).is_ok()).cloned().collect() };
        let (new, earlier) = (there(&self.note.new), there(&self.note.earlier));
        if new.is_empty() && earlier.is_empty() {
            std::fs::remove_file(dir.join(NOTE)).ok();
        } else {
            // (Should the note not take it, the one there says the same of them.)
            Note { before: self.note.before.clone(), new, earlier, ..Note::default() }.write(&dir).ok();
        }
        strays::put_back(&self.renamed);
    }
}

/// Before the book in whose folder `dir` they are is protected: the receipts under other names
/// can all be read. The words say which can't.
pub fn strays_can_be_read(dir: &Path) -> Result<(), String> {
    for s in strays::list(dir).map_err(|_| unread(true))? {
        receipts::raw(&s.path).map_err(|why| refused(why, &s.path.file_name().unwrap_or_default().to_string_lossy(), true))?;
    }
    Ok(())
}

/// Step 1: writes `data`'s files in the folder of the book at `path` again, encrypted
/// (`sealed`) or readable. `listed`: what the book on disk lists. `coming`: files written for a
/// bill and not in the book yet. On an error what was written goes, and the words say why.
pub fn prepare(path: &Path, data: &Data, sealed: bool, listed: &BTreeSet<String>, coming: &BTreeSet<String>) -> Result<Change, String> {
    let dir = receipts::dir_of(path);
    let mut renamed = strays::Renamed::new();
    if sealed {
        receipts::sweep_temps(&dir);
        if receipts::any_temps(&dir) {
            return Err("Money couldn\u{2019}t remove a half-written receipt from the receipts folder, so the book can\u{2019}t be protected. Check the folder\u{2019}s permissions".into());
        }
        renamed = strays::take(&dir, data).map_err(|_| unread(sealed))?;
    }
    match write_again(path, data, sealed, listed, coming) {
        Ok(change) => Ok(Change { renamed, ..change }),
        Err(why) => {
            strays::put_back(&renamed);
            Err(why)
        }
    }
}

fn unread(sealed: bool) -> String {
    format!("Money couldn\u{2019}t read one of the book\u{2019}s receipts, {}. Check the receipts folder\u{2019}s permissions", so(sealed))
}

fn refused(why: Lost, name: &str, sealed: bool) -> String {
    match why {
        Lost::Damaged => format!("One of the book\u{2019}s receipts isn\u{2019}t the file that was added: it is larger than a receipt can be, {}. Move {name} out of the receipts folder", so(sealed)),
        _ => unread(sealed),
    }
}

fn so(sealed: bool) -> &'static str {
    if sealed { "so it can\u{2019}t be protected" } else { "so it would stay encrypted" }
}

fn write_again(path: &Path, data: &Data, sealed: bool, listed: &BTreeSet<String>, coming: &BTreeSet<String>) -> Result<Change, String> {
    let dir = receipts::dir_of(path);
    // Removing a password touches only what is encrypted; setting one gives every file a new
    // key (one left from before is in readable backups of the book). A book that has one
    // already needs only its readable files written again.
    let already = sealed && folder::is_encrypted(path);
    let rewrite = |a: &Attachment| if sealed { !already || a.key.is_none() } else { a.key.is_some() };
    let mut files: Vec<(&Attachment, String)> = data.attachments().filter_map(|(_, a)| Some((a, a.stored_name()?))).filter(|(a, _)| rewrite(a)).collect();
    if !receipts::real_dir(&dir) {
        return Ok(Change { missing: files.len(), path: path.to_owned(), ..Change::default() });
    }
    let unwritten = |e: &dyn std::fmt::Display| format!("Money couldn\u{2019}t write the book\u{2019}s receipts again ({e})");
    // What an earlier change couldn't take away is carried over, and a book with a password
    // leaves no readable file behind, listed or not.
    let there: BTreeSet<String> = receipts::stored(&dir).map_err(|_| unread(sealed))?.into_iter().collect();
    let before: BTreeSet<String> = Note::of(&dir).map(|n| [n.old, n.new, n.neither, n.earlier].concat().into_iter().collect()).unwrap_or_default();
    let ours = data.stored_files();
    let (earlier, others): (Vec<String>, Vec<String>) = there.into_iter().filter(|n| !listed.contains(n) && !ours.contains(n) && !coming.contains(n)).partition(|n| before.contains(n));
    let mut neither: Vec<String> = others.into_iter().filter(|n| sealed && is_readable_name(n)).collect();
    // Unless it holds the very receipt an entry has lost (the folder put back from a copy made
    // before the password): then it is that entry's again.
    let mut matched: Vec<AttachmentId> = Vec::new();
    // (One Money can't read may be just that, so it stops the change like any other.)
    let mut sums: HashMap<String, String> = HashMap::new();
    for n in &neither {
        sums.insert(n.clone(), receipts::checksum(&receipts::raw(&dir.join(n)).map_err(|why| refused(why, n, sealed))?));
    }
    neither.retain(|n| {
        let sum = &sums[n];
        let lost: Vec<&Attachment> = data.attachments().map(|(_, a)| a).filter(|a| a.sha256 == *sum && !matched.contains(&a.id) && receipts::read(&dir, a).is_err()).collect();
        matched.extend(lost.iter().map(|a| a.id));
        files.retain(|(a, _)| !lost.iter().any(|l| l.id == a.id));
        files.extend(lost.iter().map(|a| (*a, n.clone())));
        lost.is_empty()
    });
    let digits = files.iter().map(|_| crypt::file_digits()).collect::<Result<Vec<String>, String>>().map_err(|e| unwritten(&e))?;
    let planned = files.iter().zip(&digits).map(|((a, _), d)| receipts::name_for(d, a.kind, sealed)).collect();
    let before = digest(path).ok_or_else(|| unwritten(&"its file can\u{2019}t be read"))?;
    let mut change = Change { path: path.to_owned(), note: Note { before, after: None, old: Vec::new(), new: planned, neither, earlier }, ..Change::default() };
    change.note.write(&dir).map_err(|e| unwritten(&e))?;
    let mut written = Vec::new();
    for ((a, name), digits) in files.into_iter().zip(digits) {
        let bytes = match receipts::raw(&dir.join(&name)) {
            Ok(b) => b,
            Err(Lost::Missing) => {
                change.missing += 1;
                continue;
            }
            Err(why) => {
                change.undo();
                return Err(refused(why, &name, sealed));
            }
        };
        // A damaged readable file is carried over as it is: it must not stay readable, and it
        // still reads as damaged. One that doesn't decrypt is no one's to read: it stays.
        let plain = match a.key.as_ref().filter(|_| !is_readable_name(&name)) {
            Some(key) => match crypt::open_file(&bytes, key, &a.file) {
                Some(plain) => plain,
                None => continue,
            },
            None => bytes,
        };
        match receipts::store_as(&dir, digits, &plain, a.kind, sealed) {
            Ok(s) => {
                change.refiled.push(Refiled { id: a.id, file: s.file, key: s.key });
                // (Its own file too, where a good one took the place of a damaged one.)
                change.note.old.extend(a.stored_name().filter(|own| *own != name));
                change.note.old.push(name);
                written.push(s.name);
            }
            Err(e) => {
                change.undo();
                return Err(unwritten(&e));
            }
        }
    }
    change.note.new = written;
    Ok(change)
}

/// Step 4: with the note of the book at `path`, the files it doesn't list leave the folder
/// (the history keeps what its copies need first). `listed`: what the book on disk lists,
/// when that is known. `fresh`: as for [`release`](crate::backups::receipts::release). How
/// many are still there.
pub fn settle(root: &Path, path: &Path, listed: Option<&BTreeSet<String>>, fresh: &BTreeSet<String>, now: NaiveDateTime) -> usize {
    let dir = receipts::dir_of(path);
    // Without the book's file there is no telling which files it needs.
    if !receipts::real_dir(&dir) || !path.is_file() {
        return 0;
    }
    let Some(Note { before, after, old, new, neither, earlier }) = Note::of(&dir) else { return 0 };
    let now_is = digest(path);
    let as_before = after.is_none() || now_is.as_ref() == Some(&before);
    let mut fresh = fresh.clone();
    let strays = neither.clone();
    let mut go = if as_before || listed.is_some_and(|l| old.iter().any(|n| l.contains(n))) {
        // Before the exchange or not, the book from before never listed what an earlier change left.
        [new.as_slice(), if listed.is_some() || now_is.as_ref() == Some(&before) { &earlier } else { &[] }].concat()
    } else if listed.is_some() || now_is == after {
        [old, neither, earlier].concat()
    } else {
        return 0;
    };
    // A readable file no bill lists, found in a book that had its password already, goes whether
    // or not its removal was reached.
    if as_before && now_is.as_ref() == Some(&before) && folder::is_encrypted(path) {
        go.extend(strays);
    }
    if as_before {
        // No book file ever listed these, so no copy does.
        fresh.extend(new);
    }
    let go: BTreeSet<String> = go.into_iter().filter(|n| is_stored_name(n) && listed.is_none_or(|l| !l.contains(n))).collect();
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let left = crate::backups::receipts::release(root, &name, &go, &dir, now, &fresh).left;
    if left == 0 {
        std::fs::remove_file(dir.join(NOTE)).ok();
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
        let path = folder::book_path(root, &book);
        if Note::of(&dir).is_some() {
            let listed = folder::read_with(&path, folder::Access::None).ok().map(|(d, _)| d.stored_files());
            settle(root, &path, listed.as_ref(), &BTreeSet::new(), now);
        }
    }
}
