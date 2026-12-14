//! The extra folder (TODO item 13): one folder for this Mac, chosen in Settings, that gets a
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
//! - Files already in a folder are never removed or changed, whatever happens later.

use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::history::{Catalog, Extra, backups_dir};
use crate::books::folder;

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
    c.extra = Some(Extra { path: path.to_path_buf(), since: now.and_utc().timestamp(), last_ok: None, failure: None, pending: Vec::new() });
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

/// What the folder thread is asked: everything that touches the extra folder (or a folder
/// once used) happens there, never on the store's thread, so a disk that hangs holds no save
/// up. Its answers go back to the store's thread, the only one that writes the catalog.
#[derive(Debug)]
pub enum Ask {
    /// Copy these copies (their path under Backups and their bytes, read on the store's
    /// thread) to `dest`, oldest first.
    Copy { dest: PathBuf, items: Vec<(String, Vec<u8>)>, now: NaiveDateTime },
    /// Whether these folders are there.
    Probe { folders: Vec<PathBuf> },
    /// Whether `path` can be the extra folder of `root` ([`check`]); `choose`: and if so,
    /// make it the extra folder (the store records it).
    Check { root: PathBuf, path: PathBuf, choose: bool },
}

/// What the folder thread found.
#[derive(Debug, PartialEq)]
pub enum Answer {
    /// `tried`: what was asked; `done`: what was copied; `failure`: how it stopped
    /// (`unavailable` or `failed`), if it did.
    Copied { dest: PathBuf, tried: Vec<String>, done: Vec<String>, failure: Option<String>, now: NaiveDateTime },
    Probed { there: Vec<(PathBuf, bool)> },
    Checked { path: PathBuf, result: Result<(), Problem>, choose: bool },
}

/// Does what the folder thread is asked (on that thread: this is the only code that touches
/// the extra folder).
pub fn run(ask: Ask) -> Answer {
    match ask {
        Ask::Probe { folders } => Answer::Probed { there: folders.into_iter().map(|p| { let t = p.is_dir(); (p, t) }).collect() },
        Ask::Check { root, path, choose } => {
            let result = check(&root, &path);
            Answer::Checked { path, result, choose }
        }
        Ask::Copy { dest, items, now } => {
            // Tests stand in for a disk that hangs with a folder of this name.
            #[cfg(test)]
            if dest.file_name().is_some_and(|n| n == "hangs") {
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            let tried: Vec<String> = items.iter().map(|(r, _)| r.clone()).collect();
            if !dest.is_dir() {
                return Answer::Copied { dest, tried, done: Vec::new(), failure: Some("unavailable".into()), now };
            }
            let mut done = Vec::new();
            let mut failure = None;
            for (rel, bytes) in items {
                let written = target(&dest, &rel).ok_or_else(|| std::io::Error::other("no free name")).and_then(|to| folder::create_bytes(&to, &bytes).map_err(|e| std::io::Error::other(e.to_string())));
                match written {
                    Ok(()) => done.push(rel),
                    Err(_) => {
                        failure = Some(if dest.is_dir() { "failed".to_owned() } else { "unavailable".to_owned() });
                        break;
                    }
                }
            }
            Answer::Copied { dest, tried, done, failure, now }
        }
    }
}

/// On the store's thread: what waits for the extra folder and isn't already being copied
/// (`busy`), read from this Mac. A waiting copy no longer on this Mac (aged out meanwhile)
/// is dropped; one that can't be read for another reason stays waiting.
pub fn prepare(root: &Path, now: NaiveDateTime, busy: &[String]) -> std::io::Result<Option<Ask>> {
    let mut c = Catalog::load(root, now.date())?;
    let Some(extra) = &mut c.extra else { return Ok(None) };
    let mut items = Vec::new();
    let mut gone = Vec::new();
    for rel in extra.pending.iter().filter(|r| !busy.contains(r)) {
        // A copy is read only where it is a file under Backups, never through a link.
        if super::history::linked(root, rel) {
            gone.push(rel.clone());
            continue;
        }
        match std::fs::read(backups_dir(root).join(rel)) {
            Ok(bytes) => items.push((rel.clone(), bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => gone.push(rel.clone()),
            Err(_) => {}
        }
    }
    let dest = extra.path.clone();
    if !gone.is_empty() {
        extra.pending.retain(|r| !gone.contains(r));
        c.save(root)?;
    }
    Ok((!items.is_empty()).then_some(Ask::Copy { dest, items, now }))
}

/// On the store's thread: records what the folder thread found. Copies made leave the
/// waiting list (an answer about a folder no longer chosen changes nothing); a probe of the
/// chosen folder with nothing waiting only says whether it is there. True when the catalog
/// changed.
pub fn record(root: &Path, answer: &Answer, today: chrono::NaiveDate) -> std::io::Result<bool> {
    let mut c = Catalog::load(root, today)?;
    let Some(extra) = &mut c.extra else { return Ok(false) };
    let before = extra.clone();
    match answer {
        Answer::Copied { dest, done, failure, now, .. } if *dest == extra.path => {
            extra.pending.retain(|p| !done.contains(p));
            if !done.is_empty() {
                extra.last_ok = Some(super::history::stamp_of(*now));
            }
            extra.failure = failure.clone();
        }
        Answer::Probed { there } => {
            if let Some((_, is)) = there.iter().find(|(p, _)| *p == extra.path)
                && (extra.pending.is_empty() || !is)
            {
                extra.failure = if *is { None } else { Some("unavailable".into()) };
            }
        }
        Answer::Copied { .. } | Answer::Checked { .. } => {}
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
    match prepare(root, now, &[])? {
        Some(ask) => record(root, &run(ask), now.date()).map(|_| ()),
        None => {
            // Nothing waits: only whether the folder is there now.
            let c = Catalog::load(root, now.date())?;
            if let Some(x) = c.extra {
                record(root, &run(Ask::Probe { folders: vec![x.path] }), now.date())?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "extra_tests.rs"]
mod tests;
