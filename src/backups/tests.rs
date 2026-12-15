//! Backups end to end: real files in a temp data folder, the app driven headlessly.

use chrono::TimeZone;
use rune::Runtime;

use crate::app::{App, Route};
use crate::books::folder::{self, book_path};
use crate::books::vault::Vault;
use crate::model::{AccountCategory, Data, demo};
use crate::testutil::{TempDir, frames, settle, shows_text, start_with_vault};

/// Seconds since 1970 for a local time on the demo's calendar.
pub(super) fn local(y: i32, m: u32, d: u32, h: u32) -> u64 {
    chrono::Local.with_ymd_and_hms(y, m, d, h, 0, 0).single().map(|t| t.timestamp() as u64).unwrap_or(0)
}

/// A data folder with Home (the demo) and Nora, opened on Home at 9 AM on Nov 20, 2026.
pub(super) fn setup(tag: &str) -> (TempDir, Vault, Runtime<App>) {
    let dir = TempDir::new(tag);
    folder::create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let vault = Vault::scripted(false);
    vault.set_now(local(2026, 11, 20, 9));
    let rt = launch(&dir, &vault, Some("Home"));
    (dir, vault, rt)
}

fn launch(dir: &TempDir, vault: &Vault, last: Option<&str>) -> Runtime<App> {
    let mut rt = crate::testutil::runtime(start_with_vault(&dir.0, last, vault));
    settle(&mut rt);
    rt
}

/// Restore… on the newest copy shown.
fn restore_newest(rt: &mut Runtime<App>) {
    let key = rt.state.backups.state.books.iter().flat_map(|h| h.copies.first()).max_by_key(|c| c.at).map(crate::backups::page::copy_key).unwrap_or_default();
    rt.click(&format!("backups/restore-{key}"));
}

/// An edit to the open book, written now.
fn edit_and_save(rt: &mut Runtime<App>, name: &str) {
    rt.update(|s, _| {
        s.edit(|d| d.add_account(name, AccountCategory::Cash));
    });
    rt.state.flush();
    settle(rt);
}

#[test]
fn a_save_keeps_the_book_as_it_was_and_restoring_it_makes_a_new_book() {
    let (dir, _vault, mut rt) = setup("backups-restore");
    let before = std::fs::read(book_path(&dir.0, "Home")).unwrap_or_default();
    edit_and_save(&mut rt, "Joint");
    let home = rt.state.backups.state.live("Home").cloned().unwrap_or_else(|| panic!("no history: {:?}", rt.state.backups.state));
    assert_eq!(home.copies.len(), 1);
    assert_eq!(std::fs::read(&home.copies[0].path).unwrap_or_default(), before, "the copy is the book before the change");
    // Settings › This book says so, and leads to the page.
    rt.update(|s, _| s.navigate(Route::Settings));
    settle(&mut rt);
    assert!(shows_text(&rt.accessibility_json(), "Most recent copy today at 9:00 AM"));
    rt.update(|s, tx| s.open_backups(true, tx));
    settle(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 backup") && shows_text(&tree, "Readable"));
    // Restore…: the import preview, in a backup's words, then a new book.
    restore_newest(&mut rt);
    settle(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Readable Money file \u{b7} Nov 20, 2026"), "{tree}");
    assert!(shows_text(&tree, "There\u{2019}s already a book called Home."));
    assert_eq!(rt.state.books.import.as_ref().map(|f| f.name.as_str()), Some("Home 2"));
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home 2"));
    assert_eq!(crate::testutil::saved(&dir.0, "Home 2").accounts.len(), demo::data().accounts.len());
    // Neither the book nor the copy changed.
    assert_eq!(crate::testutil::saved(&dir.0, "Home").accounts.len(), demo::data().accounts.len() + 1);
    assert_eq!(std::fs::read(&home.copies[0].path).unwrap_or_default(), before);
}

#[test]
fn a_restore_waits_for_a_free_name_and_says_so() {
    let (dir, _vault, mut rt) = setup("backups-race");
    edit_and_save(&mut rt, "Joint");
    rt.update(|s, tx| s.open_backups(true, tx));
    settle(&mut rt);
    restore_newest(&mut rt);
    settle(&mut rt);
    // Home 2 appears (in Finder, say) while the preview is up.
    folder::create(&dir.0, "Home 2", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home 3"));
    assert_eq!(rt.state.notice.as_deref(), Some("Imported as Home 3."));
}

#[test]
fn a_backup_that_changed_or_went_since_its_preview_isnt_imported() {
    let (dir, _vault, mut rt) = setup("backups-changed");
    edit_and_save(&mut rt, "Joint");
    rt.update(|s, tx| s.open_backups(true, tx));
    settle(&mut rt);
    let copy = rt.state.backups.state.live("Home").map(|h| h.copies[0].path.clone()).unwrap_or_default();
    restore_newest(&mut rt);
    settle(&mut rt);
    // Changed: read again, and looked at again before it can be imported.
    folder::write(&copy, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    assert_eq!(rt.state.books.import.as_ref().and_then(|f| f.error.clone()).as_deref(), Some(super::restore::CHANGED));
    assert_eq!(rt.state.books.import.as_ref().and_then(|f| f.preview.clone()).and_then(Result::ok).map(|p| p.summary.accounts), Some(0));
    // Gone: said, and Import is off.
    std::fs::remove_file(&copy).ok();
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.books.import.as_ref().and_then(|f| f.error.clone()).as_deref(), Some(super::restore::GONE));
    assert!(!rt.state.books.import.as_ref().is_some_and(crate::books::ImportBook::importable));
    assert!(!book_path(&dir.0, "Home 2").exists());
}

#[test]
fn an_import_that_cant_write_its_book_says_so_and_keeps_the_preview() {
    let (dir, _vault, mut rt) = setup("backups-write-failed");
    edit_and_save(&mut rt, "Joint");
    rt.update(|s, tx| s.open_backups(true, tx));
    settle(&mut rt);
    restore_newest(&mut rt);
    settle(&mut rt);
    // A folder where the new book's temp file goes (tests' way of failing a write).
    std::fs::create_dir_all(folder::books_dir(&dir.0).join("Home 2.json.tmp")).ok();
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.books.import.as_ref().and_then(|f| f.error.clone()).as_deref(), Some(super::restore::FAILED));
    assert!(rt.state.books.import.as_ref().is_some_and(crate::books::ImportBook::importable));
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
}

#[test]
fn an_extra_folder_is_reviewed_then_gets_the_next_days_copy() {
    let (dir, vault, mut rt) = setup("backups-folder");
    let out = TempDir::new("backups-folder-out");
    rt.update(|s, tx| s.open_backups(false, tx));
    settle(&mut rt);
    rt.click("backups/choose");
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(out.0.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    assert!(rt.state.backups.review.as_ref().is_some_and(|r| !r.checking && r.problem.is_none()), "{:?}", rt.state.backups.review);
    assert!(shows_text(&rt.accessibility_json(), "Copy backups to this folder?"));
    rt.click("backups/review/submit");
    settle(&mut rt);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(out.0.clone()));
    assert!(shows_text(&rt.accessibility_json(), "Waiting for the next backup"));
    // A change today and one tomorrow: each day's first keeps a copy, and goes there too.
    edit_and_save(&mut rt, "One");
    vault.set_now(local(2026, 11, 21, 10));
    edit_and_save(&mut rt, "Two");
    let copies: Vec<_> = walk(&out.0);
    assert_eq!(copies.len(), 2, "{copies:?}");
    assert!(copies.iter().all(|p| p.file_name().and_then(|n| n.to_str()) == Some("Home.json")));
    let f = rt.state.backups.state.folder.clone().unwrap_or_else(|| panic!("no folder"));
    assert!(f.last_ok.is_some() && f.failure.is_none());
    // Stop: nothing more goes there, and nothing there goes.
    rt.update(|s, _| s.backups.stopping = true);
    frames(&mut rt, 2);
    rt.click("backups/stop-dialog/confirm");
    settle(&mut rt);
    assert!(rt.state.backups.state.folder.is_none());
    assert_eq!(walk(&out.0).len(), 2);
    let _ = dir;
}

#[test]
fn a_folder_that_isnt_there_never_stops_a_save() {
    let (dir, _vault, mut rt) = setup("backups-unplugged");
    let out = TempDir::new("backups-unplugged-out");
    let disk = out.0.join("Archive");
    std::fs::create_dir_all(&disk).ok();
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle(&mut rt);
    std::fs::remove_dir_all(&disk).ok();
    edit_and_save(&mut rt, "Joint");
    assert!(rt.state.store.as_ref().is_some_and(|s| s.error().is_none()), "the save went through");
    assert_eq!(crate::testutil::saved(&dir.0, "Home").accounts.len(), demo::data().accounts.len() + 1);
    rt.update(|s, tx| s.open_backups(false, tx));
    settle(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Archive is unavailable"), "{tree}");
    let today = rt.state.today.naive();
    let pending = || super::history::Catalog::load(&dir.0, today).unwrap().extra.unwrap().pending;
    assert_eq!(pending().len(), 1);
    let original = std::fs::read(&rt.state.backups.state.live("Home").unwrap().copies[0].path).unwrap();
    // The disk comes back: Try again copies what waited.
    std::fs::create_dir_all(&disk).ok();
    rt.click("backups/retry");
    settle(&mut rt);
    assert_eq!(walk(&disk).len(), 1);
    assert!(!shows_text(&rt.accessibility_json(), "Archive is unavailable"));
    assert!(pending().is_empty());
    edit_and_save(&mut rt, "Later that day");
    let copies = walk(&disk);
    assert_eq!(copies.len(), 1);
    assert_eq!(std::fs::read(&copies[0]).unwrap(), original);
    assert!(pending().is_empty());
}

#[test]
fn books_and_the_history_cant_be_chosen_as_the_folder() {
    let (dir, _vault, mut rt) = setup("backups-managed");
    rt.update(|s, _| s.review_backup_folder(folder::books_dir(&dir.0)));
    settle(&mut rt);
    assert_eq!(rt.state.backups.review.as_ref().and_then(|r| r.problem), Some(super::extra::Problem::Managed));
    assert!(shows_text(&rt.accessibility_json(), "Choose a folder outside Books and Money\u{2019}s backup history."));
    rt.update(|s, _| s.start_copying());
    settle(&mut rt);
    assert!(rt.state.backups.state.folder.is_none(), "Start copying is off");
}

fn set_password(rt: &mut Runtime<App>) {
    rt.update(|s, _| {
        s.navigate(Route::Settings);
        s.open_password_form(crate::books::lock::PasswordStep::Set);
        if let Some(f) = &mut s.books.password_form {
            f.new = crate::ui::PasswordDraft::holding("example only");
            f.again = crate::ui::PasswordDraft::holding("example only");
        }
        s.submit_password_form();
    });
}

#[test]
fn setting_a_password_offers_to_remove_the_readable_copies() {
    for keep in [true, false] {
        let (dir, _vault, mut rt) = setup("backups-password");
        edit_and_save(&mut rt, "Joint");
        let copy = rt.state.backups.state.live("Home").unwrap().copies[0].path.clone();
        let before = std::fs::read(&copy).unwrap();
        assert_eq!(folder::read_with(&copy, folder::Access::None).unwrap().0, demo::data());
        set_password(&mut rt);
        settle(&mut rt);
        assert_eq!(rt.state.backups.readable.as_ref().and_then(|r| r.count), Some(1));
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "Remove 1 readable backup?") && shows_text(&tree, "Home now has a password."), "{tree}");
        if keep {
            rt.click("backups/readable/cancel");
            settle(&mut rt);
            assert!(rt.state.backups.readable.is_none());
            assert_eq!(std::fs::read(&copy).unwrap(), before);
            assert!(folder::is_encrypted(&book_path(&dir.0, "Home")));
            continue;
        }
        rt.click("backups/readable/confirm");
        settle(&mut rt);
        assert!(rt.state.backups.readable.is_none());
        assert_eq!(rt.state.backups.said.as_deref(), Some("Removed 1 readable backup."));
        assert!(rt.state.backups.state.live("Home").is_none_or(|h| h.copies.iter().all(|c| c.encrypted)));
        assert!(folder::is_encrypted(&book_path(&dir.0, "Home")), "the password stays");
        assert!(!copy.exists());
    }
}

#[test]
fn a_deleted_books_copies_stay_and_can_be_restored_from_the_first_launch_screen() {
    let dir = TempDir::new("backups-last");
    folder::create(&dir.0, "Cabin", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let vault = Vault::scripted(false);
    vault.set_now(local(2026, 11, 4, 8));
    let mut rt = launch(&dir, &vault, Some("Cabin"));
    edit_and_save(&mut rt, "Joint");
    rt.update(|s, _| {
        s.navigate(Route::Settings);
        s.open_delete_book("Cabin");
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "The backup of Cabin on this Mac stays for 60 days, until Jan 19, 2027."), "{tree}");
    assert!(shows_text(&tree, "Money will return to the welcome screen."));
    rt.click("books/delete/confirm");
    settle(&mut rt);
    settle(&mut rt);
    assert!(rt.state.book.is_none());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Cabin\u{2019}s backups are available until Jan 3, 2027."), "{tree}");
    rt.click("first/restore");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Cabin was deleted on Nov 4, 2026"));
    restore_newest(&mut rt);
    settle(&mut rt);
    assert!(!rt.state.backups.recovery, "the list steps aside for the preview");
    assert!(shows_text(&rt.accessibility_json(), "This backup and any existing books stay unchanged."));
    rt.click("books/import/cancel");
    frames(&mut rt, 3);
    assert!(rt.state.backups.recovery, "and comes back when it is cancelled");
    restore_newest(&mut rt);
    settle(&mut rt);
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Cabin"));
    assert!(!rt.state.backups.recovery);
}

#[test]
fn a_renamed_books_history_follows_it() {
    let (_dir, _vault, mut rt) = setup("backups-rename");
    edit_and_save(&mut rt, "Joint");
    rt.update(|s, _| {
        s.open_rename_book("Home");
        if let Some(r) = &mut s.books.rename {
            r.name.set_text("Household");
        }
        s.submit_rename_book();
    });
    settle(&mut rt);
    let st = &rt.state.backups.state;
    assert!(st.live("Home").is_none());
    assert_eq!(st.live("Household").map(|h| h.copies.len()), Some(1));
}

#[test]
fn a_newer_moneys_book_is_looked_at_and_never_written() {
    let dir = TempDir::new("backups-newer");
    let mut newer = demo::data();
    newer.level = crate::model::LEVEL + 1;
    let json = serde_json::to_vec_pretty(&newer).unwrap_or_default();
    std::fs::create_dir_all(folder::books_dir(&dir.0)).ok();
    std::fs::write(book_path(&dir.0, "Home"), &json).ok();
    let vault = Vault::scripted(false);
    let mut rt = launch(&dir, &vault, Some("Home"));
    assert!(rt.state.read_only());
    assert!(shows_text(&rt.accessibility_json(), crate::books::guard::READ_ONLY));
    let accounts = rt.state.data.accounts.len();
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Nope", AccountCategory::Cash));
    });
    assert_eq!(rt.state.data.accounts.len(), accounts, "no change is made");
    rt.state.flush();
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).unwrap_or_default(), json, "nothing written, quitting included");
    // Export a copy: the file's own bytes.
    let out = TempDir::new("backups-newer-out");
    let dest = out.0.join("Home copy.json");
    rt.click("books/newer/export");
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    assert_eq!(std::fs::read(&dest).unwrap_or_default(), json);
    // Settings › Export a copy… does the same (it used to send the document, and was refused).
    let dest2 = out.0.join("Home settings copy.json");
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest2.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    assert_eq!(std::fs::read(&dest2).unwrap_or_default(), json);
}

/// Every file under `dir`.
pub(super) fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn view_and_manage_backups_put_the_focus_where_they_lead() {
    let (_dir, _vault, mut rt) = setup("backups-focus");
    edit_and_save(&mut rt, "Joint");
    rt.update(|s, tx| s.open_backups(true, tx));
    settle(&mut rt);
    frames(&mut rt, 3);
    assert_eq!(crate::testutil::focused_key(&rt).as_deref(), Some("backups/book-button"));
    rt.update(|s, _| s.close_backups());
    frames(&mut rt, 2);
    rt.update(|s, tx| s.open_backups(false, tx));
    settle(&mut rt);
    frames(&mut rt, 3);
    assert_eq!(crate::testutil::focused_key(&rt).as_deref(), Some("backups/choose"));
}

#[test]
fn a_history_that_cant_be_written_fails_saves_but_never_loses_the_edits_at_quit() {
    let dir = TempDir::new("backups-unwritable-quit");
    folder::write(&book_path(&dir.0, "Home"), &demo::data()).unwrap_or_else(|e| panic!("{e:?}"));
    // A file where the Backups folder goes: no copy can ever be kept.
    std::fs::write(dir.0.join(crate::backups::history::BACKUPS_DIR), b"not a folder").unwrap_or_else(|e| panic!("{e}"));
    let mut app = App::new(demo::data(), Some(crate::testutil::store(&dir.0)), demo::today());
    app.edit(|d| {
        d.add_account("Kept at quit", AccountCategory::Cash);
    });
    app.poll();
    if let Some(store) = &app.store {
        store.flush(std::time::Duration::from_secs(5));
    }
    app.poll();
    // During the session the save fails, and says why.
    assert!(app.notice.as_deref().is_some_and(|n| n.contains("couldn\u{2019}t keep a backup of Home")), "{:?}", app.notice);
    assert!(folder::read(&book_path(&dir.0, "Home")).is_ok_and(|d| d.accounts.iter().all(|a| a.name != "Kept at quit")));
    // At quit the edits outrank the history: the book is written, and the next launch is told.
    app.flush();
    assert!(crate::testutil::saved(&dir.0, "Home").accounts.iter().any(|a| a.name == "Kept at quit"));
    assert_eq!(app.books.unkept, ["Home"]);
    assert!(crate::view_prefs::unkept_words(&app.books.unkept).is_some_and(|w| w.contains("saved Home without a backup")));
}

#[test]
fn restoring_an_encrypted_backup_stays_a_restore_through_its_password() {
    let (dir, _vault, mut rt) = setup("backups-restore-encrypted");
    // An encrypted copy of Home in the history (made by hand, as a day with a password left it).
    let lock = crate::books::crypt::Lock::with_cost("old password", crate::books::crypt::Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    let copy = crate::backups::history::backups_dir(&dir.0).join("Home").join("2026-11-19 090000").join("Home.json");
    std::fs::create_dir_all(copy.parent().unwrap_or(&dir.0)).unwrap_or_else(|e| panic!("{e}"));
    folder::write_with(&copy, &demo::data(), Some(&lock)).unwrap_or_else(|e| panic!("{e:?}"));
    let at = chrono::NaiveDate::from_ymd_opt(2026, 11, 19).and_then(|d| d.and_hms_opt(9, 0, 0)).unwrap_or_default();
    rt.update(|s, _| s.restore_backup(copy.clone(), "Home".into(), at));
    settle(&mut rt);
    assert!(rt.state.books.import.as_ref().is_some_and(|f| f.backup.is_some() && f.file_locked()));
    rt.update(|s, _| if let Some(f) = &mut s.books.import { f.file_password = crate::ui::PasswordDraft::holding("old password"); });
    rt.update(|s, _| s.submit_import());
    settle(&mut rt);
    // Unlocked, it is still a backup's preview (its words, its checks), not a plain import.
    let f = rt.state.books.import.as_ref().unwrap_or_else(|| panic!("the preview went"));
    assert!(f.backup.is_some(), "still a restore after Unlock");
    assert!(f.preview.as_ref().is_some_and(|p| p.is_ok()));
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home 2"));
    assert!(folder::is_encrypted(&book_path(&dir.0, "Home 2")), "the restored book keeps the password it had that day");
}

#[test]
fn an_extra_folder_that_hangs_never_holds_up_the_next_save() {
    let (dir, vault, mut rt) = setup("backups-hangs");
    let out = TempDir::new("backups-hangs-out");
    let disk = out.0.join("hangs");
    std::fs::create_dir_all(&disk).ok();
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle(&mut rt);
    // The day's first change keeps a copy, which goes to the folder thread (stuck for 3 s).
    edit_and_save(&mut rt, "Joint");
    // The next day's change is written at once, whatever the folder thread is doing.
    vault.set_now(local(2026, 11, 21, 9));
    let started = std::time::Instant::now();
    rt.update(|s, _| { s.edit(|d| d.add_account("Next day", AccountCategory::Cash)); });
    rt.update(|s, _| { s.poll(); });
    if let Some(store) = &rt.state.store {
        assert!(store.flush(std::time::Duration::from_secs(2)), "the save waited for the extra folder");
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    assert!(crate::testutil::saved(&dir.0, "Home").accounts.iter().any(|a| a.name == "Next day"));
}

/// An edit to the open book, written now, without waiting for the extra folder.
pub(super) fn save_now(rt: &mut Runtime<App>, name: &str) {
    rt.update(|s, _| {
        s.edit(|d| d.add_account(name, AccountCategory::Cash));
    });
    rt.state.flush();
}

/// Waits (up to 10 s) until the store has nothing in hand.
pub(super) fn settle_long(rt: &mut Runtime<App>) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while rt.state.store.as_ref().is_some_and(crate::store::Store::busy) && std::time::Instant::now() < until {
        rt.frame(1.0 / 60.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    frames(rt, 3);
}

/// Gemini round 2, 1: a choice still being looked at when Stop copying is pressed never
/// turns copying back on when its answer lands.
#[test]
fn stop_copying_overtakes_a_choice_still_being_looked_at() {
    let (_dir, _vault, mut rt) = setup("backups-stop-overtakes");
    let out = TempDir::new("backups-stop-overtakes-out");
    let disk = out.0.join("hangs");
    std::fs::create_dir_all(&disk).ok();
    // The review's own look (slow too) before Start copying.
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    frames(&mut rt, 2);
    assert!(rt.state.backups.checking, "Checking folder… while the folder thread looks");
    rt.update(|s, _| s.stop_copying());
    settle_long(&mut rt);
    assert!(rt.state.backups.state.folder.is_none(), "{:?}", rt.state.backups.state.folder);
    assert!(rt.state.notice.is_none(), "an overtaken choice is no failure: {:?}", rt.state.notice);
    assert!(!rt.state.backups.checking);
}

/// Astra round 2, 11: copies already handed to the folder thread write nothing once copying
/// to that folder has stopped.
#[test]
fn copies_already_on_their_way_stop_with_the_folder() {
    let (_dir, _vault, mut rt) = setup("backups-stop-queued");
    let out = TempDir::new("backups-stop-queued-out");
    let disk = out.0.join("hangs");
    std::fs::create_dir_all(&disk).ok();
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle_long(&mut rt);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(disk.clone()));
    // The day's first change: its copy goes to the folder thread, which is stuck for a while.
    save_now(&mut rt, "Joint");
    rt.update(|s, _| s.stop_copying());
    settle_long(&mut rt);
    assert!(walk(&disk).is_empty(), "{:?}", walk(&disk));
    assert!(rt.state.backups.state.folder.is_none());
}

/// Gemini round 2, 2: Try again keeps "Checking folder…" (and the button off) until the
/// folder thread has answered.
#[test]
fn try_again_says_checking_until_the_folder_thread_has_answered() {
    let (_dir, _vault, mut rt) = setup("backups-retry-checking");
    let out = TempDir::new("backups-retry-checking-out");
    let disk = out.0.join("hangs");
    std::fs::create_dir_all(&disk).ok();
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle_long(&mut rt);
    rt.update(|s, tx| s.open_backups(false, tx));
    settle_long(&mut rt);
    // A copy on its way (the folder thread stuck behind it), then Try again.
    save_now(&mut rt, "Joint");
    // Hold the response until the assertion even on a heavily loaded builder.
    let resume = rt.state.store.as_ref().unwrap().pause();
    rt.update(|s, _| s.retry_backup_folder());
    frames(&mut rt, 10);
    assert!(rt.state.backups.checking);
    assert!(shows_text(&rt.accessibility_json(), "Checking folder\u{2026}"));
    resume.send(()).unwrap();
    settle_long(&mut rt);
    assert!(!rt.state.backups.checking);
    assert_eq!(walk(&disk).len(), 1, "the copy went");
}

/// Astra round 2, 11 and Gemini round 2, 1: a folder that can't be made the extra folder
/// when Start copying is pressed is said, though the review has closed.
#[test]
fn a_choice_that_fails_after_the_review_closed_is_said() {
    let (_dir, _vault, mut rt) = setup("backups-choice-fails");
    let out = TempDir::new("backups-choice-fails-out");
    let disk = out.0.join("Archive");
    std::fs::create_dir_all(&disk).ok();
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle_long(&mut rt);
    // The folder goes between the review and Start copying.
    std::fs::remove_dir_all(&disk).ok();
    rt.update(|s, _| s.start_copying());
    settle_long(&mut rt);
    assert!(rt.state.backups.state.folder.is_none());
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Money didn\u{2019}t start copying backups to Archive."), "{notice}");
    assert!(!rt.state.backups.checking);
}

#[test]
fn delete_with_no_backup_only_offers_the_trash() {
    let (_dir, _vault, mut rt) = setup("delete-no-backup");
    rt.update(|s, _| {
        s.navigate(Route::Settings);
        s.open_delete_book("Nora");
    });
    frames(&mut rt, 20);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "no backups of Nora"));
    assert!(shows_text(&tree, "put Nora.json back from the Trash"));
    assert!(!shows_text(&tree, "restore a backup"));
}

#[test]
fn a_reused_name_never_puts_a_readable_password_backup_in_the_deleted_history() {
    use super::history::{CATALOG, backups_dir};
    use std::fs;
    let (dir, vault, mut rt) = setup("reused-name-password");
    edit_and_save(&mut rt, "Old book");
    let deleted = rt.state.backups.state.live("Home").unwrap().copies[0].path.clone();
    let old_copy = fs::read(&deleted).unwrap();
    rt.update(|s, _| {
        s.open_delete_book("Home");
        s.confirm_delete_book();
    });
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Nora"));
    vault.set_now(local(2026, 11, 21, 9));
    let source = dir.0.join("Home.json");
    let mut imported = Data::new_file();
    imported.add_account("Different book", AccountCategory::Cash);
    folder::write(&source, &imported).unwrap();
    rt.update(|s, _| s.inspect_import(source.clone()));
    settle(&mut rt);
    rt.update(|s, _| s.submit_import());
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    let path = book_path(&dir.0, "Home");
    let before = fs::read(&path).unwrap();
    let history = backups_dir(&dir.0);
    let catalog = history.join(CATALOG);
    let aside = dir.0.join("catalog.aside");
    fs::rename(&catalog, &aside).unwrap();
    fs::create_dir(&catalog).unwrap();
    set_password(&mut rt);
    settle(&mut rt);
    let form = rt.state.books.password_form.as_ref().unwrap();
    assert!(form.error.as_ref().is_some_and(|e| e.contains("which backups belong")));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read_dir(history.join("Home")).unwrap().count(), 1);
    assert_eq!(fs::read(&deleted).unwrap(), old_copy);

    // Restore the very same catalog. Only the imported book's copy is offered.
    fs::remove_dir(&catalog).unwrap();
    fs::rename(&aside, &catalog).unwrap();
    rt.update(|s, _| s.submit_password_form());
    settle(&mut rt);
    assert_eq!(rt.state.backups.readable.as_ref().unwrap().count, Some(1));
    let copy = rt.state.backups.state.live("Home").unwrap().copies[0].path.clone();
    assert!(copy.starts_with(history.join("Home 2")));
    assert_eq!(fs::read(&copy).unwrap(), before);
    rt.click("backups/readable/confirm");
    settle(&mut rt);
    assert!(rt.state.backups.readable.is_none() && !copy.exists());
    assert_eq!(fs::read(&deleted).unwrap(), old_copy);
    assert_eq!(folder::read_with(&path, folder::Access::Password("example only")).unwrap().0, imported);
}

#[test]
fn losing_access_to_the_catalog_requires_a_new_check_before_removing_copies() {
    use super::history::{CATALOG, backups_dir};
    use std::fs;
    let (dir, _, mut rt) = setup("backups-check-again");
    edit_and_save(&mut rt, "Joint");
    let copy = rt.state.backups.state.live("Home").unwrap().copies[0].path.clone();
    let catalog = backups_dir(&dir.0).join(CATALOG);
    set_password(&mut rt);
    settle(&mut rt);
    assert!(folder::is_encrypted(&book_path(&dir.0, "Home")));
    assert_eq!(rt.state.backups.readable.as_ref().unwrap().count, Some(1));
    fs::remove_file(&catalog).unwrap();
    fs::create_dir(&catalog).unwrap();
    rt.click("backups/readable/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.backups.readable.as_ref().unwrap().count, None);
    assert!(shows_text(&rt.accessibility_json(), "may still be readable"));
    assert!(shows_text(&rt.accessibility_json(), "Check again"));
    fs::remove_dir(&catalog).unwrap();
    rt.click("backups/readable/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.backups.readable.as_ref().unwrap().count, Some(1));
    assert_eq!(folder::read(&copy).unwrap(), demo::data(), "checking again never removes a file");
    rt.click("backups/readable/confirm");
    settle(&mut rt);
    assert!(rt.state.backups.readable.is_none() && !copy.exists());
    assert!(rt.state.books.pending_readable.is_empty());
}

#[test]
fn sleep_during_password_change_restores_the_choice_only_after_unlock() {
    use crate::view_prefs::ViewPrefs;
    for relaunch in [true, false] {
        let (dir, vault, mut rt) = setup("backups-after-sleep");
        edit_and_save(&mut rt, "Joint");
        let copy = rt.state.backups.state.live("Home").unwrap().copies[0].path.clone();
        let resume = rt.state.store.as_ref().unwrap().pause();
        set_password(&mut rt);
        rt.update(|s, _| s.power_changed(rune::PowerEvent::WillSleep));
        resume.send(()).unwrap();
        settle(&mut rt);
        assert!(rt.state.is_locked());
        assert!(rt.state.backups.readable.is_none());
        let prefs = ViewPrefs::capture(&rt.state);
        assert!(prefs.pending_readable.contains_key("Home"));
        if relaunch {
            drop(rt);
            let prefs: ViewPrefs = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
            let mut app = start_with_vault(&dir.0, Some("Home"), &vault);
            prefs.apply(&mut app);
            rt = crate::testutil::runtime(app);
            settle(&mut rt);
        }
        let unlock = |rt: &mut Runtime<App>| {
            assert!(rt.state.is_locked() && rt.state.backups.readable.is_none());
            rt.update(|s, _| {
                s.books.locked.as_mut().unwrap().password = crate::ui::PasswordDraft::holding("example only");
                s.submit_unlock();
            });
            settle(rt);
            assert!(!rt.state.is_locked());
        };
        unlock(&mut rt);
        assert_eq!(rt.state.backups.readable.as_ref().unwrap().count, Some(1));
        rt.click("backups/readable/cancel");
        settle(&mut rt);
        assert!(ViewPrefs::capture(&rt.state).pending_readable.is_empty());
        assert_eq!(folder::read(&copy).unwrap(), demo::data());
        rt.update(|s, _| s.lock_now());
        settle(&mut rt);
        unlock(&mut rt);
        assert!(rt.state.backups.readable.is_none());
    }
}

#[test]
fn every_publish_syncs_the_folder_it_publishes_into() {
    // Taking the sync out of `write::sync_dir_of` left every test passing.
    let (dir, _vault, mut rt) = setup("backups-sync");
    let synced = || crate::books::write::take_synced_under(&dir.0);
    let books = folder::books_dir(&dir.0);
    let backups = crate::backups::history::backups_dir(&dir.0);
    assert!(synced().contains(&books), "the two new books");
    // A save (the book exchanged), the day's copy (its folder, made now, and the stamp's) and
    // the catalog.
    edit_and_save(&mut rt, "Joint");
    let copy = rt.state.backups.state.live("Home").unwrap_or_else(|| panic!("no history")).copies[0].path.clone();
    let stamp = copy.parent().unwrap_or_else(|| panic!("a folder")).to_path_buf();
    let book_dir = stamp.parent().unwrap_or_else(|| panic!("a folder")).to_path_buf();
    let after_save = synced();
    for (what, folder) in [("the book", &books), ("the copy", &stamp), ("the copy's folder", &book_dir), ("the catalog", &backups)] {
        assert!(after_save.contains(folder), "{what}: {after_save:?}");
    }
    // A rename (the book's file and its history's folder).
    rt.update(|s, _| {
        s.open_rename_book("Home");
        if let Some(r) = &mut s.books.rename {
            r.name.set_text("Household");
        }
        s.submit_rename_book();
    });
    settle(&mut rt);
    assert!(book_path(&dir.0, "Household").exists());
    let after_rename = synced();
    assert!(after_rename.contains(&books) && after_rename.contains(&backups), "{after_rename:?}");
    // A new book from the store.
    rt.update(|s, _| {
        s.open_new_book();
        if let Some(n) = &mut s.books.new_book {
            n.name.set_text("Cabin");
        }
        s.submit_new_book();
    });
    settle(&mut rt);
    assert!(book_path(&dir.0, "Cabin").exists());
    assert!(synced().contains(&books));
}
