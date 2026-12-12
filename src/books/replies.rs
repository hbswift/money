//! What happens when the store answers a book job (`App::handle_reply`, from `poll`).

use super::Busy;
use crate::app::{App, Route};
use crate::model::Data;
use crate::model::book::free_name;
use crate::store::{Job, Reply};

impl App {
    /// Acts on a store reply (from `poll`).
    pub fn handle_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Listed(list) => self.books.list = list,
            Reply::Locked { name, color, touch_id } => {
                self.books.busy = None;
                self.books.delete = None;
                // After "Lock now" only the password opens it, and then the offer of Touch ID
                // is made again, as the first time on this Mac.
                if let Some(id) = self.books.locking_now.take() {
                    self.books.touch_id_asked.retain(|asked| *asked != id);
                }
                self.show_locked(name, color, touch_id);
            }
            Reply::LockRefused { why, writes, .. } => {
                // The book stays open, with why. The timer waits for another save.
                self.books.busy = None;
                self.books.locking_now = None;
                self.books.lock_refused = Some(writes);
                self.notice = Some(why);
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
                match self.books.locked.as_mut().filter(|l| l.name == name) {
                    Some(l) => l.touch_id_note = Some(why),
                    None => self.notice = Some(format!("Touch ID wasn't turned on: {why}.")),
                }
            }
            Reply::Secured { name, security } => self.book_secured(&name, security),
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
                            self.book = None;
                            self.data = Data::new_file();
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
                        self.books.new_book = None;
                        self.books.first = Default::default();
                        self.open_book(name.clone(), data);
                        self.books.created = empty.then_some(name);
                        self.route = Route::Overview;
                    }
                    Err(e) => match &mut self.books.new_book {
                        Some(f) => f.error = Some(e),
                        None => self.books.first.name.error = Some(e),
                    },
                }
            }
            Reply::Inspected { source, result } => {
                if self.books.busy == Some(Busy::Inspecting) {
                    self.books.busy = None;
                }
                let names = self.taken_names();
                if let Some(f) = &mut self.books.new_book
                    && f.source.as_ref() == Some(&source)
                {
                    if let Ok(p) = &result
                        && (f.name.value().is_empty() || f.name.value() == f.suggested)
                    {
                        f.suggested = free_name(&p.suggested, &names);
                        f.name = crate::ui::TextDraft::new(&f.suggested);
                    }
                    // A wrong password for an encrypted file is said under its field.
                    if let Err(super::folder::ReadError::Locked { wrong: true, .. }) = &result {
                        f.file_password.error = Some("That isn't this file's password.".into());
                    }
                    f.preview = Some(result);
                    f.error = None;
                }
            }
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
                        if self.books.note.as_deref() == Some(&name) {
                            self.books.note = None;
                        }
                        if self.book.as_deref() == Some(&name) {
                            // Its file is in the Trash: nothing more of it is saved, and a
                            // chooser still waiting to export it has nothing to export.
                            self.mark_clean();
                            self.books.epoch += 1;
                            self.book = None;
                            self.data = Data::new_file();
                            self.open_next(&name);
                        }
                    }
                    Err(e) => {
                        self.books.delete = None;
                        self.notice = Some(format!("Money couldn't move \u{201c}{name}\u{201d} to the Trash: {e}. Nothing was deleted."));
                    }
                }
            }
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
            None => {
                self.book = None;
                self.data = Data::new_file();
                self.books.first = Default::default();
                self.route = Route::Overview;
            }
        }
    }
}
