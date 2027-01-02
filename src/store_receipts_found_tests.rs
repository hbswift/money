//! Receipts found where nobody expected them: put back by hand, left by a crash, numbered by an
//! export, in a file Money may not read.

use super::sealed::{brings, holds_readable, protect, returned};
use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_first_backup_cut_short_leaves_no_readable_receipt_behind() {
    let mut b = Bench::new("rv3-stage");
    b.store = None;
    std::fs::remove_dir_all(history::backups_dir(b.root())).unwrap();
    let path = book_path(b.root(), "Home");
    let now = chrono::NaiveDate::from_ymd_opt(2027,1,1).unwrap().and_hms_opt(9,0,0).unwrap();
    let old = std::fs::read(path).unwrap();
    let staged = history::stage(b.root(), "Home", &old, Some(&b.data.stored_files()), &b.data, None, now).unwrap().unwrap();
    std::mem::forget(staged);
    b.reopen(None);
    b.password(None, Some("one")).unwrap();
    let result = b.ask(Job::RemoveReadable { name: "Home".into() });
    b.check(4);
    assert!(b.readable().is_empty(), "{:?} {:?}", b.readable(), result[0]);
    assert!(!history::backups_dir(b.root()).join("Home 2").exists(), "and the book's history has its own name");
}



#[test]
fn a_deleted_books_returned_receipt_goes_to_the_trash_encrypted() {
    let b = returned("rv3-trash");
    b.ask(Job::Trash { name: "Home".into() });
    assert!(b.readable().is_empty(), "{:?}", b.readable());
}

#[test]
fn an_exports_numbered_receipt_put_back_by_hand_is_a_receipt_like_any_other() {
    let mut b = Bench::new("rv3-numbered");
    let out = TempDir::new("rv3-export");
    let dest = out.0.join("Copy.json");
    let export = |b: &Bench| b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest: dest.clone() });
    export(&b);
    std::fs::write(&walk(&receipts::dir_of(&dest))[0], b"cut").unwrap();
    export(&b);
    std::fs::remove_dir_all(b.live()).unwrap();
    std::fs::rename(receipts::dir_of(&dest), b.live()).unwrap();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    assert!(b.readable().is_empty(), "{:?}", b.readable());
    b.check(4);
}

#[test]
fn a_file_money_cant_read_is_never_taken_for_a_stray() {
    let mut b = Bench::new("rv3-denied");
    let path = b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap());
    let bytes = std::fs::read(&path).unwrap();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let current = b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap());
    std::fs::remove_file(current).unwrap();
    std::fs::write(&path, bytes).unwrap();
    mode(&path, 0);
    assert!(std::fs::read(&path).is_err());
    let replies = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) });
    assert!(path.exists(), "what may be the only copy stays");
    assert!(matches!(&replies[0], Reply::ReceiptsProtected { result: Err(_), .. }), "and it is said: {replies:?}");
    // Once it can be read it is the bill's again.
    mode(&path, 0o600);
    protect(&mut b);
    b.check(4);
    assert_eq!(b.readable(), Vec::<String>::new());
}

#[test]
fn a_numbered_readable_receipt_beside_an_encrypted_copy_is_counted() {
    let mut b = Bench::new("rv3-warning");
    let out = TempDir::new("rv3-export-warning");
    let dest = out.0.join("Copy.json");
    let export = |b: &Bench| b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest: dest.clone() });
    export(&b);
    std::fs::write(&walk(&receipts::dir_of(&dest))[0], b"cut").unwrap();
    export(&b);
    for file in receipts::stored_in(&receipts::dir_of(&dest)) {
        std::fs::remove_file(receipts::dir_of(&dest).join(file)).unwrap();
    }
    b.password(None, Some("one")).unwrap();
    let replies = export(&b);
    assert_eq!(holds_readable(&out.0).len(), 1);
    assert!(matches!(&replies[0], Reply::Exported { result: Ok(0), readable: 1, .. }), "{replies:?}");
}

#[test]
fn a_delete_that_fails_after_encrypting_a_returned_receipt_tells_the_app() {
    let mut b = returned("rv3-trash-fails");
    std::fs::write(b.root().join("Books/.keep-folders"), "").unwrap();
    let replies = b.ask(Job::Trash { name: "Home".into() });
    assert!(replies.iter().any(|r| matches!(r, Reply::Trashed { result: Err(_), .. })));
    let Some(Reply::ReceiptsProtected { result: Ok(r), .. }) = replies.into_iter().find(|r| matches!(r, Reply::ReceiptsProtected { .. })) else { panic!("the app isn't told") };
    b.data.refile(&r.changes);
    b.edit_on(2);
    b.check(4);
}

#[test]
fn a_returned_receipt_that_cant_be_encrypted_as_its_book_locks_is_said() {
    let b = returned("rz-cant-lock");
    std::fs::write(b.live().join(".room"), "0").unwrap();
    let replies = b.ask(Job::Lock { name: "Home".into() });
    assert!(replies.iter().any(|r| matches!(r, Reply::Locked { .. })));
    assert!(replies.iter().any(|r| matches!(r, Reply::ReceiptsProtected { result: Err(why), .. } if why.contains("couldn\u{2019}t write"))), "{replies:?}");
}

#[test]
fn one_receipt_on_two_bills_comes_back_for_both_and_leaves_nothing_readable() {
    let mut b = Bench::new("rz-twice");
    b.attach(b.bills[3], 1);
    b.save();
    let old: Vec<(String, Vec<u8>)> = receipts::stored_in(&b.live()).into_iter().map(|n| (n.clone(), std::fs::read(b.live().join(&n)).unwrap())).collect();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    std::fs::remove_dir_all(b.live()).unwrap();
    std::fs::create_dir_all(b.live()).unwrap();
    for (n, bytes) in &old {
        std::fs::write(b.live().join(n), bytes).unwrap();
    }
    protect(&mut b);
    b.check(5);
    assert_eq!(b.readable(), Vec::<String>::new());
}

#[test]
fn the_extra_folder_gets_the_good_file_as_well_as_the_damaged_one() {
    let mut b = Bench::new("rz-both");
    b.edit_on(2);
    // Good in the history; then damaged in the book's folder, and that is kept too.
    let path = b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap());
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, b"%PDF").unwrap();
    let out = TempDir::new("rz-both-extra");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(3);
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rz-both-other");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-03 090000/Home.json"), None), 4);
}

#[test]
fn a_repaired_receipt_reaches_the_extra_folder_though_a_damaged_one_is_older_than_the_password() {
    let mut b = Bench::new("rv3-damaged-twin");
    let live = b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap());
    let good = std::fs::read(&live).unwrap();
    std::fs::write(&live, &good[..5]).unwrap();
    b.edit_on(2);
    std::fs::remove_file(&live).unwrap();
    b.at(3, 9);
    b.password(None, Some("one")).unwrap();
    let out = TempDir::new("rv3-damaged-twin-extra");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    std::fs::write(&live, &good).unwrap();
    b.edit_on(4);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rv3-damaged-twin-other");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-04 090000/Home.json"), Some("one")), 4);
    assert_eq!(holds_readable(&out.0), Vec::<PathBuf>::new());
}

#[test]
fn a_stray_money_cant_read_stops_a_password_before_anything_changes() {
    for closed in [true, false] {
        let mut b = Bench::new(&format!("rv3-stray-{closed}"));
        b.edit_on(2);
        let (stray, book) = (b.live().join(format!("{}.pdf", "f".repeat(32))), std::fs::read(book_path(b.root(), "Home")).unwrap());
        std::fs::write(&stray, b"%PDF").unwrap();
        if closed {
            mode(&stray, 0);
        } else {
            std::fs::File::options().write(true).open(&stray).unwrap().set_len(MAX_BYTES * 2).unwrap();
        }
        let Err(Some(why)) = b.password(None, Some("one")) else { panic!("a readable file would have stayed") };
        assert!(why.contains(if closed { "permissions" } else { "larger than a receipt" }), "{why}");
        assert_eq!(std::fs::read(book_path(b.root(), "Home")).unwrap(), book);
        assert!(stray.exists() && !b.live().join(".changing.json").exists());
        b.check(4);
    }
}

#[test]
fn a_locked_book_with_a_readable_receipt_isnt_deleted_before_that_is_seen_to() {
    let b = returned("rf-locked");
    let file = holds_readable(&b.live()).pop().unwrap();
    let away = b.root().join("away");
    std::fs::rename(&file, &away).unwrap();
    b.ask(Job::Lock { name: "Home".into() });
    b.ask(Job::Create { name: "Cabin".into(), data: Box::new(Data::new_file()), password: None });
    std::fs::rename(&away, &file).unwrap();
    let trash = || b.ask(Job::Trash { name: "Home".into() }).into_iter().find_map(|r| if let Reply::Trashed { result, .. } = r { Some(result) } else { None }).unwrap();
    assert!(trash().unwrap_err().contains("Unlock the book first"));
    assert!(file.exists() && book_path(b.root(), "Home").exists());
    b.ask(Job::Unlock { name: "Home".into(), password: Secret::new("one") });
    assert!(trash().is_ok());
    assert!(holds_readable(&b.root().join("Trash")).is_empty());
}

#[test]
fn trying_again_sends_the_file_that_was_refused_beside_one_that_wasnt() {
    let mut b = Bench::new("rf-extra");
    let name = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    let path = b.live().join(&name);
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, b"cut").unwrap();
    b.edit_on(2);
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, &good).unwrap();
    let out = TempDir::new("rf-drive");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let dest = out.0.join("Home/Receipts");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join(&name), b"cut").unwrap();
    let blocked = dest.join(format!("{name} 2"));
    std::fs::create_dir(&blocked).unwrap();
    b.edit_on(3);
    b.ask(Job::RetryFolder);
    std::fs::remove_dir(blocked).unwrap();
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rf-other");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-03 090000/Home.json"), None), 4);
}

#[test]
fn a_second_removal_counts_from_when_it_was_though_the_first_is_still_noted() {
    let mut b = Bench::new("rf-relisted");
    b.edit_on(2);
    let path = book_path(b.root(), "Home");
    let old = std::fs::read(&path).unwrap();
    let a = b.data.attachments().next().unwrap().1.clone();
    let live = b.live().join(a.stored_name().unwrap());
    let bytes = std::fs::read(&live).unwrap();
    b.data.remove_attachment(a.id);
    b.edit_on(3);
    b.store = None;
    std::fs::write(&path, old).unwrap();
    std::fs::write(&live, bytes).unwrap();
    b.reopen(None);
    mode(&b.kept(), 0o500);
    b.edit_on(20);
    mode(&b.kept(), 0o700);
    b.data.remove_attachment(a.id);
    b.save();
    assert!(!live.exists());
    let source = b.kept().parent().unwrap().join("2027-01-20 090000/Home.json");
    assert_eq!(brings(&TempDir::new("rf-before").0, &source, None), 4);
    b.edit_on(75);
    assert_eq!(brings(&TempDir::new("rf-after").0, &source, None), 4);
}

#[test]
fn a_readable_receipt_called_encrypted_is_copied_nowhere_and_encrypted() {
    let mut b = Bench::new("rf-plain");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let f = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(f.stored_name().unwrap());
    let pdf = receipts::read(&b.live(), &f).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, pdf).unwrap();
    let out = TempDir::new("rf-extra-plain");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    let dest = out.0.join("Copy.json");
    b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest });
    assert!(holds_readable(&out.0).is_empty(), "{:?}", holds_readable(&out.0));
    // Seen, it is taken for what it is: that bill's receipt.
    protect(&mut b);
    b.check(4);
    assert_eq!(b.readable(), Vec::<String>::new());
}

#[test]
fn a_duplicate_finder_made_is_a_receipt_like_any_other() {
    let mut b = Bench::new("rf-finder");
    let a = b.data.attachments().next().unwrap().1.clone();
    for name in [" 2", " copy", " copy 2"] {
        std::fs::copy(b.live().join(a.stored_name().unwrap()), b.live().join(format!("{}{name}.pdf", a.file))).unwrap();
    }
    std::fs::write(b.live().join("My own notes.pdf"), "mine").unwrap();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    b.check(4);
    assert_eq!(b.readable(), Vec::<String>::new());
    assert!(b.live().join("My own notes.pdf").exists(), "a file that was never Money's stays");
}

#[test]
fn receipts_whose_backups_were_moved_away_stay_when_no_book_has_them() {
    let mut b = Bench::new("rf-moved");
    b.edit_on(2);
    let book = b.kept().parent().unwrap().to_owned();
    let away = b.root().join("moved");
    std::fs::create_dir(&away).unwrap();
    for e in std::fs::read_dir(&book).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name() != "Receipts") {
        std::fs::rename(e.path(), away.join(e.file_name())).unwrap();
    }
    std::fs::remove_dir_all(b.live()).unwrap();
    b.store = None;
    crate::books::migrate::startup(b.root(), None);
    assert_eq!(brings(b.root(), &away.join("2027-01-02 090000/Home.json"), None), 4);
}

#[test]
fn a_delete_stops_while_a_returned_receipt_cant_be_encrypted_or_taken_away() {
    for how in ["no room", "history closed"] {
        let mut b = returned(&format!("rg-trash-{}", how.len()));
        if how == "no room" {
            std::fs::write(b.live().join(".room"), "0").unwrap();
        } else {
            b.edit_on(2);
            std::fs::remove_dir_all(b.kept()).ok();
            std::fs::write(b.kept(), "in the way").unwrap();
        }
        let replies = b.ask(Job::Trash { name: "Home".into() });
        assert!(replies.iter().any(|r| matches!(r, Reply::Trashed { result: Err(why), .. } if why.contains("can be read without its password"))), "{how}: {replies:?}");
        assert!(holds_readable(&b.root().join("Trash")).is_empty() && book_path(b.root(), "Home").exists());
    }
}

#[test]
fn one_books_failed_copy_doesnt_forget_what_anothers_lacks() {
    let mut b = Bench::new("rg-lacking");
    let out = TempDir::new("rg-lacking-out");
    let (extra, away) = (out.0.join("Drive"), out.0.join("away"));
    std::fs::create_dir(&extra).unwrap();
    b.ask(Job::SetFolder { path: Some(extra.clone()) });
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    let mut other = Data::new_file();
    other.bills.push(b.data.bills[3].clone());
    b.ask(Job::Create { name: "Bad".into(), data: Box::new(other.clone()), password: None });
    // A fresh disk, with something in the way of the other book's copies.
    std::fs::rename(&extra, out.0.join("disk A")).unwrap();
    std::fs::create_dir(&away).unwrap();
    std::fs::write(away.join("Bad"), b"in the way").unwrap();
    b.edit_on(3);
    other.bills[0].note = "day 3".into();
    let store = b.store.as_ref().unwrap();
    store.save(book_path(b.root(), "Bad"), other);
    assert!(store.flush(Duration::from_secs(10)));
    std::fs::rename(&away, &extra).unwrap();
    b.ask(Job::RetryFolder);
    std::fs::remove_file(extra.join("Bad")).unwrap();
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    assert_eq!(brings(&TempDir::new("rg-lacking-other").0, &extra.join("Home/2027-01-03 090000/Home.json"), None), 4);
}

#[test]
fn a_file_the_history_cant_read_just_now_still_waits_beside_one_it_can() {
    let mut b = Bench::new("rg-variant");
    b.edit_on(2);
    let name = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    let live = b.live().join(&name);
    std::fs::remove_file(&live).unwrap();
    std::fs::write(&live, b"%PDF").unwrap();
    let out = TempDir::new("rg-variant-out");
    let extra = out.0.join("Drive");
    b.ask(Job::SetFolder { path: Some(extra.clone()) });
    std::fs::create_dir(&extra).unwrap();
    b.ask(Job::SetFolder { path: Some(extra.clone()) });
    std::fs::rename(&extra, out.0.join("away")).unwrap();
    b.edit_on(3);
    std::fs::rename(out.0.join("away"), &extra).unwrap();
    mode(&b.kept().join(&name), 0);
    b.ask(Job::RetryFolder);
    mode(&b.kept().join(&name), 0o600);
    b.ask(Job::RetryFolder);
    assert_eq!(brings(&TempDir::new("rg-variant-other").0, &extra.join("Home/2027-01-03 090000/Home.json"), None), 4);
}

#[test]
fn a_newer_moneys_book_and_a_refused_password_leave_every_name_as_it_was() {
    let mut b = returned("rg-newer");
    let numbered = b.live().join(format!("{}.pdf 2", "e".repeat(32)));
    std::fs::write(&numbered, &*pdf(99)).unwrap();
    let path = book_path(b.root(), "Home");
    let (mut d, lock) = folder::read_with(&path, folder::Access::Password("one")).unwrap();
    b.store = None;
    std::fs::write(&numbered, &*pdf(99)).unwrap();
    d.level = 99;
    std::fs::write(&path, crate::books::crypt::seal(&serde_json::to_vec_pretty(&d).unwrap(), lock.as_ref().unwrap(), d.settings.color, d.settings.icon).unwrap()).unwrap();
    b.reopen(Some("one"));
    assert!(b.data.is_newer());
    b.ask(Job::Lock { name: "Home".into() });
    assert!(numbered.exists());
    let mut b = Bench::new("rg-refused");
    let numbered = b.live().join(format!("{}.pdf 2", "e".repeat(32)));
    std::fs::write(&numbered, b"%PDF").unwrap();
    std::fs::File::options().write(true).open(&numbered).unwrap().set_len(MAX_BYTES * 2).unwrap();
    let Err(Some(why)) = b.password(None, Some("one")) else { panic!("a readable file would have stayed") };
    assert!(numbered.exists() && why.contains(&format!("{}.pdf 2", "e".repeat(32))), "{why}");
}

#[test]
fn a_file_called_encrypted_that_cant_be_looked_at_stops_a_password_and_is_said_at_a_lock() {
    let mut b = Bench::new("rj-closed");
    let closed = b.live().join(format!("{}.enc", "b".repeat(32)));
    std::fs::write(&closed, &*pdf(99)).unwrap();
    mode(&closed, 0);
    assert!(matches!(b.password(None, Some("one")), Err(Some(_))));
    b.check(4);
    mode(&closed, 0o600);
    b.password(None, Some("one")).unwrap();
    assert!(!closed.exists());
    std::fs::write(&closed, &*pdf(99)).unwrap();
    mode(&closed, 0);
    let replies = b.ask(Job::Lock { name: "Home".into() });
    assert!(replies.iter().any(|r| matches!(r, Reply::ReceiptsProtected { result: Err(_), .. })), "{replies:?}");
}

#[test]
fn an_extra_folders_receipts_behind_a_link_arent_taken_to_be_there() {
    let mut b = Bench::new("rj-link");
    let (out, elsewhere) = (TempDir::new("rj-link-out"), TempDir::new("rj-link-elsewhere"));
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    let there = out.0.join("Home/Receipts");
    std::fs::rename(&there, elsewhere.0.join("moved")).unwrap();
    std::os::unix::fs::symlink(elsewhere.0.join("moved"), &there).unwrap();
    b.edit_on(3);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let c = Catalog::load(b.root(), chrono::NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()).unwrap();
    assert!(c.extra.as_ref().unwrap().failure().is_some() && !c.extra.unwrap().pending.is_empty(), "it is said, and they wait");
    std::fs::remove_file(&there).unwrap();
    b.ask(Job::RetryFolder);
    assert_eq!(brings(&TempDir::new("rj-link-other").0, &out.0.join("Home/2027-01-03 090000/Home.json"), None), 4);
}
