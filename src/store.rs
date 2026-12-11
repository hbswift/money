//! Loading and saving the document: versioned JSON in the platform data folder, written
//! atomically on a background thread, coalescing bursts of edits into few writes.
//!
//! - **Where:** `$MONEY_DATA_DIR/money.json` when that variable is set, else the platform data
//!   folder (`~/Library/Application Support/Money/money.json` on macOS).
//! - **Load** ([`load`]) runs once in `main` before the event loop. A missing file is a new
//!   document. A file that cannot be parsed (or was written by a newer version) is never
//!   overwritten: it is renamed to `money.json.corrupt-<timestamp>`, the app starts empty and
//!   says so. If it cannot even be renamed or read, the app starts empty with saving off.
//! - **Save** ([`Store::save`]) hands a copy of the document to the saver thread, which writes
//!   once edits pause for [`DEBOUNCE`] (at most [`MAX_DELAY`] after the first unsaved edit):
//!   to `money.json.tmp`, fsync, then rename over `money.json`. [`Store::flush`] writes now and
//!   waits; the app calls it on quit.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::model::{Data, VERSION};

pub const FILE_NAME: &str = "money.json";
/// Overrides the folder the data file lives in (tests, scripted runs, a second profile).
pub const DATA_DIR_ENV: &str = "MONEY_DATA_DIR";
/// Quiet time after the last edit before the saver writes.
pub const DEBOUNCE: Duration = Duration::from_millis(400);
/// The longest an edit waits for a write while edits keep coming.
pub const MAX_DELAY: Duration = Duration::from_secs(2);

/// The folder for the data file: `MONEY_DATA_DIR`, else the platform data folder for "Money".
/// `None` when neither can be found (no home folder).
pub fn data_dir() -> Option<PathBuf> {
    data_dir_with(|k| std::env::var_os(k))
}

/// [`data_dir`] with the environment looked up through `var` (tests can't set process env).
pub fn data_dir_with(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(dir) = var(DATA_DIR_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    rune::dirs::AppDirs::from_env("Money", var).map(|d| d.data().to_path_buf())
}

/// What [`load`] found.
#[derive(Debug)]
pub struct Loaded {
    pub data: Data,
    /// Something the user must be told (the file was unreadable and set aside), or `None`.
    pub notice: Option<String>,
    /// False when saving would risk a file we could not set aside: run without a store.
    pub writable: bool,
}

/// Reads `dir/money.json`. Never fails: problems come back as a notice and a fresh document.
pub fn load(dir: &Path) -> Loaded {
    let path = dir.join(FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded { data: Data::new_file(), notice: None, writable: true };
        }
        Err(e) => {
            return Loaded {
                data: Data::new_file(),
                notice: Some(format!(
                    "Money couldn't open your data file at {} ({e}). Nothing will be saved until \
                     this is fixed; quit, fix the file's permissions, and reopen.",
                    path.display()
                )),
                writable: false,
            };
        }
    };
    match parse(&bytes) {
        Ok(mut data) => {
            data.normalize();
            Loaded { data, notice: None, writable: true }
        }
        Err(reason) => match set_aside(&path) {
            Ok(kept) => Loaded {
                data: Data::new_file(),
                notice: Some(format!(
                    "Money couldn't read your data file ({reason}). It has been kept, unchanged, as \
                     {}. You're starting with an empty document.",
                    kept.display()
                )),
                writable: true,
            },
            Err(e) => Loaded {
                data: Data::new_file(),
                notice: Some(format!(
                    "Money couldn't read your data file ({reason}) or move it aside ({e}). It has \
                     not been changed, and nothing will be saved this session."
                )),
                writable: false,
            },
        },
    }
}

/// Parses a saved file, refusing one from a newer version (saving over it would drop what this
/// version doesn't know).
pub fn parse(bytes: &[u8]) -> Result<Data, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("not valid JSON: {e}"))?;
    let version = value.get("version").and_then(serde_json::Value::as_u64);
    match version {
        None => return Err("it has no version number".into()),
        Some(v) if v > u64::from(VERSION) => {
            return Err(format!("it was saved by a newer version of Money (file version {v})"));
        }
        Some(_) => {}
    }
    let mut data: Data = serde_json::from_value(value).map_err(|e| format!("unexpected contents: {e}"))?;
    data.version = VERSION;
    Ok(data)
}

/// Renames `path` to `path.corrupt-<local timestamp>` (with `-2`, `-3`… if taken).
fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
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

/// Writes `data` to `dir/money.json` atomically: a temp file, fsync, rename.
pub fn write(dir: &Path, data: &Data) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(data).map_err(std::io::Error::other)?;
    let tmp = dir.join(format!("{FILE_NAME}.tmp"));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&json)?;
        f.write_all(b"\n")?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, dir.join(FILE_NAME))
}

enum Msg {
    Save(Box<Data>),
    Flush(Sender<()>),
}

#[derive(Default)]
struct Shared {
    error: Option<String>,
    writes: u64,
    waker: Option<rune::Waker>,
}

/// The background saver for one data folder. Dropping it writes anything pending and stops.
pub struct Store {
    dir: PathBuf,
    tx: Option<Sender<Msg>>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl Store {
    /// Starts the saver thread for `dir`. Nothing is written until [`Store::save`].
    pub fn open(dir: PathBuf) -> Store {
        Store::with_timing(dir, DEBOUNCE, MAX_DELAY)
    }

    /// [`Store::open`] with other coalescing times (tests).
    pub fn with_timing(dir: PathBuf, debounce: Duration, max_delay: Duration) -> Store {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (d, s) = (dir.clone(), shared.clone());
        // A thread of its own rather than `rune::task`: coalescing needs `recv_timeout`.
        let thread = std::thread::Builder::new()
            .name("money-saver".into())
            .spawn(move || saver(&d, &rx, &s, debounce, max_delay))
            .ok();
        Store { dir, tx: thread.is_some().then_some(tx), shared, thread }
    }

    /// The data file's path.
    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    /// Queues `data` to be written; a later call before the write replaces it.
    pub fn save(&self, data: Data) {
        let sent = self.tx.as_ref().is_some_and(|tx| tx.send(Msg::Save(Box::new(data))).is_ok());
        if !sent {
            self.lock().error = Some("the background saver is not running".into());
        }
    }

    /// Writes anything pending now and waits up to `timeout` for it. True when the write
    /// finished (or there was nothing to write) in time.
    pub fn flush(&self, timeout: Duration) -> bool {
        let (ack, done) = mpsc::channel();
        let Some(tx) = &self.tx else { return false };
        tx.send(Msg::Flush(ack)).is_ok() && done.recv_timeout(timeout).is_ok()
    }

    /// Called (from the saver thread) when a write fails, so the UI's poll can show it.
    pub fn set_waker(&self, waker: rune::Waker) {
        self.lock().waker = Some(waker);
    }

    /// The last write error, if the last write failed.
    pub fn error(&self) -> Option<String> {
        self.lock().error.clone()
    }

    /// How many writes have succeeded.
    pub fn writes(&self) -> u64 {
        self.lock().writes
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            t.join().ok();
        }
    }
}

/// The saver thread: holds the newest unsaved document and writes it when edits pause.
fn saver(dir: &Path, rx: &Receiver<Msg>, shared: &Mutex<Shared>, debounce: Duration, max_delay: Duration) {
    let mut pending: Option<Box<Data>> = None;
    let mut first = Instant::now();
    let mut last = Instant::now();
    let write_pending = |pending: &mut Option<Box<Data>>| {
        let Some(data) = pending.take() else { return };
        let result = write(dir, &data);
        let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let was_failing = s.error.is_some();
        match result {
            Ok(()) => {
                s.writes += 1;
                s.error = None;
            }
            Err(e) => s.error = Some(format!("Couldn't save to {}: {e}", dir.join(FILE_NAME).display())),
        }
        if was_failing != s.error.is_some()
            && let Some(w) = &s.waker
        {
            w();
        }
    };
    loop {
        let msg = if pending.is_some() {
            let due = (last + debounce).min(first + max_delay);
            rx.recv_timeout(due.saturating_duration_since(Instant::now()))
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match msg {
            Ok(Msg::Save(data)) => {
                last = Instant::now();
                if pending.is_none() {
                    first = last;
                }
                pending = Some(data);
            }
            Ok(Msg::Flush(ack)) => {
                write_pending(&mut pending);
                ack.send(()).ok();
            }
            Err(RecvTimeoutError::Timeout) => write_pending(&mut pending),
            Err(RecvTimeoutError::Disconnected) => {
                write_pending(&mut pending);
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
