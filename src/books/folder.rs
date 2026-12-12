//! The Books folder, synchronously: listing, reading, writing, creating, renaming and exporting
//! book files. Called from the store's background thread (and from `main` before the event
//! loop), never from a frame or an input handler.
//!
//! `<data folder>/Books/<Name>.json` is one book; the folder is the whole list. Every write is
//! atomic (a `.tmp` beside the file, fsync, rename), and nothing here ever replaces a file that
//! holds another book: creating and renaming refuse a name that exists (a hard link, which
//! can't overwrite, where the disk has them).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::crypt::{self, Envelope, EnvelopeError, Lock};
use super::vault::Keys;
use crate::model::{BookColor, BookIcon, BookSummary, Data, VERSION};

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

/// The top-level sections a Money file has (it is always saved with all of them).
const MONEY_KEYS: [&str; 6] = ["accounts", "snapshots", "bills", "categories", "scenarios", "settings"];

/// What went wrong reading a book's JSON, **without anything the file holds**. serde's own
/// message quotes the value it didn't expect (``invalid type: string "Dr Smith", expected
/// i64``), and these words go to notices and to the log, which must never carry an amount, a
/// name, a payee or a note. Kept: the kind of fault, what was expected (the schema's words,
/// after the value), a missing field's name, and where in the file.
fn json_fault(e: &serde_json::Error) -> String {
    use serde_json::error::Category;
    let words = e.to_string();
    // "… at line 3 column 9" is serde_json's own ending; a value has no line.
    let (said, place) = match (e.line(), words.rfind(" at line ")) {
        (0, _) | (_, None) => (words.as_str(), String::new()),
        (line, Some(at)) => (&words[..at], format!(" at line {line}, column {}", e.column())),
    };
    let what = match e.classify() {
        Category::Io => "it couldn't be read through".to_owned(),
        Category::Eof => "it ends before it is complete".to_owned(),
        Category::Syntax => "it isn't written as JSON is".to_owned(),
        Category::Data => match said.rsplit_once(", expected ") {
            // The value comes before the last ", expected": what follows is the schema's.
            Some((_, expected)) => format!("a value of the wrong kind (expected {expected})"),
            None if said.starts_with("missing field ") => said.to_owned(),
            None => "a value Money can't use".to_owned(),
        },
    };
    format!("{what}{place}")
}

/// Parses a saved book, refusing one from a newer version (saving over it would drop what this
/// version doesn't know) and JSON that isn't Money's.
pub fn parse(bytes: &[u8]) -> Result<Data, ReadError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| ReadError::Damaged(format!("not valid JSON: {}", json_fault(&e))))?;
    let Some(obj) = value.as_object() else { return Err(ReadError::NotMoney) };
    match obj.get("version").and_then(serde_json::Value::as_u64) {
        None if ["accounts", "bills", "snapshots"].iter().any(|k| obj.contains_key(*k)) => {
            return Err(ReadError::Damaged("it has no version number".into()));
        }
        None => return Err(ReadError::NotMoney),
        Some(v) if v > u64::from(VERSION) => return Err(ReadError::Newer(v)),
        // A version number alone doesn't make it Money's: it must have one of Money's sections.
        Some(_) if !MONEY_KEYS.iter().any(|k| obj.contains_key(*k)) => return Err(ReadError::NotMoney),
        Some(_) => {}
    }
    let mut data: Data =
        serde_json::from_value(value).map_err(|e| ReadError::Damaged(format!("unexpected contents: {}", json_fault(&e))))?;
    data.version = VERSION;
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
    if crypt::is_envelope(bytes) {
        return open_envelope(bytes, access).map(|(d, l)| (d, Some(l)));
    }
    parse(bytes).map(|d| (d, None))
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
            Some(BookFile { name, path, size: meta.len(), modified: meta.modified().ok(), summary })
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

fn tmp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".tmp");
    PathBuf::from(s)
}

fn write_tmp(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(path);
    // A temp name left by an interrupted create can be a second name for the book itself (the
    // link was made, the temp name not yet removed). Writing through it would write into the
    // book in place; unlinking it first makes this a new file whatever was there.
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    // Whatever goes wrong from here, the temp file doesn't stay: while a password is being
    // removed it is the book in plain text.
    if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
        drop(f);
        std::fs::remove_file(&tmp).ok();
        return Err(e);
    }
    Ok(tmp)
}

/// The JSON a book is saved as.
pub fn to_bytes(data: &Data) -> std::io::Result<Vec<u8>> {
    let mut json = serde_json::to_vec_pretty(data).map_err(std::io::Error::other)?;
    json.push(b'\n');
    Ok(json)
}

/// Writes `data` to `path` atomically, replacing what was there: for saving the open book.
/// The bytes of `data`'s file: plain JSON, or under `lock` the encrypted envelope (a fresh
/// nonce every time).
pub fn file_bytes(data: &Data, lock: Option<&Lock>) -> std::io::Result<Vec<u8>> {
    let plain = to_bytes(data)?;
    match lock {
        Some(lock) => crypt::seal(&plain, lock, data.settings.color, data.settings.icon).map_err(std::io::Error::other),
        None => Ok(plain),
    }
}

#[cfg(test)]
pub fn write(path: &Path, data: &Data) -> std::io::Result<()> {
    write_with(path, data, None)
}

/// Writes `data` to `path` atomically, encrypted when `lock` is given.
pub fn write_with(path: &Path, data: &Data, lock: Option<&Lock>) -> std::io::Result<()> {
    let tmp = write_tmp(path, &file_bytes(data, lock)?)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        std::fs::remove_file(&tmp).ok();
    })
}

/// Whether the file at `path` is an encrypted book (by how such a file begins).
pub fn is_encrypted(path: &Path) -> bool {
    use std::io::Read as _;
    let mut head = [0u8; 96];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    String::from_utf8_lossy(&head[..n]).contains(crypt::MARKER)
}

/// Writes a copy of `data` to `dest`, a place the user chose (replacing a file of that name,
/// which the Save dialog asked about). Outside Books the folder isn't ours, so the temp file
/// takes a name nothing else there has and never touches a neighbour.
pub fn export(dest: &Path, data: &Data, lock: Option<&Lock>) -> std::io::Result<()> {
    let bytes = file_bytes(data, lock)?;
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "book.json".into());
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    for attempt in 0..16u32 {
        let tmp = dest.with_file_name(format!(".{name}.{}-{stamp}-{attempt}.tmp", std::process::id()));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = f.write_all(&bytes).and_then(|()| f.sync_all()).and_then(|()| std::fs::rename(&tmp, dest));
        if written.is_err() {
            std::fs::remove_file(&tmp).ok();
        }
        return written;
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no free temporary name beside the destination"))
}

/// Why a create or rename didn't happen.
#[derive(Debug)]
pub enum PlaceError {
    /// A file with that name is already there; nothing was changed.
    Exists,
    Io(std::io::Error),
}

impl std::fmt::Display for PlaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlaceError::Exists => f.write_str("a file with that name is already there"),
            PlaceError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Puts `from` at `to` only if nothing is at `to`: a hard link (which can't overwrite), then
/// the old name removed. On a disk without hard links, a checked rename.
fn move_no_clobber(from: &Path, to: &Path) -> Result<(), PlaceError> {
    match std::fs::hard_link(from, to) {
        Ok(()) => std::fs::remove_file(from).map_err(|e| {
            // The old name couldn't be removed: take the new one away again, so the file has
            // one name (the old one) and the move simply didn't happen.
            std::fs::remove_file(to).ok();
            PlaceError::Io(e)
        }),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(PlaceError::Exists),
        Err(_) if to.exists() => Err(PlaceError::Exists),
        Err(_) => std::fs::rename(from, to).map_err(PlaceError::Io),
    }
}

/// Writes `bytes` as a new file at `path`, refusing if one is there.
pub fn create_bytes(path: &Path, bytes: &[u8]) -> Result<(), PlaceError> {
    if path.exists() {
        return Err(PlaceError::Exists);
    }
    let tmp = write_tmp(path, bytes).map_err(PlaceError::Io)?;
    let placed = move_no_clobber(&tmp, path);
    if placed.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
    placed
}

#[cfg(test)]
/// A new book file for `data` called `name`, refusing a name in use.
pub fn create(root: &Path, name: &str, data: &Data) -> Result<PathBuf, PlaceError> {
    create_with(root, name, data, None)
}

/// Creates the book `name`, encrypted when `lock` is given.
pub fn create_with(root: &Path, name: &str, data: &Data, lock: Option<&Lock>) -> Result<PathBuf, PlaceError> {
    let path = book_path(root, name);
    create_bytes(&path, &file_bytes(data, lock).map_err(PlaceError::Io)?)?;
    Ok(path)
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
    if from.to_lowercase() == to.to_lowercase() {
        // The same file on a disk that ignores case; a different one where case matters.
        let same_file = match (std::fs::canonicalize(&old), std::fs::canonicalize(&new)) {
            (Ok(a), Ok(b)) => a == b,
            (_, Err(_)) => true,
            _ => false,
        };
        if !same_file {
            return Err(PlaceError::Exists);
        }
        std::fs::rename(&old, &new).map_err(PlaceError::Io)?;
        return Ok(new);
    }
    move_no_clobber(&old, &new)?;
    Ok(new)
}

/// What opening a book found.
#[derive(Debug)]
pub enum Opened {
    Ok(Box<Data>),
    /// It couldn't be parsed, so it was renamed to `kept` (never changed) and isn't a book any
    /// more.
    /// Encrypted, and no key for it in this session: left exactly as it is, to be unlocked.
    Locked { color: BookColor, icon: BookIcon },
    SetAside { reason: ReadError, kept: PathBuf },
    /// It couldn't be read, or couldn't be moved aside: left exactly as it is.
    Failed(String),
}

#[cfg(test)]
/// Opens a book, applying the corrupt-file rule: a file that can't be parsed (or comes from a
/// newer Money) is renamed to `<Name>.json.corrupt-<timestamp>` and never overwritten.
pub fn open(path: &Path) -> Opened {
    open_with(path, Access::None).0
}

/// [`open`] with a way into an encrypted book. A wrong password or key never sets the file
/// aside: only one that is damaged, or holds something other than a book. The lock comes back
/// when an encrypted book opened.
pub fn open_with(path: &Path, access: Access) -> (Opened, Option<Lock>) {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return (Opened::Failed(format!("Money couldn't open {} ({e}). It hasn't been changed.", path.display())), None),
    };
    let opened = match parse_with(&bytes, access) {
        Ok((data, lock)) => return (Opened::Ok(Box::new(data)), lock),
        Err(ReadError::Locked { color, icon, .. }) => Opened::Locked { color, icon },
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

/// Renames `path` to `path.corrupt-<local timestamp>` (with `-2`, `-3`… if taken).
pub fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let base = format!("{}.corrupt-{stamp}", path.display());
    let mut target = PathBuf::from(&base);
    let mut n = 2;
    while target.exists() {
        target = PathBuf::from(format!("{base}-{n}"));
        n += 1;
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

#[cfg(test)]
pub use super::import::{import, inspect};
pub use super::import::{Preview, import_name, import_with, inspect_with};

/// Whether `path` is inside the Books folder (where an export must not go: it would be a book).
pub fn in_books(root: &Path, path: &Path) -> bool {
    let dir = books_dir(root);
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    path.parent().is_some_and(|p| canon(p) == canon(&dir))
}

#[cfg(test)]
#[path = "folder_tests.rs"]
mod tests;
