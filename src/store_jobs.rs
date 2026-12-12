//! The store's thread and the book jobs: what each [`Job`] does to the Books folder and what it
//! answers. Part of `store.rs`'s worker; a pending save has always been written before one runs.

use super::{How, Job, Reply, Worker};
use crate::books::crypt::{Lock, Secret};
use crate::books::folder;

impl Worker {
    pub(super) fn job(&mut self, job: Job) -> Vec<Reply> {
        let root = self.root.clone();
        match job {
            Job::List => vec![self.listed()],
            Job::Open { name } => self.open_book(name, How::Held),
            Job::Unlock { name, password } => self.open_book(name, How::Password(password)),
            Job::UnlockWithTouchId { name } => self.open_book(name, How::TouchId),
            Job::Lock { name, keep_touch_id } => {
                let path = folder::book_path(&root, &name);
                if let Some(lock) = self.keys.remove(&path) {
                    let id = lock.salt_id();
                    if keep_touch_id { self.vault.forget_window(&id) } else { self.vault.forget(&id) }
                }
                let mut replies = self.open_book(name, How::Held);
                replies.push(self.listed());
                replies
            }
            Job::TouchId { name, on } => {
                let path = folder::book_path(&root, &name);
                let Some(lock) = self.keys.get(&path) else { return Vec::new() };
                let id = lock.salt_id();
                let failed = if on { self.vault.enable_touch_id(&lock).err() } else { None };
                if !on {
                    self.vault.disable_touch_id(&id);
                }
                // The window it was unlocked for is unchanged: read it back rather than restart it.
                let security = Self::envelope(&path).and_then(|e| self.vault.recall(&e)).map(|(_, s)| s).unwrap_or_else(|| self.vault.security(&id, self.vault.now(), 0));
                let mut replies = vec![self.secured(&name, Some(security))];
                if let Some(why) = failed {
                    replies.push(Reply::TouchIdFailed { name, why });
                }
                replies
            }
            Job::SetPassword { name, data, current, new } => {
                let result = self.set_password(&name, &data, current.as_ref(), new.as_ref());
                let security = self.keys.get(&folder::book_path(&root, &name)).map(|lock| self.vault.remember(&lock));
                let mut replies = vec![Reply::PasswordSet { name: name.clone(), result }];
                replies.push(self.secured(&name, security));
                replies.push(self.listed());
                replies
            }
            Job::Create { name, data, password } => {
                let lock = match password.as_ref().map(|p| Lock::new(p.as_str())) {
                    Some(Ok(lock)) => Some(lock),
                    Some(Err(e)) => return vec![Reply::Created { name, result: Err(format!("Money couldn't make the book's key ({e}).")) }],
                    None => None,
                };
                let mut security = None;
                let made = folder::create_with(&root, &name, &data, lock.as_ref()).map(|path| {
                    self.revive(&path);
                    match lock {
                        Some(lock) => {
                            security = Some(self.vault.remember(&lock));
                            self.keys.put(&path, lock);
                        }
                        None => drop(self.keys.remove(&path)),
                    }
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
                let result = folder::inspect_with(&source, password.as_ref().map(Secret::as_str));
                vec![Reply::Inspected { source, result }]
            }
            Job::Import { name, color, source, password } => {
                let mut security = None;
                let result = folder::import_with(&root, &name, color, &source, password.as_ref().map(Secret::as_str))
                    .map(|(path, data, lock)| {
                        self.revive(&path);
                        match lock {
                            Some(lock) => {
                                security = Some(self.vault.remember(&lock));
                                self.keys.put(&path, lock);
                            }
                            None => drop(self.keys.remove(&path)),
                        }
                        data
                    })
                    .map_err(|e| format!("Money couldn't import the file ({e}). No book was created."));
                let secured = result.is_ok().then(|| self.secured(&name, security));
                let mut replies = vec![Reply::Created { name, result }];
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
                        self.keys.rename(&old, &new);
                        self.moved.insert(old, new);
                        Ok(())
                    }
                    Err(folder::PlaceError::Exists) => Err(format!("There's already a file called {}.", folder::file_name(&to))),
                    Err(folder::PlaceError::Io(e)) => Err(format!("Money couldn't rename the file ({e}).")),
                };
                vec![Reply::Renamed { from, to, result }, self.listed()]
            }
            Job::Trash { name } => {
                let path = folder::book_path(&root, &name);
                let result = self.trash.put(&path);
                if result.is_ok() {
                    if self.unsaved.as_ref().is_some_and(|(p, _)| *p == path) {
                        self.unsaved = None;
                    }
                    if let Some(lock) = self.keys.remove(&path) {
                        self.vault.forget(&lock.salt_id());
                    }
                    self.gone.push(path);
                }
                vec![Reply::Trashed { name, result }, self.listed()]
            }
            Job::Export { book, data, dest } => {
                let lock = self.keys.get(&folder::book_path(&root, &book));
                let result = if folder::in_books(&root, &dest) {
                    Err("Choose a place outside Money's Books folder: a file there would be a book.".into())
                } else {
                    folder::export(&dest, &data, lock.as_ref()).map_err(|e| format!("Money couldn't write the copy ({e})."))
                };
                vec![Reply::Exported { dest, result }]
            }
        }
    }
}
