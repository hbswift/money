//! What the backups' commands do, and what happens when the store answers. Every file is
//! read and written on the store's thread (`store_backups.rs`); these only send jobs and
//! keep what comes back.

use std::path::PathBuf;

use rune::{FileDialogOptions, Tx};

use super::{Readable, Review};
use crate::app::{App, Route};
use crate::store::{Job, Reply};

/// What the notice says when the backup catalog had to be made again.
pub const REBUILT: &str = "Money\u{2019}s list of backups couldn\u{2019}t be read and was made again from the folders it found. If you copied backups to another folder, choose it again in Settings \u{203a} Backups.";

impl App {
    fn backup_job(&self, job: Job) -> bool {
        if self.folder_read_only() { return false; }
        match &self.store {
            Some(store) => {
                store.run(job);
                true
            }
            None => false,
        }
    }

    /// Asks the store how the backups stand.
    pub fn refresh_backups(&mut self) {
        self.backup_job(Job::Backups);
    }

    /// Opens the Backups page under Settings with the open book's history: from This book's
    /// "View backups" (`history`) the focus goes to the history's book list, from This Mac's
    /// "Manage backups" to the folder's button, each once it is on screen.
    pub fn open_backups(&mut self, history: bool, tx: &mut Tx) {
        self.navigate(Route::Settings);
        self.backups.page = true;
        self.backups.deleted_scope = false;
        self.backups.chosen = None;
        self.backups.chosen_deleted = None;
        let target = if history {
            "backups/book-button"
        } else if self.backups.state.folder.is_some() {
            "backups/change"
        } else {
            "backups/choose"
        };
        tx.focus_when_shown(target, true);
        if history {
            tx.scroll_center_in_instant("backups/page/page", target);
        }
        self.refresh_backups();
        self.land_switch(tx);
    }

    /// Back to Settings.
    pub fn close_backups(&mut self) {
        self.backups.close_page();
    }

    /// Choose folder… / Change…: the system's folder dialog; nothing changes until the
    /// folder chosen has been looked at and Start copying pressed.
    pub fn choose_backup_folder(&mut self, tx: &mut Tx) {
        let mut options = FileDialogOptions::new().confirm_label("Choose");
        options.title = "Choose a folder for backups".into();
        tx.open_folder(options, |s: &mut App, result, _: &mut Tx| match result {
            Ok(Some(path)) => s.review_backup_folder(path),
            // Cancelled: whatever was there stays (a review already up stays as it was).
            Ok(None) => {}
            Err(e) => {
                s.log.line("chooser", format!("the folder dialog couldn't be shown ({e})"));
                s.notice = Some(format!("Money couldn't show a folder chooser ({e})."));
            }
        });
    }

    /// A folder was chosen: the review (window 04), while the store sees whether it can be
    /// written.
    pub fn review_backup_folder(&mut self, path: PathBuf) {
        self.backups.review = Some(Review { path: path.clone(), checking: true, problem: None });
        if !self.backup_job(Job::CheckFolder { path }) {
            self.backups.review = self.backups.review.take().map(|r| Review { checking: false, ..r });
        }
    }

    /// The review's Start copying: copies of every book's new backups go there from now on.
    /// The page says "Checking folder…" until the folder thread has answered; a folder that
    /// can't be made the extra folder then is said in the notice.
    pub fn start_copying(&mut self) {
        let Some(r) = self.backups.review.take_if(|r| !r.checking && r.problem.is_none()) else { return };
        if self.backup_job(Job::SetFolder { path: Some(r.path) }) {
            self.backups.checking = true;
        }
    }

    /// The review's Cancel: nothing changes.
    pub fn cancel_review(&mut self) {
        self.backups.review = None;
    }

    /// Stop copying (window 06): no more copies go there; what is there stays. A choice still
    /// being looked at is overtaken too.
    pub fn stop_copying(&mut self) {
        self.backups.stopping = false;
        self.backup_job(Job::SetFolder { path: None });
        self.backups.checking = false;
    }

    /// Try again: the folder is looked at again, and what waits is copied there.
    pub fn retry_backup_folder(&mut self) {
        if self.backup_job(Job::RetryFolder) {
            self.backups.checking = true;
        }
    }

    /// Remove the readable copies (window 07's destructive button).
    pub fn remove_readable_backups(&mut self) {
        let Some(r) = &mut self.backups.readable else { return };
        if r.busy {
            return;
        }
        r.busy = true;
        let job = Job::RemoveReadable { name: r.book.clone() };
        if !self.backup_job(job) {
            self.backups.readable = None;
        }
    }

    /// Keep backups (window 07's safe answer, and its Escape).
    pub fn keep_readable_backups(&mut self) {
        if self.backups.readable.as_ref().is_some_and(|r| !r.busy) {
            self.backups.readable = None;
        }
    }

    /// The store's answers about backups (from `handle_reply`).
    /// The backups as the store reads them now (a rebuilt catalog is said once).
    pub fn take_backups_state(&mut self, state: crate::backups::State) {
        // Read earlier than what is shown (a job's answer and a pushed state can cross).
        if state.seq != 0 && state.seq < self.backups.state.seq {
            return;
        }
        // Added to what the start already said (a book set aside, put back, not alone…).
        if state.rebuilt {
            self.notice = Some(match self.notice.take() {
                Some(before) if before.contains(REBUILT) => before,
                Some(before) => format!("{before} {REBUILT}"),
                None => REBUILT.to_owned(),
            });
        }
        self.backups.state = state;
    }

    pub fn backup_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Backups(state) => self.take_backups_state(*state),
            Reply::FolderDone { path, failed } => {
                self.backups.checking = false;
                if let Some(why) = failed {
                    let name = path.as_deref().map(super::state::destination_name).unwrap_or_default();
                    self.notice = Some(format!("Money didn\u{2019}t start copying backups to {name}. {why}"));
                }
            }
            Reply::FolderChecked { path, result } => {
                if let Some(r) = self.backups.review.as_mut().filter(|r| r.path == path) {
                    r.checking = false;
                    r.problem = result.err();
                }
            }
            Reply::ReadableBackups { name, count } => {
                // Asked over the book it is about, not over another opened meanwhile.
                if self.book.as_deref() == Some(name.as_str()) {
                    self.backups.readable = Some(Readable { book: name, count, busy: false, failed: 0 });
                }
            }
            Reply::ReadableRemoved { name, removed, failed } => {
                // A late answer about a book the app has left says nothing over another.
                if self.book.as_deref() != Some(name.as_str()) {
                    return;
                }
                if failed == 0 {
                    self.backups.readable = None;
                } else if let Some(r) = self.backups.readable.as_mut().filter(|r| r.book == name) {
                    r.busy = false;
                    r.failed = failed;
                    r.count = failed;
                }
                if removed > 0 {
                    self.backups.said = Some(if removed == 1 { "Removed 1 readable backup.".to_owned() } else { format!("Removed {removed} readable backups.") });
                }
            }
            _ => {}
        }
    }
}
