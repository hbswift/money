//! A book's receipts on disk: the folder beside its file, one stored file at a time.
//! Synchronous, on the store's thread. The design, and why it can't lose a file or leave a
//! readable one behind, is in `docs/choices/receipts.md`; setting and removing a password is
//! `receipt_change.rs`, the history `backups::receipts`.
//!
//! - `Books/<Book> Receipts/<32 hex digits>.<ending>`, each written once, read back before its
//!   name appears, and never changed.
//! - Nothing is read, written or removed through a link, and only names Money makes are used.

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;
use sha2::{Digest, Sha256};

use super::{crypt, folder, write};
use crate::model::attachments::{Attachment, FILE_DIGITS, FileKey, FileKind, MAX_BYTES, Refiled, SEALED_EXTRA, is_readable_name, is_stored_name, sniff};
use crate::model::Data;

/// What follows the book's name in its folder's.
const SUFFIX: &str = " Receipts";
/// Written in Books while a book and its folder are renamed ([`finish_rename`]).
const RENAMING: &str = ".renaming.json";

/// Why a listed file can't be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lost {
    Missing,
    /// It is there, and isn't what was added.
    Damaged,
    /// It is there, and Money can't read it.
    Denied,
}

/// The folder of the book called `name`.
pub fn dir(root: &Path, name: &str) -> PathBuf {
    folder::books_dir(root).join(format!("{name}{SUFFIX}"))
}

/// The folder that goes with the book file at `path`, wherever it is.
pub fn dir_of(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{stem}{SUFFIX}"))
}

/// Whether `p` is a folder itself, not a link to one.
pub fn real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Whether something already stands where a new book's folder would: anything but an empty
/// folder.
pub fn occupied(dir: &Path) -> bool {
    match std::fs::symlink_metadata(dir) {
        Err(e) => e.kind() != io::ErrorKind::NotFound,
        Ok(m) => !m.is_dir() || std::fs::read_dir(dir).map_or(true, |mut d| d.next().is_some()),
    }
}

/// What is said of a name whose receipts folder is there without its book.
pub fn taken(name: &str) -> String {
    format!("Books already has a folder called \u{201c}{name}{SUFFIX}\u{201d}. Choose another name, or move that folder first.")
}

/// The stored files in `dir`, by name.
pub fn stored_in(dir: &Path) -> Vec<String> {
    stored(dir).unwrap_or_default()
}

/// [`stored_in`], for what has to know that it has seen every one.
pub fn stored(dir: &Path) -> io::Result<Vec<String>> {
    if !real_dir(dir) {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        names.extend(e.file_name().into_string().ok().filter(|n| is_stored_name(n) && e.file_type().is_ok_and(|t| t.is_file())));
    }
    Ok(names)
}

/// The readable receipts in `dir` under a name numbered beside another: `….pdf 2`, as Money
/// leaves them in an export or an extra folder, or `… 2.pdf`, as Finder does. No book's own, but
/// receipts all the same.
pub fn numbered(dir: &Path) -> Vec<PathBuf> {
    let entries = if real_dir(dir) { std::fs::read_dir(dir).ok() } else { None };
    let files = entries.into_iter().flatten().filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|t| t.is_file()));
    files.filter(|e| e.file_name().to_str().is_some_and(|n| !is_stored_name(n) && (holds(n).is_some_and(is_readable_name) || finder_made(n).is_some_and(|n| is_readable_name(&n))))).map(|e| e.path()).collect()
}

/// What the file at `path` is, when it is called encrypted and is a receipt anyone can read: put
/// there by hand under the name of one that was lost.
pub fn in_disguise(path: &Path) -> Option<FileKind> {
    use std::io::Read as _;
    if !path.file_name()?.to_str()?.ends_with(".enc") {
        return None;
    }
    let mut head = Vec::new();
    open(path).ok()?.take(1_024).read_to_end(&mut head).ok()?;
    if crypt::is_sealed_file(&head) { None } else { sniff(&head) }
}

fn disguised(dir: &Path) -> Vec<PathBuf> {
    stored_in(dir).iter().map(|n| dir.join(n)).filter(|p| in_disguise(p).is_some()).collect()
}

/// Gives a readable receipt under a name that isn't a readable stored file's one of its own, so
/// that it is looked after like any other.
pub fn take_odd(dir: &Path) -> io::Result<()> {
    for path in [numbered(dir), disguised(dir)].concat() {
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let named = holds(&file).map(str::to_owned).or_else(|| finder_made(&file)).unwrap_or_default();
        let ending = in_disguise(&path).map_or(named.split_once('.').map_or("", |(_, e)| e), |k| k.ending());
        let digits = crypt::file_digits().map_err(io::Error::other)?;
        write::move_no_clobber(&path, &dir.join(format!("{digits}.{ending}"))).map_err(io::Error::other)?;
    }
    Ok(())
}

/// Whether anyone can read a receipt in `dir`.
pub fn any_readable(dir: &Path) -> bool {
    stored_in(dir).iter().any(|n| is_readable_name(n)) || any_odd(dir)
}

/// Whether one of them has a name that doesn't say so.
pub fn any_odd(dir: &Path) -> bool {
    !numbered(dir).is_empty() || !disguised(dir).is_empty()
}

/// SHA-256 in hex, as the book keeps it.
pub fn checksum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn lost(e: &io::Error) -> Lost {
    match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Lost::Missing,
        _ => Lost::Denied,
    }
}

/// Whether the file at `path` could be `a`, from its size alone.
pub fn look_at(path: &Path, size: u64) -> Result<(), Lost> {
    if !path.parent().is_some_and(real_dir) {
        return Err(Lost::Missing);
    }
    let m = std::fs::symlink_metadata(path).map_err(|e| lost(&e))?;
    if !m.is_file() {
        return Err(Lost::Denied);
    }
    // A folder Money may not look inside answers for its names and not for its files.
    open(path).map_err(|e| lost(&e))?;
    if m.len() == size { Ok(()) } else { Err(Lost::Damaged) }
}

fn open(path: &Path) -> io::Result<std::fs::File> {
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    std::fs::File::options().read(true).custom_flags(flags.bits() as i32).open(path)
}

/// The bytes of the stored file at `path` as they are, never more than a receipt can have.
pub fn raw(path: &Path) -> Result<Vec<u8>, Lost> {
    use std::io::Read as _;
    if !path.parent().is_some_and(real_dir) {
        return Err(Lost::Missing);
    }
    let file = open(path).map_err(|e| lost(&e))?;
    // (A pipe in its place reads as nothing at all.)
    if !file.metadata().map_err(|e| lost(&e))?.is_file() {
        return Err(Lost::Denied);
    }
    let most = MAX_BYTES + SEALED_EXTRA;
    let mut bytes = Vec::new();
    file.take(most + 1).read_to_end(&mut bytes).map_err(|e| lost(&e))?;
    if bytes.len() as u64 > most { Err(Lost::Damaged) } else { Ok(bytes) }
}

/// The receipt `a` from the stored file at `path`: decrypted, and the same as was added.
pub fn read_at(path: &Path, a: &Attachment) -> Result<Vec<u8>, Lost> {
    look_at(path, a.stored_size())?;
    let bytes = raw(path)?;
    let plain = match &a.key {
        Some(key) => crypt::open_file(&bytes, key, &a.file).ok_or(Lost::Damaged)?,
        None => bytes,
    };
    if checksum(&plain) == a.sha256 { Ok(plain) } else { Err(Lost::Damaged) }
}

/// The receipt `a` from the book's folder.
pub fn read(dir: &Path, a: &Attachment) -> Result<Vec<u8>, Lost> {
    let name = a.stored_name().ok_or(Lost::Missing)?;
    read_at(&dir.join(name), a)
}

/// A file just stored: its random digits, and its key when it is encrypted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub file: String,
    pub key: Option<FileKey>,
    /// Its whole name in the folder.
    pub name: String,
}

/// What a stored file with these random digits is called.
pub fn name_for(digits: &str, kind: FileKind, sealed: bool) -> String {
    format!("{digits}.{}", if sealed { "enc" } else { kind.ending() })
}

/// Stores `plain` in `dir` as a new file, encrypted when `sealed`: synced, read back and
/// checked before its name appears.
pub fn store(dir: &Path, plain: &[u8], kind: FileKind, sealed: bool) -> io::Result<Stored> {
    store_as(dir, crypt::file_digits().map_err(io::Error::other)?, plain, kind, sealed)
}

/// [`store`] under random digits already chosen.
pub fn store_as(dir: &Path, digits: String, plain: &[u8], kind: FileKind, sealed: bool) -> io::Result<Stored> {
    if !real_dir(dir) {
        if std::fs::symlink_metadata(dir).is_ok() {
            return Err(io::Error::other(format!("{} isn\u{2019}t a folder", dir.display())));
        }
        std::fs::create_dir_all(dir)?;
        write::sync_dir_of(dir);
    }
    #[cfg(test)]
    tests::room(dir)?;
    let key = if sealed { Some(crypt::file_key().map_err(io::Error::other)?) } else { None };
    let name = name_for(&digits, kind, sealed);
    let sealed = key.as_ref().map(|k| crypt::seal_file(plain, k, &digits)).transpose().map_err(io::Error::other)?;
    let bytes = sealed.as_deref().unwrap_or(plain);
    write::create_checked(&dir.join(&name), bytes, |tmp| {
        let back = std::fs::read(tmp)?;
        let same = match &key {
            Some(k) => crypt::open_file(&back, k, &digits).as_deref() == Some(plain),
            None => back == plain,
        };
        if same { Ok(()) } else { Err(io::Error::other("the file Money wrote didn't read back the same")) }
    })
    .map_err(|e| match e {
        write::PlaceError::Io(e) => e,
        e => io::Error::other(e),
    })?;
    Ok(Stored { file: digits, key, name })
}

/// Takes `names` out of `dir`: how many are still there. Then the folder, if it is empty.
pub fn remove<'a>(dir: &Path, names: impl IntoIterator<Item = &'a String>) -> usize {
    if !real_dir(dir) {
        return 0;
    }
    let mut left = 0;
    for name in names.into_iter().filter(|n| is_stored_name(n)) {
        let path = dir.join(name);
        std::fs::remove_file(&path).ok();
        left += usize::from(std::fs::symlink_metadata(&path).is_ok());
    }
    write::sync_dir(dir);
    if std::fs::remove_dir(dir).is_ok() {
        write::sync_dir_of(dir);
    }
    left
}

// ---- Twins: a readable receipt where a book with a password may not leave one ----

/// What the encrypted twin of the readable file `name` is called; none for an encrypted one.
pub fn twin_name(name: &str) -> Option<String> {
    is_readable_name(name).then(|| name_for(&name[..FILE_DIGITS], FileKind::Pdf, true))
}

/// The entry of `a`'s twin; none when its file is encrypted anyway.
pub fn twin_of(a: &Attachment) -> Option<Attachment> {
    a.key.is_none().then(|| Attachment { key: Some(crypt::twin_key(&a.sha256)), ..a.clone() })
}

/// The twin of the readable file `name` holding `plain`.
pub fn seal_twin(name: &str, plain: &[u8]) -> io::Result<Vec<u8>> {
    let digits = name.get(..FILE_DIGITS).unwrap_or_default();
    crypt::seal_file(plain, &crypt::twin_key(&checksum(plain)), digits).map_err(io::Error::other)
}

/// Whether `bytes` are the twin of the readable file `name` holding `plain`.
pub fn is_twin(bytes: &[u8], name: &str, plain: &[u8]) -> bool {
    let digits = name.get(..FILE_DIGITS).unwrap_or_default();
    crypt::open_file(bytes, &crypt::twin_key(&checksum(plain)), digits).as_deref() == Some(plain)
}

// ---- Finding files for an import, a restore or an export ----

/// Where the stored files an import may need are, by name.
#[derive(Debug, Default)]
pub struct Found(HashMap<String, Vec<PathBuf>>);

/// The stored name a file in one of Money's folders holds: as it is, kept in a history after
/// its removal (`….removed-<when>`), or numbered beside another (`… 2`), or both.
pub fn holds(file: &str) -> Option<&str> {
    let end = [file.find(".removed-"), file.find(' ')].into_iter().flatten().min().unwrap_or(file.len());
    is_stored_name(&file[..end]).then_some(&file[..end])
}

/// The stored name of a file Finder made from a stored one: `<digits> 2.pdf` (Keep Both),
/// `<digits> copy.pdf` (Duplicate).
fn finder_made(file: &str) -> Option<String> {
    let (digits, rest) = file.split_at_checked(FILE_DIGITS)?;
    let ending = rest.strip_prefix(' ')?.rsplit_once('.')?.1;
    Some(format!("{digits}.{ending}")).filter(|n| is_stored_name(n))
}

impl Found {
    /// Looks beside `source`, then in the history or extra folder it came from, then in every
    /// receipts folder of this Mac.
    pub fn near(root: &Path, source: &Path) -> Found {
        let subdirs = |d: &Path| -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).collect() };
        let kept = |d: &Path| -> Vec<PathBuf> { subdirs(d).into_iter().map(|b| b.join(crate::backups::receipts::DIR)).collect() };
        let mut places = vec![dir_of(source)];
        // A copy in an extra folder: its book's files, and those of the name it had earlier.
        if crate::backups::receipts::is_copy(source) {
            places.extend(source.ancestors().nth(3).map(kept).unwrap_or_default());
        }
        places.extend(subdirs(&folder::books_dir(root)).into_iter().filter(|d| d.to_string_lossy().ends_with(SUFFIX)));
        places.extend(kept(&crate::backups::history::backups_dir(root)));
        let mut found = Found::default();
        for dir in places.iter().filter(|d| real_dir(d)) {
            for path in subdirs(dir) {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()).and_then(|n| holds(n).map(str::to_owned).or_else(|| finder_made(n))) {
                    found.0.entry(name).or_default().push(path.clone());
                }
            }
        }
        found
    }

    /// Every file that could be `a`, each with the entry that opens it: its own or its twin's.
    fn forms(&self, a: &Attachment) -> Vec<(Attachment, &PathBuf)> {
        let forms = [Some(a.clone()), twin_of(a)].into_iter().flatten();
        forms.flat_map(|a| a.stored_name().and_then(|n| self.0.get(&n)).into_iter().flatten().map(move |p| (a.clone(), p))).collect()
    }

    /// How many of `data`'s receipts have a file of the right size somewhere.
    pub fn count(&self, data: &Data) -> usize {
        data.attachments().filter(|(_, a)| self.forms(a).iter().any(|(a, p)| look_at(p, a.stored_size()).is_ok())).count()
    }

    pub fn read(&self, a: &Attachment) -> Option<Vec<u8>> {
        self.forms(a).iter().find_map(|(a, p)| read_at(p, a).ok())
    }
}

/// Gives `data` files of its own in `dir`, from wherever they were found. An entry whose file
/// wasn't is left as it is. On an error nothing of it stays.
pub fn copy_in(dir: &Path, found: &Found, data: &mut Data, sealed: bool) -> io::Result<Vec<String>> {
    let (mut changes, mut names) = (Vec::new(), Vec::new());
    for (_, a) in data.attachments() {
        let Some(plain) = found.read(a) else { continue };
        match store(dir, &plain, a.kind, sealed) {
            Ok(s) => {
                names.push(s.name);
                changes.push(Refiled { id: a.id, file: s.file, key: s.key });
            }
            Err(e) => {
                remove(dir, &names);
                return Err(e);
            }
        }
    }
    data.refile(&changes);
    Ok(names)
}

/// Copies stored files as they are from one folder to another, replacing nothing (an export):
/// which of `names` are there afterwards. `sealed`: the book has a password, so a readable
/// one that came back to it goes as its twin.
pub fn copy_out<'a>(from: &Path, to: &Path, names: impl IntoIterator<Item = &'a String>, sealed: bool) -> io::Result<BTreeSet<String>> {
    let mut made: Vec<PathBuf> = Vec::new();
    let mut there = BTreeSet::new();
    for name in names.into_iter().filter(|n| is_stored_name(n) && in_disguise(&from.join(n)).is_none()) {
        let Ok(plain) = raw(&from.join(name)) else { continue };
        let twin = if sealed { twin_name(name) } else { None };
        let bytes = if twin.is_some() { seal_twin(name, &plain)? } else { plain.clone() };
        // (One from an earlier export is there already; another file under the name stays.)
        let written = std::fs::create_dir_all(to).and_then(|()| {
            crate::backups::receipts::place(to, twin.as_ref().unwrap_or(name), &bytes, |b| twin.is_some() && is_twin(b, name, &plain))
        });
        match written {
            Ok(new) => made.extend(new),
            Err(e) => {
                made.iter().for_each(|p| { std::fs::remove_file(p).ok(); });
                std::fs::remove_dir(to).ok();
                return Err(e);
            }
        }
        there.insert(name.clone());
    }
    Ok(there)
}

// ---- Renaming ----

#[derive(serde::Serialize, serde::Deserialize)]
struct Renaming {
    from: String,
    to: String,
}

/// Runs `rename` (the book's file) with the folder following it. A note in Books lets the next
/// start finish what a crash cut short; a folder that can't follow puts the file back.
pub fn rename_with(root: &Path, from: &str, to: &str, rename: impl FnOnce() -> Result<(), write::PlaceError>, back: impl FnOnce()) -> Result<(), write::PlaceError> {
    let (old, new) = (dir(root, from), dir(root, to));
    if !real_dir(&old) {
        return rename();
    }
    let note = folder::books_dir(root).join(RENAMING);
    let text = serde_json::to_vec(&Renaming { from: from.to_owned(), to: to.to_owned() }).map_err(|e| write::PlaceError::Io(e.into()))?;
    write::export_bytes(&note, &text).map_err(write::PlaceError::Io)?;
    let done = rename().and_then(|()| {
        follow(&old, &new).inspect_err(|_| back())
    });
    // A book that couldn't be put back either still has its folder to follow it.
    if done.is_ok() || folder::book_path(root, from).exists() {
        std::fs::remove_file(&note).ok();
    }
    done
}

fn follow(old: &Path, new: &Path) -> Result<(), write::PlaceError> {
    // Only the case changed, on a disk that ignores it: one folder, two spellings.
    let same = matches!((std::fs::canonicalize(old), std::fs::canonicalize(new)), (Ok(a), Ok(b)) if a == b);
    if same {
        std::fs::rename(old, new).map_err(write::PlaceError::Io)?;
        write::sync_dir_of(new);
        return Ok(());
    }
    // An empty folder there is in nobody's way.
    std::fs::remove_dir(new).ok();
    write::move_no_clobber(old, new)
}

/// At start: a folder whose book was renamed just before a crash follows it.
pub fn finish_rename(root: &Path) {
    let note = folder::books_dir(root).join(RENAMING);
    let Ok(bytes) = std::fs::read(&note) else { return };
    let named = |s: &str| !s.is_empty() && !s.starts_with('.') && !s.contains(['/', '\\']);
    if let Ok(r) = serde_json::from_slice::<Renaming>(&bytes)
        && named(&r.from)
        && named(&r.to)
        && folder::book_path(root, &r.to).is_file()
        && !folder::book_path(root, &r.from).exists()
        && real_dir(&dir(root, &r.from))
        && follow(&dir(root, &r.from), &dir(root, &r.to)).is_err()
    {
        // Tried again at the next start.
        return;
    }
    std::fs::remove_file(&note).ok();
}

/// At start: temp files a crash left in the receipts folders (never a stored file): of a
/// receipt, or of the note of a password change.
pub fn sweep_temps(dir: &Path) -> usize {
    if !real_dir(dir) {
        return 0;
    }
    let entries = std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok);
    // `.<stored name>.<process>-<n>.tmp` (`write::write_tmp`).
    let ours = |n: &str| n.ends_with(".tmp") && n.strip_prefix('.').and_then(|n| holds(&n[..n.match_indices('.').nth(1)?.0])).is_some() || write::is_temp_name(n);
    entries
        .filter(|e| e.file_name().to_str().is_some_and(ours))
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

/// The receipts folders in Books.
pub fn folders(root: &Path) -> Vec<(String, PathBuf)> {
    let entries = std::fs::read_dir(folder::books_dir(root)).into_iter().flatten().filter_map(Result::ok);
    entries.filter_map(|e| Some((e.file_name().to_str()?.strip_suffix(SUFFIX)?.to_owned(), e.path()))).filter(|(_, p)| real_dir(p)).collect()
}

#[cfg(test)]
#[path = "receipts_tests.rs"]
pub(crate) mod tests;
