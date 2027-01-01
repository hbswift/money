//! Deleting a book when the Trash misbehaves, and the first book with a password: the flows
//! the first run on a Mac got wrong, headless, over a real Books folder in a temp dir.

use rune::Key;

use super::flow_tests::names;
use crate::app::{App, Route};
use crate::books::folder::{self, book_path};
use crate::books::trash::Trash;
use crate::model::{AccountCategory, Data, demo};
use crate::testutil::{TempDir, frames, node, press, runtime, saved, settle, shows_text, start, type_text};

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
    assert_eq!((s.route, s.data.accounts.len(), s.currency_symbol()), (Route::Overview, 0, "$"), "nothing of the deleted book is left");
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
fn the_folder_is_listed_again_before_the_next_book_is_chosen() {
    // A book put in the folder in Finder since the last listing is the one that opens when
    // the open book is deleted; the app isn't left on the first-launch screen beside it.
    let dir = TempDir::new("flow-trash-finder");
    folder::create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let startup = crate::books::migrate::startup(&dir.0, Some("Home"));
    let app = App::start(startup, Some(dir.0.clone()), Trash::Folder(dir.0.join("Trash")), demo::today());
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 1);
    assert_eq!(rt.state.books.names(), ["Home"]);
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    rt.update(|s, _| s.open_delete_book("Home"));
    frames(&mut rt, 2);
    rt.click("books/delete/confirm");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Nora"), "{:?}", rt.state.notice);
    assert_eq!(rt.state.books.names(), ["Nora"]);
}
