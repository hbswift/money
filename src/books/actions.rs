//! What the book commands do, and what happens when the store answers.

use rune::Tx;

use super::{Busy, NewBook, RenameBook, folder};
use crate::ui::PasswordDraft;
use crate::app::App;
use crate::model::book::{check_name, free_name};
use crate::model::{BookColor, BookIcon, Data};
use super::crypt::Secret;
use crate::store::Job;

/// An optional password typed twice (New book, first launch). `Some(None)`: none was typed,
/// so the book is a plain file. `None`: what was typed can't be used (said under its field).
fn optional_password(password: &mut PasswordDraft, again: &mut PasswordDraft) -> Option<Option<Secret>> {
    if password.is_empty() && again.is_empty() {
        return Some(None);
    }
    super::lock::check_new(password, again).map(Some)
}

impl App {
    /// The open book's name ("" on the first-launch screen).
    pub fn book_name(&self) -> &str {
        self.book.as_deref().unwrap_or("")
    }

    /// The open book's colour.
    pub fn book_color(&self) -> BookColor {
        self.data.settings.color
    }

    /// The open book's icon.
    pub fn book_icon(&self) -> BookIcon {
        self.data.settings.icon
    }

    /// Where the open book is saved, if it is.
    pub fn book_path(&self) -> Option<std::path::PathBuf> {
        Some(folder::book_path(self.books.root.as_deref()?, self.book.as_deref()?))
    }

    /// The names a new or renamed book can't take: every listed book's, and the open book's
    /// even when the folder no longer lists it (its file renamed or removed in Finder). The
    /// open book still owns the name until its edits are safe, even if an outside
    /// change prevents it from saving there.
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
        self.books.busy.is_some() || self.receipts.attaching() || self.expenses.form.as_ref().is_some_and(|f| f.files.busy())
    }

    /// [`App::send`] for the books' other modules.
    pub(crate) fn send_job(&mut self, job: Job, busy: Busy) -> bool {
        self.send(job, busy)
    }

    pub(super) fn send(&mut self, job: Job, busy: Busy) -> bool {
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
        if self.receipts.attaching() && self.books.busy.is_none() {
            self.receipts.then_open = Some(name.to_owned());
            return;
        }
        if self.book.as_deref() == Some(name) || self.books_busy() {
            return;
        }
        self.send(Job::Open { name: name.to_owned() }, Busy::Opening(name.to_owned()));
    }

    /// Makes `name` (holding `data`) the open book. The previous book's view state goes; the
    /// screen, the sidebar and the projection horizon stay.
    pub fn open_book(&mut self, name: String, data: Data) {
        crate::ui::plot::clear_cache();
        // Whatever book was locked on screen is left; the store says what this one's lock is.
        self.books.locked = None;
        self.books.newer = None;
        // The question about one book's readable backups isn't asked over another's.
        self.backups.readable = None;
        self.backups.said = None;
        self.books.security = None;
        self.books.idle_due = false;
        self.books.lock_refused = None;
        self.books.password_form = None;
        self.books.touch_id_offer = None;
        self.pay = Default::default();
        self.retirement = Default::default();
        // A refresh under way was for the book being left: its answers are dropped.
        self.stop_refresh();
        self.prices = Default::default();
        self.receipts = Default::default();
        let horizon = self.projections.horizon;
        let real_books = std::mem::take(&mut self.projections.real_books);
        self.data = data;
        self.book = Some(name);
        self.overview = Default::default();
        self.networth = Default::default();
        self.expenses = Default::default();
        self.cashflow = Default::default();
        self.goto = Default::default();
        self.csv = Default::default();
        self.import.reset_all();
        self.projections = Default::default();
        self.set_projection_horizon(horizon);
        self.projections.real_books = real_books;
        self.settings = Default::default();
        self.books.switcher_open = false;
        self.books.created = None;
        self.books.exported = None;
        self.books.unopenable.clear();
        self.books.epoch += 1;
        self.mark_clean();
        self.due_check_pending = false;
        self.run_due_schedules();
        self.recompute_import_draft();
    }

    /// No book is on screen any more (it was deleted, or couldn't be opened): nothing of it
    /// is left to see or to act on. Its lock and lock screen, its dialogs and drafts, its
    /// price refresh and every screen's state go, as when another book opens.
    pub fn leave_book(&mut self) {
        // Which books already failed to open is about the folder, not this book.
        let unopenable = std::mem::take(&mut self.books.unopenable);
        self.open_book(String::new(), Data::new_file());
        self.books.unopenable = unopenable;
        self.book = None;
        self.books.locked = None;
    }

    /// No book is left at all: the first-launch screen, exactly as a new install shows it
    /// (its form untouched, no dialog, no note about a book that is gone).
    pub fn show_first_launch(&mut self) {
        self.leave_book();
        self.books.rename = None;
        self.books.delete = None;
        self.books.new_book = None;
        self.books.note = None;
        self.books.created = None;
        self.books.first = Default::default();
        self.books.unopenable.clear();
        self.route = crate::shell::first_route();
    }

    // ---- New book ----

    /// File › New Book…: the New book dialog, starting empty.
    pub fn open_new_book(&mut self) {
        if self.folder_read_only() { return; }
        self.books.switcher_open = false;
        let names = self.taken_names();
        let used: Vec<BookColor> = self.books.list.iter().filter_map(|b| b.color()).collect();
        self.books.new_book = Some(NewBook::new(&free_name("New book", &names), BookColor::suggest(&used)));
    }

    /// The New book dialog's button: checks the name (and the password, if one was typed),
    /// then makes the empty book on the store's thread. The dialog stays open until it's made.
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
        let (color, icon) = (f.color, f.icon);
        let Some(password) = optional_password(&mut f.password, &mut f.again) else { return };
        let mut data = Data::new_file();
        data.settings.color = color;
        data.settings.icon = icon;
        if !self.send(Job::Create { name: name.clone(), data: Box::new(data.clone()), password }, Busy::Creating(name.clone())) {
            // No folder to save in (scenes): the book exists only in memory.
            self.books.new_book = None;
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
        // As in New book: optional, typed twice; with one the first book's file is encrypted.
        let Some(password) = optional_password(&mut first.password, &mut first.again) else { return };
        let mut data = Data::new_file();
        data.settings.color = first.color;
        data.settings.icon = first.icon;
        if !self.send(Job::Create { name: name.clone(), data: Box::new(data.clone()), password }, Busy::Creating(name.clone())) {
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

    pub(crate) fn renamed(&mut self, from: &str, to: &str) {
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
        // This Mac's Today's money choice is the book's, whatever it is called.
        for b in &mut self.projections.real_books {
            if b.eq_ignore_ascii_case(from) {
                *b = to.to_owned();
            }
        }
        self.forget_book_choices(to);
        if let Some(id) = self.books.pending_readable.remove(from) {
            self.books.pending_readable.insert(to.to_owned(), id);
            self.remember_view_now();
        }
        if self.books.touch_id_asked_plain.remove(from) {
            self.books.touch_id_asked_plain.insert(to.to_owned());
            self.remember_view_now();
        }
    }

    /// A new book at a reused name gets its own choices, including after an import.
    pub(super) fn forget_book_choices(&mut self, name: &str) {
        let pending = self.books.pending_readable.remove(name);
        if self.books.touch_id_asked_plain.remove(name) || pending.is_some() {
            self.remember_view_now();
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

    /// Settings' "Export a copy": the system's Save dialog, then a copy written there.
    pub fn export_copy(&mut self, tx: &mut Tx) {
        // A newer Money's book: the copy is the file's own bytes, never a document this build
        // read (which may have dropped what it doesn't know).
        self.finish_forecast_inputs();
        if self.read_only() {
            self.export_raw(tx);
            return;
        }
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

    /// The migration note's close button: gone for good.
    pub fn dismiss_book_note(&mut self) {
        self.books.note = None;
    }
}
