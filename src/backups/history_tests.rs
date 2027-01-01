use super::*;
use crate::books::crypt::{Cost, Lock};
use crate::books::folder::{book_path, write, write_with};
use crate::model::demo;
use crate::testutil::TempDir;

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).and_then(|d| d.and_hms_opt(h, min, 0)).unwrap()
}

fn edited(n: i64) -> Data {
    let mut d = demo::data();
    d.next_id += n as u64;
    d
}

/// Saves `data` over the book `name` as the store does: the old file kept first.
fn save(root: &Path, name: &str, data: &Data, now: NaiveDateTime) -> Keep {
    let path = book_path(root, name);
    let mut kept = Keep::Nothing;
    crate::books::write::replace(&path, data, None, || {
        kept = keep(root, name, &path, data, None, now)?;
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    kept
}

#[test]
fn the_first_change_of_a_day_keeps_the_version_it_replaces() {
    let dir = TempDir::new("history-keep");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&path).unwrap_or_default();
    assert!(matches!(save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0)), Keep::Copy(_)));
    // A later save the same day keeps nothing more.
    assert_eq!(save(&dir.0, "Home", &edited(2), at(2026, 11, 20, 15, 30)), Keep::Nothing);
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    let home = state.live("Home").unwrap_or_else(|| panic!("no history"));
    assert_eq!(home.copies.len(), 1);
    assert_eq!(std::fs::read(&home.copies[0].path).unwrap_or_default(), before);
    assert_eq!(home.copies[0].path.file_name().and_then(|n| n.to_str()), Some("Home.json"));
    assert_eq!(home.copies[0].at, at(2026, 11, 20, 9, 0));
    // The next day keeps the next.
    assert!(matches!(save(&dir.0, "Home", &edited(3), at(2026, 11, 21, 8, 0)), Keep::Copy(_)));
    assert_eq!(list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 21).unwrap()).live("Home").map(|h| h.copies.len()), Some(2));
}

#[test]
fn a_new_book_and_a_save_that_changes_nothing_keep_nothing() {
    let dir = TempDir::new("history-nothing");
    assert_eq!(keep(&dir.0, "Home", &book_path(&dir.0, "Home"), &demo::data(), None, at(2026, 11, 20, 9, 0)).ok(), Some(Keep::Nothing));
    write(&book_path(&dir.0, "Home"), &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(save(&dir.0, "Home", &demo::data(), at(2026, 11, 20, 9, 0)), Keep::Nothing);
    assert!(!backups_dir(&dir.0).join("Home").exists());
}

#[test]
fn an_encrypted_book_is_kept_encrypted_exactly_as_it_was() {
    let dir = TempDir::new("history-encrypted");
    let path = book_path(&dir.0, "Home");
    let lock = Lock::with_cost("example only", Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    write_with(&path, &demo::data(), Some(&lock)).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&path).unwrap_or_default();
    let mut kept = Keep::Nothing;
    crate::books::write::replace(&path, &edited(1), Some(&lock), || {
        kept = keep(&dir.0, "Home", &path, &edited(1), Some(&lock), at(2026, 11, 20, 9, 0))?;
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(kept, Keep::Copy(_)));
    let home = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).live("Home").cloned().unwrap_or_else(|| panic!("no history"));
    assert!(home.copies[0].encrypted);
    assert_eq!(std::fs::read(&home.copies[0].path).unwrap_or_default(), before);
    assert!(readable(&dir.0, "Home", NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).unwrap().is_empty());
}

#[test]
fn old_copies_age_out_daily_then_monthly() {
    let dir = TempDir::new("history-ages");
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let mut day = at(2026, 1, 1, 9, 0);
    let mut n = 0;
    while day.date() <= NaiveDate::from_ymd_opt(2026, 11, 20).unwrap() {
        n += 1;
        save(&dir.0, "Home", &edited(n), day);
        day += chrono::Duration::days(1);
    }
    let home = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).live("Home").cloned().unwrap_or_else(|| panic!("no history"));
    let daily = home.copies.iter().filter(|c| c.kept == Kept::Daily).count();
    let monthly = home.copies.iter().filter(|c| c.kept == Kept::Monthly).count();
    assert_eq!(daily, 30);
    // Oct 2026 back to Jan 2026 (the buckets reach back to Nov 2025, before the first copy).
    assert_eq!(monthly, 10);
    assert_eq!(home.copies.len(), 40);
}

#[test]
fn a_renamed_book_keeps_its_history_and_a_new_book_of_the_old_name_starts_its_own() {
    let dir = TempDir::new("history-rename");
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0));
    rename(&dir.0, "Home", "Household", NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert!(state.live("Home").is_none());
    assert_eq!(state.live("Household").map(|h| h.copies.len()), Some(1));
    assert!(backups_dir(&dir.0).join("Household").is_dir());
}

#[test]
fn a_deleted_books_copies_stay_sixty_days_then_go() {
    let dir = TempDir::new("history-deleted");
    write(&book_path(&dir.0, "Cabin"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, "Cabin", &edited(1), at(2026, 9, 27, 8, 22));
    save(&dir.0, "Cabin", &edited(2), at(2026, 10, 29, 13, 33));
    save(&dir.0, "Cabin", &edited(3), at(2026, 11, 4, 8, 42));
    deleted(&dir.0, "Cabin", NaiveDate::from_ymd_opt(2026, 11, 4).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    // A new Cabin starts a history of its own.
    write(&book_path(&dir.0, "Cabin"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, "Cabin", &edited(9), at(2026, 11, 20, 9, 0));
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2027, 1, 2).unwrap());
    let gone: Vec<&History> = state.deleted().collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].copies.len(), 3);
    // Frozen as they were on Nov 4: two daily, one monthly.
    assert_eq!(gone[0].copies.iter().map(|c| c.kept).collect::<Vec<_>>(), vec![Kept::Daily, Kept::Daily, Kept::Monthly]);
    assert_eq!(gone[0].deadline(), Date::new(2027, 1, 3));
    assert_eq!(state.live("Cabin").map(|h| h.copies.len()), Some(1));
    assert_eq!(readable(&dir.0, "Cabin", at(2027, 1, 2, 9, 0).date()).unwrap(), [state.live("Cabin").unwrap().copies[0].path.clone()]);
    let dir_of_deleted = gone[0].dir.clone();
    // On the deadline they go.
    let after = list(&dir.0, NaiveDate::from_ymd_opt(2027, 1, 3).unwrap());
    assert_eq!(after.deleted().count(), 0);
    assert!(!dir_of_deleted.exists());
    assert_eq!(after.live("Cabin").map(|h| h.copies.len()), Some(1));
}

#[test]
fn readable_copies_are_counted_and_removed_and_encrypted_ones_stay() {
    let dir = TempDir::new("history-readable");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, "Home", &edited(1), at(2026, 11, 3, 9, 20));
    save(&dir.0, "Home", &edited(2), at(2026, 11, 12, 8, 5));
    // A password from Nov 16: the copy kept that day is the readable book before it.
    let lock = Lock::with_cost("example only", Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    crate::books::write::replace(&path, &edited(3), Some(&lock), || keep(&dir.0, "Home", &path, &edited(3), None, at(2026, 11, 16, 18, 40)).map(|_| ())).unwrap_or_else(|e| panic!("{e}"));
    crate::books::write::replace(&path, &edited(4), Some(&lock), || keep(&dir.0, "Home", &path, &edited(4), Some(&lock), at(2026, 11, 19, 19, 15)).map(|_| ())).unwrap_or_else(|e| panic!("{e}"));
    let today = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
    assert_eq!(readable(&dir.0, "Home", today).unwrap().len(), 3);
    assert_eq!(remove_readable(&dir.0, "Home", today).unwrap(), (3, 0));
    let home = list(&dir.0, today).live("Home").cloned().unwrap_or_else(|| panic!("no history"));
    assert_eq!(home.copies.len(), 1);
    assert!(home.copies[0].encrypted);
}

#[test]
fn a_damaged_catalog_is_kept_aside_and_made_again() {
    let dir = TempDir::new("history-catalog");
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0));
    std::fs::write(backups_dir(&dir.0).join(CATALOG), b"{ not json").ok();
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert_eq!(state.live("Home").map(|h| h.copies.len()), Some(1));
    let aside = std::fs::read_dir(backups_dir(&dir.0)).map(|d| d.filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().starts_with("catalog.json.corrupt-")).count()).unwrap_or(0);
    assert_eq!(aside, 1);
    assert!(state.rebuilt, "said once");
    assert!(!list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).rebuilt, "and not again");
}

#[test]
fn a_rebuilt_catalog_names_a_renamed_books_folder_by_its_newest_copy() {
    let dir = TempDir::new("history-rebuilt-renamed");
    let backups = backups_dir(&dir.0);
    // A book first called Home, then Household: its folder holds copies of both names.
    for (stamp, file) in [("2026-10-01 090000", "Home.json"), ("2026-11-01 090000", "Household.json")] {
        let p = backups.join("Home").join(stamp).join(file);
        std::fs::create_dir_all(p.parent().unwrap_or(&backups)).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&p, b"{}").unwrap_or_else(|e| panic!("{e}"));
    }
    write(&book_path(&dir.0, "Household"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert_eq!(state.live("Household").map(|h| h.copies.len()), Some(2), "not marked deleted: {state:?}");
}

#[test]
fn a_copy_that_cant_be_kept_fails_the_save_and_leaves_the_book() {
    let dir = TempDir::new("history-fails");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&path).unwrap_or_default();
    // A file where the history's folder should be.
    std::fs::write(backups_dir(&dir.0), b"in the way").ok();
    let r = crate::books::write::replace(&path, &edited(1), None, || keep(&dir.0, "Home", &path, &edited(1), None, at(2026, 11, 20, 9, 0)).map(|_| ()));
    let e = r.err().map(|e| e.to_string()).unwrap_or_default();
    assert_eq!(e, "Money couldn\u{2019}t keep a backup of Home. Check free space and try saving again.");
    assert_eq!(std::fs::read(&path).unwrap_or_default(), before);
}

#[test]
fn a_damaged_catalog_naming_books_or_a_path_never_removes_anything_outside_the_history() {
    let dir = TempDir::new("history-escape");
    let home = book_path(&dir.0, "Home");
    write(&home, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(backups_dir(&dir.0)).unwrap_or_else(|e| panic!("{e}"));
    // A catalog that parses, with a deleted book whose 60 days are long over, pointing at
    // Books and at a path.
    let bad = r#"{"version":1,"books":[
        {"folder":"../Books","name":"Gone","deleted":"2020-01-01"},
        {"folder":"/tmp","name":"Gone2","deleted":"2020-01-01"},
        {"folder":"..","name":"Gone3","deleted":"2020-01-01"}]}"#;
    std::fs::write(backups_dir(&dir.0).join(CATALOG), bad).unwrap_or_else(|e| panic!("{e}"));
    let _ = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert!(home.exists(), "the book is still there");
    assert!(plain_folder("Home") && plain_folder("Home 2"));
    assert!(!plain_folder("..") && !plain_folder("../Books") && !plain_folder("/tmp") && !plain_folder(".hidden") && !plain_folder("catalog.json"));
}

#[test]
fn a_stray_folder_isnt_taken_as_a_history_and_expiry_removes_only_copies() {
    let dir = TempDir::new("history-stray");
    let backups = backups_dir(&dir.0);
    std::fs::create_dir_all(crate::books::folder::books_dir(&dir.0)).unwrap_or_else(|e| panic!("{e}"));
    // A folder of someone's own files in Backups: not a history, never adopted.
    let stray = backups.join("Photos");
    std::fs::create_dir_all(&stray).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(stray.join("note.txt"), b"mine").unwrap_or_else(|e| panic!("{e}"));
    // A deleted book's history with one extra file of someone's own beside its copy.
    let cabin = backups.join("Cabin");
    let copy = cabin.join("2026-01-01 090000").join("Cabin.json");
    std::fs::create_dir_all(copy.parent().unwrap_or(&cabin)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&copy, b"{}").unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(cabin.join("readme.txt"), b"mine").unwrap_or_else(|e| panic!("{e}"));
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let state = list(&dir.0, day(2026, 3, 1));
    assert!(state.books.iter().all(|h| h.name != "Photos"), "no history made of a stray folder");
    // Cabin counts as deleted from Mar 1; on May 1 its 60 days are over.
    let _ = list(&dir.0, day(2026, 5, 1));
    assert!(!copy.exists(), "the copy went");
    assert!(cabin.join("readme.txt").exists(), "a file Money didn't make stays");
    assert!(stray.join("note.txt").exists());
    let c = Catalog::load(&dir.0, day(2026, 5, 1)).unwrap_or_else(|e| panic!("{e}"));
    assert!(c.books.iter().any(|b| b.folder == "Cabin"), "kept in the catalog while its folder holds anything");
    // Once the folder is empty the entry goes.
    std::fs::remove_file(cabin.join("readme.txt")).ok();
    let _ = list(&dir.0, day(2026, 5, 2));
    let c = Catalog::load(&dir.0, day(2026, 5, 2)).unwrap_or_else(|e| panic!("{e}"));
    assert!(c.books.iter().all(|b| b.folder != "Cabin"));
    assert!(!cabin.exists());
}

#[test]
fn a_catalog_that_cant_be_read_doesnt_stop_the_copy() {
    let dir = TempDir::new("history-no-catalog");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    // A folder where the catalog file should be: it can't be read or set aside.
    std::fs::create_dir_all(backups_dir(&dir.0).join(CATALOG)).unwrap_or_else(|e| panic!("{e}"));
    assert!(Catalog::load(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).is_err());
    assert!(matches!(save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0)), Keep::Copy(_)));
    let today = at(2026, 11, 20, 9, 0).date();
    let copies = copies_in(&backups_dir(&dir.0).join("Home"));
    assert_eq!(copies.len(), 1);
    assert!(readable(&dir.0, "Home", today).is_err());
    assert!(remove_readable(&dir.0, "Home", today).is_err());
    assert!(copies[0].1.is_file());
    // Retry after the catalog becomes accessible. Discovery finds the copy
    // that was kept without a catalog, and removal can now be confirmed.
    std::fs::remove_dir(backups_dir(&dir.0).join(CATALOG)).unwrap();
    assert_eq!(readable(&dir.0, "Home", today).unwrap(), [copies[0].1.clone()]);
    assert_eq!(remove_readable(&dir.0, "Home", today).unwrap(), (1, 0));
    assert!(readable(&dir.0, "Home", today).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn unreadable_folders_and_files_prevent_even_partial_removal_until_checked() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("history-inspection");
    let root = &dir.0;
    write(&book_path(root, "Home"), &Data::new_file()).unwrap();
    save(root, "Home", &edited(1), at(2026, 11, 19, 9, 0));
    save(root, "Home", &edited(2), at(2026, 11, 20, 9, 0));
    let today = at(2026, 11, 20, 9, 0).date();
    let files = readable(root, "Home", today).unwrap();
    assert_eq!(files.len(), 2);
    let inaccessible = &files[1];
    let stamp = inaccessible.parent().unwrap();
    for (path, lost_catalog) in [(inaccessible.as_path(), false), (stamp, false), (stamp.parent().unwrap(), false), (stamp, true)] {
        // Also check adoption of an inaccessible history after catalog loss.
        if lost_catalog {
            std::fs::remove_file(backups_dir(root).join(CATALOG)).unwrap();
        }
        let original = std::fs::metadata(path).unwrap().permissions();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        // A privileged test user may still be able to read.
        if std::fs::read(inaccessible).is_err() {
            assert!(readable(root, "Home", today).is_err());
            assert!(remove_readable(root, "Home", today).is_err());
        }
        std::fs::set_permissions(path, original).unwrap();
        assert!(files.iter().all(|file| file.is_file()));
        assert_eq!(readable(root, "Home", today).unwrap().len(), 2);
    }
    // Once every copy is readable, individual unlink failures are counted.
    let damaged = backups_dir(root).join("Home/2026-11-18 090000/Home.json");
    std::fs::create_dir_all(damaged.parent().unwrap()).unwrap();
    std::fs::write(&damaged, b"{ broken").unwrap();
    let original = std::fs::metadata(stamp).unwrap().permissions();
    std::fs::set_permissions(stamp, std::fs::Permissions::from_mode(0o500)).unwrap();
    let denied = std::fs::write(stamp.join("probe"), b"x").is_err();
    let result = remove_readable(root, "Home", today).unwrap();
    std::fs::set_permissions(stamp, original).unwrap();
    if denied {
        assert_eq!(result, (1, 1));
        assert_eq!(readable(root, "Home", today).unwrap(), std::slice::from_ref(inaccessible));
        assert_eq!(remove_readable(root, "Home", today).unwrap(), (1, 0));
    } else {
        assert_eq!(result, (2, 0));
    }
    assert!(files.iter().all(|file| !file.exists()));
    assert_eq!(std::fs::read(damaged).unwrap(), b"{ broken");
}

#[test]
fn copies_waiting_for_the_extra_folder_follow_a_rename() {
    let dir = TempDir::new("history-rename-pending");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let out = TempDir::new("history-rename-pending-out");
    crate::backups::extra::choose(&dir.0, &out.0.join("Archive"), at(2026, 11, 19, 9, 0)).unwrap_or_else(|e| panic!("{e}"));
    let Keep::Copy(rel) = save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0)) else { panic!("no copy") };
    assert!(rel.starts_with("Home/"));
    rename(&dir.0, "Home", "Household", NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    let c = Catalog::load(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    let pending = c.extra.map(|x| x.pending).unwrap_or_default();
    assert_eq!(pending.len(), 1);
    assert!(pending[0].starts_with("Household/") && pending[0].ends_with("/Home.json"), "{pending:?}");
    assert!(backups_dir(&dir.0).join(&pending[0]).exists());
}

/// Opus nit: temp files a crash left in the history (the catalog's, a copy's) are swept at
/// start; nothing else is.
#[test]
fn temp_files_a_crash_left_in_the_history_are_swept() {
    let dir = crate::testutil::TempDir::new("history-sweep");
    let backups = super::backups_dir(&dir.0);
    let copy = backups.join("Home").join("2026-11-20 090000");
    std::fs::create_dir_all(&copy).ok();
    std::fs::write(backups.join(".catalog.json.123-0.tmp"), b"x").ok();
    std::fs::write(copy.join(".Home.json.123-1.tmp"), b"x").ok();
    std::fs::write(copy.join("Home.json"), b"{}").ok();
    assert_eq!(super::sweep_temps(&dir.0), 2);
    assert!(copy.join("Home.json").exists());
}

/// Astra round 2, blocker 1: nothing under Backups that is a link is followed, adopted,
/// swept, written or removed through, at any level. A disposable "live" folder stands in
/// for Books.
#[cfg(unix)]
#[test]
fn a_link_in_the_history_is_never_followed() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("history-links");
    let live = TempDir::new("history-links-live");
    let book = live.0.join("Home.json");
    let temp = live.0.join(".Home.json.1-0.tmp");
    std::fs::write(&book, b"{}").unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&temp, b"x").unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(crate::books::folder::books_dir(&dir.0)).unwrap_or_else(|e| panic!("{e}"));
    let backups = backups_dir(&dir.0);
    // A deleted book whose copy's folder is a link to the live folder; a book's folder that is
    // a link; a copy that is a link to a live file.
    let cabin = backups.join("Cabin");
    std::fs::create_dir_all(&cabin).unwrap_or_else(|e| panic!("{e}"));
    symlink(&live.0, cabin.join("2026-05-01 120000")).unwrap_or_else(|e| panic!("{e}"));
    symlink(&live.0, backups.join("Linked")).unwrap_or_else(|e| panic!("{e}"));
    let lake = backups.join("Lake").join("2026-05-01 120000");
    std::fs::create_dir_all(&lake).unwrap_or_else(|e| panic!("{e}"));
    symlink(&book, lake.join("Lake.json")).unwrap_or_else(|e| panic!("{e}"));
    let bad = r#"{"version":1,"books":[
        {"folder":"Cabin","name":"Cabin","deleted":"2020-01-01"},
        {"folder":"Linked","name":"Linked","deleted":"2020-01-01"},
        {"folder":"Lake","name":"Lake","deleted":"2020-01-01"},
        {"folder":"Home","name":"Home"}]}"#;
    std::fs::write(backups.join(CATALOG), bad).unwrap_or_else(|e| panic!("{e}"));
    // Home's own folder is a link too.
    symlink(&live.0, backups.join("Home")).unwrap_or_else(|e| panic!("{e}"));
    let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
    // Expiry, pruning and listing.
    let state = list(&dir.0, day);
    assert!(state.books.iter().all(|h| h.copies.is_empty()), "nothing through a link is listed as a copy");
    // Readable copies (none: Home's folder is a link).
    assert!(readable(&dir.0, "Home", day).unwrap().is_empty());
    assert_eq!(remove_readable(&dir.0, "Home", day).unwrap(), (0, 0));
    // The temp-file sweep.
    sweep_temps(&dir.0);
    // A save of Home keeps its copy in a folder of its own, not through the link.
    let home = book_path(&dir.0, "Home");
    write(&home, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let Keep::Copy(rel) = save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0)) else { panic!("no copy") };
    assert!(rel.starts_with("Home 2/"), "{rel}");
    assert!(!linked(&dir.0, &rel));
    assert!(linked(&dir.0, "Lake/2026-05-01 120000/Lake.json"));
    // A catalog made again adopts no link.
    std::fs::remove_file(backups.join(CATALOG)).ok();
    let c = Catalog::load(&dir.0, day).unwrap_or_else(|e| panic!("{e}"));
    assert!(c.books.iter().all(|b| b.folder != "Linked" && b.folder != "Home"), "{:?}", c.books);
    let _ = list(&dir.0, NaiveDate::from_ymd_opt(2027, 6, 1).unwrap());
    // The live folder is as it was.
    assert_eq!(std::fs::read(&book).ok().as_deref(), Some(&b"{}"[..]));
    assert!(temp.exists());
    assert_eq!(std::fs::read_dir(&live.0).map(|d| d.count()).unwrap_or(0), 2);
}

/// Opus round 2, 3: a Backups folder that can't be written is said as a permissions
/// problem (the error's kind is kept).
#[cfg(unix)]
#[test]
fn a_backups_folder_that_cant_be_written_is_said_as_such() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("history-denied");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let backups = backups_dir(&dir.0);
    std::fs::create_dir_all(&backups).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&backups, std::fs::Permissions::from_mode(0o500)).ok();
    // Running as root writes anyway: nothing to test then.
    if std::fs::write(backups.join("probe"), b"x").is_ok() {
        return;
    }
    let r = crate::books::write::replace(&path, &edited(1), None, || keep(&dir.0, "Home", &path, &edited(1), None, at(2026, 11, 20, 9, 0)).map(|_| ()));
    let e = r.err().map(|e| e.to_string()).unwrap_or_default();
    std::fs::set_permissions(&backups, std::fs::Permissions::from_mode(0o700)).ok();
    assert!(e.contains("can\u{2019}t write to its Backups folder"), "{e}");
}

/// Opus round 2, 2: a copy kept while the catalog couldn't be read lands in the folder named
/// for the book, which may be a deleted book's of the same name: nothing of that book's is
/// pruned early, and its expiry never takes the live book's copy.
#[test]
fn a_copy_kept_without_the_catalog_never_costs_a_deleted_books_copies_or_its_own() {
    let dir = TempDir::new("history-fallback-deleted");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    // Home's copies on three days, then Home deleted on Nov 4; a new Home starts "Home 2".
    for (n, day) in [(1, 2), (2, 3), (3, 4)] {
        save(&dir.0, "Home", &edited(n), at(2026, 11, day, 9, 0));
    }
    deleted(&dir.0, "Home", NaiveDate::from_ymd_opt(2026, 11, 4).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    let catalog = backups_dir(&dir.0).join(CATALOG);
    let kept = std::fs::read(&catalog).unwrap_or_default();
    // The catalog can't be read (a folder in its place) for one save, months later.
    std::fs::rename(&catalog, backups_dir(&dir.0).join("catalog.aside")).ok();
    std::fs::create_dir_all(&catalog).ok();
    assert!(matches!(save(&dir.0, "Home", &edited(9), at(2027, 2, 20, 9, 0)), Keep::Copy(_)));
    assert_eq!(copies_in(&backups_dir(&dir.0).join("Home")).len(), 4, "the deleted book's three copies weren't pruned");
    std::fs::remove_dir(&catalog).ok();
    std::fs::write(&catalog, kept).ok();
    // Its 60 days are up: its own three copies go, the live book's stays.
    let _ = list(&dir.0, NaiveDate::from_ymd_opt(2027, 2, 21).unwrap());
    let left = copies_in(&backups_dir(&dir.0).join("Home"));
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, at(2027, 2, 20, 9, 0));
}

#[test]
fn a_conflict_during_the_first_backup_does_not_spend_today_or_prune_the_previous_copy() {
    use crate::books::revision::{self, Revision};
    let key = Lock::with_cost("old", Cost::TEST).unwrap();
    let now = at(2026, 11, 20, 9, 0);
    for lock in [None, Some(&key)] {
        let dir = TempDir::new("conflict-first-copy");
        let root = &dir.0;
        let path = book_path(root, "Home");
        write_with(&path, &edited(1), lock).unwrap();
        let (_, opened) = Revision::read(&path).unwrap();
        let old = backups_dir(root).join("Home/2020-01-01 090000/Home.json");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::copy(&path, &old).unwrap();
        let out = TempDir::new("conflict-extra");
        crate::backups::extra::choose(root, &out.0, now).unwrap();
        let catalog = backups_dir(root).join(CATALOG);
        let before = std::fs::read(&catalog).unwrap();
        let local = edited(2);
        let outside = folder::file_bytes(&edited(3), lock).unwrap();
        let stage_copy = |bytes: &[u8]| stage(root, "Home", bytes, None, &local, Some(lock), now);
        let error = revision::replace(&path, &opened, &local, lock, |bytes, _| {
            let copy = stage_copy(bytes)?;
            assert!(copy.is_some());
            std::fs::write(&path, &outside)?;
            Ok(copy)
        }).unwrap_err();
        assert_eq!(error.to_string(), revision::CONFLICT);
        assert_eq!(std::fs::read(&catalog).unwrap(), before, "no extra-folder queue entry");
        assert_eq!(std::fs::read(&path).unwrap(), outside);
        assert_eq!(copies_in(&backups_dir(root).join("Home")), [(at(2020, 1, 1, 9, 0), old.clone())]);
        assert_eq!(sweep_temps(root), 0);
        // Reopen the outside book and save in the same second.
        let (_, reopened) = Revision::read(&path).unwrap();
        let (_, Keep::Copy(rel)) = revision::replace(&path, &reopened, &local, lock, |bytes, _| stage_copy(bytes)).unwrap() else { panic!("no copy") };
        assert_eq!(std::fs::read(backups_dir(root).join(&rel)).unwrap(), outside);
        assert_eq!(Catalog::load(root, now.date()).unwrap().extra.unwrap().pending, [rel]);
        assert!(!old.exists(), "pruning followed the successful save");
    }
}

#[test]
fn a_catalog_publication_error_restores_the_book_and_leaves_no_daily_copy() {
    use crate::books::revision::{self, Revision};
    let dir = TempDir::new("catalog-rollback");
    let root = &dir.0;
    let path = book_path(root, "Home");
    write(&path, &edited(1)).unwrap();
    let (original, opened) = Revision::read(&path).unwrap();
    let local = edited(2);
    let error = revision::replace(&path, &opened, &local, None, |bytes, _| {
        let pending = stage(root, "Home", bytes, None, &local, Some(None), at(2026, 11, 20, 9, 0))?;
        std::fs::create_dir(backups_dir(root).join(CATALOG))?;
        Ok(pending)
    }).unwrap_err();
    assert!(error.get_ref().unwrap().is::<KeepFailed>());
    assert_eq!(opened.check(&path).unwrap(), original);
    assert!(!backups_dir(root).join("Home").exists());
    assert_eq!(sweep_temps(root), 0);
}

#[test]
fn a_failure_after_publishing_the_copy_restores_the_prior_catalog_and_queue() {
    for existing in [true, false] {
        let dir = TempDir::new("catalog-revert");
        let root = &dir.0;
        let now = at(2026, 11, 20, 9, 0);
        let out = TempDir::new("catalog-revert-out");
        if existing { crate::backups::extra::choose(root, &out.0, now).unwrap(); }
        let catalog = backups_dir(root).join(CATALOG);
        let before = std::fs::read(&catalog).ok();
        let copy = stage(root, "Home", &folder::to_bytes(&edited(1)).unwrap(), None, &edited(2), Some(None), now).unwrap();
        let error = commit(copy, || {
            assert!(catalog.is_file());
            assert_eq!(copies_in(&backups_dir(root).join("Home")).len(), 1);
            Err(io::Error::other("failed to release displaced file"))
        }).unwrap_err();
        assert_eq!(error.to_string(), "failed to release displaced file");
        assert_eq!(std::fs::read(&catalog).ok(), before);
        assert!(!backups_dir(root).join("Home").exists());
        assert_eq!(sweep_temps(root), 0);
    }
}

#[test]
fn a_catalog_put_back_after_a_failed_save_has_its_folder_synced() {
    let dir = TempDir::new("history-rollback-sync");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    // A first copy, so the catalog is there to be exchanged and put back.
    assert!(matches!(save(&dir.0, "Home", &edited(1), at(2026, 11, 20, 9, 0)), Keep::Copy(_)));
    let catalog = std::fs::read(backups_dir(&dir.0).join(CATALOG)).unwrap();
    let old = std::fs::read(&path).unwrap();
    let pending = stage(&dir.0, "Home", &old, None, &edited(2), Some(None), at(2026, 11, 21, 9, 0)).unwrap_or_else(|e| panic!("{e}"));
    crate::books::write::take_synced_under(&dir.0);
    assert!(commit(pending, || Err(io::Error::other("the book changed"))).is_err());
    assert_eq!(std::fs::read(backups_dir(&dir.0).join(CATALOG)).unwrap(), catalog, "the old catalog is back");
    // Synced once when the new catalog went in, and again when the old one was put back.
    let backups = backups_dir(&dir.0);
    let synced = crate::books::write::take_synced_under(&dir.0);
    assert_eq!(synced.iter().filter(|d| **d == backups).count(), 2, "{synced:?}");
}
