//! Receipts attached to bills (issue #59): what the book keeps about each file. The files
//! themselves are in the book's own folder (`books::receipts`), under a random name; the
//! design is in `docs/choices/receipts.md`.
//!
//! - A file's type is what its first bytes say ([`sniff`]), never what its name says.
//! - [`Attachment::stored_name`] is the only way to a path, and it answers only for a name of
//!   the shape Money makes, so a hand-edited book can't point anywhere else.
//! - An entry is never dropped because its file is missing.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::AttachmentId;
use super::Bill;
use super::BillId;
use super::CategoryId;
use super::Data;
use super::Date;
use super::Money;
use super::expenses::Period;
use super::expenses::Scope;
use super::tags::TagFilter;

/// The largest file that can be attached: 25 MB, as macOS counts them.
pub const MAX_BYTES: u64 = 25_000_000;
/// What encrypting a file adds to its size: the format marker, the nonce and the tag.
pub const SEALED_EXTRA: u64 = 16 + 12 + 16;
/// The longest name a receipt may have.
pub const MAX_NAME: usize = 120;
/// How many hex digits a stored file's random name has.
pub const FILE_DIGITS: usize = 32;

/// What an attached file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Pdf,
    Png,
    Jpeg,
    Heic,
}

impl FileKind {
    pub const ALL: [FileKind; 4] = [FileKind::Pdf, FileKind::Png, FileKind::Jpeg, FileKind::Heic];

    /// The endings a file of this kind may have; the first is the one Money gives.
    pub fn endings(self) -> &'static [&'static str] {
        match self {
            FileKind::Pdf => &["pdf"],
            FileKind::Png => &["png"],
            FileKind::Jpeg => &["jpg", "jpeg"],
            FileKind::Heic => &["heic", "heif"],
        }
    }

    pub fn ending(self) -> &'static str {
        self.endings()[0]
    }
}

/// What `bytes` are, from how they begin.
pub fn sniff(bytes: &[u8]) -> Option<FileKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(FileKind::Png);
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(FileKind::Jpeg);
    }
    // PDF readers look for the header in the first kilobyte (PDF 1.7, 7.5.2).
    if bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Some(FileKind::Pdf);
    }
    is_heic(bytes).then_some(FileKind::Heic)
}

/// An ISO media file whose brands name HEVC stills, and not AVIF.
fn is_heic(bytes: &[u8]) -> bool {
    if bytes.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let brands = bytes.get(8..len.clamp(8, 256).min(bytes.len())).unwrap_or_default();
    // The four bytes after the major brand are its version, which no brand matches.
    let named = |names: &[&[u8; 4]]| brands.as_chunks::<4>().0.iter().any(|b| names.contains(&b));
    named(&[b"heic", b"heix", b"heim", b"heis"]) && !named(&[b"avif", b"avis"])
}

/// Why a file can't be attached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Empty,
    TooLarge,
    WrongType,
    Unreadable,
    /// The same file is on this bill already.
    Already,
}

impl Refused {
    /// The sentence under the files, naming the one refused.
    pub fn words(self, name: &str) -> String {
        match self {
            Refused::Empty => format!("\u{201c}{name}\u{201d} is empty."),
            Refused::TooLarge => format!("\u{201c}{name}\u{201d} is larger than 25 MB."),
            Refused::WrongType => format!("\u{201c}{name}\u{201d} isn\u{2019}t a PDF, PNG, JPEG or HEIC file."),
            Refused::Unreadable => format!("Money couldn\u{2019}t read \u{201c}{name}\u{201d}."),
            Refused::Already => format!("\u{201c}{name}\u{201d} is already on this bill."),
        }
    }
}

/// Whether `bytes` can be attached, and as what.
pub fn check(bytes: &[u8]) -> Result<FileKind, Refused> {
    if bytes.is_empty() {
        return Err(Refused::Empty);
    }
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    sniff(bytes).ok_or(Refused::WrongType)
}

/// The key one stored file is encrypted with, as base64. Never printed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileKey(pub String);

impl fmt::Debug for FileKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<key>")
    }
}

/// One file attached to a bill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub id: AttachmentId,
    /// The person's name for it, ending as its kind does.
    pub name: String,
    pub kind: FileKind,
    /// The file's size as it was added.
    pub size: u64,
    pub added: Date,
    /// SHA-256 of the file as it was added, in hex.
    pub sha256: String,
    /// The random part of the stored file's name.
    pub file: String,
    /// What the stored file is encrypted with; none for a readable one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<FileKey>,
}

impl Attachment {
    /// The stored file's name in the book's folder. `None` for a name Money didn't make.
    pub fn stored_name(&self) -> Option<String> {
        let ending = if self.key.is_some() { "enc" } else { self.kind.ending() };
        let name = format!("{}.{ending}", self.file);
        is_stored_name(&name).then_some(name)
    }

    /// How large the stored file is.
    pub fn stored_size(&self) -> u64 {
        if self.key.is_some() { self.size.saturating_add(SEALED_EXTRA) } else { self.size }
    }
}

/// Whether `name` is a stored file's: 32 hex digits and one of the endings Money gives.
pub fn is_stored_name(name: &str) -> bool {
    let Some((digits, ending)) = name.split_once('.') else { return false };
    digits.len() == FILE_DIGITS
        && digits.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && (ending == "enc" || FileKind::ALL.iter().any(|k| k.ending() == ending))
}

/// Whether a stored file of this name can be read by anyone.
pub fn is_readable_name(name: &str) -> bool {
    is_stored_name(name) && !name.ends_with(".enc")
}

/// `typed` as a receipt's name: one line, no slashes or colons, at most [`MAX_NAME`]
/// characters, ending as `kind` does (`scan.pdf` holding a PNG is `scan.png`). `None` when
/// nothing is left of it.
pub fn tidy_name(typed: &str, kind: FileKind) -> Option<String> {
    let clean: String = typed.chars().map(|c| if c.is_control() || matches!(c, '/' | ':' | '\\') { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_start_matches('.');
    let (stem, ending) = match clean.rsplit_once('.') {
        Some((stem, e)) if FileKind::ALL.iter().any(|k| k.endings().iter().any(|x| x.eq_ignore_ascii_case(e))) => (stem, Some(e)),
        _ => (clean, None),
    };
    let ending = ending.filter(|e| kind.endings().iter().any(|x| x.eq_ignore_ascii_case(e))).unwrap_or(kind.ending());
    let stem: String = stem.trim().chars().take(MAX_NAME - ending.len() - 1).collect();
    let stem = stem.trim_end();
    (!stem.is_empty()).then(|| format!("{stem}.{ending}"))
}

/// A stored file that took another's place when a password was set or removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refiled {
    pub id: AttachmentId,
    pub file: String,
    pub key: Option<FileKey>,
}

/// A bill on the Receipts tab and what of it counts there (a split bill's part under a filter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptRow {
    pub bill: BillId,
    /// Its place in `Data::bills`.
    pub at: usize,
    pub counted: Money,
}

/// The Receipts tab's bills, newest first, each in exactly one of three lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReceiptList {
    /// At least one of its files is there.
    pub with: Vec<ReceiptRow>,
    /// It has files, and none of them is there.
    pub lost: Vec<ReceiptRow>,
    /// It never had one.
    pub without: Vec<ReceiptRow>,
    /// The files that are there, on `with`'s bills.
    pub files: usize,
    /// The files that aren't, on any bill.
    pub files_lost: usize,
}

impl ReceiptList {
    pub fn bills(&self) -> usize {
        self.with.len() + self.lost.len() + self.without.len()
    }

    /// Every bill, newest first as the lists are.
    pub fn all(&self, d: &Data) -> Vec<ReceiptRow> {
        let mut rows: Vec<ReceiptRow> = self.with.iter().chain(&self.lost).chain(&self.without).copied().collect();
        rows.sort_unstable_by_key(|r| std::cmp::Reverse((d.bills.get(r.at).map(|b| b.date), r.bill)));
        rows
    }
}

/// What a list of rows adds up to.
pub fn total(rows: &[ReceiptRow]) -> Money {
    rows.iter().map(|r| r.counted).sum()
}

impl Data {
    /// Every attached file with its bill.
    pub fn attachments(&self) -> impl Iterator<Item = (&Bill, &Attachment)> {
        self.bills.iter().flat_map(|b| b.files.iter().map(move |f| (b, f)))
    }

    pub fn attachment(&self, id: AttachmentId) -> Option<(&Bill, &Attachment)> {
        self.attachments().find(|(_, f)| f.id == id)
    }

    /// The stored files this book needs.
    pub fn stored_files(&self) -> BTreeSet<String> {
        self.attachments().filter_map(|(_, f)| f.stored_name()).collect()
    }

    /// Replaces the files of bill `id`. Each keeps its id, or gets one when it has none (0).
    pub fn set_bill_files(&mut self, id: BillId, files: Vec<Attachment>) {
        let Some(at) = self.bills.iter().position(|b| b.id == id) else { return };
        self.bills[at].files = files;
        for i in 0..self.bills[at].files.len() {
            if self.bills[at].files[i].id == AttachmentId(0) {
                let fresh = AttachmentId(self.new_id());
                self.bills[at].files[i].id = fresh;
            }
        }
    }

    pub fn rename_attachment(&mut self, id: AttachmentId, name: &str) {
        if let Some(f) = self.bills.iter_mut().flat_map(|b| &mut b.files).find(|f| f.id == id) {
            f.name = name.to_owned();
        }
    }

    pub fn remove_attachment(&mut self, id: AttachmentId) {
        self.bills.iter_mut().for_each(|b| b.files.retain(|f| f.id != id));
    }

    /// The stored files that took others' places (a password set or removed).
    pub fn refile(&mut self, changes: &[Refiled]) {
        for f in self.bills.iter_mut().flat_map(|b| &mut b.files) {
            if let Some(c) = changes.iter().find(|c| c.id == f.id) {
                f.file.clone_from(&c.file);
                f.key.clone_from(&c.key);
            }
        }
    }

    /// Gives a file whose id another one has an id of its own (a hand-edited book).
    pub(super) fn normalize_files(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for b in 0..self.bills.len() {
            for f in 0..self.bills[b].files.len() {
                if !seen.insert(self.bills[b].files[f].id) {
                    let fresh = AttachmentId(self.new_id());
                    self.bills[b].files[f].id = fresh;
                    seen.insert(fresh);
                }
            }
        }
    }

    /// The Receipts tab's bills in `p`; `there` says whether a file can be shown.
    pub fn receipt_list(&self, p: Period, scope: Scope, category: Option<CategoryId>, tags: &TagFilter, there: impl Fn(&Attachment) -> bool) -> ReceiptList {
        let utilities = self.utility_id_set();
        let mut list = ReceiptList::default();
        for (bill, at) in self.matching_bill_indices(p, scope, category, "", |b| !tags.is_active() || tags.matches(b)) {
            let b = &self.bills[at];
            let row = ReceiptRow { bill, at, counted: b.visible_amount(scope, category, &utilities).unwrap_or(b.amount) };
            let found = b.files.iter().filter(|f| there(f)).count();
            list.files += found;
            list.files_lost += b.files.len() - found;
            match (b.files.is_empty(), found) {
                (true, _) => list.without.push(row),
                (false, 0) => list.lost.push(row),
                _ => list.with.push(row),
            }
        }
        list
    }
}

#[cfg(test)]
#[path = "attachments_tests.rs"]
pub(crate) mod tests;
