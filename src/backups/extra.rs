//! The extra folder: one folder for this Mac, chosen in Settings, that gets a
//! copy of every backup made after it was chosen, of every book. Google Drive's or iCloud
//! Drive's folder, Dropbox, an external disk: Money only writes files there, and the folder's
//! own software does the rest. No service is asked anything.
//!
//! - A copy goes to `<folder>/<Book>/<when>/<Book>.json`: a new file every time, never
//!   replacing one (a name taken gets ` 2`), the same bytes as the copy on this Mac.
//! - Only copies made after the folder was chosen; nothing earlier is copied over.
//! - A folder that isn't there (a disk unplugged) or can't be written never holds a save up:
//!   the copy waits, and is tried again at the next backup or on Try again, while the copy
//!   on this Mac is still there. Stopping (or choosing another folder) forgets what waits.
//! - A book's receipts go once each to `<folder>/<Book>/Receipts/`, before the copy that first
//!   lists them (`receipts.rs`).
//! - Files already in a folder are never removed or changed, whatever happens later.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::NaiveDateTime;

use super::{in_extra, receipts};
use super::history::{Catalog, Extra, backups_dir};
use crate::books::{folder, write};

/// Why a folder can't be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// It is (or holds, or is inside) Books or the history.
    Managed,
    /// It can't be written.
    Denied,
}

impl Problem {
    pub fn words(self) -> &'static str {
        match self {
            Problem::Managed => "Choose a folder outside Books and Money\u{2019}s backup history.",
            Problem::Denied => "Money can\u{2019}t write to this folder. Choose another folder or allow access in System Settings.",
        }
    }
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Whether `path` can be the extra folder of the data folder `root`: outside Books and the
/// history (and not holding them, through a link or otherwise), and writable.
pub fn check(root: &Path, path: &Path) -> Result<(), Problem> {
    let dest = canonical(path);
    for managed in [folder::books_dir(root), backups_dir(root)] {
        let m = canonical(&managed);
        if dest.starts_with(&m) || m.starts_with(&dest) {
            return Err(Problem::Managed);
        }
    }
    if !dest.is_dir() {
        return Err(Problem::Denied);
    }
    let probe = dest.join(format!(".money-check-{}.tmp", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            std::fs::remove_file(&probe).ok();
            Ok(())
        }
        Err(_) => Err(Problem::Denied),
    }
}

/// Makes `path` the extra folder from `now` on (nothing earlier is copied there).
pub fn choose(root: &Path, path: &Path, now: NaiveDateTime) -> std::io::Result<()> {
    let mut c = Catalog::load(root, now.date())?;
    c.extra = Some(Extra { path: path.to_path_buf(), since: now.and_utc().timestamp(), last_ok: None, failure: None, pending: Vec::new(), receipts: Vec::new() });
    if !c.used.iter().any(|p| p == path) {
        c.used.push(path.to_path_buf());
    }
    c.save(root)
}

/// No extra folder any more; what was waiting to be copied is forgotten, and what is there
/// stays there.
pub fn stop(root: &Path, now: NaiveDateTime) -> std::io::Result<()> {
    let mut c = Catalog::load(root, now.date())?;
    c.extra = None;
    c.save(root)
}

/// Where a copy at `rel` (under Backups: `<folder>/<when>/<Book>.json`) goes in `dest`, a
/// name nothing has there yet.
fn target(dest: &Path, rel: &str) -> Option<PathBuf> {
    let mut parts = rel.split('/');
    let (_, stamp, file) = (parts.next()?, parts.next()?, parts.next()?);
    let book = file.strip_suffix(".json").unwrap_or(file);
    let base = dest.join(book);
    let free = std::iter::once(stamp.to_owned()).chain((2..100).map(|n| format!("{stamp} {n}"))).map(|s| base.join(s).join(file)).find(|p| !p.exists())?;
    Some(free)
}

/// A copy or a receipt to write: its path under Backups, the name of its book (a receipt's
/// path has only the book's folder here) and its bytes, read on the store's thread.
#[derive(Debug)]
pub struct Item {
    pub rel: String,
    pub book: String,
    pub bytes: Vec<u8>,
    /// For a copy: the receipts it lists, each as it waits for the folder and its size.
    pub needs: Vec<(String, u64)>,
}

/// The most handed to the folder thread at once (but for one larger file): a book's first
/// backup after a folder is chosen can have years of receipts to copy.
const BATCH: usize = 32_000_000;

/// What the folder thread is asked: everything that touches the extra folder (or a folder
/// once used) happens there, never on the store's thread, so a disk that hangs holds no save
/// up. Its answers go back to the store's thread, the only one that writes the catalog.
///
/// `era` is the extra folder's generation when the ask was made: every choice of a folder
/// (and Stop copying) starts a new one. An ask of an older generation writes nothing more,
/// and its answer changes nothing ([`Generation`]).
#[derive(Debug)]
pub enum Ask {
    /// Copy these to `dest`, oldest first.
    Copy { dest: PathBuf, items: Vec<Item>, now: NaiveDateTime, era: u64 },
    /// Whether these folders are there.
    Probe { folders: Vec<PathBuf>, era: u64 },
    /// Whether `path` can be the extra folder of `root` ([`check`]); `choose`: and if so,
    /// make it the extra folder (the store records it).
    Check { root: PathBuf, path: PathBuf, choose: bool, era: u64 },
    /// Nothing to do: its answer says everything asked before it has been answered.
    Settle,
}

/// What the folder thread found.
#[derive(Debug, PartialEq)]
pub enum Answer {
    /// `tried`: what was asked; `done`: what was copied; `failure`: how it stopped
    /// (`unavailable` or `failed`), if it did; `lacking`: receipts the copies need that aren't
    /// there, though they may have been (another disk of the same name, a folder tidied).
    Copied { dest: PathBuf, tried: Vec<String>, done: Vec<String>, lacking: Vec<String>, failure: Option<String>, now: NaiveDateTime, era: u64 },
    Probed { there: Vec<(PathBuf, bool)>, era: u64 },
    Checked { path: PathBuf, result: Result<(), Problem>, choose: bool, era: u64 },
    Settled,
}

impl Answer {
    /// The generation the ask was made in (none for [`Answer::Settled`]).
    pub fn era(&self) -> Option<u64> {
        match self {
            Answer::Copied { era, .. } | Answer::Probed { era, .. } | Answer::Checked { era, .. } => Some(*era),
            Answer::Settled => None,
        }
    }
}

/// The extra folder's generation, shared by the store's thread (which moves it on at every
/// choice and at Stop copying) and the folder thread (which looks at it before each write).
#[derive(Clone, Debug, Default)]
pub struct Generation(std::sync::Arc<AtomicU64>);

impl Generation {
    pub fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// A new generation: whatever was asked before writes nothing more.
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }
}

/// Does what the folder thread is asked (on that thread: this is the only code that touches
/// the extra folder). `current`: the generation now; a copy asked in an older one stops
/// before its next write.
pub fn run(ask: Ask, current: &Generation) -> Answer {
    match ask {
        Ask::Probe { folders, era } => Answer::Probed { there: folders.into_iter().map(|p| { let t = p.is_dir(); (p, t) }).collect(), era },
        Ask::Check { root, path, choose, era } => {
            // Tests stand in for a disk slow to answer with a folder of this name.
            #[cfg(test)]
            if path.file_name().is_some_and(|n| n == "hangs") {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            let result = check(&root, &path);
            Answer::Checked { path, result, choose, era }
        }
        Ask::Settle => Answer::Settled,
        Ask::Copy { dest, items, now, era } => {
            // Tests stand in for a disk that hangs with a folder of this name.
            #[cfg(test)]
            if dest.file_name().is_some_and(|n| n == "hangs") {
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            let tried: Vec<String> = items.iter().map(|i| i.rel.clone()).collect();
            if current.now() != era {
                return Answer::Copied { dest, tried, done: Vec::new(), lacking: Vec::new(), failure: None, now, era };
            }
            if !dest.is_dir() {
                return Answer::Copied { dest, tried, done: Vec::new(), lacking: Vec::new(), failure: Some("unavailable".into()), now, era };
            }
            let (mut done, mut refused) = (Vec::new(), Vec::new());
            let mut failure = None;
            let mut needs: Vec<(String, Vec<(String, u64)>)> = Vec::new();
            for Item { rel, book, bytes, needs: its } in items {
                // The folder was stopped (or another chosen) meanwhile: nothing more goes there.
                if current.now() != era {
                    break;
                }
                let receipt = in_extra::parts(&rel).map(|(_, name)| in_extra::place(&dest.join(&book).join(receipts::DIR), name, &bytes, |_| false).map(|_| ()));
                let written = receipt.unwrap_or_else(|| target(&dest, &rel).ok_or_else(|| std::io::Error::other("no free name")).and_then(|to| {
                    write::create_external_checked(&to, &bytes, |copy| {
                        if std::fs::read(copy)? != bytes {
                            return Err(std::io::Error::other("the backup copy did not read back correctly"));
                        }
                        Ok(())
                    }).map_err(std::io::Error::other)
                }));
                match written {
                    Ok(()) => {
                        needs.push((rel.clone(), its));
                        done.push(rel);
                    }
                    // The folder went: nothing more can go there now.
                    Err(_) if !dest.is_dir() => {
                        failure = Some("unavailable".to_owned());
                        refused.push(rel);
                        break;
                    }
                    // One copy the folder won't take (a name its disk can't hold) stays
                    // waiting; the others still go.
                    Err(_) => {
                        failure = Some("failed".to_owned());
                        refused.push(rel);
                    }
                }
            }
            // (Two files can wait under one name: it waits until both are there.)
            done.retain(|r| !refused.contains(r));
            // Of every copy that is there now, whatever became of the others.
            let needs: Vec<(String, u64)> = needs.into_iter().filter(|(rel, _)| done.contains(rel)).flat_map(|(_, its)| its).collect();
            let there = if needs.is_empty() { Default::default() } else { in_extra::all_there(&dest) };
            let is_there = |rel: &str, size: u64| in_extra::parts(rel).is_some_and(|(_, name)| there.contains(&(name.to_owned(), size)));
            let lacking = needs.into_iter().filter(|(rel, size)| !is_there(rel, *size)).map(|(rel, _)| rel).collect();
            Answer::Copied { dest, tried, done, lacking, failure, now, era }
        }
    }
}

/// The receipts the copy at `rel` needs in the extra folder with it (none for a receipt).
fn copy_needs(root: &Path, rel: &str, bytes: &[u8]) -> std::io::Result<Vec<(String, u64)>> {
    let mut parts = rel.split('/');
    let (Some(book), Some(at)) = (parts.next(), parts.next().and_then(|s| NaiveDateTime::parse_from_str(s, super::history::STAMP).ok())) else { return Ok(Vec::new()) };
    let listed = receipts::listed_by(bytes);
    let needed = in_extra::needed_there(&backups_dir(root).join(book), at, folder::is_encrypted_bytes(bytes))?;
    Ok(needed.into_iter().filter(|(name, _)| listed.as_ref().is_none_or(|l| l.contains(name))).map(|(name, size)| (in_extra::waiting(book, &name), size)).collect())
}

/// On the store's thread: what waits for the extra folder and isn't already being copied
/// (`busy`), read from this Mac. A waiting copy no longer on this Mac (aged out meanwhile)
/// is dropped; one that can't be read for another reason stays waiting.
pub fn prepare(root: &Path, now: NaiveDateTime, busy: &[String], era: u64) -> std::io::Result<Option<Ask>> {
    let mut c = Catalog::load(root, now.date())?;
    let folders: Vec<(String, String)> = c.books.iter().map(|b| (b.folder.clone(), b.name.clone())).collect();
    let Some(extra) = &mut c.extra else { return Ok(None) };
    let mut items: Vec<Item> = Vec::new();
    let mut gone = Vec::new();
    for rel in extra.pending.iter().filter(|r| !busy.contains(r)) {
        // The rest goes once this has been answered.
        if items.iter().map(|i| i.bytes.len()).sum::<usize>() > BATCH {
            break;
        }
        let receipt = in_extra::parts(rel).map(|(folder, _)| folder);
        // (One that can't be looked for now stays waiting.)
        let Ok(paths) = (if receipt.is_some() { in_extra::waiting_at(root, rel) } else { Ok(vec![backups_dir(root).join(rel)]) }) else { continue };
        // A copy is read only where it is a file under Backups, never through a link, and a
        // readable receipt called encrypted goes nowhere.
        let paths: Vec<PathBuf> = paths.into_iter().filter(|p| !(receipt.is_some() && rel.ends_with(".enc") && matches!(crate::books::strays::in_disguise(p), Ok(Some(_))))).collect();
        if paths.is_empty() || receipt.is_none() && super::history::linked(root, rel) {
            gone.push(rel.clone());
            continue;
        }
        let book = receipt.and_then(|r| folders.iter().find(|(f, _)| f == r)).map(|(_, name)| name.clone()).unwrap_or_default();
        // (Of two files under one name both go, or neither yet.)
        let read = |path: &PathBuf| {
            let bytes = std::fs::read(path)?;
            // (A copy whose receipts can't be looked for now waits with them.)
            let needs = copy_needs(root, rel, &bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
            Ok(Item { rel: rel.clone(), book: book.clone(), bytes, needs })
        };
        match paths.iter().map(read).collect::<std::io::Result<Vec<_>>>() {
            Ok(files) => items.extend(files),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && paths.len() == 1 => gone.push(rel.clone()),
            Err(_) => {}
        }
    }
    let dest = extra.path.clone();
    if !gone.is_empty() {
        extra.pending.retain(|r| !gone.contains(r));
        // A receipt that never got there goes with the next copy that lists it.
        extra.receipts.retain(|n| !gone.iter().filter_map(|g| in_extra::parts(g)).any(|(_, name)| name == n));
        c.save(root)?;
    }
    Ok((!items.is_empty()).then_some(Ask::Copy { dest, items, now, era }))
}

/// On the store's thread: records what the folder thread found. Copies made leave the
/// waiting list (an answer about a folder no longer chosen changes nothing); a probe of the
/// chosen folder with nothing waiting only says whether it is there. An answer from an
/// older generation than `current` changes nothing. True when the catalog changed.
pub fn record(root: &Path, answer: &Answer, today: chrono::NaiveDate, current: u64) -> std::io::Result<bool> {
    if answer.era().is_some_and(|g| g != current) {
        return Ok(false);
    }
    let mut c = Catalog::load(root, today)?;
    let Some(extra) = &mut c.extra else { return Ok(false) };
    let before = extra.clone();
    match answer {
        Answer::Copied { dest, done, lacking, failure, now, .. } if *dest == extra.path => {
            extra.pending.retain(|p| !done.contains(p));
            let waiting: Vec<String> = lacking.iter().filter(|l| !extra.pending.contains(l)).cloned().collect();
            extra.pending.extend(waiting);
            if !done.is_empty() {
                extra.last_ok = Some(super::history::stamp_of(*now));
            }
            extra.failure = failure.clone();
        }
        Answer::Probed { there, .. } => {
            if let Some((_, is)) = there.iter().find(|(p, _)| *p == extra.path)
                && (extra.pending.is_empty() || !is)
            {
                extra.failure = if *is { None } else { Some("unavailable".into()) };
            }
        }
        Answer::Copied { .. } | Answer::Checked { .. } | Answer::Settled => {}
    }
    let changed = *extra != before;
    if changed {
        c.save(root)?;
    }
    Ok(changed)
}

/// Copies what waits now, in this thread (tests).
#[cfg(test)]
pub fn copy_pending(root: &Path, now: NaiveDateTime) -> std::io::Result<()> {
    let era = Generation::default();
    match prepare(root, now, &[], era.now())? {
        Some(ask) => record(root, &run(ask, &era), now.date(), era.now()).map(|_| ()),
        None => {
            // Nothing waits: only whether the folder is there now.
            let c = Catalog::load(root, now.date())?;
            if let Some(x) = c.extra {
                record(root, &run(Ask::Probe { folders: vec![x.path], era: era.now() }, &era), now.date(), era.now())?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "extra_tests.rs"]
mod tests;
