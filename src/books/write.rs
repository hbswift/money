//! Writing book files (and what protects them), synchronously, from the store's thread:
//!
//! - **A temp file of this process's own.** Every write goes to a new file beside its target,
//!   named for this process and a counter (`.Home.json.4711-3.tmp`), made with `create_new`:
//!   two copies of the app (which the data-folder lock already prevents) could never rename
//!   each other's half-written file into place. The name starts with a dot and doesn't end in
//!   `.json`, so it is never listed as a book.
//! - **Read back before it replaces anything.** The temp file is forced to disk, read again,
//!   parsed (decrypted with the key already held: no password is derived again) and compared
//!   with the document it was written from, as loading it would read it. If it doesn't
//!   match, the temp file goes, the book's file is left as it was, and the save fails like
//!   any other.
//! - **Never a newer book.** A document from a newer Money ([`Data::is_newer`]) is refused
//!   here, whatever asked: this build would write it without what it doesn't know. Every
//!   file written carries this build's [`VERSION`] and [`LEVEL`].
//! - **The folder too.** Once a name is published (a rename, an exchange, a hard link, a new
//!   file), the folder holding it is synced as well ([`sync_dir_of`]), or a power cut straight
//!   after a confirmed save could bring the previous version back. A folder sync that fails
//!   after the file is in place doesn't make the write a failure (it happened): it is kept for
//!   the log ([`take_unsynced`]) and the write goes on.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use super::crypt::{self, Lock};
use super::folder::{Access, parse_with};
use crate::model::{Data, LEVEL, VERSION};

/// The temp files' counter: with the process id, a name no other write has.
static SEQ: AtomicU64 = AtomicU64::new(0);

/// Folders whose sync failed since the store last looked, for the log: the folder and the
/// error, never a book's contents. At most a few are kept.
static UNSYNCED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Syncs the folder holding `path`, so a name just published there survives a power cut. A
/// failure is kept for the log and otherwise ignored: the file is in place either way.
pub fn sync_dir_of(path: &Path) {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    sync_dir(dir);
}

/// Syncs the folder `dir` itself (one Money just made, or one whose listing changed).
pub fn sync_dir(dir: &Path) {
    #[cfg(test)]
    SYNCED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(dir.to_path_buf());
    sync_dir_with(dir, |failed| {
        let mut kept = UNSYNCED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if kept.len() < 32 {
            kept.push(failed);
        }
    });
}

/// [`sync_dir`], handing a failure (the folder and the error) to `failed` rather than
/// returning it: there is nothing to undo.
fn sync_dir_with(dir: &Path, failed: impl FnOnce(String)) {
    if let Err(e) = File::open(dir).and_then(|d| d.sync_all()) {
        failed(format!("{} ({e})", dir.display()));
    }
}

/// Every folder [`sync_dir`] was asked to sync, in order (tests only): what shows that a
/// publish synced the folder it published into.
#[cfg(test)]
static SYNCED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The folders synced inside `root` since the last look, in order, taken out of the record
/// (tests only; each test has a folder of its own, so tests running at once don't mix).
#[cfg(test)]
pub fn take_synced_under(root: &Path) -> Vec<PathBuf> {
    let mut all = SYNCED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mine, rest): (Vec<PathBuf>, Vec<PathBuf>) = all.drain(..).partition(|d| d.starts_with(root));
    *all = rest;
    mine
}

/// The folder syncs that failed since the last call, for the store to log.
pub fn take_unsynced() -> Vec<String> {
    std::mem::take(&mut *UNSYNCED.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// Whether `name` is one of the temp files [`write_tmp`] makes (this process's or another's).
pub fn is_temp_name(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".tmp") && name.contains(".json.")
}

/// Writes `bytes` to a new temp file beside `path` and forces it to disk. On any failure the
/// temp file doesn't stay: while a password is being removed it is the book in plain text.
pub fn write_tmp(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    if !dir.as_os_str().is_empty() {
        std::fs::create_dir_all(&dir)?;
    }
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "book.json".into());
    // Tests make a book's saves fail by putting a folder at `<file>.tmp` (the one temp name
    // there was before each write had its own).
    #[cfg(test)]
    if dir.join(format!("{file}.tmp")).is_dir() {
        return Err(std::io::Error::other("Is a directory (os error 21)"));
    }
    for _ in 0..64 {
        let tmp = dir.join(format!(".{file}.{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
            drop(f);
            std::fs::remove_file(&tmp).ok();
            return Err(e);
        }
        return Ok(tmp);
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no free temporary name beside the book"))
}

/// The JSON a book is saved as, stamped with this build's version and level. A book from a
/// newer Money is refused.
pub fn to_bytes(data: &Data) -> std::io::Result<Vec<u8>> {
    if data.is_newer() {
        return Err(std::io::Error::other("this book was saved by a newer Money, so this one writes nothing to it"));
    }
    let est = 4096
        + data.bills.len() * 190
        + data.snapshots.len() * 512
        + data.import.handled.len() * 250
        + data.import.draft.as_ref().map_or(0, |d| d.rows.len() * 420);
    let mut json = Vec::with_capacity(est);
    if data.version == VERSION && data.level == LEVEL {
        serde_json::to_writer_pretty(&mut json, data)
    } else {
        let mut stamped = data.clone();
        stamped.version = VERSION;
        stamped.level = LEVEL;
        serde_json::to_writer_pretty(&mut json, &stamped)
    }
    .map_err(std::io::Error::other)?;
    json.push(b'\n');
    Ok(json)
}

/// The bytes of `data`'s file: plain JSON, or under `lock` the encrypted envelope (a fresh
/// nonce every time).
pub fn file_bytes(data: &Data, lock: Option<&Lock>) -> std::io::Result<Vec<u8>> {
    let plain = to_bytes(data)?;
    match lock {
        Some(lock) => crypt::seal(&plain, lock, data.settings.color, data.settings.icon).map_err(std::io::Error::other),
        None => Ok(plain),
    }
}

/// Reads the file just written at `tmp` back and compares it with `data`, as loading would
/// read it (sorted, numbered on: [`Data::normalize`]).
#[cfg(test)]
pub fn verify(tmp: &Path, data: &Data, lock: Option<&Lock>) -> std::io::Result<()> {
    verify_bytes(&std::fs::read(tmp)?, data, lock)
}

pub(super) fn verify_bytes(back: &[u8], data: &Data, lock: Option<&Lock>) -> std::io::Result<()> {
    let access = lock.map_or(Access::None, Access::Key);
    let (read, _) = parse_with(back, access).map_err(|e| std::io::Error::other(format!("the file Money wrote couldn't be read back ({})", e.detail())))?;
    if data.version == VERSION && data.level == LEVEL && read == *data {
        return Ok(());
    }
    let mut expected = data.clone();
    expected.version = VERSION;
    expected.level = expected.level.max(LEVEL);
    expected.normalize();
    if read != expected && to_bytes(&read)? != to_bytes(&expected)? {
        return Err(std::io::Error::other("the file Money wrote didn't read back the same as the book"));
    }
    Ok(())
}

#[cfg(test)]
pub fn write(path: &Path, data: &Data) -> std::io::Result<()> {
    write_with(path, data, None)
}

/// Writes `data` to `path` atomically, encrypted when `lock` is given, after reading it back.
#[cfg(test)]
pub fn write_with(path: &Path, data: &Data, lock: Option<&Lock>) -> std::io::Result<()> {
    replace(path, data, lock, || Ok(()))
}

/// [`write_with`], running `before` once the new file has been read back and just before it
/// replaces the old one (the backup of the old one is kept there). If `before` fails nothing
/// is replaced.
#[cfg(test)]
pub fn replace(path: &Path, data: &Data, lock: Option<&Lock>, before: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    let tmp = write_tmp(path, &file_bytes(data, lock)?)?;
    let done = verify(&tmp, data, lock).and_then(|()| before()).and_then(|()| std::fs::rename(&tmp, path));
    match done {
        Ok(()) => sync_dir_of(path),
        Err(_) => { std::fs::remove_file(&tmp).ok(); }
    }
    done
}

/// Writes a copy of `data` to `dest`, a place the user chose (replacing a file of that name,
/// which the Save dialog asked about).
pub fn export(dest: &Path, data: &Data, lock: Option<&Lock>) -> std::io::Result<()> {
    export_bytes(dest, &file_bytes(data, lock)?)
}

/// Writes `bytes` to `dest` through a temp file with a name nothing else there has (the
/// folder isn't Money's), never touching a neighbour.
pub fn export_bytes(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "book.json".into());
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    for attempt in 0..16u32 {
        let tmp = dest.with_file_name(format!(".{name}.{}-{stamp}-{attempt}.tmp", std::process::id()));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = f.write_all(bytes).and_then(|()| f.sync_all()).and_then(|()| std::fs::rename(&tmp, dest));
        match written {
            Ok(()) => sync_dir_of(dest),
            Err(_) => { std::fs::remove_file(&tmp).ok(); }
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

impl std::error::Error for PlaceError {}

impl std::fmt::Display for PlaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlaceError::Exists => f.write_str("a file with that name is already there"),
            PlaceError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Moving a book must consume its old name and claim the new one in the same operation.
/// Unlinking the old name after a hard link could remove someone else's replacement.
pub fn move_no_clobber(from: &Path, to: &Path) -> Result<(), PlaceError> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|e| {
        if e == rustix::io::Errno::EXIST { PlaceError::Exists } else { PlaceError::Io(e.into()) }
    })?;
    sync_dir_of(to);
    if from.parent() != to.parent() {
        sync_dir_of(from);
    }
    Ok(())
}

fn place_error(e: io::Error) -> PlaceError {
    if e.kind() == io::ErrorKind::AlreadyExists { PlaceError::Exists } else { PlaceError::Io(e) }
}

fn unsupported(e: &io::Error) -> bool {
    // FAT volumes can refuse links with EPERM instead of reporting ENOTSUP.
    matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput)
        || e.raw_os_error() == Some(rustix::io::Errno::PERM.raw_os_error())
        || e.raw_os_error() == Some(rustix::io::Errno::OPNOTSUPP.raw_os_error())
}

/// Writes `bytes` as a new file at `path`, refusing if one is there.
pub fn create_bytes(path: &Path, bytes: &[u8]) -> Result<(), PlaceError> {
    create_checked(path, bytes, |_| Ok(()))
}

enum Destination { Book, External }

/// A live book must be published in one step, after reading back its private temp.
pub fn create_checked<T>(path: &Path, bytes: &[u8], check: impl Fn(&Path) -> io::Result<T>) -> Result<T, PlaceError> {
    create_on(path, bytes, check, Destination::Book, move_no_clobber, |a, b| fs::hard_link(a, b))
}

/// An extra-folder backup or recovery copy can also go to a disk with neither
/// exclusive rename nor hard links. Only there, create and check a new file directly.
pub fn create_external_checked<T>(path: &Path, bytes: &[u8], check: impl Fn(&Path) -> io::Result<T>) -> Result<T, PlaceError> {
    create_on(path, bytes, check, Destination::External, move_no_clobber, |a, b| fs::hard_link(a, b))
}

fn create_on<T>(
    path: &Path, bytes: &[u8], check: impl Fn(&Path) -> io::Result<T>, dest: Destination,
    rename: impl FnOnce(&Path, &Path) -> Result<(), PlaceError>,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<T, PlaceError> {
    if path.exists() {
        return Err(PlaceError::Exists);
    }
    let tmp = write_tmp(path, bytes).map_err(PlaceError::Io)?;
    let cleanup = || { fs::remove_file(&tmp).ok(); };
    let checked = check(&tmp).inspect_err(|_| cleanup()).map_err(PlaceError::Io)?;
    match rename(&tmp, path) {
        // (`move_no_clobber` syncs the folder.)
        Ok(()) => return Ok(checked),
        Err(PlaceError::Io(e)) if unsupported(&e) => {}
        Err(e) => {
            cleanup();
            return Err(e);
        }
    }
    let linked = link(&tmp, path);
    cleanup();
    match linked {
        Ok(()) => {
            sync_dir_of(path);
            return Ok(checked);
        }
        Err(e) if matches!(dest, Destination::External) && unsupported(&e) => {}
        Err(e) => return Err(place_error(e)),
    }
    drop(checked);
    // The staged revision belonged to a different file. Return the one read here.
    create_direct(path, |file| {
        file.write_all(bytes)?;
        file.sync_all()?;
        check(path)
    })
}

/// Keep our descriptor open through verification and cleanup. If another writer
/// replaces the name during the copy, leave their file alone and report a failure.
fn create_direct<T>(path: &Path, finish: impl FnOnce(&mut File) -> io::Result<T>) -> Result<T, PlaceError> {
    let mut file = File::options().write(true).create_new(true).mode(0o600).open(path).map_err(place_error)?;
    let result = finish(&mut file);
    let ours = file.metadata().map_err(PlaceError::Io)?;
    let named = fs::symlink_metadata(path).map_err(PlaceError::Io)?;
    if (ours.dev(), ours.ino()) != (named.dev(), named.ino()) {
        return Err(PlaceError::Io(io::Error::other("the copy was replaced while Money was writing it")));
    }
    if result.is_err() {
        fs::remove_file(path).ok();
    } else {
        sync_dir_of(path);
    }
    result.map_err(PlaceError::Io)
}

/// Removes the temp files left in `dir` by a write that was cut short (a crash, a power cut).
/// Only while this process holds the data folder (`books::single`): no other write is under
/// way. The book beside each is whole: a temp file is only ever renamed over it complete.
pub fn sweep_temps(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_str().is_some_and(is_temp_name) && e.path().is_file())
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
