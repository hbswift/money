//! Readable receipts under names that aren't a stored file's own: numbered by an export or an
//! extra folder (`….pdf 2`), duplicated by Finder (`… 2.pdf`, `… copy.pdf`), or put by hand under
//! the name of an encrypted one that was lost. No book lists them so, but they are receipts all
//! the same, and a book with a password may leave none of them readable.

use std::io;
use std::path::{Path, PathBuf};

use super::receipts::{holds, is_there, open};
use super::{crypt, receipts, write};
use crate::model::Data;
use crate::model::attachments::{FILE_DIGITS, FileKind, is_readable_name, is_stored_name, sniff};

pub struct Stray {
    pub path: PathBuf,
    /// The stored name to give it: the one it is another copy of, which a book or a backup may
    /// list. None for one under an encrypted file's name, which is another file's.
    pub name: Option<String>,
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

/// The strays in `dir`. An error when one can't be looked at: it may be one.
pub fn list(dir: &Path) -> io::Result<Vec<Stray>> {
    let mut strays = Vec::new();
    if !is_there(dir)? {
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
        } else if let Some(kind) = in_disguise(&e.path())? {
            strays.push(Stray { path: e.path(), name: None, ending: kind.ending().to_owned() });
        }
    }
    Ok(strays)
}

/// What [`take`] renamed, from and to, in order.
pub type Renamed = Vec<(PathBuf, PathBuf)>;

/// Gives each of them a stored file's name, so that it is looked after like any other. One that is
/// the very receipt of `data` whose name is taken by a damaged file changes places with that.
pub fn take(dir: &Path, data: &Data) -> io::Result<Renamed> {
    let mut renamed = Renamed::new();
    let done = list(dir)?.into_iter().try_for_each(|s| {
        let mut to = |from: &Path, to: PathBuf| write::move_no_clobber(from, &to).map(|()| renamed.push((from.to_owned(), to))).map_err(io::Error::other);
        let new = |ending: &str| Ok::<_, io::Error>(dir.join(format!("{}.{ending}", crypt::file_digits().map_err(io::Error::other)?)));
        let Some(name) = s.name else { return to(&s.path, new(&s.ending)?) };
        let own = dir.join(&name);
        if to(&s.path, own.clone()).is_ok() {
            return Ok(());
        }
        let better = data.attachments().any(|(_, a)| a.stored_name().as_ref() == Some(&name) && receipts::read_at(&s.path, a).is_ok() && receipts::read_at(&own, a).is_err());
        if !better {
            return to(&s.path, new(&s.ending)?);
        }
        to(&own, new(&s.ending)?)?;
        to(&s.path, own)
    });
    done.inspect_err(|_| put_back(&renamed))?;
    Ok(renamed)
}

/// Undoes [`take`].
pub fn put_back(renamed: &Renamed) {
    for (from, to) in renamed.iter().rev() {
        write::move_no_clobber(to, from).ok();
    }
}

/// Whether anyone can read a receipt in `dir`, by any name, a half-written one's too. A folder or
/// a file Money can't look into may be one.
pub fn any_readable(dir: &Path) -> bool {
    match (receipts::stored(dir), list(dir)) {
        (Ok(stored), Ok(strays)) => {
            !strays.is_empty() || receipts::any_temps(dir) || stored.iter().any(|n| is_readable_name(n))
        }
        _ => true,
    }
}
