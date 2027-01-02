//! The files on a bill while its form is open: those the book has, and those just added, which
//! wait in memory until Save. Plain state; `actions.rs` moves it, `form.rs` draws it.

use std::sync::Arc;

use crate::books::receipts::Stored;
use crate::model::attachments::{Attachment, FileKind, Refiled, Refused, tidy_name};
use crate::model::{AttachmentId, Bill, Date};
use crate::store::Picked;

use super::draw::{Key, Source};

/// Where one of the form's files is.
#[derive(Clone)]
pub enum Held {
    /// Only in memory: nothing is written before Save.
    Waiting(Arc<[u8]>),
    /// In the book's folder: on the bill already, or written by a Save that hasn't finished.
    Stored { entry: Box<Attachment>, listed: bool },
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if matches!(self, Held::Waiting(_)) { "Waiting" } else { "Stored" })
    }
}

#[derive(Clone, Debug)]
pub struct DraftFile {
    /// Its number in this form, for keys and handlers.
    pub n: u64,
    pub name: String,
    pub kind: FileKind,
    pub size: u64,
    pub sha256: String,
    pub held: Held,
}

impl DraftFile {
    /// The picture of its page `page`.
    pub fn picture(&self, page: usize, large: bool) -> (Key, Source) {
        match &self.held {
            Held::Waiting(bytes) => (Key { file: format!("form-{}-{}", self.n, self.sha256), page, large }, Source::Form(self.kind, bytes.clone())),
            Held::Stored { entry, .. } => (Key { file: entry.stored_name().unwrap_or_default(), page, large }, Source::Book(entry.clone())),
        }
    }

    /// Its stored name, when it was written for this form and no bill lists it.
    pub fn unlisted(&self) -> Option<String> {
        if let Held::Stored { entry, listed: false } = &self.held { entry.stored_name() } else { None }
    }
}

/// What a Save pressed before the files are in place goes on to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Then {
    /// Add another.
    pub stay: bool,
}

/// The form's Receipts section.
#[derive(Clone, Debug, Default)]
pub struct FilesDraft {
    pub files: Vec<DraftFile>,
    /// Why what was last added wasn't, a line each.
    pub problems: Vec<String>,
    /// Requests to read files not yet answered.
    pub reading: Vec<u64>,
    /// The request to write them, while a Save waits for it, and which files it is for.
    pub writing: Option<u64>,
    asked: Vec<u64>,
    pub then: Option<Then>,
    next: u64,
}

impl FilesDraft {
    pub fn of(bill: &Bill) -> FilesDraft {
        let mut d = FilesDraft::default();
        for a in &bill.files {
            d.push(a.name.clone(), a.kind, a.size, a.sha256.clone(), Held::Stored { entry: Box::new(a.clone()), listed: true });
        }
        d
    }

    fn push(&mut self, name: String, kind: FileKind, size: u64, sha256: String, held: Held) {
        self.next += 1;
        self.files.push(DraftFile { n: self.next, name, kind, size, sha256, held });
    }

    /// Adds a file that was read, unless it is here already.
    pub fn add(&mut self, name: &str, picked: Result<Picked, Refused>) {
        let result = picked.and_then(|p| if self.files.iter().any(|f| f.sha256 == p.sha256) { Err(Refused::Already) } else { Ok(p) });
        match result {
            Ok(p) => {
                let name = tidy_name(name, p.kind).unwrap_or_else(|| format!("Receipt.{}", p.kind.ending()));
                self.push(name, p.kind, p.bytes.len() as u64, p.sha256, Held::Waiting(p.bytes));
            }
            Err(why) => self.problems.push(why.words(name)),
        }
    }

    /// `Screenshot`, or `Screenshot 2` beside one of that name.
    pub fn free_name(&self, stem: &str, kind: FileKind) -> String {
        let name = |n: usize| if n == 1 { format!("{stem}.{}", kind.ending()) } else { format!("{stem} {n}.{}", kind.ending()) };
        (1..).map(name).find(|n| !self.files.iter().any(|f| f.name.eq_ignore_ascii_case(n))).unwrap_or_else(|| name(1))
    }

    /// Whether Save has to wait for the store.
    pub fn busy(&self) -> bool {
        self.writing.is_some() || self.then.is_some()
    }

    /// What is still to be written, oldest first: to be handed to the store now.
    pub fn waiting(&mut self) -> Vec<(Arc<[u8]>, FileKind)> {
        let waiting: Vec<_> = self.files.iter().filter_map(|f| if let Held::Waiting(b) = &f.held { Some((f.n, (b.clone(), f.kind))) } else { None }).collect();
        self.asked = waiting.iter().map(|(n, _)| *n).collect();
        waiting.into_iter().map(|(_, f)| f).collect()
    }

    /// The store wrote what [`FilesDraft::waiting`] gave it. Returns the files nothing here
    /// needs any more: theirs was removed meanwhile.
    pub fn written(&mut self, stored: Vec<Stored>, today: Date) -> Vec<String> {
        let mut unwanted = Vec::new();
        for (n, s) in std::mem::take(&mut self.asked).into_iter().zip(stored) {
            let Some(f) = self.files.iter_mut().find(|f| f.n == n) else {
                unwanted.push(s.name);
                continue;
            };
            let entry = Attachment { id: AttachmentId(0), name: f.name.clone(), kind: f.kind, size: f.size, added: today, sha256: f.sha256.clone(), file: s.file, key: s.key };
            f.held = Held::Stored { entry: Box::new(entry), listed: false };
        }
        unwanted
    }

    /// Takes out what was never written.
    pub fn drop_waiting(&mut self) {
        self.files.retain(|f| !matches!(f.held, Held::Waiting(_)));
    }

    /// The stored files that took others' places.
    pub fn refile(&mut self, changes: &[Refiled]) {
        for f in &mut self.files {
            if let Held::Stored { entry, .. } = &mut f.held
                && let Some(c) = changes.iter().find(|c| c.id == entry.id)
            {
                entry.file.clone_from(&c.file);
                entry.key.clone_from(&c.key);
            }
        }
    }

    /// The bill got these files while its form was open.
    pub fn arrived(&mut self, files: &[Attachment]) {
        for a in files.iter().filter(|a| !self.files.iter().any(|f| f.sha256 == a.sha256)).cloned().collect::<Vec<_>>() {
            self.push(a.name.clone(), a.kind, a.size, a.sha256.clone(), Held::Stored { entry: Box::new(a), listed: true });
        }
    }

    /// The bill's files as they stand, under their names here.
    pub fn entries(&self) -> Vec<Attachment> {
        self.files.iter().filter_map(|f| if let Held::Stored { entry, .. } = &f.held { Some(Attachment { name: f.name.clone(), ..(**entry).clone() }) } else { None }).collect()
    }

    /// The files written for this form that no bill lists.
    pub fn unlisted(&self) -> Vec<String> {
        self.files.iter().filter_map(DraftFile::unlisted).collect()
    }
}
