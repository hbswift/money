//! What happens when the store answers a book job (`App::handle_reply`, from `poll`).

use super::Busy;
use crate::app::{App, Route};
use crate::store::{Job, Reply};

impl App {
    /// Acts on a store reply (from `poll`).
    pub fn handle_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Listed(list) => self.books.list = list,
            Reply::WindowsCleared(guard) => {
                if self.books.clearing_windows == Some(guard) {
                    self.books.clearing_windows = None;
                }
            }
            Reply::Locked { name, color, icon, touch_id } => {
                self.books.busy = None;
                self.books.delete = None;
                // A Rename dialog left open goes too: renaming under the lock screen would
                // leave it asking for the book by its old name.
                self.books.rename = None;
                // The lock screen the app started on asks for the fingerprint itself, once:
                // a book locked while the app is open (Lock now, its time up) waits for a
                // press, or it would ask the moment it was locked.
                let at_launch = !self.books.system_lock && self.books.locked.as_ref().is_some_and(|l| l.at_launch && l.name == name);
                self.show_locked(name, color, icon, touch_id);
                if at_launch && touch_id {
                    self.log.line("touch-id", "the app started on a locked book a fingerprint opens: asking for one");
                    self.unlock_with_touch_id();
                }
            }
            // The book stays open, with why.
            Reply::LockRefused { why, writes, .. } => self.lock_was_refused(why, writes),
            Reply::KeyKept { name, why } => {
                self.notice = Some(format!(
                    "\u{201c}{name}\u{201d} is locked here, but Money couldn't remove its key from the Keychain ({why}). Until the time it was unlocked for is up, it may open without its password the next time Money is opened."
                ));
            }
            Reply::WrongPassword { name } => {
                self.books.busy = None;
                if let Some(l) = self.books.locked.as_mut().filter(|l| l.name == name) {
                    // Said under the field: no counter, no lock-out, nothing renamed.
                    l.password.error = Some("That isn't this book's password.".into());
                }
            }
            Reply::TouchIdFailed { name, why } => {
                self.books.busy = None;
                if let Some(l) = self.books.locked.as_mut().filter(|l| l.name == name) {
                    l.touch_id_note = Some(why);
                }
            }
            Reply::TouchIdSet { name, on, result } => {
                if self.books.busy == Some(Busy::TouchId(name.clone())) {
                    self.books.busy = None;
                }
                // Why it wasn't turned on is said once, above every screen (the offer isn't
                // made again; Settings has the switch).
                match (on, result) {
                    (true, Err(why)) => self.notice = Some(format!("Touch ID wasn't turned on for \u{201c}{name}\u{201d}: {why}.")),
                    (false, Err(why)) => self.notice = Some(format!("Touch ID wasn't turned off for \u{201c}{name}\u{201d}: {why}.")),
                    _ => {}
                }
            }
            Reply::Secured { name, mut security, policy } => {
                // An open already under way can return the previous duration, even
                // zero. Apply the latest choice without moving the activity time.
                if policy != self.books.lock_after && let Some(s) = &mut security {
                    s.window = self.books.lock_after.seconds();
                }
                self.book_secured(&name, security);
            }
            Reply::PasswordSet { name, result } => {
                self.books.busy = None;
                match (result, &mut self.books.password_form) {
                    (Ok(_), _) => self.books.password_form = None,
                    (Err(None), Some(f)) => f.current.error = Some("That isn't this book's password.".into()),
                    (Err(Some(why)), Some(f)) => f.error = Some(format!("The password of \u{201c}{name}\u{201d} wasn't changed: {why}.")),
                    (Err(_), None) => {}
                }
            }
            Reply::Opened { name, result } => {
                self.books.busy = None;
                match result {
                    Ok(data) => {
                        self.books.delete = None;
                        self.open_book(name, data);
                    }
                    Err(notice) => {
                        self.notice = Some(notice);
                        // A locked book that turned out damaged was set aside: leave it.
                        if self.books.locked.as_ref().is_some_and(|l| l.name == name) {
                            self.books.locked = None;
                            self.leave_book();
                        }
                        if self.book.is_none() {
                            // Opening the next book after a delete failed: try the one after, and
                            // not this one again (the folder's list still has it).
                            self.books.unopenable.push(name.clone());
                            self.open_next(&name);
                        }
                    }
                }
            }
            Reply::Created { name, result } => {
                self.books.busy = None;
                match result {
                    Ok(data) => {
                        let empty = crate::model::BookSummary::of(&data).is_empty();
                        // A backup restored under another name than its preview said (a book
                        // took that one meanwhile) says so.
                        if self.books.import.as_ref().is_some_and(|f| f.backup.is_some() && f.name != name) {
                            self.notice = Some(format!("Imported as {name}."));
                        }
                        self.backups.recovery_back = false;
                        self.backups.recovery = false;
                        self.books.new_book = None;
                        self.books.import = None;
                        self.books.first = Default::default();
                        self.open_book(name.clone(), data);
                        self.forget_plain_offer(&name);
                        self.books.created = empty.then_some(name);
                        self.route = Route::Overview;
                    }
                    Err(e) if self.books.import.as_ref().is_some_and(|f| f.backup.is_some()) => self.backup_import_failed(e),
                    Err(e) => match (&mut self.books.import, &mut self.books.new_book) {
                        (Some(f), _) => f.error = Some(e),
                        (None, Some(f)) => f.error = Some(e),
                        (None, None) => self.books.first.name.error = Some(e),
                    },
                }
            }
            Reply::Inspected { source, result } => self.import_inspected(source, result),
            Reply::Renamed { from, to, result } => {
                self.books.busy = None;
                match result {
                    Ok(()) => {
                        self.books.rename = None;
                        self.renamed(&from, &to);
                    }
                    Err(e) => {
                        if let Some(r) = &mut self.books.rename {
                            r.name.error = Some(e);
                        }
                    }
                }
            }
            Reply::Trashed { name, result } => {
                self.books.busy = None;
                match result {
                    Ok(_) => {
                        self.books.delete = None;
                        self.books.list.retain(|b| b.name != name);
                        // A later book given this name starts with Today's money off.
                        self.projections.real_books.retain(|b| !b.eq_ignore_ascii_case(&name));
                        if self.books.note.as_deref() == Some(&name) {
                            self.books.note = None;
                        }
                        if self.book.as_deref() == Some(&name) {
                            // Its file is in the Trash: nothing more of it is saved, and a
                            // chooser still waiting to export it has nothing to export.
                            self.mark_clean();
                            self.books.epoch += 1;
                            self.leave_book();
                            self.open_next(&name);
                        }
                        self.forget_plain_offer(&name);
                    }
                    Err(e) => {
                        self.books.delete = None;
                        self.notice = Some(format!("Money couldn't move \u{201c}{name}\u{201d} to the Trash: {e}. Nothing was deleted."));
                    }
                }
            }
            Reply::Newer { name, color, icon } => {
                self.books.busy = None;
                self.show_newer(name, color, icon);
            }
            reply @ (Reply::Backups(_) | Reply::FolderChecked { .. } | Reply::FolderDone { .. } | Reply::ReadableBackups { .. } | Reply::ReadableRemoved { .. }) => self.backup_reply(reply),
            Reply::CsvWritten { dest, rows, result } => self.csv_written(dest, rows, result),
            Reply::Exported { dest, result } => {
                // Only its own: an export finishing mustn't end the wait for another job.
                if self.books.busy == Some(Busy::Exporting) {
                    self.books.busy = None;
                }
                self.books.exported = Some(result.map(|()| dest.display().to_string()));
            }
        }
    }

    /// After the open book went (or failed to open), opens the next book, or shows the
    /// first-launch screen when none is left.
    fn open_next(&mut self, after: &str) {
        self.books.list.retain(|b| b.name != after);
        match self.next_book_after(after) {
            Some(next) => {
                self.send(Job::Open { name: next.clone() }, Busy::Opening(next));
            }
            None => self.show_first_launch(),
        }
    }
}
