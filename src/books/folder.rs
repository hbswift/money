//! The Books folder, synchronously: listing, reading, writing, creating, renaming and exporting
//! book files. Called from the store's background thread (and from `main` before the event
//! loop), never from a frame or an input handler.
//!
//! `<data folder>/Books/<Name>.json` is one book; the folder is the whole list. Every write is
//! atomic (a `.tmp` beside the file, fsync, rename), and nothing here ever replaces a file that
//! holds another book. An exclusive rename claims the destination in the same step as
//! removing the old name. New files may also be published by linking a private temp file.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::crypt::{self, Envelope, EnvelopeError, Lock, json_fault, value_fault};
use super::revision::{Revision, Revisions};
use super::sniff::{self, Top};
use super::vault::Keys;
use super::receipts;
use crate::model::{BookColor, BookIcon, BookSummary, Data, LEVEL, VERSION};

/// The folder of books inside the data folder.
pub const BOOKS_DIR: &str = "Books";
/// The one file the app kept before books (`<data folder>/money.json`).
pub const LEGACY_FILE: &str = "money.json";
const EXT: &str = ".json";

pub fn books_dir(root: &Path) -> PathBuf {
    root.join(BOOKS_DIR)
}

/// `Home` → `Home.json`.
pub fn file_name(name: &str) -> String {
    format!("{name}{EXT}")
}

/// Where the book called `name` lives.
pub fn book_path(root: &Path, name: &str) -> PathBuf {
    books_dir(root).join(file_name(name))
}

/// One book file found in the folder.
#[derive(Clone, Debug, PartialEq)]
pub struct BookFile {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// What it holds, or why it couldn't be read.
    pub summary: Result<BookSummary, ReadError>,
    /// An open confirmed the lock, the key expired, or all earlier windows were
    /// revoked. Listing a file never checks its remembered unlock in the Keychain.
    pub known_locked: bool,
}

impl BookFile {
    pub fn file_name(&self) -> String {
        file_name(&self.name)
    }

    /// The book's colour, where it can be read: from its summary, or for a locked book from
    /// its envelope (with the icon, all that is readable without the password).
    pub fn color(&self) -> Option<BookColor> {
        match &self.summary {
            Ok(summary) => Some(summary.color),
            Err(ReadError::Locked { color, .. }) => Some(*color),
            Err(_) => None,
        }
    }

    /// The book's icon, read where its colour is; the book's own glyph when it can't be.
    pub fn icon(&self) -> BookIcon {
        match &self.summary {
            Ok(summary) => summary.icon,
            Err(ReadError::Locked { icon, .. }) => *icon,
            Err(_) => BookIcon::default(),
        }
    }
}

/// Why a file isn't a book Money can open. `Display` is the plain sentence the import dialog
/// shows as its heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// It couldn't be opened at all (permissions, gone).
    Io(String),
    /// Not JSON, or cut short, or the right shape broken.
    Damaged(String),
    /// JSON, but none of what Money saves.
    NotMoney,
    /// Saved by a newer Money (its file version).
    Newer(u64),
    /// Encrypted, and not opened: no password was given, or (`wrong`) the one given isn't its
    /// password. Never damage: a damaged encrypted file is [`ReadError::Damaged`].
    Locked { color: BookColor, icon: BookIcon, wrong: bool },
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(_) => f.write_str("Money couldn't open this file"),
            ReadError::Damaged(_) => f.write_str("Money couldn't read this file"),
            ReadError::NotMoney => f.write_str("This isn't a Money file"),
            ReadError::Newer(_) => f.write_str("This file is from a newer Money"),
            ReadError::Locked { wrong: false, .. } => f.write_str("This book has a password"),
            ReadError::Locked { wrong: true, .. } => f.write_str("That isn't this book's password"),
        }
    }
}

impl ReadError {
    /// The detail behind the heading, for a notice or the import dialog.
    pub fn detail(&self) -> String {
        match self {
            ReadError::Io(e) => e.clone(),
            ReadError::Damaged(e) => e.clone(),
            ReadError::NotMoney => "it holds none of what Money saves: no version, accounts or bills".into(),
            ReadError::Newer(v) => format!("it was saved by a newer version of Money (file version {v})"),
            ReadError::Locked { wrong: false, .. } => "it is encrypted: its password is needed to read it".into(),
            ReadError::Locked { wrong: true, .. } => "the file is intact, but that password doesn't open it".into(),
        }
    }
}

/// Parses a saved book, refusing one from a newer version (saving over it would drop what this
/// version doesn't know) and JSON that isn't Money's.
pub fn parse(bytes: &[u8]) -> Result<Data, ReadError> {
    if let Some(data) = sniff::deserialize_current(bytes) {
        return Ok(data);
    }
    plain(bytes, top(bytes)?)
}

/// The top level of `bytes`, read in one pass that builds nothing and checks everything
/// ([`sniff`]): what isn't JSON is found here, wherever in the file it is.
fn top(bytes: &[u8]) -> Result<Option<Top>, ReadError> {
    sniff::top(bytes).map_err(|e| ReadError::Damaged(format!("not valid JSON: {}", json_fault(&e))))
}

/// A book that isn't encrypted, once its top level has been read: the version and section
/// rules first, then the book itself, parsed straight into [`Data`]. (A section or field
/// Money reads, given twice, is unexpected contents: there is no saying which was meant.)
fn plain(bytes: &[u8], top: Option<Top>) -> Result<Data, ReadError> {
    let Some(top) = top else { return Err(ReadError::NotMoney) };
    match top.version {
        None if top.core => return Err(ReadError::Damaged("it has no version number".into())),
        None => return Err(ReadError::NotMoney),
        Some(v) if v > u64::from(VERSION) => return Err(ReadError::Newer(v)),
        Some(_) if !top.money && top.level.is_some_and(|l| l > u64::from(LEVEL)) => return Err(ReadError::Newer(top.level.unwrap_or_default())),
        // A version number alone doesn't make it Money's: it must have one of Money's sections.
        Some(_) if !top.money => return Err(ReadError::NotMoney),
        Some(_) => {}
    }
    // `top` was read from these bytes, so they are JSON: what fails here is a value. In a
    // book from a newer Money that is something this build doesn't know (a new kind of
    // account, say): not damage, and never set aside for it.
    let newer = top.level.filter(|l| *l > u64::from(LEVEL));
    // Version 1 accepted extensions and partial documents. With the level guard, a
    // legitimate new field must also have a higher level. Catch ignored keys even
    // inside records, without ever quoting a key or value in the log or notice.
    let guarded = top.version == Some(u64::from(VERSION)) && newer.is_none();
    let mut ignored = false;
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    let mut data: Data = serde_ignored::deserialize(&mut reader, |_| ignored = true).map_err(|e| match newer {
        Some(level) => ReadError::Newer(level),
        None => ReadError::Damaged(format!("unexpected contents: {}", value_fault(&e))),
    })?;
    if guarded && (ignored || (top.level.is_some() && top.sections < sniff::MONEY_KEYS.len())) {
        return Err(ReadError::Damaged(
            "a field is missing or unrecognized. Check the original file or import a known good copy".into()
        ));
    }
    data.version = VERSION;
    // An older book is this build's from now on (its next save raises it); a newer one keeps
    // its level, which is what keeps it read-only.
    data.level = data.level.max(LEVEL);
    data.normalize();
    Ok(data)
}

/// How to get into an encrypted book.
#[derive(Clone, Copy)]
pub enum Access<'a> {
    /// No way in: an encrypted book reads as [`ReadError::Locked`].
    None,
    /// With its password.
    Password(&'a str),
    /// With a key from this session or the Keychain.
    Key(&'a Lock),
}

/// What an encrypted book's file holds once it is opened, and the lock to save it with.
fn open_envelope(bytes: &[u8], access: Access) -> Result<(Data, Lock), ReadError> {
    let e = Envelope::parse(bytes).map_err(|e| match e {
        EnvelopeError::Damaged(why) => ReadError::Damaged(why),
        EnvelopeError::Newer(v) => ReadError::Newer(v),
    })?;
    let locked = |wrong: bool| ReadError::Locked { color: e.color, icon: e.icon, wrong };
    let (plain, lock) = match access {
        Access::None => return Err(locked(false)),
        Access::Password(p) => e.open(p).map_err(|_| locked(true))?,
        // A key that doesn't fit (the file was replaced by another copy) is no key.
        Access::Key(k) => (e.open_with(k).map_err(|_| locked(false))?, k.clone()),
    };
    // It decrypted, so the password is right; what's inside must be a book.
    let data = parse(&plain).map_err(|inner| match inner {
        ReadError::Newer(v) => ReadError::Newer(v),
        other => ReadError::Damaged(format!("the encrypted book's contents can't be read ({})", other.detail())),
    })?;
    Ok((data, lock))
}

/// Parses a book file, plain or encrypted. The lock comes back for an encrypted one.
pub fn parse_with(bytes: &[u8], access: Access) -> Result<(Data, Option<Lock>), ReadError> {
    if !is_encrypted_bytes(bytes)
        && let Some(data) = sniff::deserialize_current(bytes)
    {
        return Ok((data, None));
    }
    let top = top(bytes)?;
    if top.as_ref().is_some_and(|t| t.envelope) {
        return open_envelope(bytes, access).map(|(d, l)| (d, Some(l)));
    }
    plain(bytes, top).map(|d| (d, None))
}

#[cfg(test)]
/// Reads and parses the plain file at `path` (an encrypted one reads as locked).
pub fn read(path: &Path) -> Result<Data, ReadError> {
    read_with(path, Access::None).map(|(d, _)| d)
}

/// Reads and parses the file at `path`, plain or encrypted.
pub fn read_with(path: &Path, access: Access) -> Result<(Data, Option<Lock>), ReadError> {
    let bytes = std::fs::read(path).map_err(|e| ReadError::Io(e.to_string()))?;
    parse_with(&bytes, access)
}

/// Reads the book at `path` with this session's key for it, if it has one.
pub fn read_keyed(path: &Path, keys: &Keys) -> Result<Data, ReadError> {
    let key = keys.get(path);
    read_with(path, key.as_ref().map_or(Access::None, Access::Key)).map(|(d, _)| d)
}

/// The books in `root`'s Books folder, by name (ignoring case). A missing folder is no books.
/// A file that can't be read is still listed, with its error: one bad book never hides the
/// others.
pub fn list(root: &Path, keys: &Keys) -> Vec<BookFile> {
    let Ok(entries) = std::fs::read_dir(books_dir(root)) else { return Vec::new() };
    let mut books: Vec<BookFile> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let file = e.file_name().to_str()?.to_owned();
            let name = file.strip_suffix(EXT)?.to_owned();
            if name.is_empty() || name.starts_with('.') {
                return None;
            }
            let meta = std::fs::metadata(e.path()).ok().filter(std::fs::Metadata::is_file)?;
            let path = e.path();
            let summary = read_keyed(&path, keys).map(|d| BookSummary::of(&d));
            let known_locked = matches!(summary, Err(ReadError::Locked { .. })) && keys.known_locked(&path);
            Some(BookFile { name, path, size: meta.len(), modified: meta.modified().ok(), summary, known_locked })
        })
        .collect();
    books.sort_by_key(|b| (b.name.to_lowercase(), b.name.clone()));
    books
}

/// The names of the books in the folder, cheaply (no reading).
pub fn names(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(books_dir(root)) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(EXT).map(str::to_owned))
        .filter(|n| !n.is_empty() && !n.starts_with('.'))
        .collect()
}

pub use super::write::{PlaceError, create_bytes, export, export_bytes, file_bytes, move_no_clobber, to_bytes};
#[cfg(test)]
pub use super::write::write_with;

/// Whether `bytes` are an encrypted book's (by how such a file begins).
pub fn is_encrypted_bytes(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(&bytes[..bytes.len().min(96)]).contains(crypt::MARKER)
}

/// Whether the file at `path` is an encrypted book (by how such a file begins).
pub fn is_encrypted(path: &Path) -> bool {
    says_encrypted(path).unwrap_or(false)
}

/// [`is_encrypted`], for what mustn't take "can't be read" for "no": only a file seen to be a
/// plain book, or none at all, is not.
pub fn may_be_encrypted(path: &Path) -> bool {
    says_encrypted(path).unwrap_or_else(|e| e.kind() != std::io::ErrorKind::NotFound)
}

fn says_encrypted(path: &Path) -> std::io::Result<bool> {
    use std::io::Read as _;
    let mut head = [0u8; 96];
    let n = std::fs::File::open(path)?.read(&mut head)?;
    Ok(String::from_utf8_lossy(&head[..n]).contains(crypt::MARKER))
}
#[cfg(test)]
pub use super::write::write;

#[cfg(test)]
/// A new book file for `data` called `name`, refusing a name in use.
pub fn create(root: &Path, name: &str, data: &Data) -> Result<PathBuf, PlaceError> {
    create_with(root, name, data, None).map(|(p, _)| p)
}

/// Creates the book `name`, encrypted when `lock` is given.
pub fn create_with(root: &Path, name: &str, data: &Data, lock: Option<&Lock>) -> Result<(PathBuf, Revision), PlaceError> {
    let path = book_path(root, name);
    // Read back before it is put in place, as a save is.
    let bytes = file_bytes(data, lock).map_err(PlaceError::Io)?;
    let rev = super::write::create_checked(&path, &bytes, |tmp| super::revision::verify(tmp, data, lock, &bytes))?;
    Ok((path, rev))
}

/// Renames the book `from` to `to` (its file), refusing a name another file has. Changing only
/// the case of a name is a plain rename of the one file.
pub fn rename(root: &Path, from: &str, to: &str) -> Result<PathBuf, PlaceError> {
    let (old, new) = (book_path(root, from), book_path(root, to));
    if !old.exists() {
        return Err(PlaceError::Io(std::io::Error::new(std::io::ErrorKind::NotFound, format!("{} is gone", file_name(from)))));
    }
    if from == to {
        return Ok(new);
    }
    // On a case-insensitive disk the two spellings can already name the same entry.
    // A missing destination or a symlink (even to the old name) never qualifies.
    let case_only = from.to_lowercase() == to.to_lowercase();
    if !case_only && receipts::occupied(&receipts::dir(root, to)) {
        return Err(PlaceError::Io(std::io::Error::other(receipts::taken(to))));
    }
    if case_only
        && std::fs::symlink_metadata(&old).is_ok_and(|m| m.is_file())
        && std::fs::symlink_metadata(&new).is_ok_and(|m| m.is_file())
        && matches!((std::fs::canonicalize(&old), std::fs::canonicalize(&new)), (Ok(a), Ok(b)) if a == b)
    {
        receipts::rename_with(root, from, to, || rename_case(&old, &new).map_err(PlaceError::Io), || { rename_case(&new, &old).ok(); })?;
        return Ok(new);
    }
    receipts::rename_with(root, from, to, || move_no_clobber(&old, &new), || { move_no_clobber(&new, &old).ok(); })?;
    Ok(new)
}

/// A plain rename of one directory entry to another spelling of its name (only the case
/// changes, on a disk that ignores case), with its folder synced like every other publish.
fn rename_case(old: &Path, new: &Path) -> std::io::Result<()> {
    std::fs::rename(old, new)?;
    super::write::sync_dir_of(new);
    Ok(())
}

/// What opening a book found.
#[derive(Debug)]
pub enum Opened {
    Ok(Box<Data>),
    /// It couldn't be parsed, so it was renamed to `kept` (never changed) and isn't a book any
    /// more.
    /// Encrypted, and no key for it in this session: left exactly as it is, to be unlocked.
    /// `salt` is of the file refused, which may not be the one read a moment before.
    Locked { color: BookColor, icon: BookIcon, salt: String },
    /// Saved by a newer Money in a form this build can't read (a higher file version, or
    /// something new it doesn't know): left exactly as it is, never set aside.
    Newer { color: BookColor, icon: BookIcon },
    SetAside { reason: ReadError, kept: PathBuf },
    /// It couldn't be read, or couldn't be moved aside: left exactly as it is.
    Failed(String),
}

#[cfg(test)]
/// Opens a book, applying the corrupt-file rule: a file that can't be parsed (or comes from a
/// newer Money) is renamed to `<Name>.json.corrupt-<timestamp>` and never overwritten.
pub fn open(path: &Path) -> Opened {
    open_with(path, Access::None, true, &mut Revisions::new()).0
}

/// [`open`] with a way into an encrypted book. A wrong password or key never sets the file
/// aside: only one that is damaged, or holds something other than a book. The lock comes back
/// when an encrypted book opened.
pub fn open_with(path: &Path, access: Access, owns: bool, revisions: &mut Revisions) -> (Opened, Option<Lock>) {
    let (bytes, revision) = match Revision::read(path) {
        Ok(b) => b,
        Err(e) => return (Opened::Failed(format!("Money couldn't open {} ({e}). It hasn't been changed.", path.display())), None),
    };
    let opened = match parse_with(&bytes, access) {
        Ok((data, lock)) => {
            revisions.insert(path.to_owned(), revision);
            return (Opened::Ok(Box::new(data)), lock);
        }
        Err(ReadError::Locked { color, icon, .. }) => {
            let salt = Envelope::parse(&bytes).map(|e| e.salt_id()).unwrap_or_default();
            Opened::Locked { color, icon, salt }
        }
        Err(ReadError::Newer(_)) => {
            let (color, icon) = marks_of(&bytes);
            Opened::Newer { color, icon }
        }
        Err(reason) if !owns => Opened::Failed(format!(
            "Money couldn’t read {} ({}). The file is unchanged.", path.display(), reason.detail()
        )),
        Err(reason) => match set_aside(path) {
            Ok(kept) => Opened::SetAside { reason, kept },
            Err(e) => Opened::Failed(format!(
                "Money couldn't read {} ({}) or move it aside ({e}). It hasn't been changed.",
                path.display(),
                reason.detail()
            )),
        },
    };
    (opened, None)
}

/// The colour and icon a file says, as far as they can be read without opening it: an
/// envelope's, or a plain book's `settings` (leniently); the defaults otherwise.
pub fn marks_of(bytes: &[u8]) -> (BookColor, BookIcon) {
    if let Ok(e) = Envelope::parse(bytes) {
        return (e.color, e.icon);
    }
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct Marks {
        settings: MarksSettings,
    }
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct MarksSettings {
        #[serde(deserialize_with = "crate::model::book::lenient_color")]
        color: BookColor,
        #[serde(deserialize_with = "crate::model::book::lenient_icon")]
        icon: BookIcon,
    }
    let m: Marks = serde_json::from_slice(bytes).unwrap_or_default();
    (m.settings.color, m.settings.icon)
}

/// Renames `path` to `path.corrupt-<local timestamp>` (with `-2`, `-3`… if taken).
pub fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let base = format!("{}.corrupt-{stamp}", path.display());
    claim_free(path, |n| PathBuf::from(if n == 1 { base.clone() } else { format!("{base}-{n}") }))
}

/// Moves `from` to the first of `name(1)`, `name(2)`… that is free, claiming it in the same
/// step as the move ([`move_no_clobber`]), so a file that appears at a name meanwhile is never
/// written over: the move goes on to the next name.
pub fn claim_free(from: &Path, name: impl Fn(u32) -> PathBuf) -> std::io::Result<PathBuf> {
    for n in 1..=10_000 {
        let target = name(n);
        if target.exists() {
            continue;
        }
        match move_no_clobber(from, &target) {
            Ok(()) => return Ok(target),
            Err(PlaceError::Exists) => continue,
            Err(PlaceError::Io(e)) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "every name to move it to is taken"))
}

#[cfg(test)]
pub use super::import::{import, inspect};
pub use super::import::{Preview, import_name, import_with, inspect_with};

/// Whether `path` is inside the Books folder (where an export must not go: it would be a book).
pub fn in_books(root: &Path, path: &Path) -> bool {
    let dir = books_dir(root);
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    // A receipts folder is as much Books as the folder itself.
    path.parent().is_some_and(|p| canon(p).starts_with(canon(&dir)))
}

/// Whether `path` would be written inside the backup history (compared as the disk resolves
/// them): an export or a CSV there could take a copy's place.
pub fn in_history(root: &Path, path: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let history = canon(&crate::backups::history::backups_dir(root));
    path.parent().is_some_and(|p| canon(p).starts_with(&history))
}

/// What an export into Books or the history is told.
pub const MANAGED_EXPORT: &str = "Choose a place outside Money\u{2019}s Books folder and its backup history.";

#[cfg(test)]
#[path = "folder_tests.rs"]
mod tests;
