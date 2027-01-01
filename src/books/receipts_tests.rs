//! Stored receipts, one at a time and through a book's whole life.

use super::*;

/// Lets a test run out of room: `.room` in the folder says how many more files fit.
pub(super) fn room(dir: &Path) -> io::Result<()> {
    let at = dir.join(".room");
    let Ok(n) = std::fs::read_to_string(&at) else { return Ok(()) };
    match n.trim().parse::<u32>().unwrap_or(0) {
        0 => Err(io::ErrorKind::StorageFull.into()),
        n => std::fs::write(at, (n - 1).to_string()),
    }
}
