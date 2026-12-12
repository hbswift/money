//! Reading a Money file offered for import, and copying it in as a new book. Synchronous, like
//! the rest of `folder` (which re-exports these); the source file is never changed.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::crypt::Lock;
use super::folder::{Access, ReadError, create_with, read_with};
use crate::model::{BookColor, BookIcon, BookSummary, Data};

/// What a file offered for import holds, read before anything is created.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub summary: BookSummary,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// A book name from the file's name (`Parents-backup.json` → `Parents`).
    pub suggested: String,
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
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Preview {
        summary: BookSummary::of(&data),
        size: meta.len(),
        modified: meta.modified().ok(),
        suggested: crate::model::book::suggest_name(&stem),
        encrypted: lock.is_some(),
    })
}

#[cfg(test)]
/// Copies the Money file at `source` in as a new book `name` with `color`. The source is read
/// (again, in case it changed since the preview) and never modified.
pub fn import(root: &Path, name: &str, color: BookColor, icon: BookIcon, source: &Path) -> Result<(PathBuf, Data), String> {
    import_with(root, name, color, icon, source, None).map(|(p, d, _)| (p, d))
}

/// [`import`], with the password of an encrypted file. The new book keeps that password
/// under a salt and key of its own (derived again), so it shares nothing in the Keychain with
/// the book the file came from; its lock comes back so it can be saved again.
pub fn import_with(root: &Path, name: &str, color: BookColor, icon: BookIcon, source: &Path, password: Option<&str>) -> Result<(PathBuf, Data, Option<Lock>), String> {
    let (mut data, lock) = read_with(source, password.map_or(Access::None, Access::Password)).map_err(|e| format!("{e}: {}", e.detail()))?;
    let lock = match (lock, password) {
        (Some(_), Some(p)) => Some(Lock::new(p).map_err(|e| format!("Money couldn't make the book's key ({e})"))?),
        (lock, _) => lock,
    };
    data.settings.color = color;
    data.settings.icon = icon;
    // A new book in this app (the file may be someone else's export): what its owner agreed
    // to send to price services isn't agreed to here. Its first refresh asks.
    data.withdraw_price_consent();
    let path = create_with(root, name, &data, lock.as_ref()).map_err(|e| e.to_string())?;
    Ok((path, data, lock))
}
