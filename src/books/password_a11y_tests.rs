//! What a password manager on the Mac needs of a password field in a native app, checked
//! against the accessibility tree Rune hands macOS (item 9 of the first Mac run: 1Password).
//!
//! 1Password's Universal Autofill (⌘\) finds the frontmost app's fields through the
//! accessibility API. A password field is a text field with the secure-text-field subrole,
//! which is what AccessKit's `PasswordInput` becomes on macOS (Rune's
//! `vendor/accesskit_macos/src/node.rs`: `NSAccessibilityTextFieldRole` with
//! `NSAccessibilitySecureTextFieldSubrole`); it has to be named, to say when it has the
//! keyboard's focus, and to take a value set through accessibility or typed into it. All of
//! that holds here. **What this app cannot supply is the other thing Universal Autofill
//! checks first: a Developer ID (or App Store) code signature.** Since 1Password 8.7.1 it
//! refuses to fill an ad-hoc signed app, which is what Money's build is. Until the app is
//! signed with a Developer ID, the way from 1Password into Money is Quick Access (or the
//! item's Copy) and Paste, which a password field here never blocks.

use rune::Key;
use rune::accesskit::{Action, ActionData, Node, Role};

use crate::app::{App, Route};
use crate::model::{BookColor, BookIcon, demo};
use crate::testutil::{frames, press, runtime, type_text};

/// The focused node of the tree, as the system is told of it.
fn focused(rt: &rune::Runtime<App>) -> Node {
    let tree = rt.accessibility_tree();
    tree.nodes.iter().find(|(id, _)| *id == tree.focus).map(|(_, n)| n.clone()).unwrap_or_else(|| panic!("nothing has the focus"))
}

fn typed(rt: &rune::Runtime<App>) -> String {
    rt.state.books.locked.as_ref().map(|l| l.password.text().to_owned()).unwrap_or_default()
}

fn locked() -> rune::Runtime<App> {
    let mut app = App::scene(demo::data(), Route::Overview);
    app.show_locked("Nora".into(), BookColor::Violet, BookIcon::PiggyBank, false);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

#[test]
fn the_lock_screens_password_is_a_focused_secure_text_field_to_the_system() {
    let mut rt = locked();
    // The field has the keyboard's focus as the screen appears, and the system is told so.
    let node = focused(&rt);
    assert_eq!(node.role(), Role::PasswordInput, "a secure text field (AXTextField, subrole AXSecureTextField)");
    assert_eq!(node.label(), Some("Password"));
    assert!(node.supports_action(Action::Focus) && node.supports_action(Action::SetValue), "it can be focused and filled through accessibility");
    assert!(!node.is_read_only() && node.value().is_none());
    // What is typed is never in the tree.
    type_text(&mut rt, "hunter2");
    assert_eq!(typed(&rt), "hunter2");
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().all(|(_, n)| !format!("{n:?}").contains("hunter2")) && !rt.accessibility_json().to_string().contains("hunter2"), "the password isn't exposed");
    // The book's name is beside it as a read-only text field: what the password is for.
    let name = tree.nodes.iter().map(|(_, n)| n).find(|n| n.role() == Role::TextInput && n.label() == Some("Book")).unwrap_or_else(|| panic!("the book's name"));
    assert_eq!((name.value(), name.is_read_only()), (Some("Nora"), true));
    // Every other password field in the app is one too (New book's, here).
    let mut app = App::scene(demo::data(), Route::Overview);
    app.open_new_book();
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::PasswordInput && n.label() == Some("Password")));
}

#[test]
fn a_password_can_be_set_through_accessibility_typed_or_pasted() {
    // Setting the value through accessibility (what an assistive client does). Shown on the
    // import preview's password field, the only editor on screen there (the headless runtime
    // addresses a node by its key, and the kit keys every editor `input`).
    let mut app = App::scene(demo::data(), Route::Overview);
    let mut form = crate::books::ImportBook::new("/tmp/Parents.json".into(), "Parents".into());
    form.preview = Some(Err(crate::books::folder::ReadError::Locked { color: BookColor::Teal, icon: BookIcon::Book, wrong: false }));
    app.books.import = Some(form);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    assert_eq!(focused(&rt).role(), Role::PasswordInput, "the file's password has the focus as the preview opens");
    assert!(rt.accessibility_action("input", Action::SetValue, Some(ActionData::Value("correct horse".into()))), "the field takes a value set through accessibility");
    frames(&mut rt, 2);
    assert_eq!(rt.state.books.import.as_ref().map(|f| f.file_password.text().to_owned()).as_deref(), Some("correct horse"));
    // Typing (keystrokes sent to the focused field), then Return: the unlock is asked for.
    let mut rt = locked();
    type_text(&mut rt, "hunter2");
    assert_eq!(typed(&rt), "hunter2");
    press(&mut rt, Key::Enter);
    // Pasting is never blocked: ⌘V with the password on the clipboard.
    let mut rt = locked();
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.update(|_, tx| tx.copy("pasted secret"));
    frames(&mut rt, 2);
    rt.key(rune::KeyEvent { key: Key::Command('v'), mods: rune::Mods::CMD });
    frames(&mut rt, 3);
    assert_eq!(typed(&rt), "pasted secret");
}

#[test]
fn the_files_password_takes_the_focus_when_it_appears_in_a_preview_already_open() {
    // A file that takes a moment to read: the preview is up, saying so, before its password
    // field exists. When the field comes, it has the focus: the password can be typed at once.
    let mut app = App::scene(demo::data(), Route::Overview);
    app.books.import = Some(crate::books::ImportBook::new("/tmp/Parents.json".into(), "Parents".into()));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    rt.update(|s, _| {
        s.import_inspected("/tmp/Parents.json".into(), Err(crate::books::folder::ReadError::Locked { color: BookColor::Teal, icon: BookIcon::Book, wrong: false }));
    });
    frames(&mut rt, 3);
    type_text(&mut rt, "hunter2");
    assert_eq!(rt.state.books.import.as_ref().map(|f| f.file_password.text().to_owned()).as_deref(), Some("hunter2"));
    assert_eq!(focused(&rt).role(), Role::PasswordInput);
}
