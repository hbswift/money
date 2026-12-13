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

/// Copies what waits to the extra folder, oldest first, and records how it went. A copy no
/// longer on this Mac (aged out meanwhile) is dropped.
pub fn copy_pending(root: &Path, now: NaiveDateTime) -> std::io::Result<()> {
    let mut c = Catalog::load(root, now.date())?;
    let Some(extra) = &mut c.extra else { return Ok(()) };
    if extra.pending.is_empty() {
        // Nothing waits: only whether the folder is there now.
        let now_failure = (!extra.path.is_dir()).then(|| "unavailable".to_owned());
        if extra.failure.is_some() && now_failure != extra.failure {
            extra.failure = now_failure;
            return c.save(root);
        }
        return Ok(());
    }
    if !extra.path.is_dir() {
        extra.failure = Some("unavailable".into());
        return c.save(root);
    }
    let mut left = Vec::new();
    let mut failed = false;
    for rel in std::mem::take(&mut extra.pending) {
        let source = backups_dir(root).join(&rel);
        let Ok(bytes) = std::fs::read(&source) else { continue };
        if failed {
            left.push(rel);
            continue;
        }
        let written = target(&extra.path, &rel).ok_or_else(|| std::io::Error::other("no free name")).and_then(|to| folder::create_bytes(&to, &bytes).map_err(|e| std::io::Error::other(e.to_string())));
        match written {
            Ok(()) => extra.last_ok = Some(super::history::stamp_of(now)),
            Err(_) => {
                failed = true;
                left.push(rel);
            }
        }
    }
    extra.pending = left;
    extra.failure = failed.then(|| if extra.path.is_dir() { "failed".to_owned() } else { "unavailable".to_owned() });
    c.save(root)
}

#[cfg(test)]
#[path = "extra_tests.rs"]
mod tests;
