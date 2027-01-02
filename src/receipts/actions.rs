//! What attaching, looking for, renaming and removing receipts do, and what happens when the
//! store answers. Files are only read and written on the store's thread; these send jobs.

use std::path::PathBuf;
use std::sync::Arc;

use rune::{ClipboardContent, FileDialogOptions, Tx};

use super::files::{FilesDraft, Then};
use super::{Adding, Target};
use crate::app::App;
use crate::books::receipts::{Lost, checksum};
use crate::model::attachments::{Attachment, FileKind, MAX_BYTES, Refused, tidy_name};
use crate::model::{AttachmentId, BillId};
use crate::store::{Job, Picked, PickedFile, Refile, Reply};

const NOT_SAVING: &str = "Changes aren\u{2019}t being saved in this session, so nothing can be attached.";

impl App {
    fn receipt_store(&self, job: Job) -> bool {
        self.store.as_ref().map(|s| s.run(job)).is_some()
    }

    fn files_draft(&mut self) -> Option<&mut FilesDraft> {
        self.expenses.form.as_mut().map(|f| &mut f.files)
    }

    // ---- Looking for the book's files ----

    /// Sees which of the book's receipts are there: when it opens, when the Receipts tab does,
    /// when the window gets the focus. Files put back in Finder show again through this.
    pub fn look_for_receipts(&mut self) {
        if self.book.is_none() || self.books.locked.is_some() {
            return;
        }
        let files: Vec<(String, u64)> = self.data.attachments().filter_map(|(_, a)| Some((a.stored_name()?, a.stored_size()))).collect();
        // (In a book with a password a readable file counts even when no bill lists it.)
        if !files.is_empty() || self.security().is_some() {
            self.receipt_store(Job::LookReceipts { book: self.book_name().to_owned(), files });
        }
    }

    /// Why `a` can't be shown, if it can't.
    pub fn receipt_lost(&self, a: &Attachment) -> Option<Lost> {
        match a.stored_name() {
            Some(name) => self.receipts.lost.get(&name).copied(),
            None => Some(Lost::Missing),
        }
    }

    fn receipts_looked(&mut self, mut lost: std::collections::HashMap<String, Lost>, readable: bool) {
        let ui = &mut self.receipts;
        // A picture drawn before its file went doesn't stand for it.
        lost.iter().filter(|(n, why)| ui.lost.get(*n) != Some(why)).for_each(|(n, _)| ui.previews.forget(n));
        let back: Vec<String> = ui.lost.keys().filter(|n| !lost.contains_key(*n)).cloned().collect();
        for name in back {
            if ui.lost[&name] == Lost::Damaged {
                // The size is right and its bytes weren't: only reading it again tells.
                lost.insert(name.clone(), Lost::Damaged);
                if let Some(a) = self.data.attachments().map(|(_, a)| a).find(|a| a.stored_name().as_deref() == Some(&name)).cloned()
                    && let Some(store) = &self.store
                {
                    store.run(Job::ReadReceipt { book: self.book.clone().unwrap_or_default(), file: Box::new(a) });
                }
            }
            ui.previews.forget(&name);
        }
        ui.lost = lost;
        ui.revision += 1;
        // A book with a password keeps no readable receipt: one that came back is encrypted now,
        // or once what is being typed is done with (the book is saved with it).
        self.receipts.unprotected = readable;
        self.protect_when_possible();
    }

    fn protect_when_possible(&mut self) {
        if self.receipts.unprotected && !self.read_only() && !crate::menu::dialog_open(self) && !self.books_busy() && self.security().is_some() {
            self.receipts.unprotected = false;
            self.protect_receipts();
        }
    }

    fn protect_receipts(&mut self) {
        let (name, data) = (self.book_name().to_owned(), Box::new(self.data.clone()));
        self.send_job(Job::ProtectReceipts { name: name.clone(), data }, crate::books::Busy::Securing(name));
    }

    // ---- Adding files ----

    /// Attach file: the system's Open dialog, several at once.
    pub fn choose_receipts(&mut self, to: Target, tx: &mut Tx) {
        let mut options = FileDialogOptions::new().filter("Receipts", &["pdf", "png", "jpg", "jpeg", "heic", "heif"]).confirm_label("Attach");
        options.title = "Attach receipts".into();
        let epoch = self.books.epoch;
        tx.open_files(options, move |s: &mut App, result, _: &mut Tx| {
            if s.books.epoch != epoch {
                return;
            }
            match result {
                Ok(Some(paths)) => s.add_receipt_paths(to, paths),
                Ok(None) => {}
                Err(e) => {
                    s.log.line("chooser", format!("the dialog for receipts couldn't be shown ({e})"));
                    s.receipt_problem(to, "The file dialog couldn\u{2019}t open. Try again.".into());
                }
            }
        });
    }

    fn receipt_problem(&mut self, to: Target, why: String) {
        match to {
            Target::Form => {
                self.receipts.reveal_form = true;
                if let Some(d) = self.files_draft() {
                    d.problems.push(why);
                }
            }
            Target::Bill(_) => self.receipts.problem = Some(why),
        }
    }

    /// Files chosen or dropped: read off this thread, then on the bill or refused with why.
    pub fn add_receipt_paths(&mut self, to: Target, paths: Vec<PathBuf>) {
        if paths.is_empty() || self.read_only() {
            return;
        }
        let request = next_request();
        self.receipts.problem = None;
        self.receipts.said = None;
        if let (Target::Form, Some(d)) = (to, self.files_draft()) {
            d.problems.clear();
            d.reading.push(request);
        }
        if self.receipt_store(Job::ReadFiles { request, paths }) {
            self.receipts.targets.insert(request, to);
            return;
        }
        if let (Target::Form, Some(d)) = (to, self.files_draft()) {
            d.reading.clear();
        }
        self.receipt_problem(to, NOT_SAVING.into());
    }

    /// A paste in the bill form: files, or a picture. `in_field`: a text field has the focus,
    /// and what it can take as text stays text. Whether it was taken.
    pub fn paste_receipts(&mut self, content: &ClipboardContent, in_field: bool) -> bool {
        if self.read_only() || self.expenses.form.is_none() {
            return false;
        }
        if !content.files().is_empty() {
            self.add_receipt_paths(Target::Form, content.files().to_vec());
            return true;
        }
        let Some(image) = content.image() else { return false };
        // A cell copied from a spreadsheet comes as a picture too; a picture from a web page
        // comes with its address.
        let text = content.text().trim();
        if in_field && !text.is_empty() && !text.starts_with("http") {
            return false;
        }
        let bytes: Arc<[u8]> = image.png().into();
        let Some(d) = self.files_draft() else { return false };
        d.problems.clear();
        let name = d.free_name("Screenshot", FileKind::Png);
        let picked = if bytes.len() as u64 > MAX_BYTES { Err(Refused::TooLarge) } else { Ok(Picked { kind: FileKind::Png, sha256: checksum(&bytes), bytes }) };
        d.add(&name, picked);
        self.receipts.reveal_form = true;
        true
    }

    fn files_read(&mut self, request: u64, files: Vec<PickedFile>) {
        let Some(to) = self.receipts.targets.remove(&request) else { return };
        let locking = self.about_to_lock();
        match to {
            Target::Form => {
                let Some(d) = self.files_draft().filter(|d| d.reading.contains(&request)) else { return };
                d.reading.retain(|r| *r != request);
                for f in files {
                    d.add(&f.name, f.result);
                }
                // (Not while a Save goes on by itself: the form is about to close.)
                let reveal = d.then.is_none() || !d.problems.is_empty();
                // A Save was waiting for them. Something refused stops it: the person looks. (Not when
                // the book is about to lock: what was typed is saved, and what wasn't is said.)
                if d.then.is_some() && !d.problems.is_empty() {
                    if locking {
                        // (Seen on the lock screen, so no file is named.)
                        self.notice = Some(format!("A bill was saved as the book had to lock. {} couldn\u{2019}t be attached to it.", crate::model::book::plural(d.problems.len(), "file")));
                    } else {
                        d.then = None;
                    }
                }
                self.receipts.reveal_form |= reveal;
                self.go_on_saving();
            }
            Target::Bill(bill) => {
                let mut d = self.data.bill(bill).map(FilesDraft::of).unwrap_or_default();
                for f in files {
                    d.add(&f.name, f.result);
                }
                // (Of files for another bill, refused a moment ago, it is still to be read.)
                if !d.problems.is_empty() {
                    self.receipts.problem = Some(d.problems.join(" "));
                }
                let waiting = d.waiting();
                if waiting.is_empty() {
                    return;
                }
                let request = next_request();
                self.receipts.adding.push(Adding { request, bill, draft: d });
                self.receipt_store(Job::AddReceipts { book: self.book_name().to_owned(), request, files: waiting });
            }
        }
    }

    // ---- Saving the form ----

    /// Before the bill form is saved: whether its files are all in the book's folder. If not,
    /// has them written, and the save goes on by itself when they are.
    pub fn form_files_ready(&mut self, stay: bool) -> bool {
        let book = self.book_name().to_owned();
        let request = next_request();
        let Some(d) = self.files_draft() else { return false };
        if d.writing.is_some() {
            return false;
        }
        if !d.reading.is_empty() {
            d.then = Some(Then { stay });
            return false;
        }
        let files = d.waiting();
        if files.is_empty() {
            d.then = None;
            return true;
        }
        d.problems.clear();
        d.writing = Some(request);
        d.then = Some(Then { stay });
        if !self.receipt_store(Job::AddReceipts { book, request, files }) {
            self.form_files_failed(NOT_SAVING.into());
        }
        false
    }

    fn about_to_lock(&self) -> bool {
        self.security().is_some() && (self.books.system_lock || self.books.idle_due)
    }

    fn form_files_failed(&mut self, why: String) {
        // The book is about to lock, and the form with it: the bill is saved as it was typed,
        // without the files that couldn't be.
        if self.about_to_lock() {
            if let Some(d) = self.files_draft() {
                d.writing = None;
                d.then = None;
                d.drop_waiting();
            }
            self.notice = Some(format!("The book had to lock, and the receipts just attached to a bill couldn\u{2019}t be saved with it. {why}"));
            if self.save_bill_form(false, None).is_some() {
                return;
            }
        }
        self.receipts.reveal_form = true;
        if let Some(d) = self.files_draft() {
            d.writing = None;
            d.then = None;
            d.problems.push(why);
        }
    }

    fn go_on_saving(&mut self) {
        let Some(then) = self.files_draft().and_then(|d| if d.writing.is_none() { d.then.take() } else { None }) else { return };
        if self.save_bill_form(then.stay, None).is_some() && then.stay {
            // (`poll` has the handle that moves the focus.)
            self.receipts.focus_form = true;
        }
    }

    fn receipts_added(&mut self, book: String, request: u64, result: Result<Vec<crate::books::receipts::Stored>, String>) {
        if let Some(at) = self.receipts.adding.iter().position(|a| a.request == request) {
            let adding = self.receipts.adding.swap_remove(at);
            return self.receipts_attached(adding, result);
        }
        let today = self.today;
        match self.files_draft().filter(|d| d.writing == Some(request)) {
            Some(d) => match result {
                Ok(stored) => {
                    d.writing = None;
                    let unwanted = d.written(stored, today);
                    self.drop_receipts(unwanted);
                    self.go_on_saving();
                }
                Err(why) => self.form_files_failed(why),
            },
            // The form has gone, or the book has: nothing lists what was written.
            None => self.drop_receipts_of(book, result.into_iter().flatten().map(|s| s.name).collect()),
        }
    }

    fn receipts_attached(&mut self, mut a: Adding, result: Result<Vec<crate::books::receipts::Stored>, String>) {
        match result {
            Ok(stored) if self.data.bill(a.bill).is_some() && !self.read_only() && !self.changing_book() => {
                let n = stored.len();
                let names: Vec<String> = stored.iter().map(|s| s.name.clone()).collect();
                a.draft.written(stored, self.today);
                // Added to what the bill has now: another attach may have finished meanwhile.
                let new: Vec<_> = a.draft.entries().into_iter().filter(|e| e.stored_name().is_some_and(|n| names.contains(&n))).collect();
                let added = self.edit(|d| {
                    let files = d.bill(a.bill).map(|b| b.files.clone()).unwrap_or_default();
                    let new = new.into_iter().filter(|n| !files.iter().any(|f| f.sha256 == n.sha256)).collect::<Vec<_>>();
                    d.set_bill_files(a.bill, files.into_iter().chain(new).collect());
                    d.bill(a.bill).map(|b| b.files.iter().filter(|f| f.stored_name().is_some_and(|n| names.contains(&n))).cloned().collect::<Vec<_>>()).unwrap_or_default()
                });
                let twice = names.into_iter().filter(|n| !added.iter().any(|a| a.stored_name().as_ref() == Some(n))).collect();
                self.drop_receipts(twice);
                // The form open on this bill has its files from before.
                if let Some(f) = self.expenses.form.as_mut().filter(|f| f.editing == Some(a.bill)) {
                    f.files.arrived(&added);
                }
                let payee = self.data.bill(a.bill).map(|b| b.payee.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| "the bill".into());
                self.receipts.said = Some(format!("Attached {} to {payee}.", crate::model::book::plural(n, "file")));
                self.look_for_receipts();
            }
            Ok(stored) => {
                self.drop_receipts(stored.into_iter().map(|s| s.name).collect());
                self.receipts.problem = Some("The book was changing just then, so nothing was attached. Try again.".into());
            }
            Err(why) => self.receipts.problem = Some(why),
        }
    }

    /// The form was closed without saving: what a failed Save had written goes.
    pub fn drop_receipts(&mut self, files: Vec<String>) {
        self.drop_receipts_of(self.book_name().to_owned(), files);
    }

    fn drop_receipts_of(&mut self, book: String, files: Vec<String>) {
        if !files.is_empty() {
            self.receipt_store(Job::DropReceipts { book, files });
        }
    }

    // ---- The book's own ----

    pub fn rename_receipt(&mut self, id: AttachmentId, name: &str) -> Result<(), &'static str> {
        let kind = self.data.attachment(id).map(|(_, a)| a.kind);
        let Some(name) = kind.and_then(|k| tidy_name(name, k)) else { return Err("Enter a name for the file.") };
        self.edit(|d| d.rename_attachment(id, &name));
        Ok(())
    }

    /// Takes a receipt off its bill. Its file goes once the book is saved without it.
    pub fn remove_receipt(&mut self, id: AttachmentId) {
        self.edit(|d| d.remove_attachment(id));
    }

    /// The open book was saved with its receipts in another form: what it lists follows.
    pub fn receipts_refiled(&mut self, name: &str, encrypted: bool, r: Refile) {
        if self.book.as_deref() != Some(name) {
            return;
        }
        self.data.refile(&r.changes);
        // A form open on a bill holds its files as they were.
        if let Some(d) = self.files_draft() {
            d.refile(&r.changes);
        }
        self.data_revision += 1;
        let files = |n: usize| crate::model::book::plural(n, "receipt");
        let said = match (encrypted, r.missing, r.left) {
            (true, _, left) if left > 0 => Some(format!("{} can still be read without the password: Money couldn\u{2019}t remove the old files from the receipts folder. It will try again as you save and the next time the book opens.", files(left))),
            (true, missing, _) if missing > 0 => Some(format!("{} couldn\u{2019}t be found, so they aren\u{2019}t encrypted yet. Money encrypts them if their files come back.", files(missing))),
            _ => None,
        };
        if let Some(said) = said {
            self.notice = Some(said);
        }
        // (Nothing on a bill changed: there is nothing new to see, and trying again at once would
        // never end.)
        if !r.changes.is_empty() {
            self.look_for_receipts();
        }
    }

    pub fn receipt_reply(&mut self, reply: Reply) {
        match reply {
            Reply::FilesRead { request, files } => self.files_read(request, files),
            Reply::ReceiptsAdded { book, request, result } => self.receipts_added(book, request, result),
            Reply::ReceiptsLooked { book, lost, readable } if self.book.as_ref() == Some(&book) && self.books.locked.is_none() => self.receipts_looked(lost, readable),
            Reply::ReceiptRead { file, result } => {
                let was = self.receipts.lost.get(&file).copied();
                let now = result.as_ref().err().copied();
                // (One asked for a book that has been left since says nothing of this one's.)
                if was != now && self.data.attachments().any(|(_, a)| a.stored_name().as_ref() == Some(&file)) {
                    match now {
                        Some(why) => self.receipts.lost.insert(file.clone(), why),
                        None => self.receipts.lost.remove(&file),
                    };
                    self.receipts.revision += 1;
                }
                let wake = self.waker();
                self.receipts.previews.read(&file, &result, &self.receipt_system, wake);
            }
            Reply::ReceiptsProtected { name, result } => {
                // (A book being left is looked after by the store, unasked.)
                if matches!(self.books.busy, Some(crate::books::Busy::Securing(_))) {
                    self.books.busy = None;
                }
                match result {
                    Ok(r) => {
                        self.receipts.unencrypted = r.left > 0;
                        self.exit.told &= r.left > 0;
                        self.receipts_refiled(&name, true, r);
                    }
                    Err(why) => self.receipts.cant_protect(format!("Money can\u{2019}t be sure that no receipt of \u{201c}{name}\u{201d} can be read without its password: {why}."), &mut self.notice),
                }
            }
            Reply::ReceiptSaved { dest, result } => self.receipt_saved(dest, result),
            Reply::ReceiptsExported { dest, result } => self.receipts_exported(dest, result),
            _ => {}
        }
    }

    /// A bill saved with "Add another" once its files were written: the next one starts at the
    /// first field, as it does when nothing had to wait.
    pub fn poll_receipt_focus(&mut self, tx: &mut Tx) -> bool {
        let go = std::mem::take(&mut self.receipts.focus_form);
        if go {
            tx.focus(crate::expenses::FIRST_FIELD, true);
        }
        let reveal = std::mem::take(&mut self.receipts.reveal_form);
        if reveal {
            tx.scroll_into_view_in("expenses/bill-dialog", "expenses/bill/receipts");
        }
        go || reveal
    }

    /// From `poll`: pictures asked for by what is on screen. Whether anything to show came.
    pub fn poll_receipts(&mut self) -> bool {
        if self.expenses.form.is_none() {
            self.receipts.previews.forget_forms();
        }
        self.protect_when_possible();
        // (A form opened since is what the person wants now: the book stays.)
        if !self.receipts.attaching() && let Some(name) = self.receipts.then_open.take() && !crate::menu::dialog_open(self) {
            self.switch_book(&name);
        }
        let wake = self.waker();
        let read = self.receipts.previews.start(&self.receipt_system, wake);
        let book = self.book_name().to_owned();
        for file in read {
            let name = file.stored_name().unwrap_or_default();
            if !self.receipt_store(Job::ReadReceipt { book: book.clone(), file: Box::new(file) }) {
                self.receipts.previews.read(&name, &Err(Lost::Missing), &self.receipt_system, None);
            }
        }
        self.receipts.previews.take()
    }
}

/// A number no other request of this session has: an answer meant for a form or a book that
/// has gone never finds another.
fn next_request() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The bill `id` is the target of an attach under way.
pub fn attaching(s: &App, id: BillId) -> bool {
    s.receipts.adding.iter().any(|a| a.bill == id) || s.receipts.targets.values().any(|t| *t == Target::Bill(id))
}
