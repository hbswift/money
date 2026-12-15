//! Reading a Money file offered for import, and copying it in as a new book. Synchronous, like
//! the rest of `folder` (which re-exports these); the source file is never changed.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::crypt::Lock;
use super::folder::{Access, PlaceError, ReadError, create_with, read_with};
use crate::model::book::{name_from_file, numbered_name};
use crate::model::{BookSummary, Data};

/// What a file offered for import holds, read before anything is created.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub summary: BookSummary,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// The file is encrypted (and the password given opened it).
    pub encrypted: bool,
}

#[cfg(test)]
/// Reads `source` for the import preview. Changes nothing anywhere.
pub fn inspect(source: &Path) -> Result<Preview, ReadError> {
    inspect_with(source, None)
}

/// [`inspect`], with the password of an encrypted file: asked for before the preview.
pub fn inspect_with(source: &Path, password: Option<&str>) -> Result<Preview, ReadError> {
    let meta = std::fs::metadata(source).map_err(|e| ReadError::Io(e.to_string()))?;
    if !meta.is_file() {
        return Err(ReadError::Io("it's a folder, not a file".into()));
    }
    let (data, lock) = read_with(source, password.map_or(Access::None, Access::Password))?;
    // A file from a newer Money that this build can read is still never imported: the new
    // book would drop what this build doesn't know (and writing it is refused). Said now, in
    // the preview, not after Import.
    if data.is_newer() {
        return Err(ReadError::Newer(u64::from(data.level)));
    }
    Ok(Preview { summary: BookSummary::of(&data), size: meta.len(), modified: meta.modified().ok(), encrypted: lock.is_some() })
}

/// The name a book imported from the file at `source` gets: the file's own name
/// (`model::book::name_from_file`), numbered on when a book in `taken` has it.
pub fn import_name(source: &Path, taken: &[String]) -> String {
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    numbered_name(&name_from_file(&stem), taken)
}

#[cfg(test)]
/// Copies the Money file at `source` in as a new book `name`. The source is read (again, in
/// case it changed since the preview) and never modified.
pub fn import(root: &Path, name: &str, source: &Path) -> Result<(PathBuf, Data), String> {
    import_with(root, name, source, None).map(|(_, p, d, _, _)| (p, d))
}

type Imported = (String, PathBuf, Data, Option<Lock>, super::revision::Revision);

/// [`import`], with the password of an encrypted file. The book keeps the colour and the icon
/// the file has. If a book called `name` has appeared since the name was chosen, the next
/// free numbered name is taken instead (never an existing book's file); the name it got
/// comes back first. An encrypted file's book keeps that password under a salt and key of
/// its own (derived again), so it shares nothing in the Keychain with the book the file came
/// from; its lock comes back so it can be saved again.
pub fn import_with(root: &Path, name: &str, source: &Path, password: Option<&str>) -> Result<Imported, String> {
    let (mut data, lock) = read_with(source, password.map_or(Access::None, Access::Password)).map_err(|e| format!("{e}: {}", e.detail()))?;
    // A password was typed for it, so its preview said "encrypted, and keeps its password":
    // a readable file there now is another file. Nothing is imported under that promise.
    if password.is_some() && lock.is_none() {
        return Err("the file has changed since it was read (it was encrypted, and isn't now): choose it again".into());
    }
    let lock = match (lock, password) {
        (Some(_), Some(p)) => Some(Lock::new(p).map_err(|e| format!("Money couldn't make the book's key ({e})"))?),
        (lock, _) => lock,
    };
    // A new book in this app (the file may be someone else's export): what its owner allowed
    // to be sent to price services isn't allowed here. Refresh prices starts switched off.
    data.withdraw_price_consent();
    let mut name = name.to_owned();
    // A name taken in the moment since it was chosen: count on, a few times at most.
    for _ in 0..20 {
        match create_with(root, &name, &data, lock.as_ref()) {
            Ok((path, revision)) => return Ok((name, path, data, lock, revision)),
            Err(PlaceError::Exists) => {
                let taken: Vec<String> = super::folder::list(root, &Default::default()).into_iter().map(|b| b.name).chain([name.clone()]).collect();
                name = numbered_name(&name, &taken);
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!("there's already a book called \u{201c}{name}\u{201d}"))
}
