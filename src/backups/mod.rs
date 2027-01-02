//! Backups: a history of every book on this Mac, always on, and an optional
//! extra folder that gets a copy of each new backup. Settings has the way in (This Mac ›
//! Backups › Manage backups, and This book › Backups › View backups); the page is a sub-page
//! of Settings (`settings::view` shows it while [`Ui::page`] is set), with Settings still
//! selected in the sidebar.
//!
//! - The files: `history.rs` (the history on this Mac and its catalog) and `extra.rs` (the
//!   extra folder), run on the store's thread (`store_backups.rs`); `state.rs` is what the
//!   thread says about them, which the screens read.
//! - Restoring is importing: Restore opens the import preview on the copy
//!   (`books::import_dialog`), which makes a new book and never replaces one.
//! - The page (`page.rs`), its dialogs (`dialogs.rs`: choosing a folder, stopping, the
//!   readable copies left after a password is set, and the recovery list on the first-launch
//!   screen), the App methods (`actions.rs`) and the scenes (`scenes.rs`).
//!
//! Keys are `backups/…`.

pub mod extra;
pub mod history;
pub mod readable;
pub mod receipts;
pub mod in_extra;
pub mod state;
mod actions;
pub mod restore;
mod dialogs;
pub mod page;
pub mod settings_lines;
pub mod scenes;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod choice_tests;

use std::path::PathBuf;

pub use dialogs::dialogs;
pub use page::view;
pub use settings_lines::mac_line;
pub use scenes::SCENES;
pub use state::State;

/// The backups' transient view state, and the store's last word on them.
#[derive(Default)]
pub struct Ui {
    /// The history and the extra folder, as the store last read them.
    pub state: State,
    /// The Backups page is open (in place of Settings' own).
    pub page: bool,
    /// The history shows deleted books (the Books / Deleted books switch).
    pub deleted_scope: bool,
    /// The live book whose history is shown (none: the open book, or the first).
    pub chosen: Option<String>,
    /// The deleted book whose history is shown (its folder in the history).
    pub chosen_deleted: Option<PathBuf>,
    /// The book list under the history's heading is open.
    pub book_menu: bool,
    /// The extra folder chosen in the system's dialog, being reviewed before anything is
    /// written there.
    pub review: Option<Review>,
    /// "Stop copying backups to …?" is up.
    pub stopping: bool,
    /// The readable copies left after a password was set: the question.
    pub readable: Option<Readable>,
    /// The first-launch screen's list of deleted books' backups is open.
    pub recovery: bool,
    /// A backup's preview was opened from that list: cancelling it goes back to the list.
    pub recovery_back: bool,
    /// The extra folder is being tried again.
    pub checking: bool,
    /// What the last action did, for the screen to say ("Removed 4 readable backups.").
    pub said: Option<String>,
    /// The "i" beside Always on is open.
    pub info: bool,
}

/// A folder chosen to copy backups to, under review (window 04).
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    pub path: PathBuf,
    /// Being checked on the store's thread.
    pub checking: bool,
    /// Why it can't be used.
    pub problem: Option<extra::Problem>,
}

/// The readable copies left in the history after a password was set (window 07).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readable {
    pub book: String,
    /// None if Money hasn't been able to inspect every copy.
    pub count: Option<usize>,
    /// The readable receipts kept with them.
    pub receipts: usize,
    /// Checking again or removing copies.
    pub busy: bool,
    /// How many couldn't be removed at the last try.
    pub failed: usize,
}

impl Ui {
    /// Back to Settings' own page, the page's choices forgotten (the store's word kept, and
    /// a folder still being checked: only the folder thread's answer or Stop copying ends it).
    pub fn close_page(&mut self) {
        let state = std::mem::take(&mut self.state);
        // The password question belongs to the book, independent of navigation.
        *self = Ui { state, checking: self.checking, readable: self.readable.take(), ..Ui::default() };
    }
}

impl Ui {
    /// A dialog of the backups' is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.review.is_some() || self.stopping || self.readable.is_some() || self.recovery
    }
}
