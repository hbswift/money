//! What the book commands do, and what happens when the store answers.

use rune::Tx;

use super::{Busy, NewBook, RenameBook, folder};
use crate::app::{App, Route};
use crate::model::book::{check_name, free_name};
use crate::model::{BookColor, Data};
use super::crypt::Secret;
use crate::store::{Job, Reply};

impl App {
    /// The open book's name ("" on the first-launch screen).
    pub fn book_name(&self) -> &str {
        self.book.as_deref().unwrap_or("")
    }

    /// The open book's colour.
    pub fn book_color(&self) -> BookColor {
        self.data.settings.color
    }

    /// Where the open book is saved, if it is.
    pub fn book_path(&self) -> Option<std::path::PathBuf> {
        Some(folder::book_path(self.books.root.as_deref()?, self.book.as_deref()?))
    }

    /// The names a new or renamed book can't take: every listed book's, and the open book's
    /// even when the folder no longer lists it (its file renamed or removed in Finder). The
    /// open book still saves under its name, so giving that name to another book would have
    /// the next save write over it.
    pub fn taken_names(&self) -> Vec<String> {
        let mut names = self.books.names();
        if let Some(open) = &self.book
            && !names.iter().any(|n| n.to_lowercase() == open.to_lowercase())
        {
            names.push(open.clone());
        }
        names
    }

    /// Whether a book operation is waiting for the store.
    pub fn books_busy(&self) -> bool {
        self.books.busy.is_some()
    }

    /// [`App::send`] for the books' other modules.
    pub(super) fn send_job(&mut self, job: Job, busy: Busy) -> bool {
        self.send(job, busy)
    }

    fn send(&mut self, job: Job, busy: Busy) -> bool {
        // Hand over the open book's unsaved edits first: the store writes them before the job.
        // If the last save failed, what's on disk is behind what's here: hand it over again.
        self.resave_after_failure();
        self.send_save();
        match &self.store {
            Some(store) => {
                store.run(job);
                self.books.busy = Some(busy);
                true
            }
            None => false,
        }
    }

    /// Opens or closes the book switcher. Opening it reads the folder again (on the store's
    /// thread), so books added in Finder show up.
    pub fn toggle_switcher(&mut self) {
        self.books.switcher_open = !self.books.switcher_open;
        if self.books.switcher_open {
            self.refresh_books();
        }
    }

    /// Asks the store for the folder's books.
    pub fn refresh_books(&mut self) {
        if let Some(store) = &self.store {
            store.run(Job::List);
        }
    }

    /// Switches to the book `name`: the open one is saved first, then the other opened.
    pub fn switch_book(&mut self, name: &str) {
        self.books.switcher_open = false;
        if self.book.as_deref() == Some(name) || self.books_busy() {
            return;
        }
        self.send(Job::Open { name: name.to_owned() }, Busy::Opening(name.to_owned()));
    }

    /// Makes `name` (holding `data`) the open book. The previous book's view state goes; the
    /// screen, the sidebar and the projection horizon stay.
    pub fn open_book(&mut self, name: String, data: Data) {
        // Whatever book was locked on screen is left; the store says what this one's lock is.
        self.books.locked = None;
        self.books.security = None;
        self.books.password_form = None;
        self.books.touch_id_offer = None;
        self.pay = Default::default();
        self.retirement = Default::default();
        // A refresh under way was for the book being left: its answers are dropped.
        self.stop_refresh();
        self.prices = Default::default();
        let horizon = self.projections.horizon;
        self.data = data;
        self.book = Some(name);
        self.overview = Default::default();
        self.networth = Default::default();
        self.expenses = Default::default();
        self.projections = Default::default();
        self.set_projection_horizon(horizon);
        self.settings = crate::settings::Ui::new(&self.data);
        self.books.switcher_open = false;
        self.books.created = None;
        self.books.exported = None;
        self.books.unopenable.clear();
        self.books.epoch += 1;
        self.mark_clean();
    }

    // ---- New book ----

    /// File › New Book…: the New book dialog, starting empty.
    pub fn open_new_book(&mut self) {
        self.books.switcher_open = false;
        let names = self.taken_names();
        let used: Vec<BookColor> = self.books.list.iter().filter_map(|b| b.summary.as_ref().ok().map(|s| s.color)).collect();
        self.books.new_book = Some(NewBook::new(&free_name("New book", &names), BookColor::suggest(&used)));
    }

    /// File › Import a Money File…: the New book dialog on "A Money file", with the file chooser
    /// open.
    pub fn open_import(&mut self, tx: &mut Tx) {
        self.open_new_book();
        if let Some(f) = &mut self.books.new_book {
            f.from_file = true;
        }
        self.choose_import_file(tx);
    }

    /// Asks for a file to import (the system's Open dialog).
    pub fn choose_import_file(&mut self, tx: &mut Tx) {
        super::chooser::open_money_file(tx, |s: &mut App, picked: Option<std::path::PathBuf>| {
            if let Some(path) = picked {
                s.inspect_import(path);
            }
        });
    }

    /// Reads a chosen file for the preview, creating nothing.
    pub fn inspect_import(&mut self, source: std::path::PathBuf) {
        let Some(f) = &mut self.books.new_book else { return };
        f.from_file = true;
        if f.source.as_ref() != Some(&source) {
            // Another file: the password typed for the last one isn't this one's.
            f.file_password.clear();
        }
        f.source = Some(source.clone());
        f.preview = None;
        f.error = None;
        if let Some(store) = &self.store {
            let password = (!f.file_password.is_empty()).then(|| Secret::new(f.file_password.text()));
            store.run(Job::Inspect { source, password });
            // Reading a file is nothing to wait for if something weightier is already under way.
            if self.books.busy.is_none() {
                self.books.busy = Some(Busy::Inspecting);
            }
        }
    }

    /// The New book dialog's button: checks the name, then makes the book (empty, or from the
    /// chosen file) on the store's thread. The dialog stays open until it's made.
    /// Reads the encrypted file chosen for import with the password typed for it.
    pub fn read_locked_import(&mut self) {
        let Some(f) = &mut self.books.new_book else { return };
        if f.file_password.is_empty() {
            f.file_password.error = Some("Enter the file's password.".into());
            return;
        }
        if let Some(source) = f.source.clone() {
            self.inspect_import(source);
        }
    }

    pub fn submit_new_book(&mut self) {
        if self.books_busy() {
            return;
        }
        let names = self.taken_names();
        let Some(f) = &mut self.books.new_book else { return };
        let name = match check_name(f.name.value(), &names, None) {
            Ok(n) => n,
            Err(e) => {
                f.name.error = Some(e.to_string());
                return;
            }
        };
        f.name.error = None;
        let color = f.color;
        let job = if f.from_file {
            match (&f.source, f.importable()) {
                (Some(source), true) => {
                    let password = (!f.file_password.is_empty()).then(|| Secret::new(f.file_password.text()));
                    Job::Import { name: name.clone(), color, source: source.clone(), password }
                }
                _ => {
                    f.error = Some("Choose a Money file to import first.".into());
                    return;
                }
            }
        } else {
            // A password is optional: left empty, the book is a plain file as before.
            let password = if f.password.is_empty() && f.again.is_empty() {
                None
            } else {
                match super::lock::check_new(&mut f.password, &mut f.again) {
                    Some(p) => Some(p),
                    None => return,
                }
            };
            let mut data = Data::new_file();
            data.settings.color = color;
            Job::Create { name: name.clone(), data: Box::new(data), password }
        };
        if !self.send(job, Busy::Creating(name.clone())) {
            // No folder to save in (scenes): the book exists only in memory.
            self.books.new_book = None;
            let mut data = Data::new_file();
            data.settings.color = color;
            self.open_book(name, data);
        }
    }

    /// The first-launch screen's "Create book".
    pub fn create_first_book(&mut self) {
        if self.books_busy() {
            return;
        }
        let names = self.taken_names();
        let first = &mut self.books.first;
        let name = match check_name(first.name.value(), &names, None) {
            Ok(n) => n,
            Err(e) => {
                first.name.error = Some(e.to_string());
                return;
            }
        };
        first.name.error = None;
        let mut data = Data::new_file();
        data.settings.color = first.color;
        if !self.send(Job::Create { name: name.clone(), data: Box::new(data.clone()), password: None }, Busy::Creating(name.clone())) {
            self.open_book(name, data);
        }
    }

    // ---- Rename ----

    pub fn open_rename_book(&mut self, name: &str) {
        self.books.switcher_open = false;
        self.books.rename = Some(RenameBook::new(name));
    }

    pub fn submit_rename_book(&mut self) {
        if self.books_busy() {
            return;
        }
        let names = self.taken_names();
        let Some(r) = &mut self.books.rename else { return };
        let to = match check_name(r.name.value(), &names, Some(&r.book)) {
            Ok(n) => n,
            Err(e) => {
                r.name.error = Some(e.to_string());
                return;
            }
        };
        let from = r.book.clone();
        if to == from {
            self.books.rename = None;
            return;
        }
        if !self.send(Job::Rename { from: from.clone(), to: to.clone() }, Busy::Renaming { from: from.clone(), to: to.clone() }) {
            self.books.rename = None;
            self.renamed(&from, &to);
        }
    }

    fn renamed(&mut self, from: &str, to: &str) {
        if self.book.as_deref() == Some(from) {
            self.book = Some(to.to_owned());
            self.books.epoch += 1;
        }
        if self.books.note.as_deref() == Some(from) {
            self.books.note = Some(to.to_owned());
        }
        if self.books.created.as_deref() == Some(from) {
            self.books.created = Some(to.to_owned());
        }
        for b in &mut self.books.list {
            if b.name == from {
                b.name = to.to_owned();
            }
        }
    }

    // ---- Delete ----

    pub fn open_delete_book(&mut self, name: &str) {
        self.books.switcher_open = false;
        self.books.delete = Some(name.to_owned());
    }

    /// Moves the book's file to the Trash (on the store's thread).
    pub fn confirm_delete_book(&mut self) {
        if self.books_busy() {
            return;
        }
        let Some(name) = self.books.delete.clone() else { return };
        self.send(Job::Trash { name: name.clone() }, Busy::Trashing(name));
    }

    /// The book that opens after `gone` is deleted: the first other one by name.
    pub fn next_book_after(&self, gone: &str) -> Option<String> {
        self.books.list.iter().map(|b| b.name.clone()).find(|n| n != gone && !self.books.unopenable.contains(n))
    }

    // ---- Export ----

    /// Settings' "Export a copy…": the system's Save dialog, then a copy written there.
    pub fn export_copy(&mut self, tx: &mut Tx) {
        let book = self.book_name().to_owned();
        let epoch = self.books.epoch;
        let suggested = folder::file_name(&book);
        super::chooser::save_money_file(tx, &suggested, move |s: &mut App, picked: Option<std::path::PathBuf>| {
            let Some(dest) = picked else { return };
            // The chooser can stay up while the window is used: only export the book it was
            // opened for (not one opened, renamed or made under that name since), and not in
            // the middle of another book operation.
            if s.books.epoch != epoch || s.book.is_none() {
                s.books.exported =
                    Some(Err(format!("The open book changed while the Save dialog for \u{201c}{book}\u{201d} was up, so no copy was made. Export again from the book you want.")));
                return;
            }
            if s.books_busy() {
                s.books.exported = Some(Err("Money was in the middle of another book operation, so no copy was made. Export again.".into()));
                return;
            }
            let data = Box::new(s.data.clone());
            if !s.send(Job::Export { book: book.clone(), data, dest }, Busy::Exporting) {
                s.books.exported = Some(Err("Changes aren't being saved in this session, so there's no file to copy.".into()));
            }
        });
    }

    // ---- The store's answers ----

    /// Acts on a store reply (from `poll`).
    pub fn handle_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Listed(list) => self.books.list = list,
            Reply::Locked { name, color, touch_id } => {
                self.books.busy = None;
                self.books.delete = None;
                self.show_locked(name, color, touch_id);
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

    /// The migration note's close button: gone for good.
    pub fn dismiss_book_note(&mut self) {
        self.books.note = None;
    }
}
