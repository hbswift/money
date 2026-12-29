//! What the UI thread asks the store's thread ([`Job`]) and what it answers ([`Reply`]).
//! How each job is carried out is `store_jobs.rs`; how each is named in the log is
//! `store_words.rs`.

use std::path::PathBuf;

use crate::books::crypt::Secret;
use crate::books::folder::{BookFile, Preview, ReadError};
use crate::books::vault::Security;
use crate::model::{BookColor, BookIcon, Data};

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
    Expire { policy: crate::books::vault::LockAfter, at: u64, guard: crate::books::vault::WindowGuard },
    /// Revoke all automatic unlocks, including books not opened this session.
    SecureSession { guard: crate::books::vault::WindowGuard },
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
    /// Read one or more bank CSV files on the store thread with a size limit (`crate::import`).
    /// Never logs file names or contents.
    ReadCsvFiles { request_id: u64, epoch: u64, paths: Vec<PathBuf> },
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
    /// Check again after a lock or when Money could not inspect the history.
    CheckReadable { name: String },
    /// Remove the book `name`'s readable copies from the history on this Mac.
    RemoveReadable { name: String },
}

/// What a [`Job`] came to. Every job that changes the folder is followed by a fresh
/// [`Reply::Listed`].
#[derive(Debug)]
pub enum Reply {
    /// The data folder could not be locked. No file operation ran.
    ReadOnly,
    Listed(Vec<BookFile>),
    WindowsCleared(crate::books::vault::WindowGuard),
    DurationApplied,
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
    /// hasn't run out. Follows the [`Reply::Locked`], which already blocks it in preferences.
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
    /// Bank CSV files read off the UI thread (`crate::import`).
    CsvFilesRead { request_id: u64, epoch: u64, results: Vec<crate::import::ReadFileOutcome> },
    /// The book on screen was saved by a newer Money in a form this build can't read: left
    /// as it is, shown as such (`books::guard`).
    Newer { name: String, color: BookColor, icon: BookIcon },
    /// The backups as they are now: after a job about them, a save that kept a copy, a
    /// rename or a delete.
    Backups(Box<crate::backups::State>),
    /// Whether the folder offered as the extra folder can be one.
    FolderChecked { path: PathBuf, result: Result<(), crate::backups::extra::Problem> },
    /// The folder thread has answered a choice of folder (`path`) or a Try again (`None`):
    /// "Checking folder…" can go. `failed`: why the folder chosen wasn't made the extra
    /// folder.
    FolderDone { path: Option<PathBuf>, failed: Option<String> },
    /// How many copies of `name` still need a decision after setting a password.
    /// None means inspection failed. Only Some(0) confirms there are none.
    ReadableBackups { name: String, count: Option<usize> },
    /// The readable copies of `name`: how many were removed, how many couldn't be.
    ReadableRemoved { name: String, removed: usize, failed: usize },
}
