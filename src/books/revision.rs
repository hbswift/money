//! The store compares both identity and bytes with what it actually opened or wrote.
//! Listing a book (including during a retry) never changes that baseline. An exchange
//! retains the exact old inode even if another writer raced the last comparison.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};
use sha2::{Digest, Sha256};

use super::crypt::Lock;
use super::write;
use crate::model::Data;

pub type Revisions = HashMap<PathBuf, Revision>;

#[derive(Debug)]
pub struct Revision {
    // Pin the inode until we replace this baseline. Without an open handle,
    // unlink + recreate can reuse the same inode even for a different file.
    _file: File,
    identity: (u64, u64),
    digest: [u8; 32],
}

pub const CONFLICT: &str = "The book changed, moved or was deleted outside Money. Save your changes as a separate copy.";

impl Revision {
    /// Read and identify the same open descriptor, never a later lookup of its name.
    pub fn read(path: &Path) -> io::Result<(Vec<u8>, Self)> {
        let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let mut f = File::options().read(true).custom_flags(flags.bits() as i32).open(path)?;
        let meta = f.metadata()?;
        if !meta.is_file() {
            return Err(io::Error::other("expected a regular book file"));
        }
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        let digest = Sha256::digest(&bytes).into();
        Ok((bytes, Self { _file: f, identity: (meta.dev(), meta.ino()), digest }))
    }

    pub fn check(&self, path: &Path) -> io::Result<Vec<u8>> {
        match Self::read(path) {
            Ok((bytes, seen)) if seen.identity == self.identity && seen.digest == self.digest => Ok(bytes),
            _ => Err(io::Error::other(CONFLICT)),
        }
    }
}

/// The verified temporary file itself becomes the baseline. Never adopt someone
/// else's replacement by re-reading the destination after publishing our write.
pub fn verify(tmp: &Path, data: &Data, lock: Option<&Lock>, bytes: &[u8]) -> io::Result<Revision> {
    let (read, revision) = Revision::read(tmp)?;
    if read != bytes {
        return Err(io::Error::other("the bytes written did not read back correctly"));
    }
    write::verify_bytes(&read, data, lock)?;
    Ok(revision)
}

fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE).map_err(io::Error::from)
}

/// Only an unchanged book can be replaced. Never fall back to a clobbering rename on
/// file systems without atomic exchange. The backup receives the exact checked bytes.
pub fn replace(
    path: &Path, previous: &Revision, data: &Data, lock: Option<&Lock>,
    before: impl FnOnce(&[u8]) -> io::Result<()>,
) -> io::Result<Revision> {
    let old = previous.check(path)?;
    let bytes = write::file_bytes(data, lock)?;
    let tmp = write::write_tmp(path, &bytes)?;
    // Leave the file sweepable as an ordinary .tmp while verifying it and
    // keeping history. Only the exchange itself can displace another file.
    let displaced = tmp.with_extension("exchange");
    let result = (|| {
        let next = verify(&tmp, data, lock, &bytes)?;
        before(&old)?;
        next.check(&tmp)?;
        previous.check(path)?;
        renameat_with(CWD, &tmp, CWD, &displaced, RenameFlags::NOREPLACE)?;
        Ok::<_, io::Error>(next)
    })();
    let next = match result {
        Ok(next) => next,
        Err(e) => {
            fs::remove_file(tmp).ok();
            return Err(e);
        }
    };
    publish(path, previous, &displaced, next)
}

fn publish(path: &Path, previous: &Revision, displaced: &Path, next: Revision) -> io::Result<Revision> {
    if let Err(e) = exchange(displaced, path) {
        if next.check(displaced).is_ok() {
            fs::remove_file(displaced)?;
        }
        return Err(if e.kind() == io::ErrorKind::NotFound { io::Error::other(CONFLICT) } else { e });
    }
    // Check what was *actually* displaced. A writer may have arrived even after
    // the last comparison. Failure to remove the previous version also rolls
    // back, so changing a password cannot silently leave a readable file here.
    let error = if next.check(path).is_ok() && previous.check(displaced).is_ok() {
        match fs::remove_file(displaced) {
            Ok(()) => return Ok(next),
            Err(e) => e,
        }
    } else {
        io::Error::other(CONFLICT)
    };
    if next.check(path).is_ok() && exchange(displaced, path).is_ok() && next.check(displaced).is_ok() {
        fs::remove_file(displaced)?;
        return Err(error);
    }
    Err(io::Error::other(format!("{CONFLICT} A displaced file was kept at {}.", displaced.display())))
}

/// Unlike an abandoned temp file this may be the only copy of an external edit.
/// Keep it and identify it for recovery, including after a crash during exchange.
pub fn interrupted(dir: &Path) -> impl Iterator<Item = String> {
    fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok).filter_map(|entry| {
        let file = entry.file_name();
        let name = file.to_str()?;
        (name.starts_with('.') && name.contains(".json.") && name.ends_with(".exchange")).then(|| {
            format!("A save was interrupted. Check the file at {} before removing it. It may contain a readable copy of a book.", entry.path().display())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::crypt::Cost;
    use crate::model::demo;
    use crate::testutil::TempDir;

    #[test]
    fn an_edit_or_replacement_in_the_last_gap_is_rolled_back_and_a_deletion_stays_deleted() {
        let dir = TempDir::new("exchange");
        let path = dir.0.join("Home.json");
        let key = Lock::with_cost("old", Cost::TEST).unwrap();
        let new = Lock::with_cost("new", Cost::TEST).unwrap();
        for lock in [None, Some(&key)] {
            for change in ["edit", "replace", "recreate", "delete"] {
                let original = write::file_bytes(&demo::data(), lock).unwrap();
                fs::write(&path, &original).unwrap();
                let (_, previous) = Revision::read(&path).unwrap();
                let outside = write::file_bytes(&Data::new_file(), lock).unwrap();
                let local = write::file_bytes(&Data::new_file(), Some(&new)).unwrap();
                let staged = dir.0.join(".Home.json.1-1.exchange");
                fs::write(&staged, &local).unwrap();
                let next = verify(&staged, &Data::new_file(), Some(&new), &local).unwrap();
                previous.check(&path).unwrap();
                match change {
                    "edit" => fs::write(&path, &outside),
                    "replace" => fs::rename(write::write_tmp(&path, &original).unwrap(), &path),
                    "recreate" => {
                        fs::remove_file(&path).unwrap();
                        fs::write(&path, &original)
                    }
                    _ => fs::remove_file(&path),
                }.unwrap();
                let save = publish(&path, &previous, &staged, next);
                assert!(save.is_err());
                write::sweep_temps(&dir.0);
                match change {
                    "delete" => assert!(!path.exists()),
                    "replace" | "recreate" => {
                        assert_eq!(fs::read(&path).unwrap(), original);
                        assert!(previous.check(&path).is_err(), "same bytes, different inode");
                    }
                    _ => assert_eq!(fs::read(&path).unwrap(), outside),
                }
                assert_eq!(fs::read_dir(&dir.0).unwrap().count(), usize::from(path.exists()));
            }
        }
    }
}
