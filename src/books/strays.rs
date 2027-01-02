//! Readable receipts under names that aren't a stored file's own: numbered by an export or an
//! extra folder (`….pdf 2`), duplicated by Finder (`… 2.pdf`, `… copy.pdf`), or put by hand under
//! the name of an encrypted one that was lost. No book lists them so, but they are receipts all
//! the same, and a book with a password may leave none of them readable.

use std::io;
use std::path::{Path, PathBuf};

use super::receipts::{holds, open, real_dir};
use super::{crypt, write};
use crate::model::attachments::{FILE_DIGITS, FileKind, is_readable_name, is_stored_name, sniff};

pub struct Stray {
    pub path: PathBuf,
    /// The stored name to give it: the one it is another copy of, which a book or a backup may
    /// list. None for one under an encrypted file's name, which is another file's.
    name: Option<String>,
    ending: String,
}

/// The stored name that the file called `file` is (another copy of).
pub fn stored_name_of(file: &str) -> Option<String> {
    let finder_made = || {
        let (digits, rest) = file.split_at_checked(FILE_DIGITS)?;
        let ending = rest.strip_prefix(' ')?.rsplit_once('.')?.1;
        Some(format!("{digits}.{ending}")).filter(|n| is_stored_name(n))
    };
    holds(file).map(str::to_owned).or_else(finder_made)
}

/// What the file at `path`, called encrypted, is when anyone can read it. An error when that
/// can't be told.
pub fn in_disguise(path: &Path) -> io::Result<Option<FileKind>> {
    use std::io::Read as _;
    let mut head = Vec::new();
    open(path)?.take(1_024).read_to_end(&mut head)?;
    Ok(if crypt::is_sealed_file(&head) { None } else { sniff(&head) })
}

/// The strays in `dir`.
pub fn list(dir: &Path) -> io::Result<Vec<Stray>> {
    let mut strays = Vec::new();
    if !real_dir(dir) {
        return Ok(strays);
    }
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let Some(file) = e.file_name().into_string().ok().filter(|_| e.file_type().is_ok_and(|t| t.is_file())) else { continue };
        let Some(name) = stored_name_of(&file) else { continue };
        if is_readable_name(&name) {
            if name != file {
                let ending = name.split_once('.').map_or("", |(_, e)| e).to_owned();
                strays.push(Stray { path: e.path(), name: Some(name), ending });
            }
        } else if let Ok(Some(kind)) = in_disguise(&e.path()) {
            strays.push(Stray { path: e.path(), name: None, ending: kind.ending().to_owned() });
        }
    }
    Ok(strays)
}

/// Gives each of them a stored file's name, so that it is looked after like any other.
pub fn take(dir: &Path) -> io::Result<()> {
    for s in list(dir)? {
        if s.name.is_some_and(|n| write::move_no_clobber(&s.path, &dir.join(n)).is_ok()) {
            continue;
        }
        let digits = crypt::file_digits().map_err(io::Error::other)?;
        write::move_no_clobber(&s.path, &dir.join(format!("{digits}.{}", s.ending))).map_err(io::Error::other)?;
    }
    Ok(())
}

/// Whether anyone can read a receipt in `dir`, by any name. A folder Money can't look into may
/// hold one.
pub fn any_readable(dir: &Path) -> bool {
    match (super::receipts::stored(dir), list(dir)) {
        (Ok(stored), Ok(strays)) => !strays.is_empty() || stored.iter().any(|n| is_readable_name(n)),
        _ => true,
    }
}
