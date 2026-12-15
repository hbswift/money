use super::*;
use crate::books::folder::{book_path, file_name};
use crate::model::{AccountCategory, demo};
use crate::testutil::{TempDir, saved, trash_of};

const WAIT: Duration = Duration::from_secs(5);

fn open(dir: &TempDir) -> Store {
    Store::open(dir.0.clone(), trash_of(&dir.0))
}

/// Runs `job` and waits for its replies.
fn ask(store: &Store, job: Job) -> Vec<Reply> {
    store.run(job);
    let until = Instant::now() + WAIT;
    while store.busy() && Instant::now() < until {
        if store.lock().in_flight == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    store.take_replies()
}

fn books_in(dir: &TempDir) -> Vec<String> {
    folder::list(&dir.0, &Default::default()).into_iter().map(|b| b.name).collect()
}

#[test]
fn round_trip() {
    let dir = TempDir::new("round-trip");
    let data = demo::data();
    let store = open(&dir);
    store.save(book_path(&dir.0, "Home"), data.clone());
    assert!(store.flush(WAIT));
    assert_eq!(store.error(), None);
    let names: Vec<String> = std::fs::read_dir(folder::books_dir(&dir.0)).map(|r| r.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    assert_eq!(names, ["Home.json"], "no temp file left behind");
    assert_eq!(saved(&dir.0, "Home"), data);
    let text = std::fs::read_to_string(book_path(&dir.0, "Home")).unwrap_or_default();
    assert!(text.contains("\"version\": 2"), "versioned JSON");
}

#[test]
fn quick_edits_coalesce_into_few_writes() {
    let dir = TempDir::new("coalesce");
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_millis(200), Duration::from_secs(10));
    let mut data = Data::new_file();
    for i in 0..50 {
        data.add_account(&format!("Account {i}"), AccountCategory::Cash);
        store.save(book_path(&dir.0, "Home"), data.clone());
    }
    assert!(store.flush(WAIT));
    assert_eq!(store.writes(), 1);
    assert_eq!(saved(&dir.0, "Home").accounts.len(), 50);
}

#[test]
fn debounced_write_happens_without_flush_and_on_drop() {
    let dir = TempDir::new("debounce");
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_millis(20), Duration::from_millis(100));
    store.save(book_path(&dir.0, "Home"), Data::new_file());
    let start = Instant::now();
    while store.writes() == 0 && start.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(store.writes(), 1);

    let mut data = Data::new_file();
    data.settings.currency_symbol = "£".into();
    let slow = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    slow.save(book_path(&dir.0, "Home"), data);
    drop(slow);
    assert_eq!(saved(&dir.0, "Home").symbol(), "£", "dropping the store writes what was pending");
}

#[test]
fn write_errors_are_reported() {
    let dir = TempDir::new("error");
    // The data "folder" is a file, so creating Books under it fails.
    let blocker = dir.0.join("blocker");
    std::fs::write(&blocker, b"x").ok();
    let store = Store::open(blocker.clone(), trash_of(&dir.0));
    store.save(book_path(&blocker, "Home"), Data::new_file());
    assert!(!store.flush(WAIT));
    assert!(store.error().is_some_and(|e| e.starts_with("Couldn't save")));
}

#[test]
fn data_dir_prefers_the_environment_override() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| std::ffi::OsString::from(v))
    };
    assert_eq!(data_dir_with(env(&[("MONEY_DATA_DIR", "/tmp/m"), ("HOME", "/h")])), Some(PathBuf::from("/tmp/m")));
    let fallback = data_dir_with(env(&[("MONEY_DATA_DIR", ""), ("HOME", "/h")]));
    assert!(fallback.as_deref().is_some_and(|p| p.starts_with("/h") && p.ends_with("Money")), "{fallback:?}");
}

#[test]
fn a_pending_save_is_written_before_switching_books() {
    let dir = TempDir::new("order");
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    // A long debounce: only the job forces the write.
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    let mut home = demo::data();
    home.settings.currency_symbol = "€".into();
    store.save(book_path(&dir.0, "Home"), home.clone());
    let replies = ask(&store, Job::Open { name: "Nora".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { name, result: Ok(_) }) if name == "Nora"), "{replies:?}");
    assert_eq!(saved(&dir.0, "Home"), home, "Home was written before Nora opened");
}

#[test]
fn saves_follow_a_rename_and_never_revive_a_trashed_book() {
    let dir = TempDir::new("follow");
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    let replies = ask(&store, Job::Create { name: "Nora".into(), data: Box::new(Data::new_file()), password: None });
    assert!(matches!(replies.first(), Some(Reply::Created { result: Ok(_), .. })), "{replies:?}");
    let old_path = book_path(&dir.0, "Nora");
    let replies = ask(&store, Job::Rename { from: "Nora".into(), to: "Nora's savings".into() });
    assert!(matches!(replies.first(), Some(Reply::Renamed { result: Ok(()), .. })), "{replies:?}");
    assert!(matches!(replies.last(), Some(Reply::Listed(l)) if l.iter().any(|b| b.name == "Nora's savings")));
    // A save sent for the old name (before the UI heard of the rename) lands in the new file.
    let mut d = Data::new_file();
    d.settings.currency_symbol = "kr".into();
    store.save(old_path.clone(), d);
    assert!(store.flush(WAIT));
    assert!(!old_path.exists(), "the old name isn't brought back");
    assert_eq!(saved(&dir.0, "Nora's savings").symbol(), "kr");

    let replies = ask(&store, Job::Trash { name: "Nora's savings".into() });
    assert!(matches!(trashed(&replies), Some(Reply::Trashed { result: Ok(_), .. })), "{replies:?}");
    store.save(old_path.clone(), Data::new_file());
    store.save(book_path(&dir.0, "Nora's savings"), Data::new_file());
    assert!(!store.flush(WAIT));
    assert!(books_in(&dir).is_empty(), "a late save doesn't bring a trashed book back");
    assert!(store.error().is_some_and(|e| e.contains("Trash")), "{:?}", store.error());

    // A new book of the same name is a different book: its saves go through.
    let replies = ask(&store, Job::Create { name: "Nora's savings".into(), data: Box::new(Data::new_file()), password: None });
    assert!(matches!(replies.first(), Some(Reply::Created { result: Ok(_), .. })));
    let mut e = Data::new_file();
    e.settings.currency_symbol = "€".into();
    store.save(book_path(&dir.0, "Nora's savings"), e);
    assert!(store.flush(WAIT));
    assert_eq!(saved(&dir.0, "Nora's savings").symbol(), "€");
}

#[test]
fn create_and_rename_never_replace_another_book() {
    let dir = TempDir::new("no-clobber");
    let store = open(&dir);
    let mut home = demo::data();
    home.settings.currency_symbol = "£".into();
    folder::create(&dir.0, "Home", &home).unwrap_or_else(|e| panic!("{e}"));
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let replies = ask(&store, Job::Create { name: "Home".into(), data: Box::new(Data::new_file()), password: None });
    assert!(matches!(replies.first(), Some(Reply::Created { result: Err(e), .. }) if e.contains("already")), "{replies:?}");
    let replies = ask(&store, Job::Rename { from: "Nora".into(), to: "Home".into() });
    assert!(matches!(replies.first(), Some(Reply::Renamed { result: Err(_), .. })), "{replies:?}");
    assert_eq!(saved(&dir.0, "Home"), home, "Home untouched");
    assert_eq!(books_in(&dir), ["Home", "Nora"]);
}

#[test]
fn trash_moves_the_file_and_export_writes_a_copy_outside_books() {
    let dir = TempDir::new("trash-export");
    let store = open(&dir);
    folder::create(&dir.0, "Theo", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let replies = ask(&store, Job::Trash { name: "Theo".into() });
    let Some(Reply::Trashed { result: Ok(went), .. }) = trashed(&replies) else { panic!("{replies:?}") };
    assert!(went.starts_with(dir.0.join("Trash")), "{}", went.display());
    assert_eq!(folder::read(went).ok(), Some(demo::data()), "the file is whole in the Trash");
    assert!(books_in(&dir).is_empty());
    // Trashing what isn't there changes nothing and says so.
    let replies = ask(&store, Job::Trash { name: "Theo".into() });
    assert!(matches!(trashed(&replies), Some(Reply::Trashed { result: Err(_), .. })));

    let dest = dir.0.join("backup.json");
    let replies = ask(&store, Job::Export { book: "Home".into(), data: Box::new(demo::data()), dest: dest.clone() });
    assert!(matches!(replies.first(), Some(Reply::Exported { result: Ok(()), .. })), "{replies:?}");
    assert_eq!(folder::read(&dest).ok(), Some(demo::data()));
    let inside = folder::books_dir(&dir.0).join(file_name("Sneaky"));
    std::fs::create_dir_all(folder::books_dir(&dir.0)).ok();
    let replies = ask(&store, Job::Export { book: "Home".into(), data: Box::new(demo::data()), dest: inside.clone() });
    assert!(matches!(replies.first(), Some(Reply::Exported { result: Err(_), .. })), "{replies:?}");
    assert!(!inside.exists(), "an export never becomes a book");
}

#[test]
fn a_failed_save_keeps_the_app_in_its_book() {
    let dir = TempDir::new("stay");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    // Home can't be saved: a folder sits where its temp file goes. Nora could be.
    let home = book_path(&dir.0, "Home");
    let blocker = PathBuf::from(format!("{}.tmp", home.display()));
    std::fs::create_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    let mut edited = Data::new_file();
    edited.settings.currency_symbol = "€".into();
    store.save(home.clone(), edited.clone());
    // Opening another book would drop the only copy of that edit: refused, with the reason.
    let replies = ask(&store, Job::Open { name: "Nora".into() });
    assert!(
        matches!(replies.first(), Some(Reply::Opened { name, result: Err(e) }) if name == "Nora" && e.starts_with("Couldn't save") && e.contains("stayed")),
        "{replies:?}"
    );
    let replies = ask(&store, Job::Create { name: "Theo".into(), data: Box::new(Data::new_file()), password: None });
    assert!(matches!(replies.first(), Some(Reply::Created { result: Err(_), .. })), "{replies:?}");
    assert_eq!(books_in(&dir), ["Home", "Nora"], "nothing was created");
    // Renaming and listing don't replace the open book, so they still work.
    assert!(matches!(ask(&store, Job::List).first(), Some(Reply::Listed(_))));
    // Once the save goes through, the switch does too.
    std::fs::remove_dir(&blocker).ok();
    store.save(home, edited.clone());
    let replies = ask(&store, Job::Open { name: "Nora".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { result: Ok(_), .. })), "{replies:?}");
    assert_eq!(saved(&dir.0, "Home"), edited);
    assert!(store.error().is_none());
}

#[test]
fn a_file_put_under_a_renamed_books_old_name_is_its_own_book() {
    let dir = TempDir::new("reuse");
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    let household = demo::data();
    ask(&store, Job::Create { name: "Home".into(), data: Box::new(household.clone()), password: None });
    let replies = ask(&store, Job::Rename { from: "Home".into(), to: "Household".into() });
    assert!(matches!(replies.first(), Some(Reply::Renamed { result: Ok(()), .. })), "{replies:?}");
    // In Finder, another Home.json arrives; it is opened and edited.
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let replies = ask(&store, Job::Open { name: "Home".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { result: Ok(_), .. })), "{replies:?}");
    let mut edited = Data::new_file();
    edited.settings.currency_symbol = "kr".into();
    store.save(book_path(&dir.0, "Home"), edited.clone());
    assert!(store.flush(WAIT));
    assert_eq!(saved(&dir.0, "Home"), edited, "the edit went to the book that was open");
    assert_eq!(saved(&dir.0, "Household"), household, "the renamed book wasn't written over");

    // The same for a book put back from the Trash: its saves aren't refused.
    assert!(matches!(trashed(&ask(&store, Job::Trash { name: "Home".into() })), Some(Reply::Trashed { result: Ok(_), .. })));
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    ask(&store, Job::Open { name: "Home".into() });
    store.save(book_path(&dir.0, "Home"), edited.clone());
    assert!(store.flush(WAIT));
    assert_eq!(saved(&dir.0, "Home"), edited);
    assert!(store.error().is_none(), "{:?}", store.error());
}

#[test]
fn a_rename_carries_the_failed_save_with_it() {
    let dir = TempDir::new("stay-rename");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    let home = book_path(&dir.0, "Home");
    std::fs::create_dir(format!("{}.tmp", home.display())).unwrap_or_else(|e| panic!("{e}"));
    let mut edited = Data::new_file();
    edited.settings.currency_symbol = "€".into();
    store.save(home, edited.clone());
    // Renamed while unsaved: the book can be saved under its new name, and once it has been,
    // nothing holds the app in it any longer (this used to refuse every switch until relaunch).
    let replies = ask(&store, Job::Rename { from: "Home".into(), to: "Household".into() });
    assert!(matches!(replies.first(), Some(Reply::Renamed { result: Ok(()), .. })), "{replies:?}");
    let replies = ask(&store, Job::Open { name: "Nora".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { result: Err(_), .. })), "still unsaved: {replies:?}");
    store.save(book_path(&dir.0, "Household"), edited.clone());
    let replies = ask(&store, Job::Open { name: "Nora".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { result: Ok(_), .. })), "{replies:?}");
    assert_eq!(saved(&dir.0, "Household"), edited);
}

#[test]
fn a_book_whose_latest_changes_arent_saved_doesnt_go_to_the_trash() {
    let dir = TempDir::new("stay-trash");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    let home = book_path(&dir.0, "Home");
    let blocker = PathBuf::from(format!("{}.tmp", home.display()));
    std::fs::create_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    let mut edited = Data::new_file();
    edited.settings.currency_symbol = "€".into();
    store.save(home.clone(), edited.clone());
    // The file on disk is behind the book on screen: "put it back and it returns as it was"
    // wouldn't be true, so it stays.
    let replies = ask(&store, Job::Trash { name: "Home".into() });
    assert!(matches!(trashed(&replies), Some(Reply::Trashed { result: Err(e), .. }) if e.contains("aren't saved")), "{replies:?}");
    assert!(home.exists() && !dir.0.join("Trash").join("Home.json").exists());
    std::fs::remove_dir(&blocker).ok();
    store.save(home.clone(), edited.clone());
    let replies = ask(&store, Job::Trash { name: "Home".into() });
    assert!(matches!(trashed(&replies), Some(Reply::Trashed { result: Ok(_), .. })), "{replies:?}");
    let trashed = std::fs::read(dir.0.join("Trash").join("Home.json")).ok().and_then(|b| folder::parse(&b).ok());
    assert_eq!(trashed, Some(edited), "what went to the Trash is the book as it was on screen");
}

#[test]
fn a_late_save_that_fails_for_a_book_already_left_doesnt_hold_the_next_one() {
    // An edit made while a switch was under way is saved after the other book has opened. If
    // that one save fails, the app has nothing more of the old book to retry with, so it must
    // not go on refusing every switch (it used to, until relaunch).
    let dir = TempDir::new("stay-late");
    for name in ["Home", "Nora", "Theo"] {
        folder::create(&dir.0, name, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    }
    let store = Store::with_timing(dir.0.clone(), trash_of(&dir.0), Duration::from_secs(60), Duration::from_secs(60));
    assert!(matches!(ask(&store, Job::Open { name: "Nora".into() }).first(), Some(Reply::Opened { result: Ok(_), .. })));
    let home = book_path(&dir.0, "Home");
    std::fs::create_dir(format!("{}.tmp", home.display())).unwrap_or_else(|e| panic!("{e}"));
    store.save(home, Data::new_file());
    assert!(!store.flush(WAIT));
    assert!(store.error().is_some(), "the failure is reported");
    // The open book, Nora, saves: the app has moved on.
    store.save(book_path(&dir.0, "Nora"), Data::new_file());
    let replies = ask(&store, Job::Open { name: "Theo".into() });
    assert!(matches!(replies.first(), Some(Reply::Opened { result: Ok(_), .. })), "{replies:?}");
    let replies = ask(&store, Job::Trash { name: "Home".into() });
    assert!(matches!(trashed(&replies), Some(Reply::Trashed { result: Ok(_), .. })), "{replies:?}");
}

/// The answer to a delete among `replies` (the folder's new listing comes before it).
fn trashed(replies: &[Reply]) -> Option<&Reply> {
    replies.iter().find(|r| matches!(r, Reply::Trashed { .. }))
}

/// Opus round 2, 9: Export a copy (and a newer book's raw copy) is refused inside the
/// backup history, where it could take a copy's place.
#[test]
fn an_export_into_the_backup_history_is_refused() {
    let dir = TempDir::new("export-history");
    folder::create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let copy = crate::backups::history::backups_dir(&dir.0).join("Home").join("2026-11-20 090000");
    std::fs::create_dir_all(&copy).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(copy.join("Home.json"), b"{}").unwrap_or_else(|e| panic!("{e}"));
    let store = open(&dir);
    let dest = copy.join("Home.json");
    for job in [Job::Export { book: "Home".into(), data: Box::new(demo::data()), dest: dest.clone() }, Job::ExportRaw { book: "Home".into(), dest: dest.clone() }] {
        let replies = ask(&store, job);
        assert!(replies.iter().any(|r| matches!(r, Reply::Exported { result: Err(e), .. } if e == folder::MANAGED_EXPORT)), "{replies:?}");
    }
    assert_eq!(std::fs::read(&dest).unwrap_or_default(), b"{}");
}
