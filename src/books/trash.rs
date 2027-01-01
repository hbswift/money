//! Moving a deleted book's file to the Trash. Rune has no Trash call, so this is Money's own.
//!
//! - **macOS:** `-[NSFileManager trashItemAtURL:resultingItemURL:error:]`, the call Finder's
//!   "Move to Trash" uses (Put Back works), made from the app's own process through
//!   `objc2-foundation`'s safe binding. It needs no permission: the file is the app's own, in
//!   its own folder, and the Trash is the user's. (It used to be asked of `osascript`, whose
//!   script moved the file and then exited with an error and no message, so a delete that had
//!   happened was reported as failed.) Run on the store's thread, never the UI's.
//! - **Linux:** the freedesktop.org Trash (`$XDG_DATA_HOME/Trash`), so desktop file managers can
//!   restore it.
//! - **Tests:** [`Trash::Folder`], a folder of the test's own.
//!
//! In every case the file is *moved*, never copied and removed, and never deleted: if the move
//! can't happen, the file stays where it was and the caller gets the error. There is no
//! "delete it anyway" fallback.
//!
//! **Whether it worked is what is true on disk afterwards**, not what the call said: a file
//! no longer at its place was moved (whatever was reported), and one still there wasn't.

use std::path::{Path, PathBuf};

use crate::log::Log;

/// Where deleted books go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trash {
    /// The system's Trash.
    System,
    /// A plain folder (tests; never the real Trash).
    Folder(PathBuf),
    /// Tests: a Trash that moves the file into this folder and then reports that it failed,
    /// as the first Mac build's did.
    #[cfg(test)]
    Misreports(PathBuf),
    /// Tests: a Trash that says it moved the file and didn't.
    #[cfg(test)]
    Pretends,
}

impl Trash {
    /// Moves `path` to the Trash. Returns where it went (an empty path when the system
    /// didn't say). On error `path` is untouched. What the call answered, and whether the
    /// file is still at its place, go in `log`.
    pub fn put(&self, path: &Path, log: &Log) -> Result<PathBuf, String> {
        if !path.is_file() && !super::receipts::real_dir(path) {
            log.line("trash", format!("{}: not there to move", path.display()));
            return Err(format!("{} isn't there any more", path.display()));
        }
        // Tests stand in for a folder that can't be moved with a file of this name beside it.
        #[cfg(test)]
        if path.is_dir() && path.with_file_name(".keep-folders").exists() {
            return Err("the folder can't be moved".into());
        }
        let said = match self {
            Trash::Folder(dir) => into_folder(path, dir),
            Trash::System => system(path),
            #[cfg(test)]
            Trash::Misreports(dir) => into_folder(path, dir).and_then(|_| Err("macOS didn't move it to the Trash ()".into())),
            #[cfg(test)]
            Trash::Pretends => Ok(PathBuf::from("/nowhere")),
        };
        // Only a plain "no such file" counts as gone: if the place can't be looked at, the
        // file is taken to be there still.
        let gone = matches!(path.try_exists(), Ok(false));
        let answer = match &said {
            Ok(went) => format!("moved, to {}", if went.as_os_str().is_empty() { "(not said)".into() } else { went.display().to_string() }),
            Err(why) => format!("error: {why}"),
        };
        log.line("trash", format!("{}: the call answered: {answer}; the file is {} its place", path.display(), if gone { "gone from" } else { "still at" }));
        match (said, gone) {
            (Ok(went), true) => Ok(went),
            // The move happened, whatever was reported: the book is in the Trash.
            (Err(_), true) => Ok(PathBuf::new()),
            (Ok(_), false) => Err(format!("{} is still in place after moving it to the Trash", path.display())),
            (Err(why), false) => Err(why),
        }
    }
}

/// `dir/<file name>`, or `<stem> 2.json`… when the Trash already has one by that name.
fn free_in(dir: &Path, path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "book.json".into());
    let target = dir.join(&name);
    if !target.exists() {
        return target;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_owned(), format!(".{e}")),
        None => (name.clone(), String::new()),
    };
    (2..).map(|n| dir.join(format!("{stem} {n}{ext}"))).find(|p| !p.exists()).unwrap_or(target)
}

fn into_folder(path: &Path, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't open the Trash ({e})"))?;
    let target = free_in(dir, path);
    // A rename only: across disks it fails, and the file stays put.
    std::fs::rename(path, &target).map_err(|e| format!("couldn't move it to the Trash ({e})"))?;
    Ok(target)
}

#[cfg(target_os = "macos")]
fn system(path: &Path) -> Result<PathBuf, String> {
    use objc2_foundation::{NSFileManager, NSURL};
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    // The objects made here are released when the pool is: the store's thread has no other.
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::from_file_path(&path).ok_or_else(|| format!("{} can't be written as a file URL", path.display()))?;
        let mut went = None;
        // Moves the item (Put Back works) and says where it is now.
        match NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut went)) {
            Ok(()) => Ok(went.and_then(|url| url.to_file_path()).unwrap_or_default()),
            Err(e) => Err(format!("macOS didn't move it to the Trash: {} ({} error {})", e.localizedDescription(), e.domain(), e.code())),
        }
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system(path: &Path) -> Result<PathBuf, String> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or("there's no home folder to find the Trash in")?;
    let trash = data.join("Trash");
    let files = trash.join("files");
    let info = trash.join("info");
    std::fs::create_dir_all(&files).and_then(|_| std::fs::create_dir_all(&info)).map_err(|e| format!("couldn't open the Trash ({e})"))?;
    let target = free_in(&files, path);
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let original = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    let record = format!("[Trash Info]\nPath={}\nDeletionDate={stamp}\n", original.display());
    let info_file = info.join(format!("{name}.trashinfo"));
    std::fs::write(&info_file, record).map_err(|e| format!("couldn't write to the Trash ({e})"))?;
    if let Err(e) = std::fs::rename(path, &target) {
        std::fs::remove_file(&info_file).ok();
        return Err(format!("couldn't move it to the Trash ({e})"));
    }
    Ok(target)
}

#[cfg(not(unix))]
fn system(_: &Path) -> Result<PathBuf, String> {
    Err("Money can't reach the Trash on this system".into())
}
