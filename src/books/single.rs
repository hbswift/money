//! One copy of the app at a time (TODO item 13): a lock on the data folder, held for as long
//! as the app runs. A second copy finds it taken, says Money is already open, and quits
//! before it reads or writes anything. The lock is the system's advisory lock on a file of
//! its own beside Books (`std::fs::File::try_lock`, no `unsafe`); it goes when the process
//! does, however it ends, so a crash never leaves the folder locked.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

/// The lock file, in the data folder (not in Books: it is no book).
pub const LOCK_FILE: &str = ".money.lock";

/// The data folder, held by this process while this lives.
#[derive(Debug)]
pub struct DataLock {
    _file: File,
    pub path: PathBuf,
}

/// Why the data folder couldn't be held.
#[derive(Debug)]
pub enum Held {
    /// Another copy of Money has it.
    Elsewhere,
    /// The lock file couldn't be made or locked (an unwritable folder): the app goes on, as
    /// it did before the lock, and its saves will say what is wrong.
    Io(std::io::Error),
}

/// Takes the data folder `root` for this process.
pub fn acquire(root: &Path) -> Result<DataLock, Held> {
    std::fs::create_dir_all(root).map_err(Held::Io)?;
    let path = root.join(LOCK_FILE);
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path).map_err(Held::Io)?;
    match file.try_lock() {
        Ok(()) => Ok(DataLock { _file: file, path }),
        Err(TryLockError::WouldBlock) => Err(Held::Elsewhere),
        Err(TryLockError::Error(e)) => Err(Held::Io(e)),
    }
}

/// What the second copy says before it quits (the native alert's words).
pub const ALREADY_OPEN: (&str, &str) = ("Money is already open", "Use the other Money window to open your books.");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn a_second_holder_is_refused_until_the_first_lets_go() {
        let dir = TempDir::new("single");
        let first = acquire(&dir.0).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(matches!(acquire(&dir.0), Err(Held::Elsewhere)));
        drop(first);
        assert!(acquire(&dir.0).is_ok());
    }

    #[test]
    fn the_lock_file_is_no_book() {
        let dir = TempDir::new("single-file");
        let _held = acquire(&dir.0).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(crate::books::folder::names(&dir.0).is_empty());
        assert!(dir.0.join(LOCK_FILE).exists());
    }
}
