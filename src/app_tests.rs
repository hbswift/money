use super::*;
use crate::model::AccountCategory;
use crate::store::{self, FILE_NAME};
use crate::testutil::{TempDir, frames, runtime_with};

#[test]
fn edits_reach_the_store_through_poll() {
    let dir = TempDir::new("app-poll");
    let mut app = App::new(Data::new_file(), Some(Store::open(dir.0.clone())), demo::today());
    assert!(!app.poll(), "nothing to do");
    app.edit(|d| d.add_account("Checking", AccountCategory::Cash));
    assert!(app.is_dirty());
    app.poll();
    assert!(!app.is_dirty(), "handed to the store");
    app.flush();
    assert_eq!(store::load(&dir.0).data.accounts.len(), 1);
}

#[test]
fn scenes_never_save() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    assert!(!app.saves() && app.data_path.is_none());
    app.edit(|d| d.add_account("X", AccountCategory::Cash));
    app.poll();
    app.flush();
}

#[test]
fn a_corrupt_file_is_reported_on_screen() {
    let dir = TempDir::new("app-corrupt");
    std::fs::write(dir.0.join(FILE_NAME), "garbage").ok();
    let app = App::from_loaded(store::load(&dir.0), Some(dir.0.clone()));
    assert!(app.notice.as_deref().is_some_and(|n| n.contains("kept, unchanged")));
    assert!(app.data_path.is_some(), "still saves, to a fresh file");
    let mut rt = runtime_with(app, false);
    rt.frame(0.0);
    assert!(crate::testutil::node(&rt.accessibility_json(), "notice").is_some());
    rt.click("notice/dismiss");
    frames(&mut rt, 1);
    assert!(rt.state.notice.is_none());
}

#[test]
fn save_failures_show_a_notice() {
    let dir = TempDir::new("app-save-error");
    let blocker = dir.0.join("file");
    std::fs::write(&blocker, "x").ok();
    let mut app = App::new(Data::new_file(), Some(Store::open(blocker.join("sub"))), demo::today());
    app.edit(|d| d.settings.currency_symbol = "€".into());
    app.flush();
    assert!(app.poll(), "the error is news");
    assert!(app.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save")));
}

#[test]
fn quitting_flushes_pending_edits() {
    let dir = TempDir::new("app-quit");
    let slow = Store::with_timing(dir.0.clone(), Duration::from_secs(60), Duration::from_secs(60));
    let mut rt = runtime_with(App::new(Data::new_file(), Some(slow), demo::today()), false);
    rt.frame(0.0);
    rt.update(|s, _| {
        s.edit(|d| d.add_account("Savings", AccountCategory::Cash));
    });
    frames(&mut rt, 1);
    assert!(store::load(&dir.0).data.accounts.is_empty(), "not written yet (60 s debounce)");
    rt.request_quit(rune::QuitReason::User);
    frames(&mut rt, 1);
    assert_eq!(store::load(&dir.0).data.accounts.len(), 1, "on_quit wrote it");
}

#[test]
fn every_scene_renders_in_both_themes() {
    for (name, setup) in crate::scenes() {
        for dark in [false, true] {
            let mut app = App::scene(Data::new_file(), crate::shell::first_route());
            setup(&mut app);
            assert!(!app.saves(), "{name} must not save");
            let mut rt = runtime_with(app, dark);
            rt.frame(0.0);
            frames(&mut rt, 2);
            assert!(rt.duplicate_keys().is_empty(), "{name}: duplicate keys {:?}", rt.duplicate_keys());
        }
    }
}
