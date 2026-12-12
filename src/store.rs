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

use crate::books::crypt::{Lock, Secret};
use crate::books::folder::{self, Access, BookFile, Opened, Preview, ReadError};
use crate::books::trash::Trash;
use crate::books::crypt::Envelope;
use crate::books::vault::{Keys, Security, Vault};
use crate::model::{BookColor, Data};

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
    /// Forget an encrypted book's key: it asks again. `keep_touch_id`: the set time ran out, so
    /// a fingerprint still opens it; without it ("Lock now") only the password does.
    Lock { name: String, keep_touch_id: bool },
    /// Turn Touch ID on or off for the open book on this Mac.
    TouchId { name: String, on: bool },
    /// Set, change or (`new` = `None`) remove the open book's password. `current` is checked
    /// against a book that has one. The file is rewritten whole, in its new form.
    SetPassword { name: String, data: Box<Data>, current: Option<Secret>, new: Option<Secret> },
    /// Make a new book `name` holding `data`, encrypted with `password` if one is given.
    Create { name: String, data: Box<Data>, password: Option<Secret> },
    /// Read a file offered for import, changing nothing (`password`: an encrypted file's).
    Inspect { source: PathBuf, password: Option<Secret> },
    /// Copy the Money file `source` in as the book `name`; an encrypted one keeps its password.
    Import { name: String, color: BookColor, source: PathBuf, password: Option<Secret> },
    Rename { from: String, to: String },
    /// Move the book `name`'s file to the Trash.
    Trash { name: String },
    /// Write a copy of the open book `book` to `dest`, which the user chose. An encrypted
    /// book's copy is encrypted with the same password.
    Export { book: String, data: Box<Data>, dest: PathBuf },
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
    Locked { name: String, color: BookColor, touch_id: bool },
    /// What there is to know about the open book's lock (`None`: it has no password). Follows
    /// every reply that opened, made or re-keyed a book.
    Secured { name: String, security: Option<Security> },
    /// Touch ID didn't open the book (no fingerprint given, or it couldn't be asked for).
    TouchIdFailed { name: String, why: String },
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

impl Worker {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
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
                    let replies = match self.refusal(&job) {
                        Some(reply) => vec![reply],
                        None => self.job(job),
                    };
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
            Some(target) => match self.write_book(&target, &data) {
                Ok(()) => {
                    // The app only ever saves the open book. If this is the book that failed, it
                    // is saved now; if it is another, the app has moved on from the one that
                    // failed (an edit made while a switch was under way) and holds nothing more
                    // of it to save. Either way there is no longer a reason to refuse a switch.
                    self.unsaved = None;
                    Ok(())
                }
                Err(e) => {
                    let why = format!("Couldn't save to {}: {e}", target.display());
                    self.unsaved = Some((target, why.clone()));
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
                Err(e) => s.error = Some(e),
            }
            was_failing != s.error.is_some()
        };
        if changed {
            self.wake();
        }
    }

    /// Writes a book's file: encrypted under its key when it has one. A file that is encrypted
    /// on disk is never replaced by a readable one from here (only [`Job::SetPassword`] removes
    /// a password): without its key the save is refused.
    fn write_book(&self, target: &Path, data: &Data) -> std::io::Result<()> {
        let lock = self.keys.get(target);
        if lock.is_none() && folder::is_encrypted(target) {
            return Err(std::io::Error::other("the book is locked"));
        }
        folder::write_with(target, data, lock.as_ref())
    }

    /// The envelope of the encrypted book at `path`, if it is one and whole.
    fn envelope(path: &Path) -> Option<Envelope> {
        let bytes = std::fs::read(path).ok()?;
        Envelope::parse(&bytes).ok()
    }

    /// What the app is told about the open book's lock.
    fn secured(&self, name: &str, security: Option<Security>) -> Reply {
        Reply::Secured { name: name.to_owned(), security }
    }

    /// Opens `name`'s file and answers. `how`: with a password, with a fingerprint, or with
    /// what this Mac already holds (this session's key, then the Keychain's unlock window).
    fn open_book(&mut self, name: String, how: How) -> Vec<Reply> {
        let path = folder::book_path(&self.root, &name);
        let envelope = Self::envelope(&path);
        // The key from this session, else the Keychain's while its window runs.
        let mut security = None;
        let mut held = self.keys.get(&path);
        if let Some((lock, s)) = envelope.as_ref().and_then(|e| self.vault.recall(e)) {
            held = held.or(Some(lock));
            security = Some(s);
        }
        if matches!(how, How::TouchId) {
            match envelope.as_ref().map(|e| self.vault.fingerprint(e, &name)) {
                Some(Ok(Some(lock))) => held = Some(lock),
                Some(Ok(None)) => return vec![Reply::TouchIdFailed { name, why: "No fingerprint was given. Use the password instead.".into() }],
                Some(Err(why)) => return vec![Reply::TouchIdFailed { name, why: format!("{why}. Use the password instead.") }],
                None => {}
            }
        }
        let access = match (&how, &held) {
            (How::Password(p), _) => Access::Password(p.as_str()),
            (_, Some(k)) => Access::Key(k),
            (_, None) => Access::None,
        };
        let (opened, lock) = folder::open_with(&path, access);
        let mut changed = false;
        let mut replies = Vec::new();
        match opened {
            Opened::Ok(data) => {
                // Whatever was renamed away from or trashed at this name earlier, the file
                // here now (put back in Finder, say) is the book being opened: its saves
                // go to it, not to where the old one went.
                self.revive(&path);
                // A password or a fingerprint starts the window; a key already held keeps
                // the window it was unlocked for.
                let security = lock.map(|lock| {
                    self.keys.put(&path, lock.clone());
                    match how {
                        How::Held => security.unwrap_or_else(|| self.vault.security(&lock.salt_id(), self.vault.now(), 0)),
                        _ => self.vault.remember(&lock),
                    }
                });
                if security.is_none() {
                    self.keys.remove(&path);
                }
                changed = !matches!(how, How::Held);
                replies.push(Reply::Opened { name: name.clone(), result: Ok(*data) });
                replies.push(self.secured(&name, security));
            }
            Opened::Locked { .. } if matches!(how, How::Password(_)) => replies.push(Reply::WrongPassword { name }),
            Opened::Locked { color } => {
                // A key that no longer fits (the file was replaced) is dropped.
                self.keys.remove(&path);
                let touch_id = envelope.as_ref().is_some_and(|e| self.vault.touch_id_on(&e.salt_id())) && self.vault.presence.available();
                replies.push(Reply::Locked { name, color, touch_id });
            }
            Opened::SetAside { reason, kept } => {
                changed = true;
                self.keys.remove(&path);
                replies.push(Reply::Opened { name: name.clone(), result: Err(crate::books::migrate::set_aside_notice(&name, &reason.detail(), &kept)) });
            }
            Opened::Failed(message) => {
                changed = true;
                replies.push(Reply::Opened { name, result: Err(message) });
            }
        }
        if changed {
            replies.push(self.listed());
        }
        replies
    }

    /// Sets, changes or removes a book's password, rewriting its file whole.
    fn set_password(&mut self, name: &str, data: &Data, current: Option<&Secret>, new: Option<&Secret>) -> Result<bool, Option<String>> {
        let path = folder::book_path(&self.root, name);
        if let Some(lock) = self.keys.get(&path) {
            // It has a password: the current one must be given, and be right.
            if !current.is_some_and(|c| lock.is_password(c.as_str())) {
                return Err(None);
            }
            // The old key opens nothing from now on: both Keychain items go.
            self.vault.forget(&lock.salt_id());
        } else if folder::is_encrypted(&path) {
            return Err(Some("the book is locked".into()));
        }
        let lock = match new {
            Some(p) => Some(Lock::new(p.as_str()).map_err(Some)?),
            None => None,
        };
        // A temp file renamed over the old one: no readable copy is left beside an encrypted
        // book, and no half-written one in either direction.
        folder::write_with(&path, data, lock.as_ref()).map_err(|e| Some(format!("Money couldn't rewrite the book's file ({e})")))?;
        match lock {
            Some(lock) => {
                self.keys.put(&path, lock);
                Ok(true)
            }
            None => {
                self.keys.remove(&path);
                Ok(false)
            }
        }
    }

    /// A book now lives at `path` (made or renamed there): saves for it go there again.
    fn revive(&mut self, path: &Path) {
        self.gone.retain(|g| g != path);
        self.moved.remove(path);
    }

    fn listed(&self) -> Reply {
        Reply::Listed(folder::list(&self.root, &self.keys))
    }

    fn job(&mut self, job: Job) -> Vec<Reply> {
        let root = self.root.clone();
        match job {
            Job::List => vec![self.listed()],
            Job::Open { name } => self.open_book(name, How::Held),
            Job::Unlock { name, password } => self.open_book(name, How::Password(password)),
            Job::UnlockWithTouchId { name } => self.open_book(name, How::TouchId),
            Job::Lock { name, keep_touch_id } => {
                let path = folder::book_path(&root, &name);
                if let Some(lock) = self.keys.remove(&path) {
                    let id = lock.salt_id();
                    if keep_touch_id { self.vault.forget_window(&id) } else { self.vault.forget(&id) }
                }
                let mut replies = self.open_book(name, How::Held);
                replies.push(self.listed());
                replies
            }
            Job::TouchId { name, on } => {
                let path = folder::book_path(&root, &name);
                let Some(lock) = self.keys.get(&path) else { return Vec::new() };
                let id = lock.salt_id();
                let failed = if on { self.vault.enable_touch_id(&lock).err() } else { None };
                if !on {
                    self.vault.disable_touch_id(&id);
                }
                // The window it was unlocked for is unchanged: read it back rather than restart it.
                let security = Self::envelope(&path).and_then(|e| self.vault.recall(&e)).map(|(_, s)| s).unwrap_or_else(|| self.vault.security(&id, self.vault.now(), 0));
                let mut replies = vec![self.secured(&name, Some(security))];
                if let Some(why) = failed {
                    replies.push(Reply::TouchIdFailed { name, why });
                }
                replies
            }
            Job::SetPassword { name, data, current, new } => {
                let result = self.set_password(&name, &data, current.as_ref(), new.as_ref());
                let security = self.keys.get(&folder::book_path(&root, &name)).map(|lock| self.vault.remember(&lock));
                let mut replies = vec![Reply::PasswordSet { name: name.clone(), result }];
                replies.push(self.secured(&name, security));
                replies.push(self.listed());
                replies
            }
            Job::Create { name, data, password } => {
                let lock = match password.as_ref().map(|p| Lock::new(p.as_str())) {
                    Some(Ok(lock)) => Some(lock),
                    Some(Err(e)) => return vec![Reply::Created { name, result: Err(format!("Money couldn't make the book's key ({e}).")) }],
                    None => None,
                };
                let mut security = None;
                let made = folder::create_with(&root, &name, &data, lock.as_ref()).map(|path| {
                    self.revive(&path);
                    match lock {
                        Some(lock) => {
                            security = Some(self.vault.remember(&lock));
                            self.keys.put(&path, lock);
                        }
                        None => drop(self.keys.remove(&path)),
                    }
                });
                let secured = made.is_ok().then(|| self.secured(&name, security));
                let result = made.map(|()| *data).map_err(|e| match e {
                    folder::PlaceError::Exists => format!("There's already a book called \u{201c}{name}\u{201d}."),
                    folder::PlaceError::Io(e) => format!("Money couldn't create the book's file ({e})."),
                });
                let mut replies = vec![Reply::Created { name, result }];
                replies.extend(secured);
                replies.push(self.listed());
                replies
            }
            Job::Inspect { source, password } => {
                let result = folder::inspect_with(&source, password.as_ref().map(Secret::as_str));
                vec![Reply::Inspected { source, result }]
            }
            Job::Import { name, color, source, password } => {
                let mut security = None;
                let result = folder::import_with(&root, &name, color, &source, password.as_ref().map(Secret::as_str))
                    .map(|(path, data, lock)| {
                        self.revive(&path);
                        match lock {
                            Some(lock) => {
                                security = Some(self.vault.remember(&lock));
                                self.keys.put(&path, lock);
                            }
                            None => drop(self.keys.remove(&path)),
                        }
                        data
                    })
                    .map_err(|e| format!("Money couldn't import the file ({e}). No book was created."));
                let secured = result.is_ok().then(|| self.secured(&name, security));
                let mut replies = vec![Reply::Created { name, result }];
                replies.extend(secured);
                replies.push(self.listed());
                replies
            }
            Job::Rename { from, to } => {
                let old = folder::book_path(&root, &from);
                let result = match folder::rename(&root, &from, &to) {
                    Ok(new) => {
                        self.revive(&new);
                        // The book whose save failed is now under its new name: so is the record
                        // of that failure, or a later save there could never clear it.
                        if let Some((p, _)) = &mut self.unsaved
                            && *p == old
                        {
                            *p = new.clone();
                        }
                        self.keys.rename(&old, &new);
                        self.moved.insert(old, new);
                        Ok(())
                    }
                    Err(folder::PlaceError::Exists) => Err(format!("There's already a file called {}.", folder::file_name(&to))),
                    Err(folder::PlaceError::Io(e)) => Err(format!("Money couldn't rename the file ({e}).")),
                };
                vec![Reply::Renamed { from, to, result }, self.listed()]
            }
            Job::Trash { name } => {
                let path = folder::book_path(&root, &name);
                let result = self.trash.put(&path);
                if result.is_ok() {
                    if self.unsaved.as_ref().is_some_and(|(p, _)| *p == path) {
                        self.unsaved = None;
                    }
                    if let Some(lock) = self.keys.remove(&path) {
                        self.vault.forget(&lock.salt_id());
                    }
                    self.gone.push(path);
                }
                vec![Reply::Trashed { name, result }, self.listed()]
            }
            Job::Export { book, data, dest } => {
                let lock = self.keys.get(&folder::book_path(&root, &book));
                let result = if folder::in_books(&root, &dest) {
                    Err("Choose a place outside Money's Books folder: a file there would be a book.".into())
                } else {
                    folder::export(&dest, &data, lock.as_ref()).map_err(|e| format!("Money couldn't write the copy ({e})."))
                };
                vec![Reply::Exported { dest, result }]
            }
        }
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
