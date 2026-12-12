//! The log file: what the app did and what the system answered, one line per event, so that
//! when something goes wrong on a Mac the owner can open it (Settings › This Mac) and paste
//! it to whoever is looking into it.
//!
//! - **Where:** `Money.log` in the Mac's place for app logs (`~/Library/Logs/Money/`); in
//!   `$MONEY_DATA_DIR/Logs/` when that is set; on Linux `$XDG_STATE_HOME/Money/` (or
//!   `~/.local/state/Money/`). At about 1 MB it becomes `Money.1.log` (replacing the one
//!   before), so two files at most.
//! - **What:** the app starting (version, build, system, appearance, text size), every book
//!   job and what it came to, saves that fail, what the Trash, Touch ID and the Keychain
//!   answered, price refreshes, file choosers that failed.
//! - **What never:** passwords, keys, salts, what a Keychain item holds, amounts, balances,
//!   account names, payees or notes. Book names and file paths are in it. Nothing here takes
//!   a secret: callers pass words they wrote themselves and the system's error texts.
//! - **How:** [`Log::line`] only formats the line and hands it to a thread of the log's own;
//!   no file is touched on the UI thread, and a log that can't be written is dropped without
//!   a word (the app never waits for it or fails because of it). The newest lines are also
//!   kept in memory, for "Copy log".
//! - **Tests, scenes, headless runs** get [`Log::off`] or [`Log::memory`]: only `main` makes
//!   a [`Log::file`], and only for a real window.

use std::collections::VecDeque;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// The log's file name, and the name the one before it is kept under.
pub const FILE: &str = "Money.log";
pub const OLDER: &str = "Money.1.log";
/// The size at which the file is set aside and a new one started.
pub const MAX_BYTES: u64 = 1_000_000;
/// How many of the newest lines are kept in memory, and copied by "Copy log".
pub const RECENT: usize = 400;

enum Msg {
    Line(String),
    Flush(Sender<()>),
}

struct Inner {
    /// The newest lines: this session's, after the tail of what the file held when it began.
    recent: Mutex<VecDeque<String>>,
    /// The writing thread (`None`: memory only).
    tx: Option<Mutex<Sender<Msg>>>,
    path: Option<PathBuf>,
}

/// A handle on the log; clones share it. [`Log::off`] (the default) keeps nothing.
#[derive(Clone, Default)]
pub struct Log(Option<Arc<Inner>>);

impl Log {
    /// No log: every line is dropped.
    pub fn off() -> Log {
        Log(None)
    }

    /// Lines kept in memory only (tests).
    pub fn memory() -> Log {
        Log(Some(Arc::new(Inner { recent: Mutex::default(), tx: None, path: None })))
    }

    /// The log file in `dir`, written by a thread of its own. If the thread can't be started
    /// the lines are still kept in memory.
    pub fn file(dir: &Path) -> Log {
        let path = dir.join(FILE);
        let (tx, rx) = mpsc::channel::<Msg>();
        let inner = Arc::new(Inner { recent: Mutex::default(), tx: Some(Mutex::new(tx)), path: Some(path.clone()) });
        let weak = Arc::downgrade(&inner);
        let dir = dir.to_path_buf();
        std::thread::Builder::new()
            .name("money-log".into())
            .spawn(move || {
                // What the file already holds comes first in "Copy log": the session before
                // is often the one being asked about.
                let earlier = tail(&path, RECENT);
                if let Some(inner) = weak.upgrade() {
                    let mut recent = inner.recent.lock().unwrap_or_else(PoisonError::into_inner);
                    for line in earlier.into_iter().rev() {
                        recent.push_front(line);
                    }
                    while recent.len() > RECENT {
                        recent.pop_front();
                    }
                }
                drop(weak);
                while let Ok(msg) = rx.recv() {
                    match msg {
                        Msg::Line(line) => append(&dir, &path, &line),
                        Msg::Flush(ack) => {
                            ack.send(()).ok();
                        }
                    }
                }
            })
            .ok();
        Log(Some(inner))
    }

    /// Where the log is written, if it is.
    pub fn path(&self) -> Option<&Path> {
        self.0.as_ref()?.path.as_deref()
    }

    /// Records one event: `area` says whose it is (`trash`, `touch-id`, `store`…). Never pass
    /// a password, a key, a salt or anything from inside a book.
    pub fn line(&self, area: &str, message: impl AsRef<str>) {
        let Some(inner) = &self.0 else { return };
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f %z");
        // One event, one line.
        let message = message.as_ref().replace(['\n', '\r'], " ");
        let line = format!("{stamp}  [{area}] {message}");
        {
            let mut recent = inner.recent.lock().unwrap_or_else(PoisonError::into_inner);
            recent.push_back(line.clone());
            while recent.len() > RECENT {
                recent.pop_front();
            }
        }
        if let Some(tx) = &inner.tx {
            tx.lock().unwrap_or_else(PoisonError::into_inner).send(Msg::Line(line)).ok();
        }
    }

    /// The newest lines, oldest first.
    pub fn recent(&self) -> Vec<String> {
        match &self.0 {
            Some(inner) => inner.recent.lock().unwrap_or_else(PoisonError::into_inner).iter().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// The newest lines as one text, for the clipboard.
    pub fn recent_text(&self) -> String {
        let mut text = self.recent().join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        text
    }

    /// Whether any recent line contains `words` (tests).
    #[cfg(test)]
    pub fn has(&self, words: &str) -> bool {
        self.recent().iter().any(|l| l.contains(words))
    }

    /// Waits (at most `timeout`) until everything logged so far has been written: on quit.
    pub fn flush(&self, timeout: Duration) {
        let Some(tx) = self.0.as_ref().and_then(|i| i.tx.as_ref()) else { return };
        let (ack, done) = mpsc::channel();
        if tx.lock().unwrap_or_else(PoisonError::into_inner).send(Msg::Flush(ack)).is_ok() {
            done.recv_timeout(timeout).ok();
        }
    }
}

/// Appends `line` to the file at `path`, setting the file aside first when it has grown past
/// [`MAX_BYTES`]. Every failure is ignored: the log never disturbs the app.
fn append(dir: &Path, path: &Path, line: &str) {
    std::fs::create_dir_all(dir).ok();
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= MAX_BYTES) {
        std::fs::rename(path, dir.join(OLDER)).ok();
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        writeln!(file, "{line}").ok();
    }
}

/// The last `n` lines of the file at `path` (reading at most its last 256 KB).
fn tail(path: &Path, n: usize) -> Vec<String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return Vec::new() };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(256_000);
    if file.seek(SeekFrom::Start(from)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text.lines().collect();
    if from > 0 && !lines.is_empty() {
        // The first line was cut in two by where the read began.
        lines.remove(0);
    }
    let skip = lines.len().saturating_sub(n);
    lines[skip..].iter().map(|l| (*l).to_owned()).collect()
}

/// The folder the log goes in: `MONEY_DATA_DIR/Logs` when that is set, else the system's
/// place for an app's logs. `None` when there is no home folder to find it in.
pub fn dir() -> Option<PathBuf> {
    dir_with(|k| std::env::var_os(k), cfg!(target_os = "macos"))
}

/// [`dir`] with the environment looked up through `var` (tests can't set process env).
pub fn dir_with(var: impl Fn(&str) -> Option<std::ffi::OsString>, mac: bool) -> Option<PathBuf> {
    let set = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(data) = set(crate::store::DATA_DIR_ENV) {
        return Some(data.join("Logs"));
    }
    let home = set("HOME");
    if mac {
        return Some(home?.join("Library/Logs/Money"));
    }
    set("XDG_STATE_HOME").or_else(|| home.map(|h| h.join(".local/state"))).map(|d| d.join("Money"))
}

/// The system's name and version, for the first line of a session: `macOS 26.1` (from
/// `sw_vers`), or what `/etc/os-release` calls the system. Runs a command or reads a file:
/// call it off the UI thread.
pub fn system_words() -> String {
    if cfg!(target_os = "macos") {
        let field = |flag: &str| {
            let out = std::process::Command::new("/usr/bin/sw_vers").arg(flag).output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            (!text.is_empty()).then_some(text)
        };
        return match (field("-productVersion"), field("-buildVersion")) {
            (Some(version), Some(build)) => format!("macOS {version} ({build})"),
            (Some(version), None) => format!("macOS {version}"),
            _ => "macOS (version unknown: sw_vers gave nothing)".to_owned(),
        };
    }
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_owned())))
        .unwrap_or_else(|| std::env::consts::OS.to_owned())
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
