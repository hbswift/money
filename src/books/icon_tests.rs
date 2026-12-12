//! A book's icon end to end, headlessly: picked with the mouse and from the keyboard in
//! Settings, in New book and on first launch, saved in the book's file, drawn on every tile
//! of that book (the open one and the others), and readable from an encrypted book's file
//! while it is locked.

use rune::{Key, Runtime};

use super::crypt::Envelope;
use super::folder;
use super::lock::PasswordStep;
use super::lock_tests::{HOUR, file, launch, opens_with};
use super::vault::Vault;
use crate::app::{App, Route};
use crate::model::{BookColor, BookIcon, Data};
use crate::testutil::{TempDir, focused_key, frames, has_state, node, press, runtime, saved, settle, start, tiles};
use crate::ui::PasswordDraft;

/// Whether the choice keyed `key` is on screen and is the one checked.
fn checked(rt: &Runtime<App>, key: &str) -> bool {
    node(&rt.accessibility_json(), key).is_some_and(|n| has_state(n, "checked"))
}

/// Focuses `from` as the keyboard would reach it, then presses Tab `tabs` times and Space.
fn tab_and_pick(rt: &mut Runtime<App>, from: &str, tabs: usize) {
    let from = from.to_owned();
    rt.update(move |_, tx| tx.focus(from, true));
    frames(rt, 1);
    for _ in 0..tabs {
        press(rt, Key::Tab);
    }
    press(rt, Key::Text(" ".into()));
    frames(rt, 2);
}

fn count(rt: &Runtime<App>, tile: &str) -> usize {
    tiles(rt).iter().filter(|t| t.as_str() == tile).count()
}

#[test]
fn the_icon_is_picked_in_settings_with_the_mouse_and_the_keyboard_and_saved() {
    let dir = TempDir::new("icon-settings");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let mut nora = Data::new_file();
    (nora.settings.color, nora.settings.icon) = (BookColor::Violet, BookIcon::Sprout);
    folder::create(&dir.0, "Nora", &nora).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = runtime(start(&dir.0, Some("Home")));
    rt.frame(0.0);
    settle(&mut rt);
    rt.update(|s, _| s.navigate(Route::Settings));
    frames(&mut rt, 2);
    // A book starts with the book. Six choices, each named, one checked.
    assert_eq!(rt.state.book_icon(), BookIcon::Book);
    let tree = rt.accessibility_json();
    let group = node(&tree, "settings/icon").unwrap_or_else(|| panic!("the icons"));
    assert_eq!(group.get("name").and_then(|n| n.as_str()), Some("Icon"));
    for icon in BookIcon::ALL {
        let choice = node(&tree, &format!("settings/icon/{}", icon.id())).unwrap_or_else(|| panic!("{}", icon.id()));
        assert_eq!(choice.get("name").and_then(|n| n.as_str()), Some(icon.name()));
        assert_eq!(has_state(choice, "checked"), icon == BookIcon::Book, "{}", icon.id());
    }
    // Every tile of this book shows the book; the other book's row shows its own icon.
    assert!(count(&rt, "blue/book") >= 3, "the switcher, the name and its row in All books: {:?}", tiles(&rt));
    assert_eq!(count(&rt, "violet/sprout"), 1, "Nora's row: {:?}", tiles(&rt));
    // The mouse.
    rt.click("settings/icon/house");
    frames(&mut rt, 2);
    assert_eq!(rt.state.book_icon(), BookIcon::House);
    assert!(checked(&rt, "settings/icon/house") && !checked(&rt, "settings/icon/book"));
    assert!(count(&rt, "blue/house") >= 3 && count(&rt, "blue/book") == 0, "every tile follows at once: {:?}", tiles(&rt));
    // The keyboard: each choice is a Tab stop, in the order drawn, after the colours; Space picks.
    rt.update(|_, tx| tx.focus("settings/color/slate", true));
    press(&mut rt, Key::Tab);
    assert_eq!(focused_key(&rt).as_deref(), Some("settings/icon/book"), "the icons follow the colours");
    tab_and_pick(&mut rt, "settings/icon/house", 1);
    assert_eq!(focused_key(&rt).as_deref(), Some("settings/icon/briefcase"));
    assert_eq!(rt.state.book_icon(), BookIcon::Briefcase);
    assert!(checked(&rt, "settings/icon/briefcase") && !checked(&rt, "settings/icon/house"));
    // Any icon with any colour: changing one leaves the other.
    rt.click("settings/color/teal");
    frames(&mut rt, 2);
    assert_eq!((rt.state.book_color(), rt.state.book_icon()), (BookColor::Teal, BookIcon::Briefcase));
    assert!(count(&rt, "teal/briefcase") >= 3 && count(&rt, "violet/sprout") == 1, "{:?}", tiles(&rt));
    // Saved in the book's own file, and there the next time the app opens.
    rt.state.flush();
    let home = saved(&dir.0, "Home");
    assert_eq!((home.settings.icon, home.settings.color), (BookIcon::Briefcase, BookColor::Teal));
    assert_eq!(saved(&dir.0, "Nora").settings.icon, BookIcon::Sprout, "the other book is untouched");
    drop(rt);
    let mut rt = runtime(start(&dir.0, Some("Home")));
    rt.frame(0.0);
    settle(&mut rt);
    assert_eq!(rt.state.book_icon(), BookIcon::Briefcase);
    assert!(count(&rt, "teal/briefcase") >= 1, "{:?}", tiles(&rt));
}

#[test]
fn a_new_book_gets_the_icon_picked_in_its_dialog() {
    let dir = TempDir::new("icon-new");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = runtime(start(&dir.0, Some("Home")));
    rt.frame(0.0);
    settle(&mut rt);
    rt.update(|s, _| s.open_new_book());
    frames(&mut rt, 3);
    // It starts with the book, under the colours.
    assert_eq!(rt.state.books.new_book.as_ref().map(|f| f.icon), Some(BookIcon::Book));
    assert!(checked(&rt, "books/new/icon/book"));
    // The mouse.
    rt.click("books/new/icon/star");
    frames(&mut rt, 2);
    assert_eq!(rt.state.books.new_book.as_ref().map(|f| f.icon), Some(BookIcon::Star));
    assert!(checked(&rt, "books/new/icon/star") && !checked(&rt, "books/new/icon/book"));
    // The keyboard: Tab from the last colour reaches the first icon, then along the row.
    rt.update(|_, tx| tx.focus("books/new/color/slate", true));
    press(&mut rt, Key::Tab);
    assert_eq!(focused_key(&rt).as_deref(), Some("books/new/icon/book"));
    tab_and_pick(&mut rt, "books/new/icon/book", 3);
    assert_eq!(focused_key(&rt).as_deref(), Some("books/new/icon/piggy-bank"));
    assert_eq!(rt.state.books.new_book.as_ref().map(|f| f.icon), Some(BookIcon::PiggyBank));
    assert!(checked(&rt, "books/new/icon/piggy-bank") && !checked(&rt, "books/new/icon/star"));
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    assert_eq!(focused_key(&rt).as_deref(), Some("books/new/icon/star"), "six stops");
    let color = rt.state.books.new_book.as_ref().map(|f| f.color).unwrap_or_default();
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.new_book {
            f.name.edit = rune::TextEdit::new("Lena");
        }
    });
    rt.click("books/new/submit");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Lena"));
    assert_eq!(rt.state.book_icon(), BookIcon::PiggyBank);
    let lena = saved(&dir.0, "Lena");
    assert_eq!((lena.settings.icon, lena.settings.color), (BookIcon::PiggyBank, color));
    assert_eq!(saved(&dir.0, "Home").settings.icon, BookIcon::Book);
    let tile = format!("{}/piggy-bank", color.id());
    assert!(count(&rt, &tile) >= 2, "the switcher and the welcome: {:?}", tiles(&rt));
    // Back in Home, Lena is listed with her own icon: the switcher reads it from her file.
    rt.update(|s, _| s.switch_book("Home"));
    settle(&mut rt);
    let list = super::switcher::entries(&rt.state);
    assert_eq!(list.iter().map(|e| (e.name.as_str(), e.icon)).collect::<Vec<_>>(), [("Home", BookIcon::Book), ("Lena", BookIcon::PiggyBank)]);
    rt.update(|s, _| s.toggle_switcher());
    frames(&mut rt, 3);
    assert_eq!(count(&rt, &tile), 1, "her line in the menu: {:?}", tiles(&rt));
    // The next New book starts with the book again.
    rt.update(|s, _| {
        s.toggle_switcher();
        s.open_new_book();
    });
    assert_eq!(rt.state.books.new_book.as_ref().map(|f| f.icon), Some(BookIcon::Book));
}

#[test]
fn the_first_book_gets_the_icon_picked_on_first_launch() {
    let dir = TempDir::new("icon-first");
    let mut rt = runtime(start(&dir.0, None));
    rt.frame(0.0);
    frames(&mut rt, 1);
    assert!(checked(&rt, "first/icon/book"));
    // Two tiles: the big one over the title, and the chosen choice (it is the tile itself).
    assert_eq!(tiles(&rt), ["blue/book", "blue/book"]);
    rt.click("first/icon/sprout");
    frames(&mut rt, 2);
    assert!(checked(&rt, "first/icon/sprout"));
    assert_eq!(tiles(&rt), ["blue/sprout", "blue/sprout"], "the big tile follows");
    rt.update(|_, tx| tx.focus("first/color/slate", true));
    press(&mut rt, Key::Tab);
    assert_eq!(focused_key(&rt).as_deref(), Some("first/icon/book"));
    tab_and_pick(&mut rt, "first/icon/sprout", 1);
    assert!(checked(&rt, "first/icon/star") && !checked(&rt, "first/icon/sprout"));
    rt.click("first/color/rose");
    frames(&mut rt, 2);
    assert_eq!(tiles(&rt), ["rose/star", "rose/star"]);
    rt.click("first/create");
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Home"));
    let home = saved(&dir.0, "Home");
    assert_eq!((home.settings.icon, home.settings.color), (BookIcon::Star, BookColor::Rose));
    assert!(count(&rt, "rose/star") >= 2, "{:?}", tiles(&rt));
}

/// What can be read of `name`'s encrypted file without its password.
fn envelope(dir: &TempDir, name: &str) -> (BookColor, BookIcon) {
    let e = Envelope::parse(&file(dir, name)).unwrap_or_else(|e| panic!("not an intact envelope: {e:?}"));
    (e.color, e.icon)
}

#[test]
fn a_locked_book_shows_its_own_icon_which_its_file_keeps_readable() {
    let vault = Vault::scripted(false);
    let dir = TempDir::new("icon-lock");
    let outside = TempDir::new("icon-lock-out");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let mut rt = launch(&dir, Some("Home"), &vault);
    rt.update(|s, _| {
        s.open_new_book();
        if let Some(f) = &mut s.books.new_book {
            f.name.edit = rune::TextEdit::new("Private");
            (f.color, f.icon) = (BookColor::Violet, BookIcon::PiggyBank);
            f.password = PasswordDraft::holding("hunter2");
            f.again = PasswordDraft::holding("hunter2");
        }
        s.submit_new_book();
    });
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Private"));
    rt.update(|s, _| s.answer_touch_id_offer(false));
    rt.state.flush();
    // In the file: the colour and the icon beside the ciphertext, and nothing else of the book.
    assert_eq!(envelope(&dir, "Private"), (BookColor::Violet, BookIcon::PiggyBank));
    let text = String::from_utf8_lossy(&file(&dir, "Private")).into_owned();
    assert!(text.contains("\"icon\": \"piggy-bank\"") && !text.contains("categories") && !text.contains("settings"));
    // Every save writes the icon the book has now.
    rt.update(|s, _| s.set_book_icon(BookIcon::Star));
    rt.state.flush();
    assert_eq!(envelope(&dir, "Private"), (BookColor::Violet, BookIcon::Star));
    assert_eq!(opens_with(&dir, "Private", "hunter2").map(|d| d.settings.icon).ok(), Some(BookIcon::Star));
    // A new password (a new salt and key) keeps it.
    rt.update(|s, _| {
        s.open_password_form(PasswordStep::Change);
        if let Some(f) = &mut s.books.password_form {
            f.current = PasswordDraft::holding("hunter2");
            f.new = PasswordDraft::holding("second");
            f.again = PasswordDraft::holding("second");
        }
        s.submit_password_form();
    });
    settle(&mut rt);
    assert!(rt.state.books.password_form.is_none());
    assert_eq!(envelope(&dir, "Private"), (BookColor::Violet, BookIcon::Star));
    assert_eq!(opens_with(&dir, "Private", "second").map(|d| d.settings.icon).ok(), Some(BookIcon::Star));
    // An exported copy carries it; imported, the new book has the file's own colour and
    // icon, in its envelope too, and its tile shows them before the password is typed.
    let dest = outside.0.join("Private backup.json");
    rt.update(|s, tx| s.export_copy(tx));
    frames(&mut rt, 2);
    rt.resolve_file_dialog(Some(dest.clone())).unwrap_or_else(|e| panic!("{e:?}"));
    settle(&mut rt);
    let copy = Envelope::parse(&std::fs::read(&dest).unwrap_or_default()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((copy.color, copy.icon), (BookColor::Violet, BookIcon::Star));
    rt.update(|s, _| s.inspect_import(dest.clone()));
    settle(&mut rt);
    assert!(rt.state.books.import.as_ref().is_some_and(|f| f.file_locked() && f.marks() == Some((BookColor::Violet, BookIcon::Star))));
    assert!(tiles(&rt).iter().filter(|t| *t == "violet/star").count() >= 2, "the locked file's tile, beside the open book's: {:?}", tiles(&rt));
    rt.update(|s, _| {
        if let Some(f) = &mut s.books.import {
            f.file_password = PasswordDraft::holding("second");
        }
        s.submit_import();
    });
    settle(&mut rt);
    assert!(rt.state.books.import.as_ref().is_some_and(|f| f.importable()));
    rt.update(|s, _| s.submit_import());
    settle(&mut rt);
    assert_eq!(rt.state.book.as_deref(), Some("Private backup"), "named for the file");
    assert_eq!(envelope(&dir, "Private backup"), (BookColor::Violet, BookIcon::Star));
    assert_eq!(opens_with(&dir, "Private backup", "second").map(|d| d.settings.icon).ok(), Some(BookIcon::Star));
    assert_eq!(envelope(&dir, "Private"), (BookColor::Violet, BookIcon::Star), "the source book is as it was");
    rt.update(|s, _| s.answer_touch_id_offer(false));
    rt.state.flush();
    drop(rt);

    // Long after: Private opens on its lock screen, and both tiles there are its own.
    vault.set_now(vault.now() + 100 * HOUR);
    let mut rt = launch(&dir, Some("Private"), &vault);
    assert!(rt.state.is_locked());
    assert_eq!(rt.state.books.locked.as_ref().map(|l| (l.color, l.icon)), Some((BookColor::Violet, BookIcon::Star)));
    assert_eq!(tiles(&rt), ["violet/star", "violet/star"], "the switcher and the lock screen's heading");
    // Unlocked, it is still the star.
    rt.update(|s, _| {
        if let Some(l) = &mut s.books.locked {
            l.password = PasswordDraft::holding("second");
        }
        s.submit_unlock();
    });
    settle(&mut rt);
    assert!(!rt.state.is_locked());
    assert_eq!(rt.state.book_icon(), BookIcon::Star);
    rt.update(|s, _| s.answer_touch_id_offer(false));
    rt.state.flush();
    drop(rt);

    // Seen from Home while locked: "Locked", with its icon, in the switcher and in Settings.
    vault.set_now(vault.now() + 100 * HOUR);
    let mut rt = launch(&dir, Some("Home"), &vault);
    rt.update(|s, _| s.refresh_books());
    settle(&mut rt);
    let list = super::switcher::entries(&rt.state);
    let seen: Vec<_> = list.iter().map(|e| (e.name.as_str(), e.locked, e.color, e.icon)).collect();
    assert_eq!(
        seen,
        [("Home", false, BookColor::Blue, BookIcon::Book), ("Private", true, BookColor::Violet, BookIcon::Star), ("Private backup", true, BookColor::Violet, BookIcon::Star)]
    );
    rt.update(|s, _| s.toggle_switcher());
    frames(&mut rt, 3);
    assert_eq!(count(&rt, "violet/star"), 2, "the book and its imported copy: {:?}", tiles(&rt));
    rt.update(|s, _| {
        s.toggle_switcher();
        s.navigate(Route::Settings);
    });
    frames(&mut rt, 30);
    assert_eq!(count(&rt, "violet/star"), 2, "All books: {:?}", tiles(&rt));
}
