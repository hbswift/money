//! The history on this Mac (TODO item 13's backups), synchronously, on the store's thread.
//!
//! - **Where:** `<data folder>/Backups/`, beside Books (never inside it): a folder per book,
//!   and in it a folder per copy named for when it was made (`2026-11-20 090000`, local
//!   time), holding the book's file under its own name (`Home.json`), so restoring it imports
//!   a book called Home ("Home 2" while Home exists). A copy is an ordinary Money file,
//!   byte for byte the book's file as it was: encrypted under the password it had that day,
//!   or readable.
//! - **When:** just before a save replaces a book's file (once the new one has been read
//!   back), the file about to be replaced is kept, if this book has no copy from today
//!   already: the first change of a day keeps the day's version. Not for opening, reading, a
//!   failed save or a save that changes nothing. Setting, changing or removing a password is
//!   a replacement like any other. If keeping the copy fails, the save fails (the book's file
//!   stays as it was, and the edits stay in the app).
//! - **How long:** `model::retention` (daily for 30 days, monthly for a year), applied after
//!   every copy and whenever the history is read. A deleted book's copies are frozen for 60
//!   days after the delete, then removed.
//! - **The catalog** (`Backups/catalog.json`, this Mac's, in no book): which folder is which
//!   book (so a renamed book's copies follow it, and a new book with a deleted one's name
//!   starts a history of its own), each book's colour and icon, when a book was deleted, and
//!   the extra folder (`extra.rs`). A catalog that can't be read is kept aside and a new one
//!   made from the folders found (a book that isn't in the folder any more counts as deleted
//!   that day, so its copies get the full 60 days).
//! - **What Money removes:** only copy files it recognises (a `.json` in a folder named for
//!   when it was made, in a book's folder), and then a folder only once it is empty. A
//!   catalog's folder name is used only when it is one plain name inside Backups (never `..`,
//!   a path or a hidden name), and a folder found on disk is taken as a history only if it
//!   holds copies.

use std::io;
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use super::state::{Copy, Failure, Folder, History, State, Status};
use crate::books::crypt::Lock;
use crate::books::{folder, write};
use crate::model::book::{lenient_color, lenient_icon};
use crate::model::retention::{self, Kept};
use crate::model::{BookColor, BookIcon, Data, Date};

/// The history's folder in the data folder.
pub const BACKUPS_DIR: &str = "Backups";
/// The catalog's file in it.
pub const CATALOG: &str = "catalog.json";
/// How a copy's folder is named: when it was made.
const STAMP: &str = "%Y-%m-%d %H%M%S";

/// Removes the temp files writes cut short by a crash left in the history (the catalog's,
/// a copy's), when this process holds the data folder. The extra folder is left alone: it
/// may be another Mac's too.
pub fn sweep_temps(root: &Path) -> usize {
    let dir = backups_dir(root);
    let mut n = crate::books::write::sweep_temps(&dir);
    let subdirs = |d: &Path| std::fs::read_dir(d).into_iter().flatten().filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect::<Vec<_>>();
    for book in subdirs(&dir) {
        for copy in subdirs(&book) {
            n += crate::books::write::sweep_temps(&copy);
        }
    }
    n
}

pub fn backups_dir(root: &Path) -> PathBuf {
    root.join(BACKUPS_DIR)
}

/// The catalog as saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    pub version: u32,
    pub books: Vec<Entry>,
    /// The extra folder, while one is chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<Extra>,
    /// Every extra folder ever chosen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used: Vec<PathBuf>,
    /// A damaged catalog was set aside and this one made from the folders found: said once
    /// (the extra folder it named is forgotten), then cleared.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rebuilt: bool,
}

/// One book's history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Its folder's name in Backups.
    pub folder: String,
    /// The book's name (as it was when deleted, for a deleted one).
    pub name: String,
    #[serde(default, deserialize_with = "lenient_color")]
    pub color: BookColor,
    #[serde(default, deserialize_with = "lenient_icon")]
    pub icon: BookIcon,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted: Option<Date>,
}

/// The extra folder and how copying there stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extra {
    pub path: PathBuf,
    /// When it was chosen (seconds since 1970): only copies made after are copied there.
    pub since: i64,
    /// When the last copy was written there (local time, as seconds: [`stamp_of`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_ok: Option<i64>,
    /// `unavailable` or `failed`, until a copy works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// Copies made on this Mac since it was chosen and not yet copied there (paths under
    /// Backups).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<String>,
}

impl Extra {
    pub fn failure(&self) -> Option<Failure> {
        match self.failure.as_deref() {
            Some("unavailable") => Some(Failure::Unavailable),
            Some(_) => Some(Failure::Failed),
            None => None,
        }
    }
}

/// Why keeping a copy failed: the save's error says so in these words (the book's name, and
/// what went wrong).
#[derive(Debug)]
pub struct KeepFailed(pub String, pub std::io::ErrorKind);

impl std::fmt::Display for KeepFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use std::io::ErrorKind::*;
        match self.1 {
            PermissionDenied | ReadOnlyFilesystem => write!(f, "Money couldn\u{2019}t keep a backup of {}: it can\u{2019}t write to its Backups folder. Check the folder\u{2019}s permissions and try saving again.", self.0),
            _ => write!(f, "Money couldn\u{2019}t keep a backup of {}. Check free space and try saving again.", self.0),
        }
    }
}

impl std::error::Error for KeepFailed {}

/// A local time as the catalog keeps it.
pub fn stamp_of(t: NaiveDateTime) -> i64 {
    t.and_utc().timestamp()
}

/// The local time the catalog kept as `secs`.
pub fn time_of(secs: i64) -> Option<NaiveDateTime> {
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.naive_utc())
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Whether `name` is one plain path component (never `.`, `..`, a path or a hidden name), so
/// joining it to a folder stays inside that folder.
fn plain_component(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(std::path::Component::Normal(_)), None))
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

/// Whether `name` can be a book's folder in Backups: a plain component that isn't the
/// catalog's name (reserved at the history's top only).
pub fn plain_folder(name: &str) -> bool {
    plain_component(name) && !same(name, CATALOG)
}

/// Whether `rel` is a copy's path under Backups as Money writes it: a book's folder, a
/// folder named for when it was made, a `.json` file.
pub fn plain_copy(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    // A book called "Catalog" keeps its copies as `Catalog.json`, deep in its own folder.
    matches!(parts.as_slice(), [book, stamp, file] if plain_folder(book) && NaiveDateTime::parse_from_str(stamp, STAMP).is_ok() && plain_component(file) && file.ends_with(".json"))
}

/// Whether `p` is a folder itself. Nothing under Backups is read, written or removed
/// through a link: a link there could lead to Books.
fn real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Whether a link stands anywhere on the path `rel` (a [`plain_copy`] path) under Backups.
pub fn linked(root: &Path, rel: &str) -> bool {
    let mut at = backups_dir(root);
    rel.split('/').any(|part| {
        at.push(part);
        std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink())
    })
}

/// Removes one copy: its file, then its folder if that is now empty. Whether the file went.
/// Only a file in a copy's folder, never through a link.
fn remove_copy(file: &Path) -> bool {
    let real = std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file()) && file.parent().is_some_and(|d| real_dir(d) && d.parent().is_some_and(real_dir));
    if !real {
        return false;
    }
    std::fs::remove_file(file).ok();
    if let Some(dir) = file.parent() {
        std::fs::remove_dir(dir).ok();
    }
    !file.exists()
}

impl Catalog {
    /// Reads the catalog of `root` (none: an empty one). One that can't be parsed is kept
    /// aside and made again from the folders found.
    pub fn load(root: &Path, today: NaiveDate) -> io::Result<Catalog> {
        let mut c = Self::read(root)?;
        // Ordinary history operations can use the known folders even if discovery
        // is incomplete. A password check must know whether discovery succeeded.
        c.discover(root, today).ok();
        Ok(c)
    }

    fn read(root: &Path) -> io::Result<Catalog> {
        let path = backups_dir(root).join(CATALOG);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Catalog::default()),
            Err(e) => return Err(e),
        };
        match serde_json::from_slice::<Catalog>(&bytes) {
            Ok(mut c) => {
                // A name that isn't one plain folder in Backups is never used (a damaged
                // catalog can't point Money at Books or anywhere else).
                c.books.retain(|b| plain_folder(&b.folder));
                if let Some(x) = &mut c.extra {
                    x.pending.retain(|p| plain_copy(p));
                }
                Ok(c)
            }
            Err(_) => {
                folder::set_aside(&path)?;
                let c = Catalog { rebuilt: true, ..Catalog::default() };
                c.save(root).ok();
                Ok(c)
            }
        }
    }

    /// Adopt unknown folders after losing a catalog. Record a deleted book's
    /// date once. An inaccessible folder might contain the book we are looking for.
    fn discover(&mut self, root: &Path, today: NaiveDate) -> io::Result<()> {
        self.version = 1;
        let entries = match std::fs::read_dir(backups_dir(root)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let live = folder::names(root);
        // A Books folder that can't be read says nothing about which books are gone.
        let books_read = std::fs::read_dir(folder::books_dir(root)).is_ok();
        let known = self.books.len();
        let mut result = Ok(());
        for entry in entries {
            let found = entry.and_then(|e| {
                let Some(dir) = e.file_name().to_str().map(str::to_owned) else { return Ok(()) };
                if !plain_folder(&dir) || self.books.iter().any(|b| b.folder == dir) || !e.file_type()?.is_dir() {
                    return Ok(());
                }
                // Only a folder holding copies is a history. A renamed book's
                // newest copy carries its new name.
                let copies = copy_entries(&e.path())?.collect::<io::Result<Vec<_>>>()?;
                let Some((_, path)) = copies.into_iter().max_by_key(|(at, _)| *at) else { return Ok(()) };
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| dir.clone());
                let deleted = (books_read && !live.iter().any(|n| same(n, &name))).then(|| Date::from_naive(today));
                self.books.push(Entry { folder: dir, name, color: BookColor::default(), icon: BookIcon::default(), deleted });
                Ok(())
            });
            result = result.and(found);
        }
        if self.books.len() != known {
            self.save(root).ok();
        }
        result
    }

    /// Writes the catalog (a temp file renamed over it).
    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        let (tmp, path) = self.stage(root)?;
        std::fs::rename(&tmp, &path).inspect_err(|_| {
            std::fs::remove_file(&tmp).ok();
        })?;
        write::sync_dir_of(&path);
        Ok(())
    }

    fn stage(&self, root: &Path) -> io::Result<(PathBuf, PathBuf)> {
        let path = backups_dir(root).join(CATALOG);
        let mut bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        bytes.push(b'\n');
        Ok((write::write_tmp(&path, &bytes)?, path))
    }

    /// The live book `name`'s entry.
    pub fn live(&self, name: &str) -> Option<&Entry> {
        self.books.iter().find(|b| b.deleted.is_none() && same(&b.name, name))
    }

    fn live_mut(&mut self, name: &str) -> Option<&mut Entry> {
        self.books.iter_mut().find(|b| b.deleted.is_none() && same(&b.name, name))
    }

    /// A folder name for `name` that no entry and no folder on disk has.
    fn free_folder(&self, root: &Path, name: &str) -> String {
        let taken = |f: &str| self.books.iter().any(|b| same(&b.folder, f)) || std::fs::symlink_metadata(backups_dir(root).join(f)).is_ok() || same(f, CATALOG);
        if !taken(name) {
            return name.to_owned();
        }
        (2..).map(|n| format!("{name} {n}")).find(|f| !taken(f)).unwrap_or_else(|| name.to_owned())
    }

    /// The live book `name`'s entry, made if it has none.
    fn entry_for(&mut self, root: &Path, name: &str) -> &mut Entry {
        if self.live(name).is_none() {
            let folder = self.free_folder(root, name);
            self.books.push(Entry { folder, name: name.to_owned(), color: BookColor::default(), icon: BookIcon::default(), deleted: None });
        }
        let at = self.books.iter().position(|b| b.deleted.is_none() && same(&b.name, name)).unwrap_or(0);
        &mut self.books[at]
    }
}

/// The copies in a book's folder: when each was made and its file, oldest first. A link (the
/// book's folder, a copy's folder or its file) is never followed.
fn copies_in(dir: &Path) -> Vec<(NaiveDateTime, PathBuf)> {
    let mut copies: Vec<_> = copy_entries(dir).into_iter().flatten().filter_map(Result::ok).collect();
    copies.sort_by_key(|(at, _)| *at);
    copies
}

/// Listing and retention are best effort. Checking for readable backups needs
/// the same recognition rules, but must see errors on individual entries too.
fn copy_entries(dir: &Path) -> io::Result<impl Iterator<Item = io::Result<(NaiveDateTime, PathBuf)>>> {
    let entries = match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_symlink() => None,
        Ok(_) => Some(std::fs::read_dir(dir)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    Ok(entries.into_iter().flatten().filter_map(|entry| entry.and_then(copy_at).transpose()))
}

fn copy_at(entry: std::fs::DirEntry) -> io::Result<Option<(NaiveDateTime, PathBuf)>> {
    let Ok(at) = NaiveDateTime::parse_from_str(&entry.file_name().to_string_lossy(), STAMP) else { return Ok(None) };
    if entry.file_type()?.is_dir() {
        for file in std::fs::read_dir(entry.path())? {
            let file = file?;
            if file.file_name().to_str().is_some_and(|n| n.ends_with(".json") && !n.starts_with('.')) && file.file_type()?.is_file() {
                return Ok(Some((at, file.path())));
            }
        }
    }
    Ok(None)
}

/// Removes the copies of `dir` the retention rules no longer keep on `today`.
fn prune(dir: &Path, today: NaiveDate) {
    let copies = copies_in(dir);
    let at: Vec<NaiveDateTime> = copies.iter().map(|(t, _)| *t).collect();
    for ((_, file), kept) in copies.iter().zip(retention::sort_out(&at, today)) {
        if kept.is_none() {
            remove_copy(file);
        }
    }
}

/// Removes the deleted books whose 60 days are up on `today`: their copies and their entry.
fn expire(root: &Path, c: &mut Catalog, today: NaiveDate) -> bool {
    let before = c.books.len();
    c.books.retain(|b| match b.deleted {
        Some(d) if retention::expired(d.naive(), today) => {
            let dir = backups_dir(root).join(&b.folder);
            // Only its own copies, made by the day it was deleted: one made later in its folder
            // (a save while the catalog couldn't be read) is a live book's.
            for (_, file) in copies_in(&dir).into_iter().filter(|(at, _)| at.date() <= d.naive()) {
                remove_copy(&file);
            }
            std::fs::remove_dir(&dir).ok();
            // Kept in the catalog while anything is left in its folder (or a link stands in
            // its place, never followed): tried again next time.
            std::fs::symlink_metadata(&dir).is_ok()
        }
        _ => true,
    });
    before != c.books.len()
}

/// The plain bytes of the file `bytes` under `lock`, where it opens (an encrypted file the
/// lock doesn't open is `None`).
fn plain_of(bytes: &[u8], lock: Option<&Lock>) -> Option<Vec<u8>> {
    if !folder::is_encrypted_bytes(bytes) {
        return Some(bytes.to_vec());
    }
    let e = crate::books::crypt::Envelope::parse(bytes).ok()?;
    e.open_with(lock?).ok()
}

/// What [`commit`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Keep {
    /// Nothing to keep: no file yet, today's copy already kept, or nothing changed.
    Nothing,
    /// The copy at this path (under Backups), to be copied to the extra folder.
    Copy(String),
}

/// Keeps the file at `path` (the book `name`'s, about to be replaced by `data`) in the
/// history, if this is the first change of the day. Called just before the replacement:
/// an error here stops it.
#[cfg(test)]
pub fn keep(root: &Path, name: &str, path: &Path, data: &Data, lock: Option<&Lock>, now: NaiveDateTime) -> std::io::Result<Keep> {
    let old = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Keep::Nothing),
        Err(e) => return Err(e),
    };
    commit(stage(root, name, &old, data, Some(lock), now)?, || Ok(()))
}

/// The exact bytes compared with the open book, without a second lookup by name.
/// A change of password (compare = None) counts even if the contents didn't change.
pub fn stage(root: &Path, name: &str, old: &[u8], data: &Data, compare: Option<Option<&Lock>>, now: NaiveDateTime) -> io::Result<Option<Pending>> {
    let failed = |e: std::io::Error| std::io::Error::other(KeepFailed(name.to_owned(), e.kind()));
    let today = now.date();
    // Ordinary saves can keep a copy by name during a catalog outage. Never
    // introduce a readable copy that way while setting a password. A deleted
    // book can own that folder, hiding the new copy from the removal question.
    let setting_password = compare.is_none() && !folder::is_encrypted_bytes(old);
    let (mut c, catalog) = match Catalog::load(root, today) {
        Ok(c) => (c, true),
        Err(_) if setting_password => return Err(io::Error::other(
            "Money couldn’t check which backups belong to this book. Check access to the Backups folder and try again"
        )),
        Err(_) => (Catalog::default(), false),
    };
    if !catalog && plain_folder(name) {
        c.books.push(Entry { folder: name.to_owned(), name: name.to_owned(), color: BookColor::default(), icon: BookIcon::default(), deleted: None });
    }
    // Something other than a folder in the book's folder's place (a link) is never written
    // through: the book's copies start a folder of their own.
    let place = backups_dir(root).join(&c.entry_for(root, name).folder);
    if std::fs::symlink_metadata(&place).is_ok() && !real_dir(&place) {
        let free = c.free_folder(root, name);
        c.entry_for(root, name).folder = free;
    }
    let entry = c.entry_for(root, name);
    let dir = backups_dir(root).join(&entry.folder);
    if copies_in(&dir).iter().any(|(at, _)| at.date() == today) {
        return Ok(None);
    }
    // A save that changes nothing keeps nothing.
    if let Some(lock) = compare
        && let (Some(before), Ok(after)) = (plain_of(old, lock), folder::to_bytes(data))
        && before == after
    {
        return Ok(None);
    }
    entry.color = data.settings.color;
    entry.icon = data.settings.icon;
    let stamp = now.format(STAMP).to_string();
    if std::fs::symlink_metadata(dir.join(&stamp)).is_ok() {
        return Err(failed(std::io::Error::from(std::io::ErrorKind::AlreadyExists)));
    }
    let file = dir.join(&stamp).join(folder::file_name(name));
    let rel = format!("{}/{stamp}/{}", entry.folder, folder::file_name(name));
    if let Some(extra) = &mut c.extra {
        extra.pending.push(rel.clone());
    }
    // Only a visible .json is a daily copy. Stage the checked bytes and the new
    // catalog under sweepable names, synced before the book is exchanged.
    let mut pending = Pending {
        name: name.to_owned(), rel, today, new_dir: !dir.exists(), file,
        staged: None, catalog: None,
    };
    pending.staged = Some(write::write_tmp(&pending.file, old).map_err(failed)?);
    if catalog {
        pending.catalog = Some(c.stage(root).map_err(failed)?);
    }
    Ok(Some(pending))
}

/// Dropping the staged copy on a conflict leaves the day available, even for a
/// retry in the same second. Remove only the directories created for this copy.
pub struct Pending {
    name: String,
    rel: String,
    today: NaiveDate,
    new_dir: bool,
    file: PathBuf,
    staged: Option<PathBuf>,
    catalog: Option<(PathBuf, PathBuf)>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some((tmp, _)) = &self.catalog {
            std::fs::remove_file(tmp).ok();
        }
        if let Some(path) = &self.staged {
            std::fs::remove_file(path).ok();
        }
        if let Some(stamp) = self.file.parent() {
            std::fs::remove_dir(stamp).ok();
            if self.new_dir && let Some(dir) = stamp.parent() {
                std::fs::remove_dir(dir).ok();
            }
        }
    }
}

/// Only after the exchange has displaced the expected book can the copy and its
/// queue entry become visible. Retain the old catalog until the last book check
/// and unlink succeed. Pruning is irreversible, so it comes last.
pub fn commit(pending: Option<Pending>, finish: impl FnOnce() -> io::Result<()>) -> io::Result<Keep> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    let Some(mut p) = pending else {
        finish()?;
        return Ok(Keep::Nothing);
    };
    let failed = |e: io::Error| io::Error::other(KeepFailed(p.name.clone(), e.kind()));
    let staged = p.staged.as_ref().ok_or_else(|| failed(io::ErrorKind::NotFound.into()))?;
    renameat_with(CWD, staged, CWD, &p.file, RenameFlags::NOREPLACE).map_err(|e| failed(e.into()))?;
    // The copy's name, and the folders made for it, survive a power cut.
    write::sync_dir_of(&p.file);
    if let Some(stamp) = p.file.parent() {
        write::sync_dir_of(stamp);
        if p.new_dir && let Some(book) = stamp.parent() {
            write::sync_dir_of(book);
        }
    }
    p.staged = Some(p.file.clone());
    let mut old_catalog = false;
    if let Some((tmp, path)) = &p.catalog {
        old_catalog = match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => true,
            Ok(_) => return Err(failed(io::ErrorKind::AlreadyExists.into())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(failed(e)),
        };
        let flags = if old_catalog { RenameFlags::EXCHANGE } else { RenameFlags::NOREPLACE };
        renameat_with(CWD, tmp, CWD, path, flags).map_err(|e| failed(e.into()))?;
        write::sync_dir_of(path);
    }
    if let Err(e) = finish() {
        if let Some((tmp, path)) = p.catalog.take() {
            if old_catalog {
                if let Err(why) = std::fs::rename(&tmp, &path) {
                    // Keep the old catalog out of the normal temp sweep if the
                    // volume also refuses to restore it during rollback.
                    let kept = tmp.with_extension("kept");
                    let at = if write::move_no_clobber(&tmp, &kept).is_ok() { kept } else { tmp };
                    return Err(io::Error::other(format!("{e} Money couldn’t restore the backup catalog ({why}). Check {}.", at.display())));
                }
            } else {
                std::fs::remove_file(&path)?;
            }
            // The catalog put back (or the new one gone) survives a power cut too.
            write::sync_dir_of(&path);
        }
        return Err(e);
    }
    p.staged = None;
    // Without the catalog the folder may be a deleted book's of the same name.
    if p.catalog.is_some() && let Some(dir) = p.file.parent().and_then(Path::parent) {
        prune(dir, p.today);
    }
    Ok(Keep::Copy(std::mem::take(&mut p.rel)))
}

/// Reads the history on `today`: deleted books past their 60 days are removed, live books'
/// copies the rules no longer keep are removed, and what is left is listed.
pub fn list(root: &Path, today: NaiveDate) -> State {
    let mut c = match Catalog::load(root, today) {
        Ok(c) => c,
        Err(e) => return State { status: Status::Failed(e.to_string()), ..State::default() },
    };
    let rebuilt = std::mem::take(&mut c.rebuilt);
    if expire(root, &mut c, today) || rebuilt {
        c.save(root).ok();
    }
    let mut books: Vec<History> = c
        .books
        .iter()
        .map(|b| {
            let dir = backups_dir(root).join(&b.folder);
            // A deleted book's copies keep the labels they had the day it was deleted.
            let on = b.deleted.map_or(today, |d| d.naive());
            if b.deleted.is_none() {
                prune(&dir, today);
            }
            let found = copies_in(&dir);
            let at: Vec<NaiveDateTime> = found.iter().map(|(t, _)| *t).collect();
            let mut copies: Vec<Copy> = found
                .iter()
                .zip(retention::sort_out(&at, on))
                .map(|((at, path), kept)| Copy {
                    path: path.clone(),
                    at: *at,
                    size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
                    encrypted: folder::is_encrypted(path),
                    kept: kept.unwrap_or(Kept::Daily),
                })
                .collect();
            copies.reverse();
            History { name: b.name.clone(), dir, color: b.color, icon: b.icon, deleted: b.deleted, copies }
        })
        .filter(|h| !h.copies.is_empty() || h.deleted.is_none())
        .collect();
    books.sort_by(|a, b| match (a.deleted, b.deleted) {
        (None, None) => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some(x), Some(y)) => y.cmp(&x).then_with(|| a.name.cmp(&b.name)),
    });
    // No folder outside the history is looked at here (a disk that hangs would hold up the
    // store's thread): how the extra folder stands is what the folder thread last found, and
    // whether a folder once used is there is filled in by the store from its probes.
    let folder = c.extra.as_ref().map(|x| Folder { path: x.path.clone(), last_ok: x.last_ok.and_then(time_of), failure: x.failure() });
    let used = c.used.iter().map(|p| super::state::Used { path: p.clone(), there: true }).collect();
    State { status: Status::Ready, books, folder, used, rebuilt, seq: 0 }
}

/// The book `from` is now called `to`: its history follows it (its folder renamed where the
/// new name is free).
pub fn rename(root: &Path, from: &str, to: &str, today: NaiveDate) -> std::io::Result<()> {
    let mut c = Catalog::load(root, today)?;
    let Some(old_folder) = c.live(from).map(|e| e.folder.clone()) else { return Ok(()) };
    let new_folder = if same(&old_folder, to) { old_folder.clone() } else { c.free_folder(root, to) };
    let moved = new_folder == old_folder || std::fs::rename(backups_dir(root).join(&old_folder), backups_dir(root).join(&new_folder)).is_ok();
    if let Some(e) = c.live_mut(from) {
        e.name = to.to_owned();
        if moved {
            e.folder = new_folder.clone();
        }
    }
    // Copies waiting for the extra folder follow the folder they now live in (each keeps
    // the file name it was made with).
    if moved
        && new_folder != old_folder
        && let Some(x) = &mut c.extra
    {
        let prefix = format!("{old_folder}/");
        for p in &mut x.pending {
            if let Some(rest) = p.strip_prefix(&prefix) {
                *p = format!("{new_folder}/{rest}");
            }
        }
    }
    c.save(root)
}

/// The book `name` was moved to the Trash on `today`: its copies stay, as they are, for 60
/// days.
pub fn deleted(root: &Path, name: &str, today: NaiveDate) -> std::io::Result<()> {
    let mut c = Catalog::load(root, today)?;
    let Some(e) = c.live_mut(name) else { return Ok(()) };
    e.deleted = Some(Date::from_naive(today));
    c.save(root)
}

/// The book `name`'s copies on this Mac that anyone can read: intact plain Money files (the
/// handoff counts "intact readable files").
pub fn readable(root: &Path, name: &str, today: NaiveDate) -> io::Result<Vec<PathBuf>> {
    let mut c = Catalog::read(root)?;
    if c.live(name).is_none() {
        c.discover(root, today)?;
    }
    let Some(e) = c.live(name) else { return Ok(Vec::new()) };
    let mut files = Vec::new();
    for copy in copy_entries(&backups_dir(root).join(&e.folder))? {
        let (_, path) = copy?;
        let bytes = std::fs::read(&path)?;
        if !folder::is_encrypted_bytes(&bytes) && folder::parse_with(&bytes, folder::Access::None).is_ok() {
            files.push(path);
        }
    }
    files.sort(); // The stamp folders sort oldest first.
    Ok(files)
}

/// Removes the book `name`'s readable copies on this Mac (never an encrypted one, never one
/// elsewhere): how many went, and how many couldn't be removed.
pub fn remove_readable(root: &Path, name: &str, today: NaiveDate) -> io::Result<(usize, usize)> {
    // Complete the scan before removing anything. A failed inspection can
    // then be retried without losing track of a partial removal.
    let files = readable(root, name, today)?;
    let mut removed = 0;
    let mut failed = 0;
    for file in files {
        if remove_copy(&file) { removed += 1 } else { failed += 1 }
    }
    Ok((removed, failed))
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
