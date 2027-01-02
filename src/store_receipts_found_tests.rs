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
