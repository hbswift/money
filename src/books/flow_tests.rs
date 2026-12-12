//! Every book flow, headless, over a real Books folder in a temp dir: create, import (good and
//! bad), switch, rename, delete, first launch and the migration note. File work happens on the
//! store's thread; `settle` waits for it.

use rune::Key;

use crate::app::{App, Route};
use crate::books::folder::{self, book_path, books_dir};
use crate::books::trash::Trash;
use crate::model::{AccountCategory, BookColor, BookIcon, Data, demo};
use crate::testutil::{TempDir, frames, node, press, runtime, saved, settle, shows_text, start, tiles, type_text};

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
fn importing_reads_the_file_at_once_and_asks_nothing_about_the_book() {
    let (dir, mut rt) = family("flow-import", "Home");
    let source = dir.0.join("Parents-backup.json");
    let mut parents = demo::data();
    parents.settings.currency_symbol = "£".into();
    parents.settings.color = BookColor::Teal;
    parents.settings.icon = BookIcon::Briefcase;
    folder::write(&source, &parents).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&source).unwrap_or_default();

    open_switcher(&mut rt);
    rt.click("books/menu/import");
    frames(&mut rt, 2);
    assert!(rt.state.books.import.is_none() && rt.state.books.new_book.is_none(), "nothing opens before a file is chosen");
    assert!(rt.file_dialog().is_some(), "the Open dialog is up");
    rt.resolve_file_dialog(Some(source.clone())).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    // Read as soon as it was chosen: the preview, with no "Read file" step.
    let f = rt.state.books.import.as_ref().unwrap_or_else(|| panic!("the preview is open"));
    assert!(f.importable());
    assert_eq!(f.name, "Parents-backup", "named for the file, as it is");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "A Money file") && shows_text(&tree, "Will be imported as") && shows_text(&tree, "net worth £"));
    assert_eq!(node(&tree, "books/import/name").and_then(|n| n.get("name")).and_then(|n| n.as_str()), Some("Parents-backup"));
    // No name, colour or icon is asked for: the tile is the file's own.
    for absent in ["books/import/name-field", "books/new/name", "books/new/color/teal", "books/new/icon/briefcase"] {
        assert!(node(&tree, absent).is_none(), "{absent}");
    }
    assert!(tiles(&rt).contains(&"teal/briefcase".to_owned()), "{:?}", tiles(&rt));
    assert_eq!(names(&dir), ["Home", "Nora"], "nothing created by reading it");
    // One button; Return presses it.
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.books.import.is_none());
    assert_eq!(rt.state.book.as_deref(), Some("Parents-backup"));
    let book = saved(&dir.0, "Parents-backup");
    assert_eq!(book.symbol(), "£");
    assert_eq!((book.settings.color, book.settings.icon), (BookColor::Teal, BookIcon::Briefcase), "the colour and icon from inside the file");
    assert_eq!(book.accounts, parents.accounts);
    assert_eq!(std::fs::read(&source).unwrap_or_default(), before, "the original is left as it was");
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn an_imported_book_whose_name_is_taken_is_numbered_without_asking() {
    let (dir, mut rt) = family("flow-import-numbered", "Home");
    // An export of another Mac's "Home", in a folder of its own.
    let from = dir.0.join("Downloads");
    std::fs::create_dir_all(&from).unwrap_or_else(|e| panic!("{e}"));
    let source = from.join("home.json");
    folder::write(&source, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    rt.update(move |s, _| s.inspect_import(source));
    settle(&mut rt);
    let f = rt.state.books.import.as_ref().unwrap_or_else(|| panic!("the preview is open"));
    assert_eq!(f.name, "home 2", "taken ignoring case: numbered");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "home 2") && shows_text(&tree, "There is already a book called \u{201c}Home\u{201d}, so this one is numbered."));
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("home 2"));
    assert_eq!(names(&dir), ["Home", "home 2", "Nora"]);
    assert_eq!(saved(&dir.0, "Home").accounts, demo::data().accounts, "the book that had the name is untouched");
    // Again: "home 3". And a file whose name can't be a book's gets the nearest that can.
    let again = from.join("home.json");
    rt.update(move |s, _| s.inspect_import(again));
    settle(&mut rt);
    assert_eq!(rt.state.books.import.as_ref().map(|f| f.name.as_str()), Some("home 3"));
    rt.update(|s, _| s.cancel_import());
    let odd = from.join(format!(".{}.json", "x".repeat(60)));
    folder::write(&odd, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    rt.update(move |s, _| s.inspect_import(odd));
    settle(&mut rt);
    let name = rt.state.books.import.as_ref().map(|f| f.name.clone()).unwrap_or_default();
    assert_eq!(name, "x".repeat(40));
    assert!(shows_text(&rt.accessibility_json(), "The file's name can't be a book's name, so it is called this."));
    rt.click("books/import/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some(name.as_str()));
}

#[test]
fn a_file_that_isnt_a_book_is_refused_in_the_preview() {
    let (dir, mut rt) = family("flow-import-bad", "Home");
    let cases = [
        ("budget-2025.json", br#"{"rows": [1, 2, 3]}"#.to_vec(), "This isn't a Money file"),
        ("cut.json", br#"{"version": 1, "accounts": [{"#.to_vec(), "Money couldn't read this file"),
        ("future.json", br#"{"version": 9, "accounts": []}"#.to_vec(), "This file is from a newer Money"),
    ];
    for (file, bytes, says) in cases {
        let path = dir.0.join(file);
        std::fs::write(&path, &bytes).ok();
        rt.update(move |s, _| s.inspect_import(path));
        settle(&mut rt);
        let f = rt.state.books.import.as_ref().unwrap_or_else(|| panic!("open"));
        assert!(!f.importable(), "{file}");
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, says), "{file}: {says}");
        assert!(shows_text(&tree, "No book was created"), "{file}");
        // Import stays off; pressing it anyway creates nothing.
        press(&mut rt, Key::Enter);
        rt.update(|s, _| s.submit_import());
        settle(&mut rt);
        assert_eq!(names(&dir), ["Home", "Nora"], "{file}");
        assert_eq!(std::fs::read(dir.0.join(file)).unwrap_or_default(), bytes, "{file} untouched");
        assert_eq!(rt.state.book.as_deref(), Some("Home"));
    }
    // "Choose another…" asks for a file again; Cancel closes the preview.
    rt.click("books/import/choose");
    frames(&mut rt, 2);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog(None).unwrap_or_else(|e| panic!("{e}"));
    frames(&mut rt, 2);
    rt.click("books/import/cancel");
    frames(&mut rt, 2);
    assert!(rt.state.books.import.is_none());
}

#[test]
fn new_book_makes_empty_books_only() {
    let (_dir, mut rt) = family("flow-new-empty", "Home");
    rt.update(|s, _| s.open_new_book());
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "books/new/name").is_some() && node(&tree, "books/new/password").is_some());
    assert!(node(&tree, "books/new/start").is_none() && !shows_text(&tree, "A Money file"), "importing has its own command");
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

/// A folder holding Home and Nora over a Trash of the test's choosing, open on `open`.
fn family_with_trash(tag: &str, open: &str, trash: impl FnOnce(&std::path::Path) -> Trash) -> (TempDir, rune::Runtime<App>) {
    let dir = TempDir::new(tag);
    folder::create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let startup = crate::books::migrate::startup(&dir.0, Some(open));
    let app = App::start(startup, Some(dir.0.clone()), trash(&dir.0), demo::today());
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 1);
    (dir, rt)
}

#[test]
fn a_trash_that_reports_failure_after_moving_the_file_still_deleted_the_book() {
    // What the first Mac build did: the file went to the Trash and the call said it failed.
    // The book was reported as not deleted, stayed listed, and the last one never gave way
    // to the first-launch screen. What is true on disk decides.
    let (dir, mut rt) = family_with_trash("flow-trash-misreports", "Home", |root| Trash::Misreports(root.join("Trash")));
    rt.update(|s, _| s.navigate(Route::Settings));
    settle(&mut rt);
    // Another book: gone from the list at once, with no complaint.
    rt.click("settings/books/Nora/delete");
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
    assert!(rt.state.books.delete.is_none());
    assert_eq!(rt.state.books.names(), ["Home"], "the list is right without a restart");
    assert!(node(&rt.accessibility_json(), "settings/books/Nora").is_none());
    assert!(dir.0.join("Trash").join("Nora.json").exists());
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    // The open book, and the last one: the first-launch screen, as a new install shows it.
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
        s.books.first.name = crate::ui::TextDraft::new("typed earlier");
        s.open_delete_book("Home");
    });
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    let s = &rt.state;
    assert!(s.notice.is_none(), "{:?}", s.notice);
    assert!(s.book.is_none() && s.books.names().is_empty() && names(&dir).is_empty());
    assert!(dir.0.join("Trash").join("Home.json").exists(), "moved, not deleted");
    assert_eq!(s.books.first.name.value(), "Home", "the form is a new install's");
    assert!(s.books.locked.is_none() && s.books.security.is_none() && s.books.delete.is_none() && !s.is_dirty() && !s.saves());
    assert_eq!((s.route, s.data.accounts.len(), s.symbol()), (Route::Overview, 0, "$"), "nothing of the deleted book is left");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Welcome to Money") && node(&tree, "first/create").is_some());
    assert!(!shows_text(&tree, "couldn't move"));
    // The log has what the call said and what was true.
    let log = rt.state.log.recent_text();
    assert!(log.contains("[trash]") && log.contains("the call answered: error: macOS didn't move it to the Trash ()") && log.contains("the file is gone from its place"), "{log}");
    assert!(log.contains("\u{201c}Home\u{201d} is in the Trash"), "{log}");
    // Nothing is written for the book that is gone, and a new first book can be made.
    rt.state.flush();
    assert!(names(&dir).is_empty(), "no save brought it back");
    rt.click("first/create");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    assert_eq!(saved(&dir.0, "Home"), Data::new_file(), "a new book, not the one in the Trash");
}

#[test]
fn a_trash_that_says_it_moved_the_file_and_didnt_deleted_nothing() {
    let (dir, mut rt) = family_with_trash("flow-trash-pretends", "Home", |_| Trash::Pretends);
    rt.update(|s, _| s.open_delete_book("Home"));
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"), "the book stays open");
    assert_eq!(names(&dir), ["Home", "Nora"]);
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.contains("couldn't move \u{201c}Home\u{201d} to the Trash") && notice.contains("still in place") && notice.contains("Nothing was deleted"), "{notice}");
    // It is still the book it was: an edit is saved to it.
    rt.update(|s, _| {
        s.edit(|d| d.settings.currency_symbol = "€".into());
    });
    rt.state.flush();
    assert_eq!(saved(&dir.0, "Home").symbol(), "€");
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
    assert!(node(&tree, "first/password").is_some(), "a password is offered, as in New book");
    assert!(node(&tree, "first/again").is_none() && node(&tree, "first/password-warning").is_none(), "nothing more until one is typed");
    assert!(dir.files().is_empty(), "nothing written before asked");
    rt.click("first/color/teal");
    frames(&mut rt, 1);
    rt.click("first/create");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    assert_eq!(saved(&dir.0, "Home").settings.color, BookColor::Teal);
    assert!(rt.state.security().is_none() && !folder::is_encrypted(&book_path(&dir.0, "Home")), "no password, a plain file");
    assert!(shows_text(&rt.accessibility_json(), "Home is a new, empty book"));
}

#[test]
fn the_first_book_can_have_a_password_from_the_start() {
    let dir = TempDir::new("flow-first-password");
    let mut rt = runtime(start(&dir.0, None));
    rt.frame(0.0);
    frames(&mut rt, 1);
    rt.update(|_, tx| tx.focus("first/password", false));
    type_text(&mut rt, "correct horse");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "first/again").is_some(), "typed twice");
    assert!(shows_text(&tree, "A forgotten password cannot be recovered"), "said before the book is made");
    // Not the same twice: said under the field, nothing made.
    rt.update(|_, tx| tx.focus("first/again", false));
    type_text(&mut rt, "correct");
    rt.click("first/create");
    settle(&mut rt);
    assert!(rt.state.book.is_none() && names(&dir).is_empty());
    assert!(shows_text(&rt.accessibility_json(), "The two passwords are not the same."));
    rt.update(|_, tx| tx.focus("first/again", false));
    type_text(&mut rt, " horse");
    // Return creates, as the button does.
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    assert!(rt.state.security().is_some(), "the first book is encrypted");
    let path = book_path(&dir.0, "Home");
    assert!(folder::is_encrypted(&path));
    let bytes = std::fs::read(&path).unwrap_or_default();
    assert!(!String::from_utf8_lossy(&bytes).contains("Electricity"), "nothing readable in the file");
    assert!(rt.state.books.first.password.is_empty(), "the form keeps no password");
    // It opens with that password and no other.
    let (opened, _) = folder::read_with(&path, folder::Access::Password("correct horse")).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(opened.categories.len(), Data::new_file().categories.len());
    assert!(folder::read_with(&path, folder::Access::Password("correct")).is_err());
    // An edit is saved encrypted.
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Secret account", AccountCategory::Cash));
    });
    rt.state.flush();
    assert!(!String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()).contains("Secret account"));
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
