//! Real headless lifecycle hooks. Only disposable files, a scripted vault and local keys.

use super::*;
use std::fs;

use rune::{CloseResponse, QuitReason, QuitResponse, Runtime};

use crate::books::folder::{Access, book_path};
use crate::books::lock_tests::{launch, with_private};
use crate::books::vault::Vault;
use crate::model::AccountCategory;
use crate::testutil::{TempDir, frames, settle};

fn request(rt: &mut Runtime<App>, close: bool) {
    if close {
        assert_eq!(rt.request_close(), CloseResponse::Defer);
    } else {
        assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
    }
    frames(rt, 20);
    assert!(!rt.quitted() && !rt.window_closed());
    assert!(rt.state.exit.message.is_some());
    assert!(rt.find("exit/failed/secondary").is_some());
}

fn choose(rt: &mut Runtime<App>, dest: &Path) {
    rt.click("exit/failed/secondary");
    frames(rt, 2);
    rt.resolve_file_dialog(Some(dest.to_owned())).unwrap();
    frames(rt, 1); // Deliver the picker answer before waiting for the writer.
    let until = Instant::now() + Duration::from_secs(10);
    while rt.state.exit.writing.is_some() && Instant::now() < until {
        frames(rt, 1);
        std::thread::sleep(Duration::from_millis(2));
    }
    frames(rt, 20);
}

fn edit(rt: &mut Runtime<App>, name: &'static str) {
    rt.update(move |s, _| { s.edit(|d| d.add_account(name, AccountCategory::Cash)); });
}

#[test]
fn close_and_quit_check_the_last_save_cancel_and_retry_plain_and_protected_books() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    for name in ["Home", "Private"] {
        for close in [false, true] {
            let mut rt = launch(&dir, Some(name), &vault);
            let path = book_path(&dir.0, name);
            let before = fs::read(&path).unwrap();
            let blocker = PathBuf::from(format!("{}.tmp", path.display()));
            fs::create_dir(&blocker).unwrap();
            edit(&mut rt, "Just before quitting");
            request(&mut rt, close);
            assert_eq!(fs::read(&path).unwrap(), before);
            let edited = rt.state.data.clone();
            rt.click("exit/failed/cancel");
            frames(&mut rt, 15);
            assert!(!rt.state.exit.pending());
            assert_eq!(rt.state.data, edited);
            request(&mut rt, close);
            fs::remove_dir(blocker).unwrap();
            rt.click("exit/failed/submit");
            frames(&mut rt, 2);
            assert!(rt.state.exit.approved);
            drop(rt);
            assert_eq!(launch(&dir, Some(name), &vault).state.data, edited);
        }
    }
}

#[test]
fn external_changes_after_todays_backup_survive_refresh_retries_and_recovery() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    for (name, encrypted) in [("Home", false), ("Private", true)] {
        let mut rt = launch(&dir, Some(name), &vault);
        edit(&mut rt, "First change");
        rt.state.flush();
        settle(&mut rt);
        assert_eq!(rt.state.backups.state.live(name).unwrap().copies.len(), 1);
        let path = book_path(&dir.0, name);
        let mut outside = Data::new_file();
        outside.add_account("Outside", AccountCategory::Cash);
        let lock = encrypted.then(|| Lock::new("external password").unwrap());
        let bytes = write::file_bytes(&outside, lock.as_ref()).unwrap();
        fs::write(&path, &bytes).unwrap();
        rt.update(|s, _| s.refresh_books());
        settle(&mut rt);
        edit(&mut rt, "Local edit");
        let edited = rt.state.data.clone();
        request(&mut rt, encrypted);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        rt.click("exit/failed/submit");
        frames(&mut rt, 10);
        assert!(!rt.state.exit.approved);
        assert_eq!(rt.state.data, edited);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        choose(&mut rt, &path);
        assert!(!rt.state.exit.approved);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let out = TempDir::new("recovery");
        let dest = out.0.join("Saved.json");
        choose(&mut rt, &dest);
        assert!(rt.state.exit.approved, "{:?}", rt.state.exit.message);
        let access = if encrypted { Access::Password("hunter2") } else { Access::None };
        assert_eq!(folder::read_with(&dest, access).unwrap().0, edited);
        assert_eq!(folder::is_encrypted(&dest), encrypted);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(folder::read_with(&path, lock.as_ref().map_or(Access::None, Access::Key)).unwrap().0, outside);
    }
}

#[test]
fn a_timeout_keeps_both_exit_routes_open_and_allows_copying_off_a_stalled_disk() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    for name in ["Private", "Home"] {
        for close in [true, false] {
            let mut rt = launch(&dir, Some(name), &vault);
            let resume = rt.state.store.as_ref().unwrap().pause();
            rt.state.exit.timeout = Duration::from_millis(2);
            edit(&mut rt, "Pending");
            let edited = rt.state.data.clone();
            request(&mut rt, close);
            assert!(rt.state.exit.message.as_ref().unwrap().contains("waiting"));
            let out = TempDir::new("slow-save");
            let dest = out.0.join("Copy.json");
            choose(&mut rt, &dest);
            assert!(rt.state.exit.approved);
            let access = if name == "Private" { Access::Password("hunter2") } else { Access::None };
            assert_eq!(folder::read_with(&dest, access).unwrap().0, edited);
            assert_eq!(folder::is_encrypted(&dest), name == "Private");
            resume.send(()).unwrap();
            assert!(rt.state.store.as_ref().unwrap().flush(Duration::from_secs(10)));
        }
    }
}

#[test]
fn an_outside_replacement_blocks_each_password_action_without_changing_the_open_key() {
    use crate::books::lock::PasswordStep;
    use crate::ui::PasswordDraft;
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    for step in [PasswordStep::Set, PasswordStep::Change, PasswordStep::Remove] {
        let name = if step == PasswordStep::Set { "Home" } else { "Private" };
        let mut rt = launch(&dir, Some(name), &vault);
        let path = book_path(&dir.0, name);
        let old_id = rt.state.security().map(|s| s.id.clone());
        let original = path.with_extension("original");
        fs::rename(&path, &original).unwrap();
        // Even byte-identical replacements have their own identity.
        fs::copy(&original, &path).unwrap();
        let bytes = fs::read(&path).unwrap();
        for _ in 0..2 {
            rt.update(move |s, _| {
                s.open_password_form(step);
                let f = s.books.password_form.as_mut().unwrap();
                f.current = PasswordDraft::holding("hunter2");
                f.new = PasswordDraft::holding("new password");
                f.again = PasswordDraft::holding("new password");
                s.submit_password_form();
            });
            settle(&mut rt);
            let error = rt.state.books.password_form.as_ref().unwrap().error.as_deref();
            assert!(error.is_some_and(|e| e.contains("outside Money")), "{error:?}");
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert_eq!(rt.state.security().map(|s| s.id.clone()), old_id);
        }
        fs::rename(original, path).unwrap();
    }
}

#[test]
fn a_history_failure_cannot_authorize_overwriting_an_external_edit_at_quit() {
    let dir = TempDir::new("history-conflict");
    folder::create(&dir.0, "Home", &Data::new_file()).unwrap();
    fs::write(dir.0.join(crate::backups::history::BACKUPS_DIR), b"not a folder").unwrap();
    let mut rt = launch(&dir, Some("Home"), &Vault::scripted(false));
    edit(&mut rt, "Pending");
    rt.state.poll();
    assert!(!rt.state.store.as_ref().unwrap().flush(Duration::from_secs(10)));
    let path = book_path(&dir.0, "Home");
    let outside = write::file_bytes(&crate::model::demo::data(), None).unwrap();
    fs::write(&path, &outside).unwrap();
    request(&mut rt, false);
    assert!(rt.state.books.unkept.is_empty());
    assert_eq!(fs::read(path).unwrap(), outside);
    assert_eq!(rt.state.data.accounts[0].name, "Pending");
}

#[test]
fn an_in_flight_lock_waiting_on_a_save_still_allows_encrypted_recovery() {
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let resume = rt.state.store.as_ref().unwrap().pause();
    rt.state.exit.timeout = Duration::from_millis(2);
    edit(&mut rt, "Pending");
    let edited = rt.state.data.clone();
    rt.update(|s, _| s.lock_now());
    request(&mut rt, true);
    assert!(rt.state.cover_book());
    assert!(!crate::testutil::shows_text(&rt.accessibility_json(), "Secret stash"));
    let out = TempDir::new("recover-before-lock");
    let dest = out.0.join("Copy.json");
    choose(&mut rt, &dest);
    assert!(rt.state.exit.approved);
    assert_eq!(folder::read_with(&dest, Access::Password("hunter2")).unwrap().0, edited);
    resume.send(()).unwrap();
    assert!(rt.state.store.as_ref().unwrap().flush(Duration::from_secs(10)));
}

#[test]
fn quit_during_a_password_rewrite_leaves_the_error_or_readable_backup_choice_visible() {
    use crate::books::lock::PasswordStep;
    use crate::ui::PasswordDraft;
    let vault = Vault::scripted(false);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Home"), &vault);
    let path = book_path(&dir.0, "Home");
    let blocker = path.with_extension("json.tmp");
    fs::create_dir(&blocker).unwrap();
    for blocked in [true, false] {
        if !blocked { fs::remove_dir(&blocker).unwrap(); }
        rt.state.open_password_form(PasswordStep::Set);
        let form = rt.state.books.password_form.as_mut().unwrap();
        form.new = PasswordDraft::holding("new password");
        form.again = PasswordDraft::holding("new password");
        rt.state.submit_password_form();
        assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
        frames(&mut rt, 15);
        assert!(!rt.state.exit.pending());
        assert_eq!(folder::is_encrypted(&path), !blocked);
        if blocked {
            assert!(rt.state.books.password_form.as_ref().unwrap().error.is_some());
        } else {
            assert!(rt.state.backups.readable.is_some());
        }
    }
}
