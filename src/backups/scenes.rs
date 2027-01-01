//! Scenes for backups (windows 01–12 of the design, and the chapter's other states). The
//! history is made up in memory, as the store would report it (`State`); no scene touches a
//! folder. Times are local, on the demo's Nov 20, 2026.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use chrono::{NaiveDate, NaiveDateTime};

use super::Readable;
use super::extra::Problem;
use super::restore::Origin;
use super::state::{Copy, Failure, Folder, History, State, Status, Used};
use crate::app::{App, Route, Scene};
use crate::books::folder::{Preview, ReadError};
use crate::books::scenes::{family, family_on};
use crate::books::vault::Security;
use crate::books::{BookFile, ImportBook};
use crate::model::book::BookSummary;
use crate::model::retention::Kept;
use crate::model::{BookColor, BookIcon, Data, Date, demo};

/// The history's folder scenes show.
const SHOWN_BACKUPS: &str = "/Users/you/Library/Application Support/Money/Backups";
/// The extra folder: a removable disk called Archive.
const ARCHIVE: &str = "/Volumes/Archive/Money backups";

fn at(m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, m, d).and_then(|d| d.and_hms_opt(h, min, 0)).unwrap_or_default()
}

fn copy(book: &str, folder: &str, t: NaiveDateTime, kb: u64, encrypted: bool, kept: Kept) -> Copy {
    let path = PathBuf::from(SHOWN_BACKUPS).join(folder).join(t.format("%Y-%m-%d %H%M%S").to_string()).join(format!("{book}.json"));
    Copy { path, at: t, size: kb * 1_000, encrypted, kept }
}

/// Home's eight copies: four encrypted, then four readable (the design's fixture).
fn home() -> History {
    use Kept::*;
    let rows = [
        (at(11, 20, 9, 0), 212, true, Daily),
        (at(11, 19, 19, 15), 212, true, Daily),
        (at(11, 16, 18, 40), 211, true, Daily),
        (at(11, 12, 8, 5), 210, true, Daily),
        (at(11, 3, 9, 20), 209, false, Daily),
        (at(10, 31, 16, 10), 207, false, Daily),
        (at(9, 30, 18, 32), 203, false, Monthly),
        (at(8, 31, 19, 46), 199, false, Monthly),
    ];
    History {
        name: "Home".into(),
        dir: PathBuf::from(SHOWN_BACKUPS).join("Home"),
        color: BookColor::Blue,
        icon: BookIcon::House,
        deleted: None,
        copies: rows.into_iter().map(|(t, kb, enc, kept)| copy("Home", "Home", t, kb, enc, kept)).collect(),
    }
}

/// Cabin, deleted on Nov 4: three encrypted copies, kept until Jan 3, 2027.
fn cabin() -> History {
    History {
        name: "Cabin".into(),
        dir: PathBuf::from(SHOWN_BACKUPS).join("Cabin"),
        color: BookColor::Teal,
        icon: BookIcon::House,
        deleted: Date::new(2026, 11, 4),
        copies: vec![
            copy("Cabin", "Cabin", at(11, 4, 8, 42), 34, true, Kept::Daily),
            copy("Cabin", "Cabin", at(10, 29, 13, 33), 33, true, Kept::Daily),
            copy("Cabin", "Cabin", at(9, 27, 8, 22), 30, true, Kept::Monthly),
        ],
    }
}

fn archive(last_ok: Option<NaiveDateTime>, failure: Option<Failure>) -> Folder {
    Folder { path: PathBuf::from(ARCHIVE), last_ok, failure }
}

fn used(there: bool) -> Vec<Used> {
    vec![Used { path: PathBuf::from(ARCHIVE), there }]
}

/// The family's books on `route`, Home's history and Cabin's, copying to Archive (last
/// today at 9:00 AM).
fn backed_up(route: Route) -> App {
    let mut s = family(route);
    s.backups.state = State { status: Status::Ready, books: vec![home(), cabin()], folder: Some(archive(Some(at(11, 20, 9, 0)), None)), used: used(true), rebuilt: false, seq: 0 };
    s
}

/// The Backups page over [`backed_up`].
fn page() -> App {
    let mut s = backed_up(Route::Settings);
    s.backups.page = true;
    s
}

/// A backup of Home chosen for restoring: the preview, with what reading it found.
fn restoring(s: &mut App, copy_at: NaiveDateTime, preview: Result<Preview, ReadError>) {
    let path = PathBuf::from(SHOWN_BACKUPS).join("Home").join(copy_at.format("%Y-%m-%d %H%M%S").to_string()).join("Home.json");
    let name = crate::books::folder::import_name(&path, &s.taken_names());
    let mut f = ImportBook::new(path, name);
    f.preview = Some(preview);
    f.backup = Some(Origin { book: "Home".into(), at: copy_at });
    s.books.import = Some(f);
}

fn home_preview(encrypted: bool, kb: u64) -> Preview {
    let mut d = demo::data();
    d.settings.icon = BookIcon::House;
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_000_000);
    Preview { summary: BookSummary::of(&d), size: kb * 1_000, modified: Some(modified), encrypted, receipts_found: 0 }
}

fn locked_home() -> ReadError {
    ReadError::Locked { color: BookColor::Blue, icon: BookIcon::House, wrong: false }
}

/// Home encrypted, unlocked until 6:00 PM, Touch ID on (window 07).
fn secured(s: &mut App) {
    let at = s.vault_now() - 3 * 3_600;
    s.books.security = Some(Security { id: "salt".into(), last_active: at, window: 12 * 3_600, touch_id: true, can_touch_id: true });
}

/// The first-launch screen with only Cabin's backups left (window 10).
fn last_book_gone(s: &mut App) {
    *s = App::scene(Data::new_file(), Route::Overview);
    s.book = None;
    s.books.list.clear();
    s.backups.state = State { status: Status::Ready, books: vec![cabin()], folder: Some(archive(Some(at(11, 4, 8, 42)), None)), used: used(true), rebuilt: false, seq: 0 };
}

pub const SCENES: &[Scene] = &[
    // ---- The windows ----
    ("settings-backups", |s| *s = backed_up(Route::Settings)),
    ("settings-backups-history", |s| *s = page()),
    ("settings-backups-first", |s| {
        // Home has just been made: no history, no folder.
        let mut home = Data::new_file();
        home.settings.icon = BookIcon::House;
        *s = family(Route::Settings);
        s.data = home;
        s.backups.state = State { status: Status::Ready, books: Vec::new(), folder: None, used: Vec::new(), rebuilt: false, seq: 0 };
        s.backups.page = true;
    }),
    ("settings-backups-folder", |s| {
        // Archive chosen in the folder dialog, before Start copying.
        *s = page();
        s.backups.state.folder = None;
        s.backups.review = Some(super::Review { path: PathBuf::from(ARCHIVE), checking: false, problem: None });
    }),
    ("settings-backups-offline", |s| {
        // Archive unplugged; its last copy was Nov 16 at 6:40 PM.
        *s = page();
        s.backups.state.folder = Some(archive(Some(at(11, 16, 18, 40)), Some(Failure::Unavailable)));
        s.backups.state.used = used(false);
    }),
    ("settings-backups-stop", |s| {
        *s = page();
        s.backups.stopping = true;
    }),
    ("settings-backups-password", |s| {
        // A password just set on Home again: four readable copies left on this Mac.
        *s = backed_up(Route::Settings);
        secured(s);
        s.backups.readable = Some(Readable { book: "Home".into(), count: Some(4), receipts: 0, busy: false, failed: 0 });
    }),
    ("settings-backups-unreadable", |s| {
        *s = backed_up(Route::Settings);
        secured(s);
        s.backups.readable = Some(Readable { book: "Home".into(), count: None, receipts: 0, busy: false, failed: 0 });
    }),
    ("settings-backups-delete", |s| {
        // Delete on the open Home: Nora opens next; its eight copies stay until Jan 19, 2027.
        *s = backed_up(Route::Settings);
        s.books.delete = Some("Home".into());
    }),
    ("settings-backups-deleted", |s| {
        *s = page();
        s.backups.deleted_scope = true;
    }),
    ("books-first-launch-recovery", last_book_gone),
    ("books-restore-locked", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Err(locked_home()));
        if let Some(f) = &mut s.books.import {
            f.file_password.edit.focused = true;
        }
    }),
    ("books-restore-preview", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Ok(home_preview(true, 212)));
    }),
    // ---- The chapter's other states ----
    ("settings-backups-off", |s| {
        *s = page();
        s.backups.state.folder = None;
    }),
    ("settings-backups-first-checking", |s| {
        // The first extra folder, chosen and still being looked at (not recorded yet).
        *s = page();
        s.backups.state.folder = None;
        s.backups.checking = true;
    }),
    ("settings-backups-pending", |s| {
        *s = page();
        s.backups.state.folder = Some(archive(None, None));
    }),
    ("settings-backups-choose-denied", |s| {
        *s = page();
        s.backups.state.folder = None;
        s.backups.review = Some(super::Review { path: PathBuf::from(ARCHIVE), checking: false, problem: Some(Problem::Denied) });
    }),
    ("settings-backups-choose-managed", |s| {
        *s = page();
        s.backups.state.folder = None;
        let inside = PathBuf::from(SHOWN_BACKUPS).join("Home");
        s.backups.review = Some(super::Review { path: inside, checking: false, problem: Some(Problem::Managed) });
    }),
    ("settings-backups-copy-failed", |s| {
        *s = page();
        s.backups.state.folder = Some(archive(None, Some(Failure::Failed)));
    }),
    ("settings-backups-local-error", |s| {
        *s = page();
        s.notice = Some("Money couldn\u{2019}t keep a backup of Home. Check free space and try saving again.".into());
    }),
    ("settings-backups-loading", |s| {
        *s = page();
        s.backups.state.status = Status::Loading;
    }),
    ("settings-backups-list-error", |s| {
        *s = page();
        s.backups.state = State { status: Status::Failed("Permission denied".into()), ..State::default() };
    }),
    ("settings-backups-no-deleted", |s| {
        *s = page();
        s.backups.state.books.retain(|h| h.deleted.is_none());
        s.backups.deleted_scope = true;
    }),
    ("settings-backups-remove-failed", |s| {
        *s = backed_up(Route::Settings);
        secured(s);
        s.backups.readable = Some(Readable { book: "Home".into(), count: Some(1), receipts: 0, busy: false, failed: 1 });
    }),
    ("settings-backups-no-readable", |s| {
        // Nothing readable was left: the normal encrypted state, no question.
        *s = backed_up(Route::Settings);
        secured(s);
    }),
    ("settings-backups-before-deadline", |s| {
        // Cabin on Jan 2, 2027: still there, until Jan 3.
        *s = page();
        s.today = Date::new(2027, 1, 2).unwrap_or_else(demo::today);
        s.backups.deleted_scope = true;
    }),
    ("settings-backups-rename", |s| {
        // Home renamed Household: its history follows it.
        *s = family_on("Home", Route::Settings);
        rename_home(s);
        let mut h = home();
        h.name = "Household".into();
        h.dir = PathBuf::from(SHOWN_BACKUPS).join("Household");
        s.backups.state = State { status: Status::Ready, books: vec![h, cabin()], folder: Some(archive(Some(at(11, 20, 9, 0)), None)), used: used(true), rebuilt: false, seq: 0 };
        s.backups.page = true;
    }),
    ("books-recovery-list", |s| {
        last_book_gone(s);
        s.backups.recovery = true;
    }),
    ("books-restore-readable", |s| {
        *s = page();
        restoring(s, at(11, 3, 9, 20), Ok(home_preview(false, 209)));
    }),
    ("books-restore-wrong-password", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Err(ReadError::Locked { color: BookColor::Blue, icon: BookIcon::House, wrong: true }));
        if let Some(f) = &mut s.books.import {
            f.file_password = crate::ui::PasswordDraft::holding("not this one");
            f.file_password.error = Some("That isn't this file's password.".into());
            f.file_password.edit.focused = true;
        }
    }),
    ("books-restore-missing", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Err(ReadError::Io("No such file or directory".into())));
    }),
    ("books-restore-damaged", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Err(ReadError::Damaged("it ends before it is complete".into())));
    }),
    ("books-restore-changed", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Ok(home_preview(true, 213)));
        if let Some(f) = &mut s.books.import {
            f.error = Some(super::restore::CHANGED.into());
        }
    }),
    ("books-restore-newer", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Err(ReadError::Newer(3)));
    }),
    ("books-restore-write-failed", |s| {
        *s = page();
        restoring(s, at(11, 20, 9, 0), Ok(home_preview(true, 212)));
        if let Some(f) = &mut s.books.import {
            f.error = Some(super::restore::FAILED.into());
        }
    }),
    ("books-restore-race", |s| {
        // Home 2 was taken while the preview was up: the book is Home 3, and the app says so.
        *s = backed_up(Route::Overview);
        s.book = Some("Home 3".into());
        s.notice = Some("Imported as Home 3.".into());
    }),
    ("books-newer-read-only", |s| {
        // Home saved by a newer Money: looked at, not changed.
        *s = family(Route::Overview);
        s.data.level = crate::model::LEVEL + 1;
    }),
    ("books-newer-unreadable", |s| {
        *s = family(Route::Overview);
        s.show_newer("Home".into(), BookColor::Blue, BookIcon::House);
    }),
    ("books-recovered-newer", |s| {
        *s = family(Route::Overview);
        s.notice = Some("Put Home.json back in Books.".into());
    }),
];

/// The family with Home renamed Household (as the folder would list it).
fn rename_home(s: &mut App) {
    s.book = Some("Household".into());
    for b in &mut s.books.list {
        if b.name == "Home" {
            *b = BookFile { name: "Household".into(), path: b.path.with_file_name("Household.json"), ..b.clone() };
        }
    }
}
