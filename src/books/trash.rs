//! Moving a deleted book's file to the Trash. Rune has no Trash call, so this is Money's own.
//!
//! - **macOS:** `NSFileManager.trashItemAtURL`, the call Finder's "Move to Trash" uses, reached
//!   through `osascript`'s JavaScript-for-Automation bridge (no extra dependency, no Finder
//!   automation prompt). Run on the store's thread, never the UI's.
//! - **Linux:** the freedesktop.org Trash (`$XDG_DATA_HOME/Trash`), so desktop file managers can
//!   restore it.
//! - **Tests:** [`Trash::Folder`], a folder of the test's own.
//!
//! In every case the file is *moved*, never copied and removed, and never deleted: if the move
//! can't happen, the file stays where it was and the caller gets the error. There is no
//! "delete it anyway" fallback.

use std::path::{Path, PathBuf};

/// Where deleted books go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trash {
    /// The system's Trash.
    System,
    /// A plain folder (tests; never the real Trash).
    Folder(PathBuf),
}

impl Trash {
    /// Moves `path` to the Trash. Returns where it went. On error `path` is untouched.
    pub fn put(&self, path: &Path) -> Result<PathBuf, String> {
        if !path.is_file() {
            return Err(format!("{} isn't there any more", path.display()));
        }
        let went = match self {
            Trash::Folder(dir) => into_folder(path, dir),
            Trash::System => system(path),
        }?;
        if path.exists() {
            return Err(format!("{} is still in place after moving it to the Trash", path.display()));
        }
        Ok(went)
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
    // trashItemAtURL:resultingItemURL:error: moves the item (Put Back works) and returns its new URL.
    const SCRIPT: &str = "ObjC.import('Foundation');\
        function run(argv) {\
          var url = $.NSURL.fileURLWithPath(argv[0]);\
          var out = Ref(); var err = Ref();\
          var ok = $.NSFileManager.defaultManager.trashItemAtURLResultingItemURLError(url, out, err);\
          if (!ok) { throw new Error(err[0] ? ObjC.unwrap(err[0].localizedDescription) : 'not moved'); }\
          return out[0] ? ObjC.unwrap(out[0].path) : '';\
        }";
    // An absolute path can't be taken for one of osascript's own options.
    let path = &std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let output = std::process::Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", SCRIPT])
        .arg(path)
        .output()
        .map_err(|e| format!("couldn't ask macOS to move it to the Trash ({e})"))?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(format!("macOS didn't move it to the Trash ({why})"));
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()))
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
