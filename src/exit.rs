//! Both normal quit routes need consent *before* teardown. An unsuccessful save
//! keeps the session and key live. A recovery copy has its own thread so a stuck
//! original volume cannot prevent saving on a different disk.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use rune::{El, Tx, text};
use rune_kit::Kit;

use crate::app::App;
use crate::books::{Busy, chooser, crypt::Lock, folder, revision, touch_id, write};
use crate::model::Data;
use crate::ui::FormDialog;

/// Resolve the managed locations when the folder opens. A recovery write
/// must only need the destination volume, even if the book's drive hangs.
#[derive(Clone)]
pub(crate) struct Managed {
    books: PathBuf,
    history: PathBuf,
}

impl Managed {
    pub fn at_startup(root: &Path) -> Self {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
        let resolve = |p: PathBuf| p.canonicalize().unwrap_or(p);
        Self {
            books: resolve(folder::books_dir(&root)),
            history: resolve(crate::backups::history::backups_dir(&root)),
        }
    }

    fn check_destination(&self, dest: &Path) -> Result<(), String> {
        let parent = dest.parent().and_then(|p| p.canonicalize().ok())
            .ok_or_else(|| "Choose an existing folder for the copy.".to_owned())?;
        if parent.starts_with(&self.books) || parent.starts_with(&self.history) {
            return Err(folder::MANAGED_EXPORT.into());
        }
        Ok(())
    }
}

/// What the quit checks are run for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Purpose {
    #[default]
    Quit,
    /// Restarting into an update (`updates`): asked for, not yet approved.
    Update,
    /// Everything is saved and the installer is being started. The window is covered, and
    /// neither an edit nor another quit comes in between.
    HandingOver,
}

pub(crate) struct Exit {
    pub message: Option<String>,
    pub purpose: Purpose,
    pub approved: bool,
    /// The quit request overlapped a password rewrite, including across Retry.
    securing: bool,
    /// It was said that a receipt would stay readable.
    pub told: bool,
    attempt: u64,
    writing: Option<Copy>,
    timeout: Duration,
}

impl Default for Exit {
    fn default() -> Self {
        Self { message: None, purpose: Purpose::Quit, approved: false, securing: false, told: false, attempt: 0, writing: None, timeout: Duration::from_secs(5) }
    }
}

struct Copy {
    done: Receiver<Result<PathBuf, String>>,
    epoch: u64,
}

impl Exit {
    pub fn pending(&self) -> bool {
        self.message.is_some() || self.writing.is_some() || self.purpose == Purpose::HandingOver
    }
}

impl App {
    fn checked_save(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + self.exit.timeout;
        self.resave_after_failure();
        self.poll();
        loop {
            let Some(store) = &self.store else { return Ok(()) };
            let sent = store.submitted();
            let result = store.flush_quitting(deadline.saturating_duration_since(Instant::now()));
            self.books.unkept.extend(store.take_unkept());
            // A just-finished switch, rename or security job can itself start work.
            // Include it in the same bounded wait. Never wait for the extra folder.
            self.poll();
            // A late write to a book that's already locked can leave a
            // diagnostic behind. There is no draft on a lock or welcome
            // screen. Still require the worker to answer (including timeouts).
            if let Err(why) = result
                && (self.saves() || self.books_busy() || self.save_error.as_ref() != Some(&why))
            {
                return Err(why);
            }
            if self.store.as_ref().is_none_or(|s| s.submitted() == sent) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("Money is still finishing a book operation.".into());
            }
        }
    }

    /// The checks before a restart into an update, the same as before quitting. Approved, the
    /// window is covered until the installer has the update or [`App::stay_open`] is called.
    pub fn may_restart(&mut self) -> bool {
        self.exit.purpose = Purpose::Update;
        let approved = self.may_exit();
        self.exit.purpose = match (approved, self.exit.pending()) {
            (true, _) => Purpose::HandingOver,
            // Refused, and the dialog's Retry is for this restart.
            (false, true) => Purpose::Update,
            (false, false) => Purpose::Quit,
        };
        approved
    }

    /// The approved restart didn't happen: the session goes on.
    pub fn stay_open(&mut self) {
        self.exit.purpose = Purpose::Quit;
        self.exit.approved = false;
        touch_id::resume();
    }

    /// Quitting or closing the window was asked for: never an install.
    pub fn may_quit(&mut self) -> bool {
        if !self.exit.pending() {
            self.exit.purpose = Purpose::Quit;
        }
        self.may_exit()
    }

    fn may_exit(&mut self) -> bool {
        if self.exit.pending() {
            return false;
        }
        // Closing the window asks twice: a refusal takes back the first answer.
        self.exit.approved = false;
        touch_id::stop_waiting();
        self.exit.securing |= matches!(self.books.busy, Some(Busy::Securing(_)));
        let saving = self.expenses.form.as_ref().is_some_and(|f| f.files.busy());
        let attaching = self.receipts.attaching();
        let result = self.checked_save();
        // A file on its way to a bill that couldn't be written: the Receipts tab says why.
        if attaching && self.receipts.problem.is_some() {
            self.exit.securing = false;
            touch_id::resume();
            return false;
        }
        // A bill being saved as quitting was asked for, whose receipts couldn't be written: its
        // form says why, and holds what was typed.
        if saving && self.expenses.form.as_ref().is_some_and(|f| !f.files.problems.is_empty()) {
            self.exit.securing = false;
            touch_id::resume();
            return false;
        }
        // A receipt that came back and can't be encrypted is said before Money goes. Asked again,
        // it goes.
        if result.is_ok() && std::mem::take(&mut self.receipts.unencrypted) && !self.exit.told {
            self.exit.told = true;
            touch_id::resume();
            return false;
        }
        // The password reply can land between a timeout and Retry. Check
        // the actual result, even when the worker is no longer busy.
        if self.password_needs_answer() {
            self.exit.securing = false;
            touch_id::resume();
            return false;
        }
        match result {
            Ok(()) => {
                self.exit.approved = true;
                true
            }
            Err(why) => {
                touch_id::resume();
                self.exit.message = Some(why);
                false
            }
        }
    }

    fn password_needs_answer(&self) -> bool {
        // A recheck or removal can itself be stalled. An unresolved choice
        // survives recovery quit and is asked again after unlocking the book.
        self.backups.readable.as_ref().is_some_and(|r| !r.busy) || (self.exit.securing && self.books.password_form.is_some()
            && !matches!(self.books.busy, Some(Busy::Securing(_))))
    }

    /// A successful recovery is also approval. Never re-submit the conflicting
    /// save in on_quit or overwrite the copy the owner just chose.
    pub fn finish_quit(&mut self) {
        touch_id::stop_waiting();
        if !self.exit.approved {
            // An OS teardown that bypasses both interactive request hooks.
            let _ = self.checked_save();
        }
        if self.remember_view {
            crate::view_prefs::ViewPrefs::capture(self).save();
        }
        self.log.line("app", "quit");
        self.log.flush(Duration::from_secs(2));
    }

    #[cfg(test)]
    pub fn flush(&mut self) {
        let _ = self.checked_save();
    }

    fn dismiss_exit(&mut self) {
        self.exit.attempt += 1;
        self.exit.message = None;
        self.exit.writing = None;
        touch_id::resume();
    }

    /// Offer the same explicit save-and-quit decision from the notice.
    /// Otherwise the unresolved original would block importing the copy.
    pub fn offer_recovery(&mut self, _: &mut Tx) {
        self.finish_forecast_inputs();
        self.exit.purpose = Purpose::Quit;
        self.exit.message = self.save_error.clone();
    }

    fn recover_copy(&mut self, tx: &mut Tx) {
        self.finish_forecast_inputs();
        let name = format!("{} recovered.json", self.book_name());
        let epoch = self.books.epoch;
        self.exit.attempt += 1;
        let attempt = self.exit.attempt;
        chooser::save_money_file(tx, &name, move |s, picked| {
            let Some(dest) = picked else { return };
            if s.exit.attempt != attempt || !s.exit.pending() {
                return;
            }
            if let Err(e) = s.write_copy(epoch, dest) {
                s.exit.message = Some(e);
            }
        });
    }

    // A queued lock or switch may itself be waiting for a stalled save.
    // Re-check the open book and its key when the chooser comes back. A
    // password rewrite must settle first to avoid using the wrong protection.
    fn can_recover(&self) -> bool {
        (self.saves() || self.books.shown_folder.is_some())
            && !self.password_needs_answer()
            && !matches!(self.books.busy, Some(Busy::Securing(_)))
            && !matches!(&self.books.busy, Some(Busy::Trashing(name)) if self.book.as_ref() == Some(name))
    }

    fn write_copy(&mut self, epoch: u64, dest: PathBuf) -> Result<(), String> {
        if self.books.epoch != epoch || !self.can_recover() {
            return Err("The open book changed or a book operation is still running. Try again.".into());
        }
        let (Some(store), Some(path)) = (&self.store, self.book_path()) else {
            return Err("No open book to copy.".into());
        };
        let key = store.recovery_key(&path, self.security().map(|s| s.id.as_str()))?;
        let managed = store.managed.clone();
        let data = self.data.clone();
        let wake = self.waker();
        let (tx, done) = mpsc::channel();
        std::thread::Builder::new().name("money-recovery".into()).spawn(move || {
            let result = save_copy(&managed, &dest, &data, key.as_ref());
            tx.send(result.map(|()| dest)).ok();
            if let Some(wake) = wake { wake(); }
        }).map_err(|e| format!("Money couldn’t start saving the copy ({e})."))?;
        self.exit.writing = Some(Copy { done, epoch });
        Ok(())
    }

    pub fn poll_recovery(&mut self, tx: &mut Tx) -> bool {
        let Some(copy) = &self.exit.writing else { return false };
        let result = match copy.done.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("The copy could not be verified. Try again.".to_owned()),
            Ok(result) => result,
        };
        let current = self.books.epoch == copy.epoch;
        self.exit.writing = None;
        match result {
            Ok(_) if current => {
                self.exit.approved = true;
                if let Some(store) = &mut self.store { store.detach(); }
                tx.quit();
            }
            Ok(dest) => {
                self.exit.message = None;
                self.notice = Some(format!("The open book changed. A separate copy was saved at {}.", dest.display()));
            }
            Err(e) => self.exit.message = Some(e),
        }
        true
    }
}

fn save_copy(managed: &Managed, dest: &Path, data: &Data, lock: Option<&Lock>) -> Result<(), String> {
    managed.check_destination(dest)?;
    let bytes = write::file_bytes(data, lock).map_err(|e| e.to_string())?;
    let written = write::create_external_checked(dest, &bytes, |tmp| revision::verify(tmp, data, lock, &bytes))
        .map_err(|e| format!("Money couldn’t save that copy ({e}). Choose a new file."))?;
    written.check(dest).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let cancel = |s: &mut App, _: &mut Tx| {
        s.exit.securing = false;
        s.exit.purpose = Purpose::Quit;
        s.dismiss_exit();
    };
    if s.exit.writing.is_some() {
        FormDialog::new("exit/copy", "Saving a separate copy…").open(true)
            .description("Money will check the copy before continuing.")
            .on_cancel(cancel).cancel_label("Stay open")
            .submit("Wait", |_, _| {}).submit_enabled(false).build(k, layer);
        return;
    }
    let Some(why) = &s.exit.message else { return };
    let mut form = FormDialog::new("exit/failed", "Money couldn’t confirm the save").open(true)
        .width(520.0)
        .field(text(why.clone()).font(k.ty.ui).color(k.c.text_base).wrap().role("alert"))
        .on_cancel(cancel).cancel_label("Cancel quit")
        .submit("Retry", |s: &mut App, tx| {
            s.dismiss_exit();
            if s.exit.purpose == Purpose::Update {
                s.install_update();
            } else if s.may_quit() {
                tx.quit();
            }
        });
    if s.can_recover() {
        let protection = if s.security().is_some() { "The copy keeps this book’s password." } else { "The copy will be readable without a password." };
        // The copy is written without touching the book's own disk, which may be what hangs.
        let receipts = if s.data.attachments().next().is_some() { " Its receipts stay in the book\u{2019}s receipts folder, and importing the copy on this Mac finds them there." } else { "" };
        let update = if s.exit.purpose == Purpose::Update { " Quitting this way won\u{2019}t install the update." } else { "" };
        form = form.field(text(format!("Save a copy to a new file and quit. {protection} Import the copy next time to continue with your changes.{receipts}{update}"))
                .font(k.ty.ui).color(k.c.text_muted).wrap())
            .secondary("Save a copy", App::recover_copy);
    }
    form.build(k, layer);
}

#[cfg(test)]
#[path = "exit_tests.rs"]
mod tests;
