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

pub(crate) struct Exit {
    pub message: Option<String>,
    approved: bool,
    attempt: u64,
    writing: Option<Copy>,
    timeout: Duration,
}

impl Default for Exit {
    fn default() -> Self {
        Self { message: None, approved: false, attempt: 0, writing: None, timeout: Duration::from_secs(5) }
    }
}

struct Copy {
    done: Receiver<Result<PathBuf, String>>,
    epoch: u64,
    quit: bool,
}

impl Exit {
    pub fn pending(&self) -> bool {
        self.message.is_some() || self.writing.is_some()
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
            result?;
            if self.store.as_ref().is_none_or(|s| s.submitted() == sent) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("Money is still finishing a book operation.".into());
            }
        }
    }

    pub fn may_exit(&mut self) -> bool {
        if self.exit.pending() {
            return false;
        }
        let securing = matches!(self.books.busy, Some(Busy::Securing(_)));
        touch_id::stop_waiting();
        match self.checked_save() {
            // Password jobs answer through their own form. A clean book save
            // must not hide a failed rewrite or the readable-backup choice.
            Ok(()) if securing && (self.books.password_form.is_some() || self.backups.readable.is_some()) => {
                touch_id::resume();
                false
            }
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

    fn cancel_exit(&mut self) {
        self.exit.attempt += 1;
        self.exit.message = None;
        self.exit.writing = None;
        touch_id::resume();
    }

    pub fn recover_copy(&mut self, tx: &mut Tx, quit: bool) {
        self.finish_forecast_inputs();
        let name = format!("{} recovered.json", self.book_name());
        let epoch = self.books.epoch;
        self.exit.attempt += 1;
        let attempt = self.exit.attempt;
        chooser::save_money_file(tx, &name, move |s, picked| {
            let Some(dest) = picked else { return };
            if s.exit.attempt != attempt || quit != s.exit.pending() {
                return;
            }
            if let Err(e) = s.write_copy(epoch, dest, quit) {
                if quit { s.exit.message = Some(e); } else { s.notice = Some(e); }
            }
        });
    }

    // A queued lock or switch may itself be waiting for a stalled save.
    // Re-check the open book and its key when the chooser comes back. A
    // password rewrite must settle first to avoid using the wrong protection.
    fn can_recover(&self) -> bool {
        (self.saves() || self.books.shown_folder.is_some())
            && !matches!(self.books.busy, Some(Busy::Securing(_) | Busy::Trashing(_)))
    }

    fn write_copy(&mut self, epoch: u64, dest: PathBuf, quit: bool) -> Result<(), String> {
        if self.books.epoch != epoch || !self.can_recover() {
            return Err("The open book changed or a book operation is still running. Try again.".into());
        }
        let (Some(store), Some(path)) = (&self.store, self.book_path()) else {
            return Err("No open book to copy.".into());
        };
        let key = store.recovery_key(&path, self.security().map(|s| s.id.as_str()))?;
        let root = store.root().to_owned();
        let data = self.data.clone();
        let wake = self.waker();
        let (tx, done) = mpsc::channel();
        std::thread::Builder::new().name("money-recovery".into()).spawn(move || {
            let result = save_copy(&root, &dest, &data, key.as_ref());
            tx.send(result.map(|()| dest)).ok();
            if let Some(wake) = wake { wake(); }
        }).map_err(|e| format!("Money couldn’t start saving the copy ({e})."))?;
        self.exit.writing = Some(Copy { done, epoch, quit });
        Ok(())
    }

    pub fn poll_recovery(&mut self, tx: &mut Tx) -> bool {
        let Some(copy) = &self.exit.writing else { return false };
        let result = match copy.done.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("The copy could not be verified. Try again.".to_owned()),
            Ok(result) => result,
        };
        let quit = copy.quit;
        let current = self.books.epoch == copy.epoch;
        self.exit.writing = None;
        match result {
            Ok(_) if quit && current => {
                self.exit.approved = true;
                if let Some(store) = &mut self.store { store.detach(); }
                tx.quit();
            }
            Ok(dest) => {
                self.exit.message = None;
                self.notice = Some(format!("Saved a separate copy at {}. Import it to continue with those changes.", dest.display()));
            }
            Err(e) if quit => self.exit.message = Some(e),
            Err(e) => self.notice = Some(e),
        }
        true
    }
}

fn save_copy(root: &Path, dest: &Path, data: &Data, lock: Option<&Lock>) -> Result<(), String> {
    if folder::in_books(root, dest) || folder::in_history(root, dest) {
        return Err(folder::MANAGED_EXPORT.into());
    }
    let bytes = write::file_bytes(data, lock).map_err(|e| e.to_string())?;
    let written = write::create_checked(dest, &bytes, |tmp| revision::verify(tmp, data, lock, &bytes))
        .map_err(|e| format!("Money couldn’t save that copy ({e}). Choose a new file."))?;
    written.check(dest).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let cancel = |s: &mut App, _: &mut Tx| s.cancel_exit();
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
            s.cancel_exit();
            if s.may_exit() { tx.quit(); }
        });
    if s.can_recover() {
        let protection = if s.security().is_some() { "The copy keeps this book’s password." } else { "The copy will be readable without a password." };
        form = form.field(text(format!("Save a copy to a new file and quit. {protection} Import the copy next time to continue with your changes."))
                .font(k.ty.ui).color(k.c.text_muted).wrap())
            .secondary("Save a copy…", |s: &mut App, tx| s.recover_copy(tx, true));
    }
    form.build(k, layer);
}

#[cfg(test)]
#[path = "exit_tests.rs"]
mod tests;
