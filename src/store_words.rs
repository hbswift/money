//! What the store's thread writes in the log (`crate::log`) for each [`Job`] and each
//! [`Reply`]: the book's name, the file's path, the full error text. Never a password (a
//! [`Secret`](crate::books::crypt::Secret) is only said to be there), a salt, or anything from
//! inside a book.

use super::{Job, Reply};
use crate::books::folder::ReadError;

/// "with a password" / "without a password".
fn with(password: bool) -> &'static str {
    if password { "with a password" } else { "without a password" }
}

impl Job {
    /// The job in the log's words.
    pub(super) fn words(&self) -> String {
        match self {
            Job::List => "list the books".to_owned(),
            Job::Open { name } => format!("open \u{201c}{name}\u{201d}"),
            Job::Unlock { name, .. } => format!("unlock \u{201c}{name}\u{201d} with its password"),
            Job::UnlockWithTouchId { name } => format!("unlock \u{201c}{name}\u{201d} with Touch ID"),
            Job::Lock { name } => format!("lock \u{201c}{name}\u{201d}"),
            Job::SecureSession { .. } => "invalidate remembered unlocks after a system lock or sleep".into(),
            Job::Expire { policy, .. } => format!("lock the books in the background whose time is up (the time-to-lock is now {} seconds)", policy.seconds()),
            Job::TouchId { name, on } => format!("turn Touch ID {} for \u{201c}{name}\u{201d}", if *on { "on" } else { "off" }),
            Job::SetPassword { name, current, new, .. } => match (current.is_some(), new.is_some()) {
                (false, true) => format!("set a password for \u{201c}{name}\u{201d}"),
                (true, true) => format!("change the password of \u{201c}{name}\u{201d}"),
                (_, false) => format!("remove the password of \u{201c}{name}\u{201d}"),
            },
            Job::Create { name, password, .. } => format!("create \u{201c}{name}\u{201d} {}", with(password.is_some())),
            Job::Inspect { source, password } => format!("read {} for import, {}", source.display(), with(password.is_some())),
            Job::Import { name, source, password, .. } => format!("import {} as \u{201c}{name}\u{201d}, {}", source.display(), with(password.is_some())),
            Job::Rename { from, to } => format!("rename \u{201c}{from}\u{201d} to \u{201c}{to}\u{201d}"),
            Job::Trash { name } => format!("move \u{201c}{name}\u{201d} to the Trash"),
            Job::Export { book, dest, .. } => format!("export \u{201c}{book}\u{201d} to {}", dest.display()),
            Job::WriteCsv { book, dest, rows, .. } => format!("write a CSV of {rows} rows from \u{201c}{book}\u{201d} to {}", dest.display()),
            Job::ReadCsvFiles { paths, .. } => format!("read {} CSV file(s) for import", paths.len()),
            Job::ExportRaw { book, dest } => format!("copy the file of \u{201c}{book}\u{201d} as it is to {}", dest.display()),
            Job::Backups => "read the backups".to_owned(),
            Job::CheckFolder { path } => format!("check {} as the extra backup folder", path.display()),
            Job::SetFolder { path: Some(path) } => format!("copy backups to {} from now on", path.display()),
            Job::SetFolder { path: None } => "stop copying backups to another folder".to_owned(),
            Job::RetryFolder => "try the extra backup folder again".to_owned(),
            Job::CheckReadable { name } => format!("check for readable backups of “{name}”"),
            Job::ReadFiles { paths, .. } => format!("read {} file(s) chosen for a bill", paths.len()),
            Job::AddReceipts { book, files, .. } => format!("write {} receipt(s) of \u{201c}{book}\u{201d}", files.len()),
            Job::DropReceipts { book, files } => format!("take back {} receipt(s) of \u{201c}{book}\u{201d} that weren't saved", files.len()),
            Job::LookReceipts { book, files } => format!("look for the {} receipt(s) of \u{201c}{book}\u{201d}", files.len()),
            // One for every preview: only one that fails is worth a line.
            Job::ReadReceipt { .. } => String::new(),
            Job::SaveReceipt { book, .. } => format!("save a copy of a receipt of \u{201c}{book}\u{201d}"),
            Job::ProtectReceipts { name, .. } => format!("encrypt the readable receipts of \u{201c}{name}\u{201d}"),
            Job::ExportReceipts { book, rows, .. } => format!("export the receipts of {} bill(s) of \u{201c}{book}\u{201d}", rows.len()),
            Job::RemoveReadable { name } => format!("remove the readable backups of \u{201c}{name}\u{201d}"),
        }
    }
}

/// What a book's receipts came to when it was saved in another form.
fn refiled(r: &super::Refile) -> String {
    match (r.changes.len(), r.missing, r.left) {
        (0, 0, 0) => String::new(),
        (n, missing, left) => format!("; {n} receipt(s) written again, {missing} missing, {left} old file(s) still in the folder"),
    }
}

fn outcome<T, E: std::fmt::Display>(result: &Result<T, E>) -> String {
    match result {
        Ok(_) => "done".to_owned(),
        Err(e) => format!("failed: {e}"),
    }
}

impl Reply {
    /// The reply in the log's words.
    pub(super) fn words(&self) -> String {
        match self {
            Reply::ReadOnly => "folder is read-only".into(),
            Reply::WindowsCleared(_) => "remembered unlocks invalidated".into(),
            Reply::DurationApplied => "lock duration applied".into(),
            Reply::Listed(list) => {
                let locked = list.iter().filter(|b| b.known_locked).count();
                let protected = list.iter().filter(|b| !b.known_locked && matches!(b.summary, Err(ReadError::Locked { .. }))).count();
                let unread: Vec<String> = list
                    .iter()
                    .filter_map(|b| match &b.summary {
                        Err(e) if !matches!(e, ReadError::Locked { .. }) => Some(format!("\u{201c}{}\u{201d} can't be read ({e}: {})", b.name, e.detail())),
                        _ => None,
                    })
                    .collect();
                let mut words = format!("{} book(s) in the folder, {locked} locked, {protected} protected but unchecked", list.len());
                if !unread.is_empty() {
                    words = format!("{words}; {}", unread.join("; "));
                }
                words
            }
            Reply::Opened { name, result } => format!("opening \u{201c}{name}\u{201d}: {}", outcome(result)),
            Reply::Locked { name, touch_id, .. } => {
                format!("\u{201c}{name}\u{201d} is locked ({})", if *touch_id { "a fingerprint opens it" } else { "only its password opens it" })
            }
            Reply::Secured { name, security } => match security {
                Some(s) => format!(
                    "\u{201c}{name}\u{201d} has a password; Touch ID {} for it, and {} be asked for on this Mac",
                    if s.touch_id { "is on" } else { "is off" },
                    if s.can_touch_id { "can" } else { "can't" }
                ),
                None => format!("\u{201c}{name}\u{201d} has no password"),
            },
            Reply::TouchIdFailed { name, why } => format!("Touch ID didn't open \u{201c}{name}\u{201d}: {why}"),
            Reply::TouchIdSet { name, on, result } => format!("Touch ID {} for \u{201c}{name}\u{201d}: {}", if *on { "on" } else { "off" }, outcome(result)),
            Reply::LockRefused { name, why, .. } => format!("\u{201c}{name}\u{201d} wasn't locked: {why}"),
            Reply::KeyKept { name, why } => format!("the unlock-window key of \u{201c}{name}\u{201d} is still in the Keychain: {why}"),
            Reply::WrongPassword { name } => format!("wrong password for \u{201c}{name}\u{201d}"),
            Reply::PasswordSet { name, result } => match result {
                Ok((true, r)) => format!("\u{201c}{name}\u{201d} is encrypted with the new password{}", refiled(r)),
                Ok((false, r)) => format!("\u{201c}{name}\u{201d} has no password any more{}", refiled(r)),
                Err(None) => format!("the password of \u{201c}{name}\u{201d} wasn't changed: the current password given was wrong"),
                Err(Some(why)) => format!("the password of \u{201c}{name}\u{201d} wasn't changed: {why}"),
            },
            Reply::Created { name, result } => format!("creating \u{201c}{name}\u{201d}: {}", outcome(result)),
            Reply::Inspected { source, result } => match result {
                Ok(p) => format!("{} is a Money file ({} bytes{})", source.display(), p.size, if p.encrypted { ", encrypted" } else { "" }),
                Err(ReadError::Locked { wrong: false, .. }) => format!("{} is encrypted: its password is needed", source.display()),
                Err(ReadError::Locked { wrong: true, .. }) => format!("{}: the password given isn't the file's", source.display()),
                Err(e) => format!("{} can't be imported: {e}: {}", source.display(), e.detail()),
            },
            Reply::Renamed { from, to, result } => format!("renaming \u{201c}{from}\u{201d} to \u{201c}{to}\u{201d}: {}", outcome(result)),
            Reply::Trashed { name, result } => match result {
                Ok(went) if went.as_os_str().is_empty() => format!("\u{201c}{name}\u{201d} is in the Trash"),
                Ok(went) => format!("\u{201c}{name}\u{201d} is in the Trash, at {}", went.display()),
                Err(why) => format!("\u{201c}{name}\u{201d} wasn't moved to the Trash: {why}"),
            },
            Reply::CsvWritten { dest, rows, result } => format!("writing a CSV of {rows} rows to {}: {}", dest.display(), match result { Ok(()) => "written".to_owned(), Err(e) => format!("{e:?}") }),
            Reply::CsvFilesRead { results, .. } => {
                let ok = results.iter().filter(|r| r.result.is_ok()).count();
                let failed = results.len() - ok;
                format!("read {} CSV file(s) for import: {ok} ok, {failed} failed", results.len())
            }
            Reply::Exported { dest, result, .. } => format!("exporting to {}: {}", dest.display(), outcome(result)),
            Reply::Newer { name, .. } => format!("\u{201c}{name}\u{201d} was saved by a newer Money and can't be read here; left as it is"),
            Reply::Backups(state) => {
                let copies: usize = state.books.iter().map(|b| b.copies.len()).sum();
                let folder = match &state.folder {
                    Some(f) => format!("; extra folder {}{}", f.path.display(), match f.failure {
                        Some(crate::backups::state::Failure::Unavailable) => " (unavailable)",
                        Some(crate::backups::state::Failure::Failed) => " (the last copy failed)",
                        None => "",
                    }),
                    None => String::new(),
                };
                match &state.status {
                    crate::backups::state::Status::Failed(e) => format!("the backups couldn't be read: {e}"),
                    _ => format!("{copies} backup(s) of {} book(s), {} deleted{folder}", state.books.len(), state.deleted().count()),
                }
            }
            Reply::FolderChecked { path, result } => match result {
                Ok(()) => format!("{} can be the extra backup folder", path.display()),
                Err(p) => format!("{} can't be the extra backup folder: {}", path.display(), p.words()),
            },
            Reply::FolderDone { path: Some(path), failed: Some(why) } => format!("{} wasn't made the extra backup folder: {why}", path.display()),
            Reply::FolderDone { path: Some(path), failed: None } => format!("{} was looked at for the extra backup folder", path.display()),
            Reply::FolderDone { path: None, .. } => "the extra backup folder was looked at again".to_owned(),
            Reply::ReadableBackups { name, count: None } => format!("couldn't check the readable backups of “{name}”"),
            Reply::ReadableBackups { name, count: Some(c) } => format!("\u{201c}{name}\u{201d} has {} readable backup(s) and {} receipt(s) left on this Mac", c.copies, c.receipts),
            Reply::ReadableRemoved { name, removed, failed } => format!("removed {} readable backup(s) and {} receipt(s) of \u{201c}{name}\u{201d}; {} and {} couldn't be removed", removed.copies, removed.receipts, failed.copies, failed.receipts),
            Reply::FilesRead { files, .. } => format!("{} can be attached", files.iter().filter(|f| f.result.is_ok()).count()),
            Reply::ReceiptsAdded { result, .. } => outcome(result),
            Reply::ReceiptsLooked { lost, .. } if lost.is_empty() => "all there".to_owned(),
            Reply::ReceiptsLooked { lost, .. } => format!("{} can't be shown", lost.len()),
            Reply::ReceiptRead { result: Ok(_), .. } => String::new(),
            Reply::ReceiptRead { result: Err(why), .. } => format!("a receipt couldn't be read: {why:?}"),
            Reply::ReceiptSaved { result, .. } => outcome(result),
            Reply::ReceiptsProtected { result: Ok(r), .. } => format!("done{}", refiled(r)),
            Reply::ReceiptsProtected { result: Err(e), .. } => format!("failed: {e}"),
            Reply::ReceiptsExported { result: Ok(x), .. } => format!("{} file(s) and a list, {} missing", x.files, x.missing),
            Reply::ReceiptsExported { result: Err(e), .. } => format!("failed: {e}"),
        }
    }
}
