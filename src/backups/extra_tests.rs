use chrono::NaiveDate;

use super::*;
use crate::backups::history::{Keep, keep, list};
use crate::backups::state::Failure;
use crate::books::folder::{book_path, write};
use crate::model::{Data, demo};
use crate::testutil::TempDir;

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).and_then(|d| d.and_hms_opt(h, min, 0)).unwrap()
}

fn save(root: &Path, data: &Data, now: NaiveDateTime) -> Keep {
    let path = book_path(root, "Home");
    let mut kept = Keep::Nothing;
    crate::books::write::replace(&path, data, None, || {
        kept = keep(root, "Home", &path, data, None, now)?;
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    kept
}

fn edited(n: u64) -> Data {
    let mut d = demo::data();
    d.next_id += n;
    d
}

#[test]
fn books_and_the_history_cant_be_the_extra_folder() {
    let dir = TempDir::new("extra-managed");
    std::fs::create_dir_all(folder::books_dir(&dir.0)).ok();
    std::fs::create_dir_all(backups_dir(&dir.0)).ok();
    assert_eq!(check(&dir.0, &folder::books_dir(&dir.0)), Err(Problem::Managed));
    assert_eq!(check(&dir.0, &backups_dir(&dir.0).join("x")), Err(Problem::Managed));
    // The data folder holds both.
    assert_eq!(check(&dir.0, &dir.0), Err(Problem::Managed));
    let out = TempDir::new("extra-managed-out");
    assert_eq!(check(&dir.0, &out.0), Ok(()));
    assert_eq!(check(&dir.0, &out.0.join("not there")), Err(Problem::Denied));
    assert_eq!(Problem::Managed.words(), "Choose a folder outside Books and Money\u{2019}s backup history.");
}

#[test]
fn copies_made_after_the_folder_was_chosen_go_there_and_nothing_earlier() {
    let dir = TempDir::new("extra-copy");
    let out = TempDir::new("extra-copy-out");
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, &edited(1), at(2026, 11, 19, 19, 15));
    choose(&dir.0, &out.0, at(2026, 11, 19, 20, 0)).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, &edited(2), at(2026, 11, 20, 9, 0));
    copy_pending(&dir.0, at(2026, 11, 20, 9, 0)).unwrap_or_else(|e| panic!("{e}"));
    let copied = out.0.join("Home").join("2026-11-20 090000").join("Home.json");
    assert!(copied.is_file());
    assert!(!out.0.join("Home").join("2026-11-19 191500").exists());
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    let f = state.folder.unwrap_or_else(|| panic!("no folder"));
    assert_eq!(f.last_ok, Some(at(2026, 11, 20, 9, 0)));
    assert_eq!(f.failure, None);
    assert_eq!(state.used.iter().map(|u| u.path.clone()).collect::<Vec<_>>(), vec![out.0.clone()]);
}

#[test]
fn a_missing_folder_never_stops_a_save_and_the_copy_waits_for_it() {
    let dir = TempDir::new("extra-missing");
    let out = TempDir::new("extra-missing-out");
    let gone = out.0.join("Archive");
    std::fs::create_dir_all(&gone).ok();
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    choose(&dir.0, &gone, at(2026, 11, 16, 8, 0)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::remove_dir_all(&gone).ok();
    assert!(matches!(save(&dir.0, &edited(1), at(2026, 11, 20, 9, 0)), Keep::Copy(_)));
    copy_pending(&dir.0, at(2026, 11, 20, 9, 0)).unwrap_or_else(|e| panic!("{e}"));
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert_eq!(state.folder.as_ref().and_then(|f| f.failure), Some(Failure::Unavailable));
    // The disk comes back: Try again copies what waited.
    std::fs::create_dir_all(&gone).ok();
    copy_pending(&dir.0, at(2026, 11, 20, 10, 0)).unwrap_or_else(|e| panic!("{e}"));
    assert!(gone.join("Home").join("2026-11-20 090000").join("Home.json").is_file());
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert_eq!(state.folder.as_ref().and_then(|f| f.failure), None);
}

#[test]
fn stopping_leaves_the_files_there_and_forgets_what_waits() {
    let dir = TempDir::new("extra-stop");
    let out = TempDir::new("extra-stop-out");
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    choose(&dir.0, &out.0, at(2026, 11, 19, 8, 0)).unwrap_or_else(|e| panic!("{e}"));
    save(&dir.0, &edited(1), at(2026, 11, 20, 9, 0));
    copy_pending(&dir.0, at(2026, 11, 20, 9, 0)).unwrap_or_else(|e| panic!("{e}"));
    stop(&dir.0, at(2026, 11, 20, 12, 0)).unwrap_or_else(|e| panic!("{e}"));
    assert!(out.0.join("Home").join("2026-11-20 090000").join("Home.json").is_file());
    let state = list(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap());
    assert!(state.folder.is_none());
    assert_eq!(state.used.iter().map(|u| u.path.clone()).collect::<Vec<_>>(), vec![out.0.clone()]);
}

#[test]
fn a_waiting_copy_that_cant_be_read_stays_waiting_and_one_that_aged_out_goes() {
    let dir = TempDir::new("extra-pending-read");
    let out = TempDir::new("extra-pending-read-out");
    choose(&dir.0, &out.0, at(2026, 11, 19, 9, 0)).unwrap_or_else(|e| panic!("{e}"));
    let mut c = Catalog::load(&dir.0, at(2026, 11, 20, 9, 0).date()).unwrap_or_else(|e| panic!("{e}"));
    let (odd, gone) = ("Home/2026-11-20 090000/Home.json".to_owned(), "Home/2026-11-01 090000/Home.json".to_owned());
    // Something that can't be read as a file (not "not found") at the first; nothing at the second.
    std::fs::create_dir_all(backups_dir(&dir.0).join(&odd)).unwrap_or_else(|e| panic!("{e}"));
    if let Some(x) = &mut c.extra { x.pending = vec![odd.clone(), gone.clone()]; }
    c.save(&dir.0).unwrap_or_else(|e| panic!("{e}"));
    assert!(prepare(&dir.0, at(2026, 11, 20, 9, 0), &[], 0).unwrap_or_else(|e| panic!("{e}")).is_none());
    let c = Catalog::load(&dir.0, at(2026, 11, 20, 9, 0).date()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.extra.map(|x| x.pending).unwrap_or_default(), [odd]);
}

/// Astra round 2, blocker 1: a waiting copy whose path under Backups goes through a link is
/// never read (and so never copied out); it is dropped.
#[cfg(unix)]
#[test]
fn a_waiting_copy_behind_a_link_is_never_read() {
    let dir = TempDir::new("extra-link");
    let out = TempDir::new("extra-link-out");
    let live = TempDir::new("extra-link-live");
    std::fs::write(live.0.join("Home.json"), b"{\"secret\":1}").unwrap_or_else(|e| panic!("{e}"));
    write(&book_path(&dir.0, "Home"), &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    choose(&dir.0, &out.0, at(2026, 11, 19, 20, 0)).unwrap_or_else(|e| panic!("{e}"));
    let Keep::Copy(rel) = save(&dir.0, &edited(2), at(2026, 11, 20, 9, 0)) else { panic!("no copy") };
    // The copy's folder replaced by a link to the live folder.
    let stamp = backups_dir(&dir.0).join(&rel).parent().map(Path::to_path_buf).unwrap_or_default();
    std::fs::remove_dir_all(&stamp).unwrap_or_else(|e| panic!("{e}"));
    std::os::unix::fs::symlink(&live.0, &stamp).unwrap_or_else(|e| panic!("{e}"));
    assert!(prepare(&dir.0, at(2026, 11, 20, 9, 1), &[], 0).unwrap_or_else(|e| panic!("{e}")).is_none());
    let c = Catalog::load(&dir.0, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    assert!(c.extra.is_some_and(|x| x.pending.is_empty()));
    assert!(!out.0.join("Home").exists());
}

/// Opus round 2, 7: one copy the folder won't take stays waiting and the others still go.
#[test]
fn one_copy_the_folder_wont_take_never_stops_the_others() {
    let out = TempDir::new("extra-one-fails");
    // A file where the first book's folder would go: its copy can't be written there.
    std::fs::write(out.0.join("Bad"), b"in the way").unwrap_or_else(|e| panic!("{e}"));
    let item = |rel: &str| Item { rel: rel.to_owned(), book: String::new(), bytes: b"{}".to_vec(), needs: Vec::new() };
    let items = vec![item("Bad/2026-11-19 090000/Bad.json"), item("Home/2026-11-20 090000/Home.json")];
    let era = Generation::default();
    let answer = run(Ask::Copy { dest: out.0.clone(), items, now: at(2026, 11, 20, 9, 0), era: era.now() }, &era);
    let Answer::Copied { done, failure, .. } = answer else { panic!("{answer:?}") };
    assert_eq!(done, ["Home/2026-11-20 090000/Home.json"]);
    assert_eq!(failure.as_deref(), Some("failed"));
    assert!(out.0.join("Home").join("2026-11-20 090000").join("Home.json").is_file());
}

/// Astra round 2, 12: a book called "Catalog" (or "catalog") gets its copies in the extra
/// folder like any other; the catalog's name is reserved only at the history's top.
#[test]
fn a_book_called_catalog_is_copied_like_any_other() {
    for name in ["Catalog", "catalog"] {
        let dir = TempDir::new("extra-catalog");
        let out = TempDir::new("extra-catalog-out");
        let path = book_path(&dir.0, name);
        write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
        choose(&dir.0, &out.0, at(2026, 11, 19, 20, 0)).unwrap_or_else(|e| panic!("{e}"));
        let now = at(2026, 11, 20, 9, 0);
        let mut kept = Keep::Nothing;
        crate::books::write::replace(&path, &edited(1), None, || {
            kept = keep(&dir.0, name, &path, &edited(1), None, now)?;
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e}"));
        let Keep::Copy(rel) = kept else { panic!("no copy") };
        assert!(crate::backups::history::plain_copy(&rel), "{rel}");
        assert!(matches!(prepare(&dir.0, now, &[], 0), Ok(Some(_))), "{name}: the copy waits for the folder");
        copy_pending(&dir.0, now).unwrap_or_else(|e| panic!("{e}"));
        assert!(out.0.join(name).join("2026-11-20 090000").join(format!("{name}.json")).is_file(), "{name}");
    }
    assert!(!crate::backups::history::plain_folder("catalog.json") && !crate::backups::history::plain_folder("Catalog.JSON"));
}
