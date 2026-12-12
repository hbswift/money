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

use crate::model::{BookSummary, Data, VERSION};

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
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(_) => f.write_str("Money couldn't open this file"),
            ReadError::Damaged(_) => f.write_str("Money couldn't read this file"),
            ReadError::NotMoney => f.write_str("This isn't a Money file"),
            ReadError::Newer(_) => f.write_str("This file is from a newer Money"),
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
        }
    }
}

/// The top-level sections a Money file has (it is always saved with all of them).
const MONEY_KEYS: [&str; 6] = ["accounts", "snapshots", "bills", "categories", "scenarios", "settings"];

/// Parses a saved book, refusing one from a newer version (saving over it would drop what this
/// version doesn't know) and JSON that isn't Money's.
pub fn parse(bytes: &[u8]) -> Result<Data, ReadError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| ReadError::Damaged(format!("not valid JSON: {e}")))?;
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
        serde_json::from_value(value).map_err(|e| ReadError::Damaged(format!("unexpected contents: {e}")))?;
    data.version = VERSION;
    data.normalize();
    Ok(data)
}

/// Reads and parses the file at `path`.
pub fn read(path: &Path) -> Result<Data, ReadError> {
    let bytes = std::fs::read(path).map_err(|e| ReadError::Io(e.to_string()))?;
    parse(&bytes)
}

/// The books in `root`'s Books folder, by name (ignoring case). A missing folder is no books.
/// A file that can't be read is still listed, with its error: one bad book never hides the
/// others.
pub fn list(root: &Path) -> Vec<BookFile> {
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
            let summary = read(&path).map(|d| BookSummary::of(&d));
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
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(tmp)
}

/// The JSON a book is saved as.
pub fn to_bytes(data: &Data) -> std::io::Result<Vec<u8>> {
    let mut json = serde_json::to_vec_pretty(data).map_err(std::io::Error::other)?;
    json.push(b'\n');
    Ok(json)
}

/// Writes `data` to `path` atomically, replacing what was there: for saving the open book.
pub fn write(path: &Path, data: &Data) -> std::io::Result<()> {
    let tmp = write_tmp(path, &to_bytes(data)?)?;
    std::fs::rename(&tmp, path)
}

/// Writes a copy of `data` to `dest`, a place the user chose (replacing a file of that name,
/// which the Save dialog asked about). Outside Books the folder isn't ours, so the temp file
/// takes a name nothing else there has and never touches a neighbour.
pub fn export(dest: &Path, data: &Data) -> std::io::Result<()> {
    let bytes = to_bytes(data)?;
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

/// A new book file for `data` called `name`, refusing a name in use.
pub fn create(root: &Path, name: &str, data: &Data) -> Result<PathBuf, PlaceError> {
    let path = book_path(root, name);
    create_bytes(&path, &to_bytes(data).map_err(PlaceError::Io)?)?;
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
    SetAside { reason: ReadError, kept: PathBuf },
    /// It couldn't be read, or couldn't be moved aside: left exactly as it is.
    Failed(String),
}

/// Opens a book, applying the corrupt-file rule: a file that can't be parsed (or comes from a
/// newer Money) is renamed to `<Name>.json.corrupt-<timestamp>` and never overwritten.
pub fn open(path: &Path) -> Opened {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return Opened::Failed(format!("Money couldn't open {} ({e}). It hasn't been changed.", path.display())),
    };
    match parse(&bytes) {
        Ok(data) => Opened::Ok(Box::new(data)),
        Err(reason) => match set_aside(path) {
            Ok(kept) => Opened::SetAside { reason, kept },
            Err(e) => Opened::Failed(format!(
                "Money couldn't read {} ({}) or move it aside ({e}). It hasn't been changed.",
                path.display(),
                reason.detail()
            )),
        },
    }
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

/// What a file offered for import holds, read before anything is created.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub summary: BookSummary,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// A book name from the file's name (`Parents-backup.json` → `Parents`).
    pub suggested: String,
}

/// Reads `source` for the import preview. Changes nothing anywhere.
pub fn inspect(source: &Path) -> Result<Preview, ReadError> {
    let meta = std::fs::metadata(source).map_err(|e| ReadError::Io(e.to_string()))?;
    if !meta.is_file() {
        return Err(ReadError::Io("it's a folder, not a file".into()));
    }
    let data = read(source)?;
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Preview {
        summary: BookSummary::of(&data),
        size: meta.len(),
        modified: meta.modified().ok(),
        suggested: crate::model::book::suggest_name(&stem),
    })
}

/// Copies the Money file at `source` in as a new book `name` with `color`. The source is read
/// (again, in case it changed since the preview) and never modified.
pub fn import(root: &Path, name: &str, color: crate::model::BookColor, source: &Path) -> Result<(PathBuf, Data), String> {
    let mut data = read(source).map_err(|e| format!("{e}: {}", e.detail()))?;
    data.settings.color = color;
    let path = create(root, name, &data).map_err(|e| e.to_string())?;
    Ok((path, data))
}

/// Whether `path` is inside the Books folder (where an export must not go: it would be a book).
pub fn in_books(root: &Path, path: &Path) -> bool {
    let dir = books_dir(root);
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    path.parent().is_some_and(|p| canon(p) == canon(&dir))
}

#[cfg(test)]
#[path = "folder_tests.rs"]
mod tests;
