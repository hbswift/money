//! Importing a Money file, headless, over a real Books folder in a temp dir: the file is read
//! as soon as it is chosen, nothing is asked about the book (its name is the file's, numbered
//! when taken; its colour and icon are the file's own), and one button imports it.

use rune::Key;

use super::flow_tests::{family, names, open_switcher};
use crate::books::folder;
use crate::model::{BookColor, BookIcon, Data, demo};
use crate::testutil::{TempDir, frames, node, press, runtime, saved, settle, shows_text, start, tiles};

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
fn a_file_can_be_imported_from_the_first_launch_screen() {
    let dir = TempDir::new("import-first");
    let outside = TempDir::new("import-first-from");
    let source = outside.0.join("Household.json");
    let mut theirs = demo::data();
    theirs.settings.color = BookColor::Amber;
    theirs.settings.icon = BookIcon::House;
    folder::write(&source, &theirs).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = runtime(start(&dir.0, None));
    rt.frame(0.0);
    frames(&mut rt, 1);
    assert!(rt.state.book.is_none());
    rt.click("first/import");
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(source)).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut rt);
    assert!(rt.state.books.import.as_ref().is_some_and(|f| f.importable() && f.name == "Household"));
    assert!(shows_text(&rt.accessibility_json(), "Will be imported as"));
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Household"));
    assert_eq!((rt.state.book_color(), rt.state.book_icon()), (BookColor::Amber, BookIcon::House));
    assert_eq!(names(&dir), ["Household"]);
    assert!(!rt.state.data.prices_on(), "an imported book starts with Prices off");
}

#[test]
fn a_file_chosen_again_starts_again_with_nothing_typed_for_it() {
    // The file at a path may be another by now (an encrypted export replaced by a plain
    // one): a password typed for the earlier reading isn't carried to the new one.
    let mut app = crate::app::App::scene(demo::data(), crate::app::Route::Overview);
    let path = std::path::PathBuf::from("/tmp/Export.json");
    let mut earlier = crate::books::forms::ImportBook::new(path.clone(), "Export".into());
    earlier.file_password = crate::ui::PasswordDraft::holding("hunter2");
    earlier.opened_with = Some(crate::books::crypt::Secret::new("hunter2"));
    app.books.import = Some(earlier);
    app.inspect_import(path);
    let f = app.books.import.as_ref().unwrap_or_else(|| panic!("the preview"));
    assert!(f.file_password.is_empty() && f.opened_with.is_none());
}

#[test]
fn a_file_from_a_newer_money_is_refused_in_the_preview_not_after_import() {
    let dir = TempDir::new("import-newer-level");
    let mut newer = demo::data();
    newer.level = crate::model::LEVEL + 1;
    let source = dir.0.join("Newer.json");
    std::fs::write(&source, serde_json::to_vec_pretty(&newer).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(folder::inspect(&source), Err(folder::ReadError::Newer(_))));
}
