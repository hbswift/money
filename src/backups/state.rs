//! What the store's thread says about the backups (`history::list`), as the screens read it:
//! every book's history on this Mac (live and deleted), and the extra folder. Plain data:
//! scenes make one up, tests compare them.

use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use crate::model::retention::{Kept, deadline};
use crate::model::{BookColor, BookIcon, Date};

/// The backups as last read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub status: Status,
    /// Every book with a history on this Mac, live ones first by name, then deleted ones,
    /// the latest deletion first.
    pub books: Vec<History>,
    /// The extra folder, while one is chosen.
    pub folder: Option<Folder>,
    /// Every extra folder ever chosen on this Mac (copies there are never removed).
    pub used: Vec<Used>,
    /// The catalog was damaged and has just been made again (said once, in the notice).
    pub rebuilt: bool,
    /// When the store read it (a count): of two that cross on the way, the later stands.
    pub seq: u64,
}

/// An extra folder chosen at some time, and whether it is there now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    pub path: PathBuf,
    pub there: bool,
}

/// Whether the history has been read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Not yet (the page says "Reading backups…").
    #[default]
    Loading,
    Ready,
    /// It couldn't be read (the page says so, with Try again).
    Failed(String),
}

/// One book's copies on this Mac.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    /// The book's name (its name when it was deleted, for a deleted one).
    pub name: String,
    /// Its folder in the history.
    pub dir: PathBuf,
    pub color: BookColor,
    pub icon: BookIcon,
    /// When the book was deleted (its copies go 60 days on).
    pub deleted: Option<Date>,
    /// Newest first.
    pub copies: Vec<Copy>,
}

impl History {
    /// The day a deleted book's copies go.
    pub fn deadline(&self) -> Option<Date> {
        self.deleted.map(|d| Date::from_naive(deadline(d.naive())))
    }

    /// The copies whose file is readable (no password).
    pub fn readable(&self) -> usize {
        self.copies.iter().filter(|c| !c.encrypted).count()
    }
}

/// One copy: a whole Money file, as the book was before a change on that day.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub path: PathBuf,
    /// When it was made (local time).
    pub at: NaiveDateTime,
    /// The file's size in bytes.
    pub size: u64,
    /// The file is encrypted (as the book was that day).
    pub encrypted: bool,
    pub kept: Kept,
}

/// The extra folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub path: PathBuf,
    /// When the last copy was written there.
    pub last_ok: Option<NaiveDateTime>,
    /// Why the last try failed, until one works.
    pub failure: Option<Failure>,
}

/// Why copying to the extra folder failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It isn't there (a disk unplugged).
    Unavailable,
    /// It is there, and the copy couldn't be written.
    Failed,
}

/// Why keeping a copy failed: the save's error says so in these words (the book's name, and
/// what went wrong).
#[derive(Debug)]
pub struct KeepFailed(pub String, pub std::io::ErrorKind);

impl std::fmt::Display for KeepFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use std::io::ErrorKind::*;
        match self.1 {
            PermissionDenied | ReadOnlyFilesystem => write!(f, "Money couldn\u{2019}t keep a backup of {}: it can\u{2019}t write to its Backups folder. Check the folder\u{2019}s permissions and try saving again.", self.0),
            _ => write!(f, "Money couldn\u{2019}t keep a backup of {}. Check free space and try saving again.", self.0),
        }
    }
}

impl std::error::Error for KeepFailed {}

impl State {
    /// The live book `name`'s history (names compared ignoring case).
    pub fn live(&self, name: &str) -> Option<&History> {
        self.books.iter().find(|h| h.deleted.is_none() && h.name.to_lowercase() == name.to_lowercase())
    }

    /// The deleted books with copies left.
    pub fn deleted(&self) -> impl Iterator<Item = &History> {
        self.books.iter().filter(|h| h.deleted.is_some())
    }
}

/// How the extra folder is called on screen: a removable disk's name (`/Volumes/Archive/…`
/// is "Archive"), else the folder's own name.
pub fn destination_name(path: &Path) -> String {
    let parts: Vec<String> = path.components().filter_map(|c| match c {
        std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
        _ => None,
    }).collect();
    if parts.first().map(String::as_str) == Some("Volumes") && parts.len() >= 2 {
        return parts[1].clone();
    }
    parts.last().cloned().unwrap_or_else(|| path.display().to_string())
}

/// A file's size: `{bytes} bytes` below 1,000, whole KB (rounded up) below 1,000,000, MB to
/// one decimal from there.
pub fn size_words(bytes: u64) -> String {
    if bytes < 1_000 {
        format!("{bytes} bytes")
    } else if bytes < 1_000_000 {
        format!("{} KB", bytes.div_ceil(1_000))
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    }
}

/// `9:00 AM`.
pub fn time_words(at: NaiveDateTime) -> String {
    at.format("%-I:%M %p").to_string()
}

/// `count` copies: "1 backup", "8 backups", "No backups".
pub fn count_words(count: usize) -> String {
    match count {
        0 => "No backups".to_owned(),
        1 => "1 backup".to_owned(),
        n => format!("{n} backups"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removable_disk_is_called_by_its_name() {
        assert_eq!(destination_name(Path::new("/Volumes/Archive/Money backups")), "Archive");
        assert_eq!(destination_name(Path::new("/Users/you/Google Drive/Money")), "Money");
    }

    #[test]
    fn sizes_read_as_the_design_says() {
        assert_eq!(size_words(999), "999 bytes");
        assert_eq!(size_words(1_000), "1 KB");
        assert_eq!(size_words(212_000), "212 KB");
        assert_eq!(size_words(211_001), "212 KB");
        assert_eq!(size_words(1_000_000), "1.0 MB");
        assert_eq!(size_words(1_250_000), "1.2 MB");
    }

    #[test]
    fn counts() {
        assert_eq!(count_words(0), "No backups");
        assert_eq!(count_words(1), "1 backup");
        assert_eq!(count_words(8), "8 backups");
    }
}
