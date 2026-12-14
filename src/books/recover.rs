//! Putting back the books an older Money set aside (TODO item 13). A build from before the
//! format guard knows only file version 1; asked to open a book this build saved (version 2)
//! it renames it to `<Name>.json.corrupt-<time>`, unchanged, and it drops out of the list.
//! At every start this build looks for such files and puts each back as the book it was.
//!
//! Only a file this build can read is put back: a plain book that parses, or an encrypted
//! one whose envelope is whole (its checksum holds; its password isn't needed for that). A
//! file that really is damaged stays aside, as the corrupt-file rule left it. Only to a name
//! nothing has: a book at that name stays, and the file aside is left where it is, and said.
//! When several files aside share a name, the newest is the one considered.

use std::path::{Path, PathBuf};

use super::crypt::Envelope;
use super::folder::{self, books_dir};

const MARK: &str = ".json.corrupt-";

/// What was found aside, and what became of it.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovered {
    /// The file is the book `file` again.
    PutBack { file: String },
    /// A book has that name; the file aside (`aside`, its name in Books) was left as it was.
    Taken { file: String, aside: String },
}

impl Recovered {
    /// The notice's words.
    pub fn words(&self) -> String {
        match self {
            Recovered::PutBack { file } => format!("Put {file} back in Books."),
            Recovered::Taken { file, aside } => format!("{file} is already in Books. The other file was left where it was, as {aside} in the Books folder: rename it to end in .json and import it to open it as another book."),
        }
    }
}

/// Whether `bytes` are a book this build can read: a plain book that parses, or a whole
/// envelope.
fn readable(bytes: &[u8]) -> bool {
    folder::parse(bytes).is_ok() || Envelope::parse(bytes).is_ok()
}

/// `<Name>.json.corrupt-<YYYYMMDD-HHMMSS>` (with `-<n>` when that was taken), exactly as the
/// corrupt-file rule names a file it sets aside: the book's name and the stamp. Anything
/// else, a live book whose name merely contains the marker included, is no file aside.
pub fn aside_parts(file: &str) -> Option<(String, String)> {
    let at = file.rfind(MARK)?;
    let stamp = &file[at + MARK.len()..];
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = stamp.splitn(3, '-');
    let (day, time, n) = (parts.next()?, parts.next()?, parts.next());
    (digits(day, 8) && digits(time, 6) && n.is_none_or(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).then(|| (file[..at].to_owned(), stamp.to_owned()))
}

/// Looks in `root`'s Books folder and puts back what an older Money set aside.
pub fn put_back(root: &Path) -> Vec<Recovered> {
    let dir = books_dir(root);
    let Ok(entries) = std::fs::read_dir(&dir) else { return Vec::new() };
    // The newest file aside per book name: by time, then by its number (`-10` after `-9`).
    let order = |stamp: &str| {
        let mut parts = stamp.splitn(3, '-');
        let (day, time) = (parts.next().unwrap_or_default().to_owned(), parts.next().unwrap_or_default().to_owned());
        (day, time, parts.next().map_or(0, |n| n.parse::<u64>().unwrap_or(u64::MAX)))
    };
    let mut newest: Vec<(String, String, PathBuf)> = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let Some(file) = e.file_name().to_str().map(str::to_owned) else { continue };
        let Some((name, stamp)) = aside_parts(&file) else { continue };
        if name.is_empty() || name.starts_with('.') || !e.path().is_file() {
            continue;
        }
        match newest.iter_mut().find(|(n, ..)| *n == name) {
            Some((_, s, p)) if order(&stamp) > order(s) => {
                *s = stamp;
                *p = e.path();
            }
            Some(_) => {}
            None => newest.push((name, stamp, e.path())),
        }
    }
    newest.sort_by(|a, b| a.0.cmp(&b.0));
    let mut done = Vec::new();
    for (name, _, aside) in newest {
        let Ok(bytes) = std::fs::read(&aside) else { continue };
        if !readable(&bytes) {
            continue;
        }
        let file = folder::file_name(&name);
        let aside_name = aside.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let target = folder::book_path(root, &name);
        let taken = folder::names(root).iter().any(|n| n.to_lowercase() == name.to_lowercase());
        if taken {
            done.push(Recovered::Taken { file, aside: aside_name });
            continue;
        }
        match folder::move_no_clobber(&aside, &target) {
            Ok(()) => done.push(Recovered::PutBack { file }),
            Err(folder::PlaceError::Exists) => done.push(Recovered::Taken { file, aside: aside_name }),
            Err(folder::PlaceError::Io(_)) => {}
        }
    }
    done
}

#[cfg(test)]
#[path = "recover_tests.rs"]
mod tests;
