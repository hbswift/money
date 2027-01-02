//! Books: completely separate sets of finances ("Home", "Nora", "Theo"), one file each.
//!
//! - `<data folder>/Books/<Name>.json` is a book; the folder is the list (no index file). The
//!   book's name is its file's name; its colour, icon and currency (code and symbol) are inside it.
//! - Which book was open last is a view choice (`view_prefs`), not data.
//! - Every file operation runs on the store's thread (`crate::store`): the UI sends a [`Job`]
//!   and handles the [`Reply`] in `poll` ([`App::handle_reply`]). While one is under way
//!   ([`Ui::busy`]) its dialog stays open with its button off, so nothing can be typed into a
//!   book that is being renamed, deleted or switched away from.
//! - `main` migrates the old single `money.json` and opens the first book before the event loop
//!   (`migrate.rs`).
//!
//! [`Job`]: crate::store::Job
//! [`Reply`]: crate::store::Reply

pub mod actions;
pub mod chooser;
pub mod crypt;
pub mod first_launch;
mod journal;
pub mod folder;
pub mod import;
pub mod write;
pub mod revision;
pub mod keys;
mod inactivity;
pub mod lock;
pub mod forms;
pub mod guard;
pub mod receipt_change;
pub mod receipts;
pub mod strays;
pub mod recover;
pub mod single;
pub mod import_dialog;
pub mod manage;
pub mod migrate;
pub mod new_book;
pub mod note;
pub mod replies;
pub mod scenes;
mod sniff;
pub mod switcher;
pub mod touch_id;
pub mod trash;
pub mod vault;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod trash_tests;
#[cfg(test)]
mod touch_id_tests;
#[cfg(test)]
mod icon_tests;
#[cfg(test)]
pub(crate) mod lock_tests;
#[cfg(test)]
mod password_a11y_tests;
#[cfg(test)]
mod lock_edge_tests;
#[cfg(test)]
mod lock_timing_tests;
#[cfg(test)]
mod stays_locked_tests;
#[cfg(test)]
mod guard_tests;

use std::path::PathBuf;

pub use folder::BookFile;
pub use forms::{ImportBook, NewBook, RenameBook};

use crate::model::{BookColor, BookIcon};
use crate::ui::{PasswordDraft, TextDraft};

/// An operation sent to the store and not yet answered.
#[derive(Clone, Debug, PartialEq)]
pub enum Busy {
    /// Opening this book (switching to it, or after a delete).
    Opening(String),
    /// Saving before the open book can be locked.
    Locking,
    /// Making (or importing) this book.
    Creating(String),
    Renaming { from: String, to: String },
    Trashing(String),
    /// Setting, changing or removing this book's password.
    Securing(String),
    /// Turning Touch ID on for this book: the system's fingerprint sheet may be up.
    TouchId(String),
    /// Reading a file offered for import.
    Inspecting,
    Exporting,
}

/// The books' transient view state.
#[derive(Default)]
pub struct Ui {
    /// The data folder (the Books folder's parent). `None` in scenes and in tests without a
    /// store; scenes set [`Ui::shown_folder`] to show a plausible path.
    pub root: Option<PathBuf>,
    /// A folder to show in Settings when there is no real one (scenes).
    pub shown_folder: Option<PathBuf>,
    /// Books saved at quit without a backup of the version they replaced (said at the next
    /// launch, through this Mac's view choices).
    pub unkept: Vec<String>,
    /// The books in the folder, as last listed (the open book's own figures come from memory).
    pub list: Vec<BookFile>,
    pub switcher_open: bool,
    pub new_book: Option<NewBook>,
    /// The import preview, from the moment a file is chosen.
    pub import: Option<ImportBook>,
    /// Where a password field's late event lands once its dialog has closed. Never read.
    pub scratch: PasswordDraft,
    pub rename: Option<RenameBook>,
    /// The book whose delete is being confirmed.
    pub delete: Option<String>,
    pub busy: Option<Busy>,
    /// The one-time note after the old file became a book: the book's name.
    pub note: Option<String>,
    /// The book made empty this session: its Overview says where its file is.
    pub created: Option<String>,
    /// The first-launch screen's form.
    pub first: FirstLaunch,
    /// Books that failed to open while looking for one to show after a delete: not tried again.
    pub unopenable: Vec<String>,
    /// The result of the last export, shown in Settings.
    pub exported: Option<Result<String, String>>,
    /// Goes up whenever the open book becomes another (opened, made, or renamed): how a
    /// waiting file chooser knows the book it was opened for is still the one on screen.
    pub epoch: u64,
    /// A file chooser shown without Rune's native dialogs, waiting for its answer.
    pub chooser: Option<chooser::Waiting>,
    /// The book on screen is encrypted and locked: its lock screen shows in place of its
    /// screens, and nothing of it is in memory.
    pub locked: Option<lock::Locked>,
    /// The book on screen was saved by a newer Money in a form this build can't read
    /// (`guard`): its page shows in place of its screens.
    pub newer: Option<guard::Newer>,
    /// The running app could not locate a writable data folder.
    pub no_folder: bool,
    /// The open book's lock, when it has a password (`None`: a plain file).
    pub security: Option<vault::Security>,
    /// The set / change / remove password dialog, while open.
    pub password_form: Option<lock::PasswordForm>,
    /// "Use Touch ID to unlock this book on this Mac?" is up, for the book with this salt.
    pub touch_id_offer: Option<String>,
    /// The books (by salt) that offer has been made for on this Mac. It is made once per
    /// book, whatever was answered and whether or not turning Touch ID on worked, and never
    /// again: Settings has the switch.
    pub touch_id_asked: Vec<String>,
    /// While a book has no password it has no salt. Track the offer by its name until
    /// it gets a new salt. This never enables Touch ID or remembers a key.
    pub touch_id_asked_plain: std::collections::BTreeSet<String>,
    /// An unanswered readable-backup decision survives locking. The name identifies
    /// its history and the salt distinguishes this book from a replacement.
    pub pending_readable: std::collections::BTreeMap<String, String>,
    /// How long books stay unlocked on this Mac (a preference of this Mac's, not the book's).
    pub lock_after: vault::LockAfter,
    /// Duration changes queued behind an open may precede its reply on screen.
    /// Retain them in order until the worker acknowledges each one.
    pub pending_durations: std::collections::VecDeque<(u64, vault::LockAfter)>,
    /// The store refused to lock the open book (it couldn't be saved, or its file is away):
    /// how many saves it had written by then, and when the timer may ask again whether or
    /// not another has been (a minute on). Dropped when the book is given a new window.
    pub lock_refused: Option<(u64, u64)>,
    /// The time the lock timer was last set for (`None`: the open book isn't on a timer).
    pub lock_wake: Option<u64>,
    /// An expired book stays due while an operation finishes or a failed save is retried.
    pub idle_due: bool,
    /// A system lock also applies to the result of a book operation already under way.
    pub system_lock: bool,
    /// Keep earlier summaries off screen until the worker has dropped background keys.
    pub clearing_windows: Option<vault::WindowGuard>,
    /// Remembered windows from before a system lock cannot open any book on this Mac.
    pub window_guard: vault::WindowGuard,
}

/// The first-launch form: a name (Home suggested), a colour, an icon and an optional
/// password, typed twice.
pub struct FirstLaunch {
    pub name: TextDraft,
    pub color: BookColor,
    pub icon: BookIcon,
    pub password: PasswordDraft,
    pub again: PasswordDraft,
}

impl Default for FirstLaunch {
    fn default() -> FirstLaunch {
        let mut name = TextDraft::new("Home");
        name.edit.focused = true;
        FirstLaunch { name, color: BookColor::Blue, icon: BookIcon::Book, password: PasswordDraft::default(), again: PasswordDraft::default() }
    }
}

/// Mounts whichever book dialog is open (New book, Import, Rename, Delete) in `layer`.
pub fn dialogs(s: &crate::app::App, k: &rune_kit::Kit, layer: &mut Vec<rune::El>) {
    lock::dialogs(s, k, layer);
    new_book::dialog(s, k, layer);
    import_dialog::dialog(s, k, layer);
    manage::rename_dialog(s, k, layer);
    manage::delete_dialog(s, k, layer);
    crate::backups::dialogs(s, k, layer);
}

impl Ui {
    /// Every book's name, as listed.
    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|b| b.name.clone()).collect()
    }

    /// The folder the books live in, to show (real or a scene's).
    pub fn folder(&self) -> Option<PathBuf> {
        self.root.as_deref().map(folder::books_dir).or_else(|| self.shown_folder.clone())
    }
}

impl Ui {
    /// A book dialog is open, a book job is under way, the lock screen or a newer Money's
    /// unreadable book is on screen: menu commands wait.
    pub fn dialog_open(&self) -> bool {
        self.form_open() || self.busy.is_some() || self.locked.is_some() || self.newer.is_some()
    }

    /// Whether one of the book dialogs is open.
    pub fn form_open(&self) -> bool {
        self.new_book.is_some() || self.import.is_some() || self.rename.is_some() || self.delete.is_some()
            || self.password_form.is_some() || self.touch_id_offer.is_some()
    }
}
