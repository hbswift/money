//! The store's thread and the book jobs: what each [`Job`] does to the Books folder and what it
//! answers. Part of `store.rs`'s worker; a pending save has always been written before one runs.

use super::{How, Job, Reply, Worker};
use crate::books::crypt::{Lock, Secret};
use crate::books::folder;
use crate::books::receipts;
use crate::books::strays;
use crate::books::vault::Security;
use crate::model::attachments::{Attachment, Refiled};

impl Worker {
    /// Moves a book to the Trash: its file first, then its receipts folder, so that whatever
    /// stops it between the two never leaves a book without its receipts. If the folder can't
    /// go the file is put back.
    fn trash_with_receipts(&mut self, name: &str, path: &std::path::Path) -> Result<std::path::PathBuf, String> {
        let dir = receipts::dir_of(path);
        // Without the book's file there is nothing to delete, and its receipts aren't touched.
        let folder = receipts::real_dir(&dir) && path.is_file();
        if folder {
            // (In the Trash no more than in Books.)
            self.protect_returned(path);
            if folder::may_be_encrypted(path) && strays::any_readable(&dir) {
                let inside = dir.file_name().unwrap_or_default().to_string_lossy();
                let first = if self.keys.get(path).is_some() { "Money couldn\u{2019}t encrypt it or take it away. Try again, or" } else { "Unlock the book first, and Money encrypts it, or" };
                return Err(format!("a receipt in its folder can be read without its password, or Money can\u{2019}t look. {first} take the file out of \u{201c}{inside}\u{201d}"));
            }
            // A receipt there as a duplicate is kept under the name its backups list.
            if let Err(e) = crate::backups::receipts::hold_strays(&self.root, name, &dir, self.local_now()) {
                self.log().line("receipts", format!("one or more duplicate receipts of \u{201c}{name}\u{201d} couldn\u{2019}t be kept with its backups ({e}); they are in the Trash"));
            }
            let unheld = crate::backups::receipts::hold_all(&self.root, name, &dir, &Default::default(), self.local_now());
            if unheld > 0 {
                self.log().line("receipts", format!("{unheld} receipt(s) of \u{201c}{name}\u{201d} couldn\u{2019}t be kept with its backups; they are in the Trash"));
            }
        }
        let went = self.trash.put(path, self.vault.log())?;
        if folder && let Err(e) = self.trash.put(&dir, self.vault.log()) {
            if !went.as_os_str().is_empty() && folder::move_no_clobber(&went, path).is_ok() {
                return Err(format!("its receipts couldn't be moved: {e}"));
            }
            // The book is gone all the same: its folder is in nobody's way but its name's.
            self.log().line("receipts", format!("the receipts folder of \u{201c}{name}\u{201d} is still in Books: {e}"));
        }
        Ok(went)
    }

    /// A book just made or imported at `path` is the one on screen: its key (if it has a
    /// password) is kept for this session and for the unlock window.
    fn keep(&mut self, path: &std::path::Path, lock: Option<Lock>) -> Option<Security> {
        let security = lock.map(|lock| {
            let security = self.vault.remember(&lock);
            self.keys.put(path, lock, security.last_active, security.window);
            security
        });
        if security.is_none() {
            self.keys.unseal(path);
        }
        self.now_open(path);
        security
    }

    pub(super) fn job(&mut self, job: Job) -> Vec<Reply> {
        let root = self.root.clone();
        match job {
            Job::List => vec![self.listed()],
            Job::Open { name } => self.open_book(name, How::Held),
            Job::Unlock { name, password } => self.open_book(name, How::Password(password)),
            Job::UnlockWithTouchId { name } => self.open_book(name, How::TouchId),
            Job::Lock { name } => self.lock_book(name),
            Job::SecureSession { guard } => {
                self.keys.revoke();
                self.vault.apply_guard(guard);
                vec![self.listed(), Reply::WindowsCleared(guard)]
            }
            Job::Expire { policy, at, guard } => {
                self.vault.set_policy(policy);
                self.vault.apply_guard(guard);
                self.keys.change_duration(policy, at, self.vault.now());
                self.expire_keys();
                self.checkpoint_windows();
                vec![Reply::DurationApplied, self.listed()]
            }
            Job::TouchId { name, on } => {
                let path = folder::book_path(&root, &name);
                // Only for a book that is unlocked here: its key is what is kept.
                let Some((lock, at, window)) = self.keys.held(&path) else {
                    let why = "the book has to be open and unlocked with its password first: open it, then turn Touch ID on in Settings".to_owned();
                    return vec![Reply::TouchIdSet { name, on, result: Err(why) }];
                };
                let id = lock.salt_id();
                let result = if on {
                    self.vault.enable_touch_id(&lock, &name)
                } else {
                    self.vault.disable_touch_id(&id).map_err(|e| format!("its key couldn't be removed from the Keychain ({e}), so a fingerprint still opens the book"))
                };
                // The window it was unlocked for is unchanged.
                let security = self.vault.security(&id, at, window);
                vec![self.secured(&name, Some(security)), Reply::TouchIdSet { name, on, result }]
            }
            Job::SetPassword { name, data, current, new } => {
                // On failure nothing changed, so nothing more is said: the book's lock (its
                // unlock window, Touch ID) is as the app has it.
                match self.set_password(&name, &data, current.as_ref(), new.as_ref()) {
                    Ok((security, refile)) => {
                        let encrypted = security.is_some();
                        let mut replies = vec![Reply::PasswordSet { name: name.clone(), result: Ok((encrypted, refile)) }, self.secured(&name, security), self.listed()];
                        // Readable copies of it are left in the history: the app asks, each
                        // time a password is set, whether to remove them.
                        if encrypted {
                            replies.push(self.readable_left(name));
                        }
                        replies
                    }
                    Err(why) => vec![Reply::PasswordSet { name, result: Err(why) }],
                }
            }
            Job::Create { name, data, password } => {
                let lock = match password.as_ref().map(|p| Lock::new(p.as_str())) {
                    Some(Ok(lock)) => Some(lock),
                    Some(Err(e)) => return vec![Reply::Created { name, result: Err(format!("Money couldn't make the book's key ({e}).")) }],
                    None => None,
                };
                if receipts::occupied(&receipts::dir(&root, &name)) {
                    return vec![Reply::Created { result: Err(receipts::taken(&name)), name }];
                }
                let mut security = None;
                let made = folder::create_with(&root, &name, &data, lock.as_ref()).map(|(path, revision)| {
                    self.revisions.insert(path.clone(), revision);
                    self.files.listed.insert(path.clone(), data.stored_files());
                    self.revive(&path);
                    security = self.keep(&path, lock);
                });
                let secured = made.is_ok().then(|| self.secured(&name, security));
                let result = made.map(|()| *data).map_err(|e| match e {
                    folder::PlaceError::Exists => format!("There's already a book called \u{201c}{name}\u{201d}."),
                    folder::PlaceError::Io(e) => format!("Money couldn't create the book's file ({e})."),
                });
                let mut replies = vec![Reply::Created { name, result }];
                replies.extend(secured);
                replies.push(self.listed());
                replies
            }
            Job::Inspect { source, password } => {
                let result = folder::inspect_with(&root, &source, password.as_ref().map(Secret::as_str));
                vec![Reply::Inspected { source, result }]
            }
            Job::Import { name, source, password, expect } => {
                // A backup restored is imported only as its preview showed it.
                if let Some(why) = expect.and_then(|seen| crate::backups::restore::changed(&source, seen)) {
                    return vec![Reply::Created { name, result: Err(why.to_owned()) }];
                }
                let mut security = None;
                let mut made = name.clone();
                let result = folder::import_with(&root, &name, &source, password.as_ref().map(Secret::as_str))
                    .map(|(name, path, data, lock, revision)| {
                        self.revisions.insert(path.clone(), revision);
                        self.files.listed.insert(path.clone(), data.stored_files());
                        self.revive(&path);
                        security = self.keep(&path, lock);
                        made = name;
                        data
                    })
                    .map_err(|e| format!("Money couldn't import the file ({e}). No book was created."));
                let secured = result.is_ok().then(|| self.secured(&made, security));
                let mut replies = vec![Reply::Created { name: made, result }];
                replies.extend(secured);
                replies.push(self.listed());
                replies
            }
            Job::Rename { from, to } => {
                let old = folder::book_path(&root, &from);
                let result = match folder::rename(&root, &from, &to) {
                    Ok(new) => {
                        self.revive(&new);
                        // The book whose save failed is now under its new name: so is the record
                        // of that failure, or a later save there could never clear it.
                        if let Some((p, _)) = &mut self.unsaved
                            && *p == old
                        {
                            *p = new.clone();
                        }
                        if let Some(revision) = self.revisions.remove(&old) {
                            self.revisions.insert(new.clone(), revision);
                        }
                        if let Some(files) = self.files.listed.remove(&old) {
                            self.files.listed.insert(new.clone(), files);
                        }
                        self.keys.rename(&old, &new);
                        self.moved.insert(old, new);
                        self.history_renamed(&from, &to);
                        Ok(())
                    }
                    Err(folder::PlaceError::Exists) => Err(format!("There's already a file called {}.", folder::file_name(&to))),
                    Err(folder::PlaceError::Io(e)) => Err(format!("Money couldn't rename the file ({e}).")),
                };
                vec![Reply::Renamed { from, to, result }, self.listed()]
            }
            Job::Trash { name } => {
                let path = folder::book_path(&root, &name);
                // What the Keychain holds for the book goes with it, locked or not: its
                // items are named by the salt in its file.
                let salt = Self::envelope(&path).map(|e| e.salt_id());
                let key = self.keys.get(&path).map(|lock| lock.salt_id());
                let result = self.trash_with_receipts(&name, &path);
                if result.is_ok() {
                    if self.unsaved.as_ref().is_some_and(|(p, _)| *p == path) {
                        self.unsaved = None;
                    }
                    for id in salt.iter().chain(&key) {
                        self.vault.forget(id);
                    }
                    self.keys.trashed(&path);
                    self.revisions.remove(&path);
                    self.files.listed.remove(&path);
                    self.gone.push(path);
                    // Its copies on this Mac stay, as they are, for 60 days.
                    self.history_deleted(&name);
                    self.send_copies();
                }
                // The folder as it is now comes first: the app picks the next book to open (or
                // the first-launch screen) from it, not from a list read before the delete.
                let listed = self.listed();
                vec![listed, Reply::Trashed { name, result }]
            }
            job @ (Job::ExportRaw { .. } | Job::Backups | Job::CheckFolder { .. } | Job::SetFolder { .. } | Job::RetryFolder | Job::CheckReadable { .. } | Job::RemoveReadable { .. }) => self.backup_job(job),
            job @ (Job::ReadFiles { .. } | Job::AddReceipts { .. } | Job::DropReceipts { .. } | Job::LookReceipts { .. } | Job::ReadReceipt { .. } | Job::SaveReceipt { .. } | Job::ProtectReceipts { .. } | Job::ExportReceipts { .. }) => self.receipt_job(job),
            Job::WriteCsv { book: _, dest, text, rows } => {
                let result = crate::csv::write(&root, &dest, text.as_bytes());
                vec![Reply::CsvWritten { dest, rows, result }]
            }
            Job::ReadCsvFiles { request_id, epoch, paths } => {
                let results = crate::import::read_csv_files_job(paths);
                vec![Reply::CsvFilesRead { request_id, epoch, results }]
            }
            Job::Export { book, data, dest } => {
                let path = folder::book_path(&root, &book);
                let lock = self.keys.get(&path);
                let result = if folder::in_books(&root, &dest) || folder::in_history(&root, &dest) {
                    Err(folder::MANAGED_EXPORT.into())
                } else if self.locked_out(&path) {
                    // An encrypted book's copy is encrypted, or isn't made.
                    Err("The book is locked, so no copy was written.".into())
                } else {
                    // The receipts first: a copy of the book always finds what could be copied.
                    receipts::copy_out(&receipts::dir_of(&path), &receipts::dir_of(&dest), &data.stored_files(), lock.is_some())
                        .and_then(|there| {
                            let has = |a: &Attachment| a.stored_name().is_some_and(|n| there.contains(&n));
                            let missing = data.attachments().filter(|(_, a)| !has(a) || receipts::read(&receipts::dir_of(&path), a).is_err()).count();
                            // One that went encrypted though it isn't here is listed so.
                            let twins: Vec<Refiled> = data.attachments().filter(|(_, a)| lock.is_some() && has(a)).filter_map(|(_, a)| receipts::twin_of(a)).map(|a| Refiled { id: a.id, file: a.file, key: a.key }).collect();
                            let mut data = data;
                            data.refile(&twins);
                            folder::export(&dest, &data, lock.as_ref()).map(|()| missing)
                        })
                        .map_err(|e| format!("Money couldn't write the copy ({e})."))
                };
                vec![super::backups::exported(dest, result)]
            }
        }
    }
}
