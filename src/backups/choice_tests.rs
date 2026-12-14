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
