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
use crate::books::folder;
use crate::books::trash::Trash;
use crate::books::vault::{Keys, Vault};
use crate::model::Data;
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

pub use messages::{Job, Reply};

enum Msg {
    Activity { id: String, at: u64 },
    Save { path: PathBuf, data: Box<Data> },
    Job(Job),
    /// What the folder thread found (`backups::extra`).
    Folder(crate::backups::extra::Answer),
    /// The store is going: write what is pending and stop (the folder thread may still be
    /// busy with a disk that hangs; it is not waited for).
    Stop,
    /// Write now; `quitting`: the app is quitting, so the owner's edits outrank the history.
    Flush(Sender<()>, bool),
}

#[derive(Default)]
struct Shared {
    error: Option<String>,
    writes: u64,
    waker: Option<rune::Waker>,
    replies: Vec<Reply>,
    /// Jobs sent and not yet answered.
    in_flight: usize,
    /// Suppress duplicate timer requests without waiting for unrelated backup jobs.
    listing: usize,
    /// The backups as they stood after something changed them unasked (a save that kept a
    /// copy, a rename, a delete), not yet taken by the app.
    backups: Option<crate::backups::State>,
    /// Books written at quit without a backup of the version they replaced.
    unkept: Vec<String>,
}

/// The background thread for one data folder. Dropping it writes anything pending and stops.
pub struct Store {
    pub owns_folder: bool,
    root: PathBuf,
    tx: Option<Sender<Msg>>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
    vault: Vault,
    timers: Keys,
}

impl Store {
    /// Starts the thread for the data folder `root`. Nothing is written until asked.
    #[cfg(test)]
    pub fn open(root: PathBuf, trash: Trash) -> Store {
        Store::with_timing(root, trash, DEBOUNCE, MAX_DELAY)
    }

    /// Start the store using this session’s keys and the Mac’s vault.
    pub fn open_with(root: PathBuf, trash: Trash, keys: Keys, vault: Vault, owns_folder: bool) -> Store {
        Store::start(root, trash, (keys, vault), DEBOUNCE, MAX_DELAY, owns_folder)
    }

    /// [`Store::open`] with other coalescing times (tests).
    #[cfg(test)]
    pub fn with_timing(root: PathBuf, trash: Trash, debounce: Duration, max_delay: Duration) -> Store {
        // Never the real Keychain from here: only `main` hands a store the system's vault.
        Store::start(root, trash, (Keys::default(), Vault::memory()), debounce, max_delay, true)
    }

    /// A store over a vault of the test's own (a scripted fingerprint sensor and clock).
    #[cfg(test)]
    pub fn with_vault(root: PathBuf, trash: Trash, vault: Vault) -> Store {
        Store::start(root, trash, (Keys::default(), vault), DEBOUNCE, MAX_DELAY, true)
    }

    fn start(root: PathBuf, trash: Trash, (keys, vault): (Keys, Vault), debounce: Duration, max_delay: Duration, owns_folder: bool) -> Store {
        let its_vault = vault.clone();
        let timers = keys.clone();
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (r, s) = (root.clone(), shared.clone());
        // The folder thread: the extra folder is only ever touched there. Its answers come
        // back on the store's own queue.
        let (ask_tx, ask_rx) = mpsc::channel::<crate::backups::extra::Ask>();
        let back = tx.clone();
        let folder_gen = crate::backups::extra::Generation::default();
        let its_gen = folder_gen.clone();
        let folder = std::thread::Builder::new()
            .name("money-folder".into())
            .spawn(move || {
                while let Ok(ask) = ask_rx.recv() {
                    if back.send(Msg::Folder(crate::backups::extra::run(ask, &its_gen))).is_err() {
                        break;
                    }
                }
            })
            .ok()
            .map(|_| ask_tx);
        // A thread of its own rather than `rune::task`: coalescing needs `recv_timeout`.
        let thread = std::thread::Builder::new()
            .name("money-store".into())
            .spawn(move || {
                Worker { owns_folder, root: r, trash, keys, vault, shared: s, moved: HashMap::new(), gone: Vec::new(), unsaved: None, quitting: false, folder, folder_gen, folder_busy: Vec::new(), choosing: None, reads: std::cell::Cell::new(0), there: HashMap::new() }
                    .run(&rx, debounce, max_delay)
            })
            .ok();
        Store { owns_folder, root, tx: thread.is_some().then_some(tx), shared, thread, vault: its_vault, timers }
    }

    pub fn activity(&self, id: String, at: u64) {
        self.send(Msg::Activity { id, at });
    }

    pub fn next_background_lock(&self) -> Option<u64> {
        if self.lock().listing > 0 { None } else { self.timers.next_background_lock(self.vault.now()) }
    }

    /// The app reads the clock here. The store thread handles Keychain requests.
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
        let listing = usize::from(matches!(job, Job::List));
        {
            let mut s = self.lock();
            s.in_flight += 1;
            s.listing += listing;
        }
        if !self.send(Msg::Job(job)) {
            let mut s = self.lock();
            s.in_flight -= 1;
            s.listing -= listing;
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
        self.send(Msg::Flush(ack, false)) && done.recv_timeout(timeout).is_ok()
    }

    /// [`Store::flush`] at quit: a save that fails only because no backup of the version it
    /// replaces could be kept is written anyway (read back as always), and said
    /// ([`Store::take_unkept`]).
    pub fn flush_quitting(&self, timeout: Duration) -> bool {
        let (ack, done) = mpsc::channel();
        self.send(Msg::Flush(ack, true)) && done.recv_timeout(timeout).is_ok()
    }

    /// The books saved at quit without a backup of the version they replaced.
    pub fn take_unkept(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().unkept)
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
        // The folder thread holds a way back to the store's queue, so the store is told to
        // stop rather than left to notice the queue close.
        self.send(Msg::Stop);
        self.tx = None;
        if let Some(t) = self.thread.take() {
            t.join().ok();
        }
    }
}

#[path = "store_messages.rs"]
mod messages;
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
    owns_folder: bool,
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
    /// Inside a quitting flush: a save the history can't back up is written anyway.
    quitting: bool,
    /// The folder thread: every probe of and copy to the extra folder (`backups::extra`).
    folder: Option<Sender<crate::backups::extra::Ask>>,
    /// The extra folder's generation (`extra::Generation`): moved on at every choice and at
    /// Stop copying, so nothing asked before writes there or changes the record.
    folder_gen: crate::backups::extra::Generation,
    /// Copies sent to the folder thread and not yet answered (not sent twice).
    folder_busy: Vec<String>,
    /// A folder being looked at to become the extra folder (its generation): meanwhile
    /// nothing more is sent to the folder chosen before it.
    choosing: Option<u64>,
    /// How many times the backups have been read (each `State` carries it).
    reads: std::cell::Cell<u64>,
    /// What the folder thread last found about folders once chosen (unknown: there).
    there: HashMap<PathBuf, bool>,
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
                Ok(Msg::Activity { id, at }) => self.keys.activity(&id, at, self.vault.policy()),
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
                    let listing = usize::from(matches!(job, Job::List));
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
                        s.listing = s.listing.saturating_sub(listing);
                        s.replies.extend(replies);
                    }
                    self.wake();
                }
                Ok(Msg::Flush(ack, quitting)) => {
                    self.quitting = quitting;
                    self.write_pending(&mut pending);
                    self.quitting = false;
                    self.checkpoint_windows();
                    ack.send(()).ok();
                }
                Ok(Msg::Folder(answer)) => {
                    self.folder_answer(answer);
                    let mut s = self.lock();
                    s.in_flight = s.in_flight.saturating_sub(1);
                }
                Ok(Msg::Stop) => {
                    self.write_pending(&mut pending);
                    self.checkpoint_windows();
                    return;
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
        // Even listing the backup history can rebuild its catalog and expire copies.
        // Fail closed for any new job until it has been checked for writes.
        if !self.owns_folder && !matches!(job,
            Job::List | Job::Open { .. } | Job::Unlock { .. } | Job::UnlockWithTouchId { .. }
            | Job::Lock { .. } | Job::Expire { .. } | Job::SecureSession { .. } | Job::Inspect { .. }
        ) {
            return Some(Reply::ReadOnly);
        }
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
            _ if !self.owns_folder => Err(crate::books::migrate::NOT_ALONE.into()),
            // A save that arrives after its book was locked (an edit made in the moment the
            // lock took): refused and reported, but the app no longer holds that book, so
            // there is nothing to keep it in and nothing to try again with. Not `unsaved`.
            // Only a book this session has known as encrypted and holds no key for: a plain
            // book whose file was replaced by an encrypted one is still on screen with its
            // edits, and its refused save is recorded like any other failed save (below).
            Some(target) if self.keys.sealed(&target) && self.keys.get(&target).is_none() => Err(format!("Couldn't save to {}: the book is locked", target.display())),
            Some(target) => match self.write_book(&target, &data).or_else(|e| self.unkept_at_quit(&target, &data, e)) {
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
