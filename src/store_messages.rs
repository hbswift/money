//! What the UI thread asks the store's thread ([`Job`]) and what it answers ([`Reply`]).
//! How each job is carried out is `store_jobs.rs`; how each is named in the log is
//! `store_words.rs`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::backups::readable::Left;
use crate::books::crypt::Secret;
use crate::books::folder::{BookFile, Preview, ReadError};
use crate::books::receipts::{Lost, Stored};
use crate::books::vault::Security;
use crate::model::attachments::{Attachment, FileKind, Refiled, Refused};
use crate::model::receipt_export::Row;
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
    /// Read files chosen for a bill into memory, saying why any can't be attached.
    ReadFiles { request: u64, paths: Vec<PathBuf> },
    /// Write files for a bill of `book` into its folder, before the book that lists them is
    /// saved. All of them, or none.
    AddReceipts { book: String, request: u64, files: Vec<(Arc<[u8]>, FileKind)> },
    /// Take back files written for a form that was closed without saving.
    DropReceipts { book: String, files: Vec<String> },
    /// Whether `book`'s receipts are there, each by stored name and size.
    LookReceipts { book: String, files: Vec<(String, u64)> },
    ReadReceipt { book: String, file: Box<Attachment> },
    /// Write a readable copy of a receipt where the person chose: one of the book's, or bytes
    /// still waiting in a form.
    SaveReceipt { book: String, from: ReceiptSource, dest: PathBuf },
    /// Encrypt the readable receipts found in a book with a password, and save it with them.
    ProtectReceipts { name: String, data: Box<Data> },
    /// Write the files of `rows` and the list of them into the folder `dest`.
    ExportReceipts { book: String, dest: PathBuf, rows: Vec<Row>, list: String, code: String },
}

/// Where a saved copy of a receipt comes from.
#[derive(Debug)]
pub enum ReceiptSource {
    Book(Box<Attachment>),
    Form(Arc<[u8]>),
}

/// A file chosen for a bill: its name, and what it is or why it can't be attached.
#[derive(Debug)]
pub struct PickedFile {
    pub name: String,
    pub result: Result<Picked, Refused>,
}

#[derive(Clone, Debug)]
pub struct Picked {
    pub kind: FileKind,
    pub bytes: Arc<[u8]>,
    pub sha256: String,
}

/// The stored files that took others' places when a book was saved in another form.
#[derive(Debug, Default)]
pub struct Refile {
    pub changes: Vec<Refiled>,
    /// Receipts whose files weren't there, so they are as they were.
    pub missing: usize,
    /// Old files still in the folder (tried again at every save and the next start).
    pub left: usize,
}

/// What an export of receipts came to.
#[derive(Debug, Default)]
pub struct Exported {
    pub files: usize,
    pub missing: usize,
    /// The list's name in the folder.
    pub list: String,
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
    PasswordSet { name: String, result: Result<(bool, Refile), Option<String>> },
    /// A new or imported book: its data on success, so it can open without reading it back.
    Created { name: String, result: Result<Data, String> },
    Inspected { source: PathBuf, result: Result<Preview, ReadError> },
    Renamed { from: String, to: String, result: Result<(), String> },
    Trashed { name: String, result: Result<PathBuf, String> },
    /// `Ok`: how many of the book's receipts weren't found to go with it. `readable`: receipts of
    /// an earlier copy, still beside one that is encrypted now.
    Exported { dest: PathBuf, result: Result<usize, String>, readable: usize },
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
    ReadableBackups { name: String, count: Option<Left> },
    /// The readable copies of `name`: how many were removed, how many couldn't be.
    ReadableRemoved { name: String, removed: Left, failed: Left },
    /// Files chosen for a bill, read and looked at (`crate::receipts`).
    FilesRead { request: u64, files: Vec<PickedFile> },
    /// Files written for a bill, in the order asked; or why not, and then none of them was.
    ReceiptsAdded { book: String, request: u64, result: Result<Vec<Stored>, String> },
    /// Which of the book's receipts can't be shown, by stored name, and why. `readable`: some
    /// that can are readable, in a book with a password.
    ReceiptsLooked { book: String, lost: HashMap<String, Lost>, readable: bool },
    /// A receipt's bytes, by its stored name.
    ReceiptRead { file: String, result: Result<Arc<[u8]>, Lost> },
    ReceiptSaved { dest: PathBuf, result: Result<(), String> },
    /// Readable receipts that came back to a book with a password are encrypted now.
    ReceiptsProtected { name: String, result: Result<Refile, String> },
    ReceiptsExported { dest: PathBuf, result: Result<Exported, String> },
}
