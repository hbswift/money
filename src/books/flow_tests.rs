//! Every book flow, headless, over a real Books folder in a temp dir: create, import (good and
//! bad), switch, rename, delete, first launch and the migration note. File work happens on the
//! store's thread; `settle` waits for it.

use rune::Key;

use crate::app::{App, Route};
use crate::books::folder::{self, book_path, books_dir};
use crate::model::{AccountCategory, BookColor, Data, demo};
use crate::testutil::{TempDir, frames, node, press, runtime, saved, settle, shows_text, start, type_text};

fn names(dir: &TempDir) -> Vec<String> {
    folder::list(&dir.0, &Default::default()).into_iter().map(|b| b.name).collect()
}

/// A folder holding Home (the demo) and Nora, opened on `open`.
fn family(tag: &str, open: &str) -> (TempDir, rune::Runtime<App>) {
    let dir = TempDir::new(tag);
    folder::create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let mut nora = Data::new_file();
    nora.settings.color = BookColor::Violet;
    nora.add_account("Savings", AccountCategory::Cash);
    folder::create(&dir.0, "Nora", &nora).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = runtime(start(&dir.0, Some(open)));
    rt.frame(0.0);
    frames(&mut rt, 1);
    (dir, rt)
}

fn open_switcher(rt: &mut rune::Runtime<App>) {
    rt.click("books/switcher-trigger");
    settle(rt);
    assert!(rt.state.books.switcher_open, "the switcher opened");
}

#[test]
fn switching_saves_the_open_book_first() {
    let (dir, mut rt) = family("flow-switch", "Home");
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
    });
    open_switcher(&mut rt);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "books/menu/book-Nora").is_some(), "Nora is listed");
    rt.click("books/menu/book-Nora");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Nora"));
    assert_eq!(rt.state.book_color(), BookColor::Violet);
    assert_eq!(rt.state.data.accounts.len(), 1);
    assert_eq!(saved(&dir.0, "Home").symbol(), "€", "Home's edit was saved before Nora opened");
    // Edits now go to Nora, never Home.
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Piggy bank", AccountCategory::Cash));
    });
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Nora").accounts.len(), 2);
    assert_eq!(saved(&dir.0, "Home").accounts.len(), demo::data().accounts.len());
    assert!(shows_text(&rt.accessibility_json(), "Nora"), "the toolbar names the book");
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn a_new_empty_book_is_made_from_the_keyboard_and_opens() {
    let (dir, mut rt) = family("flow-new", "Home");
    open_switcher(&mut rt);
    rt.click("books/menu/new");
    frames(&mut rt, 3);
    assert!(rt.state.books.new_book.is_some());
    // The name field has focus with a suggestion; replace it.
    rt.update(|_, tx| tx.focus("books/new/name", false));
    frames(&mut rt, 1);
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.new_book {
            f.name.edit = rune::TextEdit::new("");
        }
    });
    type_text(&mut rt, "Nora");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    let f = rt.state.books.new_book.as_ref().unwrap_or_else(|| panic!("still open"));
    assert!(f.name.error.as_deref().is_some_and(|e| e.contains("already a book")), "{:?}", f.name.error);
    for bad in ["a/b", "x:y", "   "] {
        rt.update(move |s, _| {
            if let Some(f) = &mut s.books.new_book {
                f.name.edit = rune::TextEdit::new(bad);
            }
        });
        press(&mut rt, Key::Enter);
        settle(&mut rt);
        assert!(rt.state.books.new_book.as_ref().is_some_and(|f| f.name.error.is_some()), "{bad:?} refused");
    }
    assert_eq!(names(&dir), ["Home", "Nora"], "nothing created");

    rt.update(|s, _| {
        if let Some(f) = &mut s.books.new_book {
            f.name.edit = rune::TextEdit::new("Lena");
        }
    });
    rt.click("books/new/color/rose");
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.books.new_book.is_none(), "the dialog closed");
    assert_eq!(rt.state.book.as_deref(), Some("Lena"));
    assert_eq!(rt.state.route, Route::Overview);
    assert_eq!(names(&dir), ["Home", "Lena", "Nora"]);
    let lena = saved(&dir.0, "Lena");
    assert_eq!(lena.settings.color, BookColor::Rose);
    assert_eq!(lena.categories.len(), Data::new_file().categories.len(), "the standard categories");
    assert!(lena.accounts.is_empty());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Lena is a new, empty book"), "the empty book's welcome");
    assert!(shows_text(&tree, "Lena.json"), "and where its file is");
}

#[test]
fn importing_reads_the_file_first_and_copies_it_in() {
    let (dir, mut rt) = family("flow-import", "Home");
    let source = dir.0.join("Parents-backup.json");
    let mut parents = demo::data();
    parents.settings.currency_symbol = "£".into();
    folder::write(&source, &parents).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&source).unwrap_or_default();

    open_switcher(&mut rt);
    rt.click("books/menu/import");
    frames(&mut rt, 2);
    assert!(rt.state.books.new_book.as_ref().is_some_and(|f| f.from_file), "on A Money file");
    assert!(rt.file_dialog().is_some(), "the Open dialog is up");
    rt.resolve_file_dialog(Some(source.clone())).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    let f = rt.state.books.new_book.as_ref().unwrap_or_else(|| panic!("open"));
    assert!(f.importable());
    assert_eq!(f.name.value(), "Parents", "named from the file");
    assert!(shows_text(&rt.accessibility_json(), "A Money file"));
    assert_eq!(names(&dir), ["Home", "Nora"], "nothing created by reading it");
    rt.click("books/new/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Parents"));
    assert_eq!(saved(&dir.0, "Parents").symbol(), "£");
    assert_eq!(saved(&dir.0, "Parents").accounts, parents.accounts);
    assert_eq!(std::fs::read(&source).unwrap_or_default(), before, "the original is left as it was");
}

#[test]
fn a_file_that_isnt_a_book_is_refused_in_the_dialog() {
    let (dir, mut rt) = family("flow-import-bad", "Home");
    let cases = [
        ("budget-2025.json", br#"{"rows": [1, 2, 3]}"#.to_vec(), "This isn't a Money file"),
        ("cut.json", br#"{"version": 1, "accounts": [{"#.to_vec(), "Money couldn't read this file"),
        ("future.json", br#"{"version": 9, "accounts": []}"#.to_vec(), "This file is from a newer Money"),
    ];
    rt.update(|s, _| s.open_new_book());
    frames(&mut rt, 2);
    for (file, bytes, says) in cases {
        let path = dir.0.join(file);
        std::fs::write(&path, &bytes).ok();
        rt.update(move |s, _| s.inspect_import(path));
        settle(&mut rt);
        let f = rt.state.books.new_book.as_ref().unwrap_or_else(|| panic!("open"));
        assert!(!f.importable(), "{file}");
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, says), "{file}: {says}");
        assert!(shows_text(&tree, "No book was created"), "{file}");
        // Import stays off; pressing it anyway creates nothing.
        rt.update(|s, _| s.submit_new_book());
        settle(&mut rt);
        assert_eq!(names(&dir), ["Home", "Nora"], "{file}");
        assert_eq!(std::fs::read(dir.0.join(file)).unwrap_or_default(), bytes, "{file} untouched");
    }
}

#[test]
fn renaming_renames_the_file_and_refuses_a_taken_name() {
    let (dir, mut rt) = family("flow-rename", "Nora");
    rt.update(|s, _| s.navigate(Route::Settings));
    settle(&mut rt);
    rt.click("settings/rename");
    frames(&mut rt, 2);
    assert!(rt.state.books.rename.is_some());
    rt.update(|s, _| {
        if let Some(r) = &mut s.books.rename {
            r.name.edit = rune::TextEdit::new("home");
        }
    });
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.books.rename.as_ref().is_some_and(|r| r.name.error.is_some()), "a taken name, ignoring case");
    rt.update(|s, _| {
        if let Some(r) = &mut s.books.rename {
            r.name.edit = rune::TextEdit::new("Nora's savings");
        }
    });
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.books.rename.is_none());
    assert_eq!(rt.state.book.as_deref(), Some("Nora's savings"));
    assert_eq!(names(&dir), ["Home", "Nora's savings"]);
    // Saving goes to the new file.
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "kr".into());
    });
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Nora's savings").symbol(), "kr");
    assert!(!book_path(&dir.0, "Nora").exists());
}

#[test]
fn deleting_moves_the_file_to_the_trash_and_return_cancels() {
    let (dir, mut rt) = family("flow-delete", "Home");
    rt.update(|s, _| s.navigate(Route::Settings));
    settle(&mut rt);
    rt.click("settings/books/Nora/delete");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Move Nora to Trash"));
    assert!(shows_text(&tree, "Everything in Nora: 1 account"));
    // Return presses Cancel, the default.
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.books.delete.is_none());
    assert_eq!(names(&dir), ["Home", "Nora"], "Return is safe");

    rt.click("settings/books/Nora/delete");
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert_eq!(names(&dir), ["Home"]);
    assert!(dir.0.join("Trash").join("Nora.json").exists(), "in the Trash, whole");
    assert_eq!(rt.state.book.as_deref(), Some("Home"), "the open book stays open");

    // Deleting the open book opens the next; deleting the last shows the first-launch screen.
    folder::create(&dir.0, "Theo", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| s.refresh_books());
    settle(&mut rt);
    rt.update(|s, _| s.open_delete_book("Home"));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "After deleting, Money opens Theo"));
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Theo"));
    assert!(dir.0.join("Trash").join("Home.json").exists());
    rt.update(|s, _| s.open_delete_book("Theo"));
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert!(rt.state.book.is_none());
    assert!(names(&dir).is_empty());
    assert!(shows_text(&rt.accessibility_json(), "Welcome to Money"));
    assert!(books_dir(&dir.0).exists(), "the folder stays");
}

#[test]
fn first_launch_makes_the_first_book() {
    let dir = TempDir::new("flow-first");
    let mut rt = runtime(start(&dir.0, None));
    rt.frame(0.0);
    frames(&mut rt, 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Welcome to Money"));
    assert!(node(&tree, "first/create").is_some() && node(&tree, "first/import").is_some());
    assert!(dir.files().is_empty(), "nothing written before asked");
    rt.click("first/color/teal");
    frames(&mut rt, 1);
    rt.click("first/create");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    assert_eq!(saved(&dir.0, "Home").settings.color, BookColor::Teal);
    assert!(shows_text(&rt.accessibility_json(), "Home is a new, empty book"));
}

#[test]
fn the_migration_note_shows_once_and_goes_for_good() {
    let dir = TempDir::new("flow-note");
    std::fs::write(dir.0.join(folder::LEGACY_FILE), folder::to_bytes(&demo::data()).unwrap_or_default()).ok();
    let mut rt = runtime(start(&dir.0, None));
    rt.frame(0.0);
    frames(&mut rt, 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Your money is now a book called \u{201c}Home\u{201d}"));
    assert_eq!(crate::view_prefs::ViewPrefs::capture(&rt.state).note.as_deref(), Some("Home"), "kept until dismissed");
    rt.click("books/note/dismiss");
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "books/note").is_none());
    assert_eq!(crate::view_prefs::ViewPrefs::capture(&rt.state).note, None, "gone for good");
    assert_eq!(rt.state.data, demo::data(), "everything you had is here, unchanged");
}

#[cfg(unix)]
#[test]
fn deleting_the_open_book_gets_past_books_that_cant_be_opened() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut rt) = family("flow-unreadable", "Home");
    // Two books that can't be read or moved aside come before Nora by name.
    for name in ["Abel", "Ben"] {
        folder::create(&dir.0, name, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
        std::fs::set_permissions(book_path(&dir.0, name), std::fs::Permissions::from_mode(0o000)).ok();
    }
    std::fs::set_permissions(books_dir(&dir.0), std::fs::Permissions::from_mode(0o555)).ok();
    rt.update(|s, _| s.refresh_books());
    settle(&mut rt);
    std::fs::set_permissions(books_dir(&dir.0), std::fs::Permissions::from_mode(0o755)).ok();
    rt.update(|s, _| s.open_delete_book("Home"));
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    for name in ["Abel", "Ben"] {
        std::fs::set_permissions(book_path(&dir.0, name), std::fs::Permissions::from_mode(0o644)).ok();
    }
    assert_eq!(rt.state.book.as_deref(), Some("Nora"), "it reached the book that opens");
    assert!(!rt.state.books_busy());
}

#[test]
fn an_export_never_writes_another_book_under_the_first_ones_name() {
    let (dir, mut rt) = family("flow-export", "Home");
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    assert!(rt.file_dialog().is_some(), "the Save dialog is up");
    // The window stays usable under the scripted chooser on a Mac: the user switches books.
    rt.update(|s, _| s.switch_book("Nora"));
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Nora"));
    let dest = dir.0.join("Home-copy.json");
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    assert!(!dest.exists(), "Nora wasn't written out as Home");
    assert!(matches!(&rt.state.books.exported, Some(Err(e)) if e.contains("open book changed")), "{:?}", rt.state.books.exported);
    // From the book it's started in, it works.
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    assert_eq!(folder::read(&dest).ok().map(|d| d.accounts.len()), Some(1), "Nora's one account");
}

#[test]
fn a_failed_save_stops_a_switch_and_the_edit_survives() {
    let (dir, mut rt) = family("flow-stay", "Home");
    let blocker = std::path::PathBuf::from(format!("{}.tmp", book_path(&dir.0, "Home").display()));
    std::fs::create_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
    });
    rt.update(|s, _| s.switch_book("Nora"));
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"), "still in Home");
    assert_eq!(rt.state.symbol(), "€", "with the edit");
    assert!(
        rt.state.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save") && n.contains("stayed in this book")),
        "the notice says what happened, not just that a save failed: {:?}",
        rt.state.notice
    );
    // The cause fixed, switching again saves Home (without another edit) and opens Nora.
    std::fs::remove_dir(&blocker).ok();
    rt.update(|s, _| s.switch_book("Nora"));
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Nora"));
    assert_eq!(saved(&dir.0, "Home").symbol(), "€");
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
}

#[test]
fn quitting_right_after_a_switch_remembers_the_book_that_opened() {
    let (dir, mut rt) = family("flow-quit", "Home");
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
        s.switch_book("Nora");
        // Quit in the same breath, before the store has answered.
        s.flush();
    });
    assert_eq!(rt.state.book.as_deref(), Some("Nora"));
    assert_eq!(saved(&dir.0, "Home").symbol(), "€");
}

#[test]
fn the_open_books_name_stays_taken_when_its_file_is_renamed_in_finder() {
    let (dir, mut rt) = family("flow-reserve", "Home");
    // In Finder, the open book's file gets another name; Money still has Home open.
    std::fs::rename(book_path(&dir.0, "Home"), book_path(&dir.0, "Household")).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| s.refresh_books());
    settle(&mut rt);
    assert!(!rt.state.books.names().iter().any(|n| n == "Home"), "the folder no longer lists Home");
    // Nora can't be renamed to Home: the open book's next save would land on top of her.
    rt.update(|s, _| {
        s.open_rename_book("Nora");
        if let Some(r) = &mut s.books.rename {
            r.name = crate::ui::TextDraft::new("Home");
        }
        s.submit_rename_book();
    });
    settle(&mut rt);
    assert!(rt.state.books.rename.as_ref().is_some_and(|r| r.name.error.is_some()), "refused in the dialog");
    assert!(book_path(&dir.0, "Nora").exists() && !book_path(&dir.0, "Home").exists());
    assert_eq!(saved(&dir.0, "Nora").accounts.len(), 1, "Nora untouched");
}

#[test]
fn quitting_retries_a_save_that_failed_earlier() {
    let (dir, mut rt) = family("flow-quit-retry", "Home");
    let blocker = std::path::PathBuf::from(format!("{}.tmp", book_path(&dir.0, "Home").display()));
    std::fs::create_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
        s.flush();
    });
    assert!(rt.state.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save")));
    // The cause goes away; nothing more is typed; the user quits.
    std::fs::remove_dir(&blocker).ok();
    rt.update(|s, _| s.flush());
    assert_eq!(saved(&dir.0, "Home").symbol(), "€", "the edit was written on the way out");
}

#[test]
fn an_export_left_waiting_never_writes_an_empty_book_after_the_last_one_is_deleted() {
    let dir = TempDir::new("flow-export-last");
    folder::create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = runtime(start(&dir.0, Some("Home")));
    rt.frame(0.0);
    // A backup already sits where the copy would go.
    let backup = dir.0.join("backup.json");
    folder::export(&backup, &demo::data(), None).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    assert!(rt.file_dialog().is_some());
    // With the chooser still up, the only book is deleted.
    rt.update(|s, _| s.open_delete_book("Home"));
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert!(rt.state.book.is_none());
    rt.resolve_file_dialog(Some(backup.clone())).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    assert_eq!(folder::read(&backup).ok(), Some(demo::data()), "the backup wasn't replaced by an empty book");
    assert!(matches!(&rt.state.books.exported, Some(Err(_))), "{:?}", rt.state.books.exported);
}

#[test]
fn a_failed_save_is_reported_even_when_another_failure_arrives_with_it() {
    let (dir, mut rt) = family("flow-two-failures", "Home");
    // Home can't be saved, and the Trash can't be opened (a file sits where its folder goes).
    std::fs::create_dir(format!("{}.tmp", book_path(&dir.0, "Home").display())).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.0.join("Trash"), b"x").ok();
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
        s.open_delete_book("Nora");
        s.confirm_delete_book();
    });
    settle(&mut rt);
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Couldn't save"), "the unsaved edit is what matters most: {notice}");
    assert!(notice.contains("Nora") && notice.contains("Nothing was deleted"), "and the delete that failed is still told: {notice}");
    assert!(book_path(&dir.0, "Nora").exists());
}

#[test]
fn a_standing_save_failure_isnt_hidden_by_a_later_notice_and_can_be_dismissed() {
    let (dir, mut rt) = family("flow-standing", "Home");
    let blocker = std::path::PathBuf::from(format!("{}.tmp", book_path(&dir.0, "Home").display()));
    std::fs::create_dir(&blocker).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.0.join("Trash"), b"x").ok();
    // The save fails and is reported on its own, in one poll…
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
        s.flush();
    });
    settle(&mut rt);
    let first = rt.state.notice.clone().unwrap_or_default();
    assert!(first.starts_with("Couldn't save"), "{first}");
    // …and a delete of another book fails later, in another.
    rt.update(|s, _| {
        s.open_delete_book("Nora");
        s.confirm_delete_book();
    });
    settle(&mut rt);
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.starts_with(&first), "the unsaved edit is still told, first: {notice}");
    assert!(notice.contains("Nora") && notice.contains("Nothing was deleted"), "{notice}");
    // The notice can still be dismissed, and doesn't come back by itself.
    rt.update(|s, tx| s.dismiss_notice(tx));
    frames(&mut rt, 3);
    assert!(rt.state.notice.is_none());
    // A handler's message while the failure stands carries it too.
    rt.update(|s, _| s.notice = Some("Something else happened.".into()));
    frames(&mut rt, 2);
    assert!(rt.state.notice.as_deref().is_some_and(|n| n.starts_with(&first) && n.ends_with("Something else happened.")));
    // Once the save goes through, the notice about it goes.
    std::fs::remove_dir(&blocker).ok();
    rt.update(|s, _| s.flush());
    settle(&mut rt);
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
    assert_eq!(saved(&dir.0, "Home").symbol(), "€");
}
