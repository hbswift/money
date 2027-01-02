//! Receipts in the history on this Mac: each file once, for as long as a copy may need it.
//! Synchronous, on the store's thread, like `history.rs`; the design is in
//! `docs/choices/receipts.md`.
//!
//! - `Backups/<Book>/Receipts/<stored name>`, a hard link to the book's own file where the
//!   volume allows (stored files never change), a copy where it doesn't. They go in as the
//!   copy that lists them is kept ([`hold`]).
//! - Once the book no longer lists a file its name here gains `.removed-<when>` ([`release`]),
//!   and it goes when no copy made by then is left ([`prune`]). Only dates are compared, so
//!   copies Money has no password for count too.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::in_extra;
use super::history::{self, Catalog, STAMP, backups_dir, copy_entries};
use crate::books::{folder, receipts, strays, write};
use crate::model::Data;
use crate::model::attachments::is_readable_name;

/// The folder in a book's history.
pub const DIR: &str = "Receipts";
const REMOVED: &str = ".removed-";

/// Whether `source` is a copy as Money files them, here or in an extra folder: in a folder
/// named for when it was made (`2026-11-20 090000`, or that and a number).
pub fn is_copy(source: &Path) -> bool {
    source.parent().and_then(Path::file_name).and_then(|n| n.to_str()).and_then(|n| n.get(..17)).is_some_and(|n| NaiveDateTime::parse_from_str(n, STAMP).is_ok())
}

/// A file in the history.
#[derive(Debug)]
pub struct Held {
    /// The stored file's name.
    pub name: String,
    /// Its own name here, without when it was removed: another file under the same name (one
    /// of them is damaged) is `… 2`.
    here: String,
    pub path: PathBuf,
    pub removed: Option<NaiveDateTime>,
}

/// The files in the history folder `book`.
pub fn held(book: &Path) -> Vec<Held> {
    every_held(book).unwrap_or_default()
}

/// [`held`], for what has to know that it has seen every one.
pub(super) fn every_held(book: &Path) -> io::Result<Vec<Held>> {
    let dir = book.join(DIR);
    if !receipts::is_there(book)? || !receipts::is_there(&dir)? {
        return Ok(Vec::new());
    }
    let one = |e: std::fs::DirEntry| {
        let file = e.file_name().into_string().ok()?;
        let (here, removed) = match file.split_once(REMOVED) {
            Some((here, when)) => (here, Some(NaiveDateTime::parse_from_str(when, STAMP).ok()?)),
            None => (file.as_str(), None),
        };
        Some(Held { name: receipts::holds(here)?.to_owned(), here: here.to_owned(), path: e.path(), removed })
    };
    let mut all = Vec::new();
    for e in std::fs::read_dir(&dir)? {
        let e = e?;
        if e.file_type()?.is_file() {
            all.extend(one(e));
        }
    }
    Ok(all)
}

/// `files` and the names their twins would have: what a copy listing `files` needs is held
/// under either.
pub fn with_twins(files: &BTreeSet<String>) -> BTreeSet<String> {
    files.iter().cloned().chain(files.iter().filter_map(|n| receipts::twin_name(n))).collect()
}

/// When the newest copy in the history folder `book` was made, and the oldest. An error when
/// that can't be told: a history Money can't read isn't an empty one.
fn span(book: &Path) -> io::Result<Option<(NaiveDateTime, NaiveDateTime)>> {
    let at = copy_entries(book)?.map(|c| c.map(|(at, _)| at)).collect::<io::Result<BTreeSet<_>>>()?;
    Ok(at.last().copied().zip(at.first().copied()))
}

/// Whether two files are one (a hard link), or hold the same bytes.
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let (Ok(x), Ok(y)) = (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) else { return false };
    (x.dev(), x.ino()) == (y.dev(), y.ino()) || x.len() == y.len() && matches!((receipts::raw(a), receipts::raw(b)), (Ok(a), Ok(b)) if a == b)
}

/// Whether `h` is the book's file `name` at `from`: the same file, or its twin.
fn is_it(h: &Held, name: &str, from: &Path) -> bool {
    if h.name == name {
        return same_file(from, &h.path);
    }
    receipts::twin_name(name).is_some_and(|t| t == h.name)
        && matches!((receipts::raw(from), receipts::raw(&h.path)), (Ok(plain), Ok(twin)) if receipts::is_twin(&twin, name, &plain))
}

/// Whether `h` is still the book's file `name`, without reading both each day. Where the volume
/// has hard links the two are one file, and when they aren't any more (one was put in the
/// other's place) they are compared, and made one again if they are the same. Elsewhere `h` was
/// given the other's date, and either one changed since has another.
fn unchanged(h: &Held, name: &str, from: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    // (One that isn't there can't take its place.)
    let Ok(live) = std::fs::symlink_metadata(from) else { return true };
    let Ok(kept) = std::fs::symlink_metadata(&h.path) else { return false };
    let size = if h.name == name { live.len() } else { live.len() + crate::model::attachments::SEALED_EXTRA };
    if (live.dev(), live.ino()) == (kept.dev(), kept.ino()) {
        return true;
    }
    if h.name == name && size == kept.len() {
        let tmp = h.path.with_file_name(format!(".{}.{}-0.tmp", h.here, std::process::id()));
        if link(from, &tmp).is_ok() {
            let same = is_it(h, name, from) && std::fs::rename(&tmp, &h.path).is_ok();
            std::fs::remove_file(&tmp).ok();
            return same;
        }
    }
    let same_date = live.modified().is_ok_and(|t| kept.modified().is_ok_and(|k| k == t));
    size == kept.len() && same_date || is_it(h, name, from) && { dated_as(&h.path, from); true }
}

/// Gives the history's copy `to` the date of the file it was made from.
fn dated_as(to: &Path, from: &Path) {
    if let (Ok(at), Ok(file)) = (std::fs::metadata(from).and_then(|m| m.modified()), std::fs::File::options().write(true).open(to)) {
        file.set_modified(at).ok();
    }
}

fn link(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if to.with_file_name(".no-links").exists() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    std::fs::hard_link(from, to)
}

/// The first name in `DIR` of the history folder `book` that is free for the file `name`.
fn free(book: &Path, name: &str) -> io::Result<PathBuf> {
    let here: BTreeSet<String> = held(book).into_iter().map(|h| h.here).collect();
    let free = (1..10).map(|n| if n == 1 { name.to_owned() } else { format!("{name} {n}") }).find(|n| !here.contains(n));
    free.map(|n| book.join(DIR).join(n)).ok_or_else(|| io::Error::other("no free name"))
}

pub(super) fn write_new(to: &Path, bytes: &[u8]) -> io::Result<()> {
    write::create_external_checked(to, bytes, |tmp| if std::fs::read(tmp)? == bytes { Ok(()) } else { Err(io::Error::other("the receipt didn't read back the same")) }).map_err(io::Error::other)
}

/// Puts the book's file `name` in the history folder `book`, beside any file there already:
/// what it is called there. `sealed`: the book has a password, and its history never gains a
/// readable file, so a readable one goes in as its twin.
fn put(live: &Path, name: &str, book: &Path, sealed: bool) -> io::Result<String> {
    put_file(&live.join(name), name, book, sealed)
}

/// [`put`], from wherever the file `name` is.
fn put_file(from: &Path, name: &str, book: &Path, sealed: bool) -> io::Result<String> {
    let dir = book.join(DIR);
    // (Not being able to look isn't "no".)
    if name.ends_with(".enc") && strays::in_disguise(from)?.is_some() {
        return Err(io::Error::other("the receipt can be read, though it says it is encrypted"));
    }
    if !from.parent().is_some_and(receipts::real_dir) || !std::fs::symlink_metadata(from)?.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    std::fs::create_dir_all(&dir)?;
    if !receipts::real_dir(&dir) {
        return Err(io::Error::other("the history's receipts folder isn't a folder"));
    }
    let unread = |_| io::Error::other("the receipt couldn't be read");
    if let Some(twin) = receipts::twin_name(name).filter(|_| sealed) {
        let to = free(book, &twin)?;
        write_new(&to, &receipts::seal_twin(name, &receipts::raw(from).map_err(unread)?)?)?;
        dated_as(&to, from);
        write::sync_dir(book);
        return Ok(twin);
    }
    let to = free(book, name)?;
    if link(from, &to).is_err() {
        write_new(&to, &receipts::raw(from).map_err(unread)?)?;
        dated_as(&to, from);
    }
    // Before the book's own file goes, this one survives a power cut.
    write::sync_dir(&dir);
    write::sync_dir(book);
    Ok(name.to_owned())
}

/// Marks a held file as no longer the book's: when it was removed, or the newest copy's time
/// if the clock is behind that copy (which may list it). One that can't be marked is kept,
/// and marked as the next copy is.
fn mark(h: &Held, newest: Option<NaiveDateTime>, now: NaiveDateTime) {
    let when = newest.map_or(now, |n| n.max(now));
    write::move_no_clobber(&h.path, &h.path.with_file_name(format!("{}{REMOVED}{}", h.here, when.format(STAMP)))).ok();
}

/// As a copy of the book is kept that lists `files`: each goes into the history folder `book`
/// once, and waits for the extra folder. One that isn't there, or can't be held, is left to
/// [`release`]. `None`: Money doesn't know what the copy lists, so everything in the book's
/// folder is held and nothing is marked. `sealed`: as for [`put`]. Nothing here stops a save.
/// What was put there now, by the names it has there.
pub fn hold(live: &Path, files: Option<&BTreeSet<String>>, book: &Path, sealed: bool, now: NaiveDateTime) -> Vec<String> {
    let here = held(book);
    let all;
    let files = match files {
        Some(files) => {
            // Left unmarked by a crash between a save and what follows it.
            let needed = with_twins(files);
            if let Ok(copies) = span(book) {
                here.iter().filter(|h| h.removed.is_none() && !needed.contains(&h.name)).for_each(|h| mark(h, copies.map(|(newest, _)| newest), now));
            }
            files
        }
        None => {
            all = receipts::stored_in(live).into_iter().collect();
            &all
        }
    };
    let mut new = Vec::new();
    for name in files {
        let twin = receipts::twin_name(name);
        let of_it = || here.iter().filter(|h| h.name == *name || twin.as_ref() == Some(&h.name));
        // Listed again (an older book put back by hand): no longer due to go.
        // (Looked at first: a new name counts as a touch.)
        let has_it = of_it().any(|h| unchanged(h, name, &live.join(name)));
        let back = of_it().filter(|h| h.removed.is_some()).filter(|h| write::move_no_clobber(&h.path, &h.path.with_file_name(&h.here)).is_ok()).count();
        if !has_it || back == 0 && !of_it().any(|h| h.removed.is_none()) {
            new.extend(put(live, name, book, sealed).ok());
        }
    }
    // One held since before the password goes on to the extra folder only as its twin.
    if sealed {
        for h in held(book).iter().filter(|h| is_readable_name(&h.name) && files.contains(&h.name)) {
            // (The copy that needs its twin is only being made.)
            stop_reading(book, h, true).ok();
        }
    }
    new
}

/// What came of taking files from a book's folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Released {
    pub removed: usize,
    /// Still in the folder, unlisted.
    pub left: usize,
}

/// The book `name` was saved without `gone`: what its copies may need is in the history and
/// marked as removed, and then the files leave the book's folder `live`. `fresh`: files
/// written since the newest copy, which no copy can list. Any other may be listed by one.
pub fn release(root: &Path, name: &str, gone: &BTreeSet<String>, live: &Path, now: NaiveDateTime, fresh: &BTreeSet<String>) -> Released {
    if gone.is_empty() {
        return Released::default();
    }
    // Not knowing what the history needs, nothing goes.
    let stay = keep_for_copies(root, name, gone, live, now, fresh).unwrap_or_else(|_| gone.clone());
    let there = |n: &&String| std::fs::symlink_metadata(live.join(n)).is_ok();
    let go: Vec<&String> = gone.difference(&stay).filter(there).collect();
    let left = receipts::remove(live, go.iter().copied());
    Released { removed: go.len() - left, left: left + stay.iter().filter(there).count() }
}

/// Whether the book called `name` has a password, or had one as any copy in the history folder
/// `book` was made: then a twin is what that copy needs, and all its disks may get.
fn is_sealed(root: &Path, name: &str, book: &Path) -> bool {
    folder::may_be_encrypted(&folder::book_path(root, name)) || history::copies_in(book).iter().any(|(_, copy)| folder::may_be_encrypted(copy))
}

/// Makes sure the history has what its copies may need of `gone`: which of them it hasn't got
/// and can't take now.
fn keep_for_copies(root: &Path, name: &str, gone: &BTreeSet<String>, live: &Path, now: NaiveDateTime, fresh: &BTreeSet<String>) -> io::Result<BTreeSet<String>> {
    let mut c = Catalog::known(root, name, now.date())?;
    let Some(folder) = c.live(name).map(|e| e.folder.clone()) else { return Ok(BTreeSet::new()) };
    let book = backups_dir(root).join(&folder);
    let copies = span(&book)?;
    let sealed = is_sealed(root, name, &book);
    let (mut stuck, mut late) = (BTreeSet::new(), Vec::new());
    if copies.is_some() {
        let here = held(&book);
        for file in gone.difference(fresh) {
            let from = live.join(file);
            if here.iter().any(|h| is_it(h, file, &from)) {
                continue;
            }
            match put(live, file, &book, sealed) {
                Ok(held) => late.push(held),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => {
                    stuck.insert(file.clone());
                }
            }
        }
    }
    send_late(root, &mut c, &folder, late);
    // It is removed now, whatever an earlier removal says here (the book listed it again since, and
    // that couldn't be noted).
    let needed = with_twins(gone);
    held(&book).iter().filter(|h| needed.contains(&h.name)).for_each(|h| mark(h, copies.map(|(newest, _)| newest), now));
    prune(&book);
    Ok(stuck)
}

/// The names a readable copy's receipts are held under; `None` for one under a password.
pub fn listed_by(copy: &[u8]) -> Option<BTreeSet<String>> {
    folder::parse_with(copy, folder::Access::None).ok().map(|(d, _)| with_twins(&d.stored_files()))
}

/// Receipts the history folder `folder` took only now wait for the extra folder when a copy there
/// needs them. Whether any do.
pub fn queue_late(root: &Path, x: &mut history::Extra, folder: &str, mut late: Vec<String>) -> bool {
    if late.is_empty() {
        return false;
    }
    // Only what a copy there lists. One under a password can't say, and may list any twin.
    let copies = history::copies_in(&backups_dir(root).join(folder)).into_iter().filter(|(at, _)| history::stamp_of(*at) >= x.since);
    let lists: Vec<Option<BTreeSet<String>>> = copies.map(|(_, copy)| std::fs::read(copy).ok().and_then(|bytes| listed_by(&bytes))).collect();
    late.retain(|n| lists.iter().any(|l| l.as_ref().map_or(!is_readable_name(n), |l| l.contains(n))));
    x.pending.extend(late.iter().map(|n| in_extra::waiting(folder, n)));
    let any = !late.is_empty();
    x.receipts.extend(late);
    any
}

fn send_late(root: &Path, c: &mut Catalog, folder: &str, late: Vec<String>) {
    if c.extra.as_mut().is_some_and(|x| queue_late(root, x, folder, late)) {
        c.save(root).ok();
    }
}

/// What is in the book's folder that neither a copy being made (`files`) nor the book being saved
/// (`data`) lists goes into the history folder `book` too, where it hasn't got it: a receipt
/// removed while it couldn't be taken may be listed by an earlier copy. What is there of them that the extra folder hasn't been given
/// (`sent`): also what was put there for a save that then failed, and its queue with it.
pub fn hold_unlisted(live: &Path, files: Option<&BTreeSet<String>>, data: &Data, book: &Path, sealed: bool, sent: &[String]) -> Vec<String> {
    let Some(files) = files.filter(|_| matches!(span(book), Ok(Some(_)))) else { return Vec::new() };
    let (here, saved) = (held(book), data.stored_files());
    let others = receipts::stored_in(live).into_iter().filter(|n| !files.contains(n) && !saved.contains(n));
    let of_it = others.filter_map(|n| match here.iter().find(|h| is_it(h, &n, &live.join(&n))) {
        Some(h) if sent.contains(&h.name) || sealed && is_readable_name(&h.name) => None,
        Some(h) => Some(h.name.clone()),
        None => put(live, &n, book, sealed).ok(),
    });
    of_it.collect()
}

/// Gives the history of the book `name` the receipts in its folder `live` that are another copy of
/// a stored file (a duplicate Finder made, say), under the name its copies may list: the file by
/// that name can be gone, or damaged. An error when it couldn't take one, after trying them all.
pub fn hold_strays(root: &Path, name: &str, live: &Path, now: NaiveDateTime) -> io::Result<()> {
    let strays: Vec<(PathBuf, String)> = strays::list(live)?.into_iter().filter_map(|s| Some((s.path, s.name?))).collect();
    if strays.is_empty() {
        return Ok(());
    }
    let mut c = Catalog::known(root, name, now.date())?;
    let Some(folder) = c.live(name).map(|e| e.folder.clone()) else { return Ok(()) };
    let book = backups_dir(root).join(&folder);
    if span(&book)?.is_none() {
        return Ok(());
    }
    let sealed = is_sealed(root, name, &book);
    let here = held(&book);
    let new = strays.iter().filter(|(from, name)| !here.iter().any(|h| is_it(h, name, from)));
    let (late, failed): (Vec<_>, Vec<_>) = new.map(|(from, name)| put_file(from, name, &book, sealed)).partition(Result::is_ok);
    send_late(root, &mut c, &folder, late.into_iter().flatten().collect());
    failed.into_iter().next().map_or(Ok(()), |first| first.map(|_| ()))
}

/// Before the book `name` goes to the Trash: everything in its folder is held, since a book
/// that is locked can't say which files its copies list. How many couldn't be (they are in the
/// Trash with the book all the same).
pub fn hold_all(root: &Path, name: &str, live: &Path, now: NaiveDateTime) -> usize {
    let files = receipts::stored_in(live);
    let held_back = || -> io::Result<usize> {
        let mut c = Catalog::known(root, name, now.date())?;
        let Some(folder) = c.live(name).map(|e| e.folder.clone()) else { return Ok(0) };
        let book = backups_dir(root).join(&folder);
        if span(&book)?.is_none() {
            return Ok(0);
        }
        let here = held(&book);
        let new = files.iter().filter(|n| !here.iter().any(|h| is_it(h, n, &live.join(n))));
        let sealed = is_sealed(root, name, &book);
        let put: Vec<io::Result<String>> = new.map(|n| put(live, n, &book, sealed)).collect();
        let failed = put.iter().filter(|p| p.is_err()).count();
        send_late(root, &mut c, &folder, put.into_iter().flatten().collect());
        Ok(failed)
    };
    if files.is_empty() { 0 } else { held_back().unwrap_or(files.len()) }
}

/// Removes what no copy left in the history folder `book` can need: a file removed before the
/// oldest of them was made.
pub fn prune(book: &Path) {
    let files = held(book);
    if files.is_empty() {
        return;
    }
    let Ok(copies) = span(book) else { return };
    let due: Vec<Held> = files.into_iter().filter(|h| h.removed.is_some_and(|t| copies.is_none_or(|(_, oldest)| oldest > t))).collect();
    if !due.is_empty() {
        // A copy made since can list one again, if that couldn't be noted here as it was made.
        let listed: BTreeSet<String> = history::copies_in(book).iter().filter_map(|(_, copy)| listed_by(&std::fs::read(copy).ok()?)).flatten().collect();
        due.iter().filter(|h| !listed.contains(&h.name)).for_each(|h| { std::fs::remove_file(&h.path).ok(); });
    }
    std::fs::remove_dir(book.join(DIR)).ok();
}

/// Removes every receipt in the history folder `book`, once its copies have gone.
pub fn clear(book: &Path) {
    if !matches!(span(book), Ok(None)) {
        return;
    }
    for h in held(book) {
        std::fs::remove_file(&h.path).ok();
    }
    std::fs::remove_dir(book.join(DIR)).ok();
}

/// At start: a history folder whose first copy was cut short by a crash holds receipts and no
/// copy, so no book's history is found there. What a book still has in its own folder goes; what
/// none has stays (someone may have moved the copies away, and this be the only one).
pub fn drop_unowned(root: &Path, book: &Path) {
    let files = held(book);
    if files.is_empty() || !matches!(span(book), Ok(None)) {
        return;
    }
    let books = receipts::folders(root);
    for h in files.iter().filter(|h| books.iter().any(|(_, live)| is_it(h, &h.name, &live.join(&h.name)))) {
        std::fs::remove_file(&h.path).ok();
    }
    // (Only what is empty goes.)
    for made_for_it in std::fs::read_dir(book).into_iter().flatten().filter_map(Result::ok) {
        std::fs::remove_dir(made_for_it.path()).ok();
    }
    std::fs::remove_dir(book).ok();
}

/// The receipts in the history folder `book` anyone can read.
pub fn readable(book: &Path) -> io::Result<Vec<Held>> {
    let mut readable = Vec::new();
    for h in every_held(book)? {
        if is_readable_name(&h.name) || strays::in_disguise(&h.path)?.is_some() {
            readable.push(h);
        }
    }
    Ok(readable)
}

/// Removes the readable receipt `h` from the history folder `book`. While copies are left, or one
/// is `coming`, which may list it, its twin takes its place for as long.
pub fn stop_reading(book: &Path, h: &Held, coming: bool) -> io::Result<()> {
    if (coming || span(book)?.is_some()) && let Some(twin) = receipts::twin_name(&h.name) {
        let plain = receipts::raw(&h.path).map_err(|_| io::Error::other("the receipt couldn't be read"))?;
        let to = free(book, &twin)?;
        let when = h.removed.map(|t| format!("{REMOVED}{}", t.format(STAMP))).unwrap_or_default();
        write_new(&to.with_file_name(format!("{}{when}", to.file_name().unwrap_or_default().to_string_lossy())), &receipts::seal_twin(&h.name, &plain)?)?;
    }
    std::fs::remove_file(&h.path)
}
