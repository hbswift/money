use super::*;
use crate::books::folder::{book_path, books_dir, create, read};
use crate::model::{BookColor, demo};
use crate::testutil::TempDir;

fn legacy(dir: &TempDir) -> PathBuf {
    dir.0.join(LEGACY_FILE)
}

fn write_legacy(dir: &TempDir, data: &Data) -> Vec<u8> {
    let bytes = folder::to_bytes(data).unwrap_or_default();
    std::fs::write(legacy(dir), &bytes).ok();
    bytes
}

#[test]
fn nothing_to_move_without_an_old_file() {
    let dir = TempDir::new("mig-none");
    assert_eq!(migrate(&dir.0), Migration::Nothing);
    let s = startup(&dir.0, None);
    assert!(s.books.is_empty() && s.open.is_none() && s.notices.is_empty() && s.migrated.is_none());
    assert!(dir.files().is_empty(), "starting creates nothing");
}

#[test]
fn the_old_file_becomes_home_byte_for_byte_and_is_kept_as_a_backup() {
    let dir = TempDir::new("mig-move");
    let bytes = write_legacy(&dir, &demo::data());
    let s = startup(&dir.0, None);
    assert_eq!(s.migrated.as_deref(), Some("Home"));
    assert!(s.notices.is_empty(), "{:?}", s.notices);
    let (name, data) = s.open.unwrap_or_else(|| panic!("Home opened"));
    assert_eq!((name.as_str(), data), ("Home", demo::data()));
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).ok(), Some(bytes.clone()), "an exact copy");
    assert!(!legacy(&dir).exists());
    assert_eq!(std::fs::read(dir.0.join(BACKUP_FILE)).ok(), Some(bytes), "the original kept as a backup");
    // The next launch moves nothing and opens Home.
    let again = startup(&dir.0, Some("Home"));
    assert!(again.migrated.is_none() && again.notices.is_empty());
    assert_eq!(again.open.map(|(n, _)| n).as_deref(), Some("Home"));
}

#[test]
fn files_from_before_books_keep_everything() {
    // A file written by 0.2 (no colour field, an unknown field from the future of 0.2's time).
    let dir = TempDir::new("mig-old-shape");
    let json = br#"{"version":1,"settings":{"currency_symbol":"kr"},"accounts":[],"snapshots":[],"categories":[],"bills":[],"scenarios":[],"next_id":7}"#;
    std::fs::write(legacy(&dir), json).ok();
    let s = startup(&dir.0, None);
    let (_, data) = s.open.unwrap_or_else(|| panic!("opened"));
    assert_eq!((data.symbol(), data.settings.color), ("kr", BookColor::Blue));
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).ok().as_deref(), Some(&json[..]));
}

#[test]
fn an_existing_home_is_never_replaced() {
    let dir = TempDir::new("mig-taken");
    let mut other = Data::new_file();
    other.settings.currency_symbol = "€".into();
    create(&dir.0, "Home", &other).unwrap_or_else(|e| panic!("{e}"));
    let bytes = write_legacy(&dir, &demo::data());
    let s = startup(&dir.0, Some("Home"));
    assert_eq!(s.migrated.as_deref(), Some("Home 2"));
    assert_eq!(read(&book_path(&dir.0, "Home")).ok(), Some(other), "the book already there is untouched");
    assert_eq!(std::fs::read(book_path(&dir.0, "Home 2")).ok(), Some(bytes));
    assert_eq!(s.open.map(|(n, _)| n).as_deref(), Some("Home 2"), "the moved data opens, with the note");
    assert_eq!(s.books.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Home", "Home 2"]);
}

#[test]
fn a_move_cut_short_after_the_copy_finishes_without_a_duplicate() {
    let dir = TempDir::new("mig-resume");
    let bytes = write_legacy(&dir, &demo::data());
    // The copy was made, then the app stopped before renaming the old file.
    std::fs::create_dir_all(books_dir(&dir.0)).ok();
    std::fs::write(book_path(&dir.0, "Home"), &bytes).ok();
    // And a temp file from a copy interrupted even earlier.
    std::fs::write(books_dir(&dir.0).join("Home 2.json.tmp"), &bytes[..10]).ok();
    let s = startup(&dir.0, None);
    assert_eq!(s.migrated.as_deref(), Some("Home"));
    assert_eq!(s.books.len(), 1, "no Home 2: {:?}", s.books.iter().map(|b| &b.name).collect::<Vec<_>>());
    assert!(!legacy(&dir).exists() && dir.0.join(BACKUP_FILE).exists());
}

#[test]
fn a_corrupt_old_file_is_set_aside_and_no_book_is_made() {
    let dir = TempDir::new("mig-corrupt");
    std::fs::write(legacy(&dir), b"{ not json").ok();
    let s = startup(&dir.0, None);
    assert!(s.open.is_none() && s.books.is_empty() && s.migrated.is_none());
    assert!(s.notices.iter().any(|n| n.contains("kept, unchanged")), "{:?}", s.notices);
    let kept: Vec<String> = dir.files().into_iter().filter(|f| f.starts_with("money.json.corrupt-")).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(dir.0.join(&kept[0])).ok().as_deref(), Some(&b"{ not json"[..]));

    // A file from a newer Money is set aside the same way.
    let dir = TempDir::new("mig-newer");
    std::fs::write(legacy(&dir), br#"{"version": 99, "accounts": []}"#).ok();
    let s = startup(&dir.0, None);
    assert!(s.notices.iter().any(|n| n.contains("newer version")), "{:?}", s.notices);
    assert!(!legacy(&dir).exists() && s.books.is_empty());
}

#[cfg(unix)]
#[test]
fn a_move_that_cant_write_leaves_the_old_file_alone() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("mig-readonly");
    let bytes = write_legacy(&dir, &demo::data());
    std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o555)).ok();
    let s = startup(&dir.0, None);
    std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755)).ok();
    assert!(s.migrated.is_none() && s.open.is_none());
    assert!(s.notices.iter().any(|n| n.contains("hasn't been changed")), "{:?}", s.notices);
    assert_eq!(std::fs::read(legacy(&dir)).ok(), Some(bytes.clone()), "money.json exactly as it was");
    // Once the folder can be written, the next launch moves it.
    let s = startup(&dir.0, None);
    assert_eq!(s.migrated.as_deref(), Some("Home"));
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).ok(), Some(bytes));
}

#[test]
fn a_bad_book_never_keeps_the_others_shut() {
    let dir = TempDir::new("mig-bad-book");
    create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(book_path(&dir.0, "Abel"), b"garbage").ok();
    // Abel was open last and comes first by name; it can't be read.
    let s = startup(&dir.0, Some("Abel"));
    assert_eq!(s.open.map(|(n, _)| n).as_deref(), Some("Home"));
    assert!(s.notices.iter().any(|n| n.contains("Abel") && n.contains("kept, unchanged")), "{:?}", s.notices);
    assert_eq!(s.books.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Home"], "listed again without it");
}

#[test]
fn the_last_open_book_opens_again() {
    let dir = TempDir::new("mig-last");
    create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(startup(&dir.0, Some("Nora")).open.map(|(n, _)| n).as_deref(), Some("Nora"));
    assert_eq!(startup(&dir.0, Some("Deleted")).open.map(|(n, _)| n).as_deref(), Some("Home"), "else the first by name");
}

#[cfg(unix)]
#[test]
fn an_old_file_that_cant_be_renamed_isnt_copied_in_twice() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("mig-no-rename");
    write_legacy(&dir, &demo::data());
    // Books can be written; the data folder itself can't, so money.json can't be renamed.
    std::fs::create_dir_all(books_dir(&dir.0)).ok();
    let lock = |mode| std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(mode)).ok();
    lock(0o555);
    let s = startup(&dir.0, None);
    assert_eq!(s.migrated.as_deref(), Some("Home"));
    assert!(s.notices.iter().any(|n| n.contains("couldn't rename")), "{:?}", s.notices);
    assert!(legacy(&dir).exists());
    // The user edits Home; its bytes no longer match the old file.
    let mut edited = demo::data();
    edited.settings.currency_symbol = "€".into();
    folder::write(&book_path(&dir.0, "Home"), &edited).unwrap_or_else(|e| panic!("{e}"));
    // Next launch: no second copy, no note, and the edited Home opens.
    let s = startup(&dir.0, Some("Home"));
    assert!(s.migrated.is_none() && s.notices.is_empty(), "{:?} {:?}", s.migrated, s.notices);
    assert_eq!(s.books.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Home"]);
    assert_eq!(s.open, Some(("Home".to_owned(), edited.clone())));
    // Once the folder can be written the rename is finished, still without a copy.
    lock(0o755);
    let s = startup(&dir.0, Some("Home"));
    assert!(s.migrated.is_none());
    assert!(!legacy(&dir).exists() && dir.0.join(BACKUP_FILE).exists());
    assert!(!books_dir(&dir.0).join(MOVED_MARKER).exists());
    assert_eq!(read(&book_path(&dir.0, "Home")).ok(), Some(edited));
    assert_eq!(s.books.len(), 1);
}

#[test]
fn without_the_folders_lock_nothing_that_assumes_it_is_alone_runs() {
    let dir = TempDir::new("migrate-not-alone");
    folder::create(&dir.0, "Home", &crate::model::demo::data()).unwrap_or_else(|e| panic!("{e}"));
    // Another copy's write under way: a temp file of its own beside the book.
    let other = folder::books_dir(&dir.0).join(".Home.json.99999-1.tmp");
    std::fs::write(&other, b"half written").unwrap_or_else(|e| panic!("{e}"));
    let s = startup_owning(&dir.0, Some("Home"), &Keys::default(), false);
    assert!(other.exists(), "another copy's temp file is left alone");
    assert!(s.notices.iter().any(|n| n == NOT_ALONE));
    assert!(s.open.is_some(), "the book still opens");
    // The exchange name might be the only copy of an outside edit.
    let displaced = other.with_extension("exchange");
    std::fs::write(&displaced, b"outside edit").unwrap();
    // Holding the lock, the same temp file is a crash's leftover and goes.
    let s = startup_owning(&dir.0, Some("Home"), &Keys::default(), true);
    assert!(!other.exists());
    assert_eq!(std::fs::read(&displaced).unwrap(), b"outside edit");
    assert!(s.notices.iter().any(|n| n.contains(".exchange")));
    assert!(s.notices.iter().all(|n| n != NOT_ALONE));
}

#[test]
fn read_only_startup_and_store_leave_books_legacy_file_and_history_alone() {
    use crate::store::{Job, Reply};
    use crate::testutil::{runtime, settle, trash_of};
    use crate::books::lock_tests::with_private;
    let vault = crate::books::vault::Vault::scripted(false);
    let dir = with_private(&vault);
    let old = write_legacy(&dir, &demo::data());
    let broken = book_path(&dir.0, "Broken");
    std::fs::write(&broken, b"{").unwrap();
    let backup = dir.0.join("Backups/catalog.json");
    std::fs::write(&backup, b"bad catalog").unwrap();
    let keys = Keys::default();
    let startup = startup_owning(&dir.0, Some("Broken"), &keys, false);
    assert!(startup.migrated.is_none());
    let mut rt = runtime(crate::app::App::start_with(startup, Some(dir.0.clone()), trash_of(&dir.0), demo::today(), (keys, vault)));
    settle(&mut rt);
    let app = &mut rt.state;
    assert!(app.read_only() && !app.saves());
    let original = app.data.clone();
    app.edit(|d| d.accounts.clear());
    assert!(!app.is_dirty());
    assert_eq!(app.data, original);
    let store = app.store.as_ref().unwrap();
    let path = book_path(&dir.0, "Private");
    let private = std::fs::read(&path).unwrap();
    store.run(Job::Open { name: "Broken".into() });
    store.run(Job::Unlock { name: "Private".into(), password: crate::books::crypt::Secret::new("hunter2") });
    store.run(Job::Backups);
    store.run(Job::RemoveReadable { name: "Home".into() });
    store.run(Job::Trash { name: "Home".into() });
    store.run(Job::Rename { from: "Home".into(), to: "Away".into() });
    store.run(Job::Create { name: "Other".into(), data: Box::default(), password: None });
    store.run(Job::SetPassword { name: "Private".into(), data: Box::default(), current: None, new: None });
    store.save(path.clone(), demo::data());
    store.save(book_path(&dir.0, "Home"), demo::data());
    store.flush(std::time::Duration::from_secs(10));
    let replies = store.take_replies();
    assert!(replies.iter().any(|r| matches!(r, Reply::Opened { result: Ok(_), .. })));
    assert_eq!(replies.iter().filter(|r| matches!(r, Reply::ReadOnly)).count(), 6);
    assert_eq!(store.writes(), 0);
    assert_eq!(std::fs::read(path).unwrap(), private);
    assert_eq!(read(&book_path(&dir.0, "Home")).unwrap(), Data::new_file());
    assert_eq!(std::fs::read(backup).unwrap(), b"bad catalog");
    assert_eq!(std::fs::read(broken).unwrap(), b"{");
    assert_eq!(std::fs::read(legacy(&dir)).unwrap(), old);
    assert!(!book_path(&dir.0, "Other").exists());
}
