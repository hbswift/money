//! All of the app's file work, on one background thread: saving the open book, and every book
//! operation (listing, opening, creating, importing, renaming, moving to the Trash, exporting).
//! The UI thread never touches a file during frames or input; it hands the thread a message and
//! picks up the [`Reply`] in `poll`.
//!
//! - **Where:** `<data folder>/Books/<Name>.json` (see `books::folder`). The data folder is
//!   `$MONEY_DATA_DIR` when set, else the platform data folder (`~/Library/Application
//!   Support/Money` on macOS).
//! - **Save** ([`Store::save`]) hands the thread a copy of a book and the path it belongs at;
//!   the thread writes once edits pause for [`DEBOUNCE`] (at most [`MAX_DELAY`] after the first
//!   unsaved edit), atomically. [`Store::flush`] writes now and waits; the app calls it on quit.
//! - **Order:** messages run in the order sent, and a pending save is written before any book
//!   operation runs. So "save this book, then open that one" can't happen the other way round,
//!   and a save always lands in the file of the book it came from. If that book was renamed in
//!   the meantime, the save follows it to its new name; if it went to the Trash, the save is
//!   refused (and reported) rather than bringing the file back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::books::crypt::Secret;
use crate::books::folder::{self, BookFile, Preview, ReadError};
use crate::books::trash::Trash;
use crate::books::vault::{Keys, Security, Vault};
use crate::model::{BookColor, BookIcon, Data};
use crate::log::Log;

/// Overrides the data folder (tests, scripted runs, a second profile).
pub const DATA_DIR_ENV: &str = "MONEY_DATA_DIR";
/// Quiet time after the last edit before the saver writes.
pub const DEBOUNCE: Duration = Duration::from_millis(400);
/// The longest an edit waits for a write while edits keep coming.
pub const MAX_DELAY: Duration = Duration::from_secs(2);

/// The data folder: `MONEY_DATA_DIR`, else the platform data folder for "Money". `None` when
/// neither can be found (no home folder).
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

/// A book operation for the thread.
#[derive(Debug)]
pub enum Job {
    /// Read the folder: every book with its summary.
    List,
    /// Open the book `name` (the corrupt-file rule applies).
    Open { name: String },
    /// Open an encrypted book with its password.
    Unlock { name: String, password: Secret },
    /// Open an encrypted book with a fingerprint (Touch ID was turned on for it on this Mac).
    UnlockWithTouchId { name: String },
    /// Forget an encrypted book's key ("Lock now", or the set time running out): it asks
    /// again, for its password or, where Touch ID is on for it, a fingerprint.
    Lock { name: String },
    /// The time-to-lock was changed to `policy`: the books left in the background whose time
    /// is up under it lock now. (Under the setting as it was when this was asked, whatever it
    /// is by the time this runs: a shorter time made longer again a moment later has still
    /// locked them, and locked stays locked.)
    Expire { policy: crate::books::vault::LockAfter },
    /// Turn Touch ID on (asking for a fingerprint first) or off for the open book on this Mac.
    TouchId { name: String, on: bool },
    /// Set, change or (`new` = `None`) remove the open book's password. `current` is checked
    /// against a book that has one. The file is rewritten whole, in its new form.
    SetPassword { name: String, data: Box<Data>, current: Option<Secret>, new: Option<Secret> },
    /// Make a new book `name` holding `data`, encrypted with `password` if one is given.
    Create { name: String, data: Box<Data>, password: Option<Secret> },
    /// Read a file offered for import, changing nothing (`password`: an encrypted file's).
    Inspect { source: PathBuf, password: Option<Secret> },
    /// Copy the Money file `source` in as a new book called `name`, or, if a book has taken
    /// that name meanwhile, the next free numbered one. It keeps the file's own colour and
    /// icon; an encrypted one keeps its password.
    Import { name: String, source: PathBuf, password: Option<Secret>, expect: Option<crate::backups::restore::Seen> },
    Rename { from: String, to: String },
    /// Move the book `name`'s file to the Trash.
    Trash { name: String },
    /// Write a copy of the open book `book` to `dest`, which the user chose. An encrypted
    /// book's copy is encrypted with the same password.
    Export { book: String, data: Box<Data>, dest: PathBuf },
    /// Write a CSV extract of the open book to `dest`, which the user chose (`crate::csv`):
    /// never inside Books or the backup history. Its contents are never logged.
    WriteCsv { book: String, dest: PathBuf, text: String, rows: usize },
    /// Copy the book `book`'s file to `dest` byte for byte (a newer Money's book: this build
    /// mustn't write its reading of it).
    ExportRaw { book: String, dest: PathBuf },
    /// Read the history on this Mac and the extra folder (`crate::backups`).
    Backups,
    /// See whether `path` can be the extra folder, writing nothing that stays.
    CheckFolder { path: PathBuf },
    /// Make `path` the extra folder from now on (`None`: stop copying to one).
    SetFolder { path: Option<PathBuf> },
    /// Try the extra folder again with the copies that wait for it.
    RetryFolder,
    /// Remove the book `name`'s readable copies from the history on this Mac.
    RemoveReadable { name: String },
}

/// What a [`Job`] came to. Every job that changes the folder is followed by a fresh
/// [`Reply::Listed`].
#[derive(Debug)]
pub enum Reply {
    Listed(Vec<BookFile>),
    /// `Err` is the notice to show (the file was kept aside, or couldn't be read).
    Opened { name: String, result: Result<Data, String> },
    /// The book is encrypted and locked (it was opened without its key, or just locked).
    /// `touch_id`: a fingerprint opens it on this Mac.
    Locked { name: String, color: BookColor, icon: BookIcon, touch_id: bool },
    /// What there is to know about the open book's lock (`None`: it has no password). Follows
    /// every reply that opened, made or re-keyed a book.
    Secured { name: String, security: Option<Security> },
    /// Touch ID didn't open the book (no fingerprint given, or it couldn't be asked for).
    TouchIdFailed { name: String, why: String },
    /// Touch ID was turned on or off for the open book, or why it wasn't turned on (words
    /// for the screen). Follows the [`Reply::Secured`] that says how things stand.
    TouchIdSet { name: String, on: bool, result: Result<(), String> },
    /// The book wasn't locked, and stays open: its latest changes couldn't be saved, or its
    /// file isn't there to lock. `writes`: how many saves had been written by then (the app
    /// doesn't ask again on its timer until another has).
    LockRefused { name: String, why: String, writes: u64 },
    /// The book was locked here, but the Keychain kept the key of its unlock window, which
    /// hasn't run out: it may still open without its password at the next launch. Follows
    /// the [`Reply::Locked`].
    KeyKept { name: String, why: String },
    /// The password given to unlock `name` isn't its password. Nothing was changed.
    WrongPassword { name: String },
    /// A password was set, changed or removed (`Ok(encrypted now)`), or why not: `Err(None)`
    /// when the current password given was wrong.
    PasswordSet { name: String, result: Result<bool, Option<String>> },
    /// A new or imported book: its data on success, so it can open without reading it back.
    Created { name: String, result: Result<Data, String> },
    Inspected { source: PathBuf, result: Result<Preview, ReadError> },
    Renamed { from: String, to: String, result: Result<(), String> },
    Trashed { name: String, result: Result<PathBuf, String> },
    Exported { dest: PathBuf, result: Result<(), String> },
    /// A CSV written (or why not), with the rows it holds.
    CsvWritten { dest: PathBuf, rows: usize, result: Result<(), crate::csv::WriteError> },
    /// The book on screen was saved by a newer Money in a form this build can't read: left
    /// as it is, shown as such (`books::guard`).
    Newer { name: String, color: BookColor, icon: BookIcon },
    /// The backups as they are now: after a job about them, a save that kept a copy, a
    /// rename or a delete.
    Backups(Box<crate::backups::State>),
    /// Whether the folder offered as the extra folder can be one.
    FolderChecked { path: PathBuf, result: Result<(), crate::backups::extra::Problem> },
    /// A password was just set on `name` and `count` readable copies of it are left in the
    /// history: the app asks what to do with them.
    ReadableBackups { name: String, count: usize },
    /// The readable copies of `name`: how many were removed, how many couldn't be.
    ReadableRemoved { name: String, removed: usize, failed: usize },
}

enum Msg {
    Save { path: PathBuf, data: Box<Data> },
    Job(Job),
    Flush(Sender<()>),
}

#[derive(Default)]
struct Shared {
    error: Option<String>,
    writes: u64,
    waker: Option<rune::Waker>,
    replies: Vec<Reply>,
    /// Jobs sent and not yet answered.
    in_flight: usize,
    /// The backups as they stood after something changed them unasked (a save that kept a
    /// copy, a rename, a delete), not yet taken by the app.
    backups: Option<crate::backups::State>,
}

/// The background thread for one data folder. Dropping it writes anything pending and stops.
pub struct Store {
    root: PathBuf,
    tx: Option<Sender<Msg>>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
    vault: Vault,
}

impl Store {
    /// Starts the thread for the data folder `root`. Nothing is written until asked.
    pub fn open(root: PathBuf, trash: Trash) -> Store {
        Store::with_timing(root, trash, DEBOUNCE, MAX_DELAY)
    }

    /// [`Store::open`] sharing `keys`: the keys of books `main` unlocked before the event loop.
    pub fn open_with(root: PathBuf, trash: Trash, keys: Keys, vault: Vault) -> Store {
        Store::start(root, trash, (keys, vault), DEBOUNCE, MAX_DELAY)
    }

    /// [`Store::open`] with other coalescing times (tests).
    pub fn with_timing(root: PathBuf, trash: Trash, debounce: Duration, max_delay: Duration) -> Store {
        // Never the real Keychain from here: only `main` hands a store the system's vault.
        Store::start(root, trash, (Keys::default(), Vault::memory()), debounce, max_delay)
    }

    /// A store over a vault of the test's own (a scripted fingerprint sensor and clock).
    #[cfg(test)]
    pub fn with_vault(root: PathBuf, trash: Trash, vault: Vault) -> Store {
        Store::start(root, trash, (Keys::default(), vault), DEBOUNCE, MAX_DELAY)
    }

    fn start(root: PathBuf, trash: Trash, (keys, vault): (Keys, Vault), debounce: Duration, max_delay: Duration) -> Store {
        let its_vault = vault.clone();
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (r, s) = (root.clone(), shared.clone());
        // A thread of its own rather than `rune::task`: coalescing needs `recv_timeout`.
        let thread = std::thread::Builder::new()
            .name("money-store".into())
            .spawn(move || Worker { root: r, trash, keys, vault, shared: s, moved: HashMap::new(), gone: Vec::new(), unsaved: None }.run(&rx, debounce, max_delay))
            .ok();
        Store { root, tx: thread.is_some().then_some(tx), shared, thread, vault: its_vault }
    }

    /// The data folder.
    /// The Keychain side (the unlock window, Touch ID), shared with the store's thread: the
    /// app changes its time-to-lock setting through this, and reads its clock.
    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Queues `data` to be written to `path`; a later save before the write replaces it.
    pub fn save(&self, path: PathBuf, data: Data) {
        if !self.send(Msg::Save { path, data: Box::new(data) }) {
            self.lock().error = Some("the background saver is not running".into());
        }
    }

    /// Queues a book operation; its [`Reply`] comes back through [`Store::take_replies`].
    pub fn run(&self, job: Job) {
        self.lock().in_flight += 1;
        if !self.send(Msg::Job(job)) {
            let mut s = self.lock();
            s.in_flight -= 1;
            s.error = Some("the background saver is not running".into());
        }
    }

    /// Replies that have arrived since the last call.
    pub fn take_replies(&self) -> Vec<Reply> {
        std::mem::take(&mut self.lock().replies)
    }

    /// The backups, when something changed them since the last call (apart from the jobs
    /// about them, which answer with [`Reply::Backups`]).
    pub fn take_backups(&self) -> Option<crate::backups::State> {
        self.lock().backups.take()
    }

    /// Whether a job is still running or its reply hasn't been taken.
    pub fn busy(&self) -> bool {
        let s = self.lock();
        s.in_flight > 0 || !s.replies.is_empty()
    }

    fn send(&self, msg: Msg) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.send(msg).is_ok())
    }

    /// Writes anything pending now and waits up to `timeout` for it (and for jobs sent before).
    /// True when it finished in time.
    pub fn flush(&self, timeout: Duration) -> bool {
        let (ack, done) = mpsc::channel();
        self.send(Msg::Flush(ack)) && done.recv_timeout(timeout).is_ok()
    }

    /// Called (from the thread) when a reply arrives or a save fails or recovers.
    pub fn set_waker(&self, waker: rune::Waker) {
        self.lock().waker = Some(waker);
    }

    /// The last write error, if the last write failed.
    pub fn error(&self) -> Option<String> {
        self.lock().error.clone()
    }

    /// How many saves have been written.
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

#[path = "store_secure.rs"]
mod secure;
#[path = "store_jobs.rs"]
mod jobs;
#[path = "store_words.rs"]
mod words;
#[path = "store_backups.rs"]
mod backups;

/// How a book is being opened.
enum How {
    /// With what this Mac already holds: this session's key, or the Keychain's unlock window.
    Held,
    Password(Secret),
    TouchId,
}

struct Worker {
    root: PathBuf,
    trash: Trash,
    /// The keys of the encrypted books unlocked in this session: their saves are encrypted.
    keys: Keys,
    /// The Keychain: the unlock window and Touch ID.
    vault: Vault,
    shared: Arc<Mutex<Shared>>,
    /// Books renamed this session: a save for the old path goes to the new one.
    moved: HashMap<PathBuf, PathBuf>,
    /// Books moved to the Trash this session: a late save for them is refused.
    gone: Vec<PathBuf>,
    /// The book whose latest save failed, with why: its newest edits exist only in the app.
    /// While this is set no other book is opened in its place.
    unsaved: Option<(PathBuf, String)>,
}

/// Whether a save has just recovered: the failing state changed, and to "no error".
fn was_failing_before(changed: bool, shared: &Arc<Mutex<Shared>>) -> bool {
    changed && shared.lock().unwrap_or_else(PoisonError::into_inner).error.is_none()
}

impl Worker {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The app's log (carried by the vault).
    fn log(&self) -> &Log {
        self.vault.log()
    }

    fn wake(&self) {
        if let Some(w) = &self.lock().waker {
            w();
        }
    }

    fn run(mut self, rx: &Receiver<Msg>, debounce: Duration, max_delay: Duration) {
        let mut pending: Option<(PathBuf, Box<Data>)> = None;
        let mut first = Instant::now();
        let mut last = Instant::now();
        loop {
            let msg = if pending.is_some() {
                let due = (last + debounce).min(first + max_delay);
                rx.recv_timeout(due.saturating_duration_since(Instant::now()))
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match msg {
                Ok(Msg::Save { path, data }) => {
                    last = Instant::now();
                    match &pending {
                        // Another book's edits are waiting: write them first.
                        Some((p, _)) if *p != path => self.write_pending(&mut pending),
                        _ => {}
                    }
                    if pending.is_none() {
                        first = last;
                    }
                    pending = Some((path, data));
                }
                Ok(Msg::Job(job)) => {
                    self.write_pending(&mut pending);
                    let asked = job.words();
                    let replies = match self.refusal(&job) {
                        Some(reply) => vec![reply],
                        None => self.backup_job(job),
                    };
                    // Every job and what it came to.
                    let said: Vec<String> = replies.iter().map(Reply::words).collect();
                    self.log().line("store", format!("{asked}: {}", if said.is_empty() { "done".to_owned() } else { said.join("; ") }));
                    {
                        let mut s = self.lock();
                        s.in_flight = s.in_flight.saturating_sub(1);
                        s.replies.extend(replies);
                    }
                    self.wake();
                }
                Ok(Msg::Flush(ack)) => {
                    self.write_pending(&mut pending);
                    ack.send(()).ok();
                }
                Err(RecvTimeoutError::Timeout) => self.write_pending(&mut pending),
                Err(RecvTimeoutError::Disconnected) => {
                    self.write_pending(&mut pending);
                    return;
                }
            }
        }
    }

    /// Where a save for `path` goes now (following renames), or `None` if its book is gone.
    fn target(&self, path: &Path) -> Option<PathBuf> {
        let mut p = path.to_path_buf();
        let mut hops = 0;
        while let Some(next) = self.moved.get(&p) {
            p = next.clone();
            hops += 1;
            if hops > 64 {
                break;
            }
        }
        (!self.gone.contains(&p)).then_some(p)
    }

    /// Opening another book replaces the one in the app. If that one's latest save failed, its
    /// newest edits are only in memory, so the job is refused and the app stays where it is.
    fn refusal(&self, job: &Job) -> Option<Reply> {
        let (unsaved, why) = self.unsaved.as_ref()?;
        let stayed = format!("{why}. Money stayed in this book so your changes aren't lost; fix that, then try again.");
        match job {
            Job::Open { name } | Job::Unlock { name, .. } | Job::UnlockWithTouchId { name } => Some(Reply::Opened { name: name.clone(), result: Err(stayed) }),
            Job::Create { name, .. } | Job::Import { name, .. } => Some(Reply::Created { name: name.clone(), result: Err(stayed) }),
            // Locking drops the book from the app: the edits that couldn't be saved would go
            // with it. It stays open, and locks once it has been saved.
            Job::Lock { name } if folder::book_path(&self.root, name) == *unsaved => Some(Reply::LockRefused {
                name: name.clone(),
                why: format!("{why}. \u{201c}{name}\u{201d} wasn't locked, so your changes aren't lost; it can be locked once it has been saved."),
                writes: self.lock().writes,
            }),
            // The file that would go to the Trash is older than the book on screen, so putting
            // it back wouldn't bring the book back "as it was".
            Job::Trash { name } if folder::book_path(&self.root, name) == *unsaved => Some(Reply::Trashed {
                name: name.clone(),
                result: Err(format!("its latest changes aren't saved yet ({why}), so the file in the Trash would be out of date")),
            }),
            _ => None,
        }
    }

    fn write_pending(&mut self, pending: &mut Option<(PathBuf, Box<Data>)>) {
        let Some((path, data)) = pending.take() else { return };
        let result = match self.target(&path) {
            // A save that arrives after its book was locked (an edit made in the moment the
            // lock took): refused and reported, but the app no longer holds that book, so
            // there is nothing to keep it in and nothing to try again with. Not `unsaved`.
            // Only a book this session has known as encrypted and holds no key for: a plain
            // book whose file was replaced by an encrypted one is still on screen with its
            // edits, and its refused save is recorded like any other failed save (below).
            Some(target) if self.keys.sealed(&target) && self.keys.get(&target).is_none() => Err(format!("Couldn't save to {}: the book is locked", target.display())),
            Some(target) => match self.write_book(&target, &data) {
                Ok(kept) => {
                    if kept {
                        self.after_keep();
                    }
                    // The app only ever saves the open book. If this is the book that failed, it
                    // is saved now; if it is another, the app has moved on from the one that
                    // failed (an edit made while a switch was under way) and holds nothing more
                    // of it to save. Either way there is no longer a reason to refuse a switch.
                    self.unsaved = None;
                    Ok(())
                }
                Err(e) => {
                    // A copy that couldn't be kept is said in its own words (the book was left
                    // as it was, and the edits are still in the app).
                    let why = match e.get_ref().and_then(|r| r.downcast_ref::<crate::backups::history::KeepFailed>()) {
                        Some(kept) => kept.to_string(),
                        None => format!("Couldn't save to {}: {e}", target.display()),
                    };
                    // Recorded only for the book on screen. A late save for a book the app
                    // has already left (an edit made while a switch was under way) is
                    // reported, but the app holds nothing more of that book to save, so it
                    // must not hold the app out of the one it is in now (a locked book on
                    // screen sends no save that could clear the record).
                    if !self.keys.is_elsewhere(&target) {
                        self.unsaved = Some((target, why.clone()));
                    }
                    Err(why)
                }
            },
            None => Err(format!("Couldn't save: {} was moved to the Trash.", path.display())),
        };
        let changed = {
            let mut s = self.lock();
            let was_failing = s.error.is_some();
            match result {
                Ok(()) => {
                    s.writes += 1;
                    s.error = None;
                }
                Err(e) => {
                    // Each failure once, not once per retry of the same one.
                    if s.error.as_deref() != Some(e.as_str()) {
                        self.vault.log().line("save", &e);
                    }
                    s.error = Some(e);
                }
            }
            was_failing != s.error.is_some()
        };
        if was_failing_before(changed, &self.shared) {
            self.vault.log().line("save", "saving works again");
        }
        if changed {
            self.wake();
        }
    }

    /// A book now lives at `path` (made or renamed there): saves for it go there again.
    fn revive(&mut self, path: &Path) {
        self.gone.retain(|g| g != path);
        self.moved.remove(path);
    }

    /// The folder's books. A book left unlocked in the background whose time is up is locked
    /// first, so it is listed as locked.
    fn listed(&self) -> Reply {
        self.expire_keys();
        Reply::Listed(folder::list(&self.root, &self.keys))
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
