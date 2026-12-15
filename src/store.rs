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
//!   unsaved edit), atomically. [`Store::flush_quitting`] waits for confirmation before quit.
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
use crate::books::revision::Revisions;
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
    Flush(Sender<Result<(), String>>, bool),
    #[cfg(test)]
    Pause(Receiver<()>),
}

#[derive(Default)]
struct Shared {
    error: Option<String>,
    writes: u64,
    submitted: u64,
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
    pub(crate) managed: crate::exit::Managed,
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
    pub fn open_with(root: PathBuf, trash: Trash, keys: Keys, vault: Vault, owns_folder: bool, revisions: Revisions) -> Store {
        Store::start(root, trash, (keys, vault), DEBOUNCE, MAX_DELAY, owns_folder, revisions)
    }

    /// [`Store::open`] with other coalescing times (tests).
    #[cfg(test)]
    pub fn with_timing(root: PathBuf, trash: Trash, debounce: Duration, max_delay: Duration) -> Store {
        // Never the real Keychain from here: only `main` hands a store the system's vault.
        let revisions = Self::test_revisions(&root);
        Store::start(root, trash, (Keys::default(), Vault::memory()), debounce, max_delay, true, revisions)
    }

    /// A store over a vault of the test's own (a scripted fingerprint sensor and clock).
    #[cfg(test)]
    pub fn with_vault(root: PathBuf, trash: Trash, vault: Vault) -> Store {
        let revisions = Self::test_revisions(&root);
        Store::start(root, trash, (Keys::default(), vault), DEBOUNCE, MAX_DELAY, true, revisions)
    }

    // Tests that build a store without opening the books through startup.
    #[cfg(test)]
    fn test_revisions(root: &Path) -> Revisions {
        folder::names(root).into_iter().filter_map(|n| {
            let path = folder::book_path(root, &n);
            let (_, rev) = crate::books::revision::Revision::read(&path).ok()?;
            Some((path, rev))
        }).collect()
    }

    fn start(root: PathBuf, trash: Trash, (keys, vault): (Keys, Vault), debounce: Duration, max_delay: Duration, owns_folder: bool, revisions: Revisions) -> Store {
        let managed = crate::exit::Managed::at_startup(&root);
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
                Worker { revisions, owns_folder, root: r, trash, keys, vault, shared: s, moved: HashMap::new(), gone: Vec::new(), unsaved: None, quitting: false, folder, folder_gen, folder_busy: Vec::new(), choosing: None, reads: std::cell::Cell::new(0), there: HashMap::new() }
                    .run(&rx, debounce, max_delay)
            })
            .ok();
        Store { owns_folder, managed, root, tx: thread.is_some().then_some(tx), shared, thread, vault: its_vault, timers }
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
        self.lock().submitted += 1;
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
            s.submitted += 1;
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

    /// A completion signal alone says nothing about whether the write succeeded.
    fn checked_flush(&self, timeout: Duration, quitting: bool) -> Result<(), String> {
        let (ack, done) = mpsc::channel();
        let stopped = "The background saver is not running.";
        if !self.send(Msg::Flush(ack, quitting)) {
            return Err(stopped.into());
        }
        match done.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err("Money is still waiting for the save. It may finish while you decide.".into()),
            Err(RecvTimeoutError::Disconnected) => Err(stopped.into()),
        }
    }

    #[cfg(test)]
    pub fn pause(&self) -> Sender<()> {
        let (tx, rx) = mpsc::channel();
        assert!(self.send(Msg::Pause(rx)));
        tx
    }

    #[cfg(test)]
    pub fn flush(&self, timeout: Duration) -> bool {
        self.checked_flush(timeout, false).is_ok()
    }

    pub fn submitted(&self) -> u64 {
        self.lock().submitted
    }

    /// At quit only a backup failure can be bypassed. Both replacements must match
    /// the original revision, and both are verified.
    pub fn flush_quitting(&self, timeout: Duration) -> Result<(), String> {
        self.checked_flush(timeout, true)
    }

    /// A hung original disk must not hold up an approved quit after recovery.
    pub fn detach(&mut self) {
        self.thread.take();
    }

    pub fn recovery_key(&self, path: &Path, expected: Option<&str>) -> Result<Option<crate::books::crypt::Lock>, String> {
        let key = self.timers.get(path);
        if !self.owns_folder || self.timers.is_elsewhere(path) || self.timers.sealed(path) != key.is_some()
            || key.as_ref().map(|k| k.salt_id()).as_deref() != expected
        {
            return Err("The open book or its password changed. Try again.".into());
        }
        Ok(key)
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
    revisions: Revisions,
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
                    let result = self.lock().error.clone().map_or(Ok(()), Err);
                    ack.send(result).ok();
                }
                #[cfg(test)]
                Ok(Msg::Pause(resume)) => {
                    resume.recv().ok();
                }
                Ok(Msg::Folder(answer)) => {
                    self.folder_answer(answer);
                    let mut s = self.lock();
                    s.in_flight = s.in_flight.saturating_sub(1);
                }
                Ok(Msg::Stop) => {
                    self.write_pending(&mut pending);
                    self.checkpoint_windows();
                    self.log_unsynced();
                    return;
                }
                Err(RecvTimeoutError::Timeout) => self.write_pending(&mut pending),
                Err(RecvTimeoutError::Disconnected) => {
                    self.write_pending(&mut pending);
                    self.log_unsynced();
                    return;
                }
            }
            self.log_unsynced();
        }
    }

    /// Folder syncs that failed after a write was in place (`books::write::sync_dir_of`): the
    /// write happened, so they are only said in the log (the folder and the error).
    fn log_unsynced(&self) {
        for dir in crate::books::write::take_unsynced() {
            self.log().line("store", format!("couldn't sync the folder after writing: {dir}"));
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

#[path = "store_saves.rs"]
mod saves;
