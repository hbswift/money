//! Review round 3: once another extra folder is chosen, nothing more goes to the one before
//! (Opus 1, Astra 2); if the choice fails, what waits still goes there.

use super::tests::{save_now, settle_long, setup, walk};
use crate::testutil::TempDir;

/// Opus round 3, 1: a copy on its way to folder A when B is chosen never lands in A
/// afterwards (it used to be sent again under B's generation and written once B was
/// recorded).
#[test]
fn a_newer_choice_sends_nothing_more_to_the_old_folder() {
    let (_dir, _vault, mut rt) = setup("choice-newer");
    let out = TempDir::new("choice-newer-out");
    let a = out.0.join("hangs");
    let b = out.0.join("Other");
    std::fs::create_dir_all(&a).ok();
    std::fs::create_dir_all(&b).ok();
    rt.update(|s, _| s.review_backup_folder(a.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle_long(&mut rt);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(a.clone()));
    // The day's first change: its copy goes to the folder thread, stuck on A for a while.
    save_now(&mut rt, "Joint");
    // B is chosen meanwhile (as Start copying asks, without the review's own look first).
    if let Some(store) = &rt.state.store {
        store.run(crate::store::Job::SetFolder { path: Some(b.clone()) });
    }
    settle_long(&mut rt);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(b.clone()));
    assert!(walk(&a).is_empty(), "written to the folder no longer chosen: {:?}", walk(&a));
    assert!(walk(&b).is_empty(), "a copy made before B was chosen: {:?}", walk(&b));
}

/// Astra round 3, 2: a copy kept while B is still being looked at is never queued for A.
#[test]
fn a_copy_kept_while_another_folder_is_looked_at_never_goes_to_the_old_one() {
    let (_dir, _vault, mut rt) = setup("choice-pending");
    let out = TempDir::new("choice-pending-out");
    let a = out.0.join("Archive");
    let b = out.0.join("hangs");
    std::fs::create_dir_all(&a).ok();
    std::fs::create_dir_all(&b).ok();
    rt.update(|s, _| s.review_backup_folder(a.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle_long(&mut rt);
    // B is chosen; its look takes a while. The day's first change comes meanwhile.
    rt.update(|s, _| s.review_backup_folder(b.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    crate::testutil::frames(&mut rt, 2);
    assert!(rt.state.backups.checking);
    save_now(&mut rt, "Joint");
    settle_long(&mut rt);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(b.clone()));
    assert!(walk(&a).is_empty(), "written to the folder no longer chosen: {:?}", walk(&a));
}

/// The other half of Astra round 3, 2: a choice that fails leaves the folder before as it
/// was, and what waited for it goes there.
#[test]
fn a_failed_choice_sends_what_waits_to_the_old_folder() {
    let (_dir, _vault, mut rt) = setup("choice-fails");
    let out = TempDir::new("choice-fails-out");
    let a = out.0.join("Archive");
    let b = out.0.join("hangs");
    std::fs::create_dir_all(&a).ok();
    std::fs::create_dir_all(&b).ok();
    rt.update(|s, _| s.review_backup_folder(a.clone()));
    settle_long(&mut rt);
    rt.update(|s, _| s.start_copying());
    settle_long(&mut rt);
    rt.update(|s, _| s.review_backup_folder(b.clone()));
    settle_long(&mut rt);
    // B goes before its look (slow) is over: the choice fails.
    std::fs::remove_dir_all(&b).ok();
    rt.update(|s, _| s.start_copying());
    crate::testutil::frames(&mut rt, 2);
    save_now(&mut rt, "Joint");
    settle_long(&mut rt);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(a.clone()));
    assert_eq!(walk(&a).len(), 1, "the copy went to the folder still chosen");
    assert!(rt.state.notice.as_deref().is_some_and(|n| n.starts_with("Money didn\u{2019}t start copying backups to hangs.")), "{:?}", rt.state.notice);
}

/// Opus round 3, 2 / Gemini round 3, 5: a rebuilt catalog's notice goes after what the start
/// said, never in its place.
#[test]
fn a_rebuilt_catalogs_notice_adds_to_the_startup_notices() {
    let (dir, vault, mut rt) = setup("choice-rebuilt");
    // A copy, so the history has a catalog to damage.
    save_now(&mut rt, "Joint");
    settle_long(&mut rt);
    rt.state.flush();
    drop(rt);
    let catalog = crate::backups::history::backups_dir(&dir.0).join(crate::backups::history::CATALOG);
    std::fs::write(&catalog, b"{ damaged").unwrap_or_else(|e| panic!("{e}"));
    let mut app = crate::testutil::start_with_vault(&dir.0, Some("Home"), &vault);
    app.notice = Some("Put Home.json back in Books.".into());
    let mut rt = crate::testutil::runtime(app);
    crate::testutil::settle(&mut rt);
    let notice = rt.state.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("Put Home.json back in Books. "), "{notice}");
    assert!(notice.ends_with(super::actions::REBUILT), "{notice}");
}

/// Round 4's follow-up: the first extra folder ever chosen, while the folder thread still
/// looks at it, says "Checking folder…" on the Backups page and in Settings (it isn't
/// recorded yet, so the page used to say "No folder chosen").
#[test]
fn the_first_folder_says_checking_until_it_is_recorded() {
    let (_dir, _vault, mut rt) = setup("choice-first-checking");
    let out = TempDir::new("choice-first-checking-out");
    let disk = out.0.join("Archive");
    std::fs::create_dir_all(&disk).ok();
    rt.update(|s, tx| s.open_backups(false, tx));
    settle_long(&mut rt);
    rt.update(|s, _| s.review_backup_folder(disk.clone()));
    settle_long(&mut rt);
    // Keep the result pending across all three renders, independent of host speed.
    let resume = rt.state.store.as_ref().unwrap().pause();
    rt.update(|s, _| s.start_copying());
    crate::testutil::frames(&mut rt, 10);
    assert!(rt.state.backups.checking);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Checking folder\u{2026}"), "{tree}");
    assert!(!crate::testutil::shows_text(&tree, "No folder chosen"), "{tree}");
    // Back to Settings (‹ Settings) before the folder has answered: its Backups line says so.
    rt.update(|s, _| s.close_backups());
    crate::testutil::frames(&mut rt, 10);
    assert!(rt.state.backups.checking);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::node(&tree, "settings/backups/manage").is_some(), "Settings' own page: {tree}");
    assert!(crate::testutil::shows_text(&tree, "Checking folder\u{2026}"), "{tree}");
    // And Backups opened again still does.
    rt.update(|s, tx| s.open_backups(false, tx));
    crate::testutil::frames(&mut rt, 10);
    let tree = rt.accessibility_json();
    assert!(crate::testutil::shows_text(&tree, "Checking folder\u{2026}"), "{tree}");
    assert!(!crate::testutil::shows_text(&tree, "No folder chosen"), "{tree}");
    resume.send(()).unwrap();
    settle_long(&mut rt);
    assert!(!rt.state.backups.checking);
    assert_eq!(rt.state.backups.state.folder.as_ref().map(|f| f.path.clone()), Some(disk));
}

#[test]
fn backup_review_cloud_note_uses_the_compact_info_banner() {
    let mut app = crate::app::App::scene(crate::model::demo::data(), crate::app::Route::Settings);
    app.backups.review = Some(super::Review {
        path: std::path::PathBuf::from("/tmp/iCloud Drive/Backups"),
        checking: false,
        problem: None,
    });
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    crate::testutil::frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let status = crate::testutil::node(&tree, "backups/review/cloud").expect("cloud info banner");
    assert_eq!(status["role"].as_str(), Some("status"));
    assert!(crate::testutil::shows_text(status, "Money only writes files."));
    let all = rt.elements();
    let idx = all.iter().position(|e| e.key.as_deref() == Some("backups/review/cloud")).unwrap();
    let banner = all[idx].rect;
    let children: Vec<_> = all.iter().filter(|e| e.parent == Some(idx)).collect();
    assert_eq!(children.len(), 2);
    let (icon, words) = (children[0].rect, children[1].rect);
    assert!((icon[0] - banner[0] - 12.0).abs() < 0.5, "compact px(12): icon={icon:?} in {banner:?}");
    assert!((words[1] - banner[1] - 8.0).abs() < 0.5, "compact py(8): words={words:?} in {banner:?}");
    assert!((words[0] - (icon[0] + icon[2]) - 8.0).abs() < 0.5, "compact gap(8): icon={icon:?} words={words:?}");
    assert!(icon[1] < words[1] + 6.0, "icon aligned to top line: icon={icon:?} words={words:?}");
}

#[test]
fn readable_backups_and_the_receipts_kept_with_them_are_counted_in_words() {
    use super::dialogs::readable_words as words;
    assert_eq!(words(1, 0), "1 readable backup");
    assert_eq!(words(4, 6), "4 readable backups and 6 receipts");
    assert_eq!(words(0, 1), "1 readable receipt");
}
