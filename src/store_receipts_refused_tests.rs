//! Receipts taken by the history beside one it can't take, and removed ones still in the folder as
//! a book is saved, protected or deleted.

use super::sealed::{brings, holds_readable, returned};
use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_removed_receipt_taken_as_a_password_is_set_isnt_sent_out_readable() {
    let mut b = Bench::new("s1");
    let out = TempDir::new("s1-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let a = b.data.attachments().next().unwrap().1.clone();
    let name = a.stored_name().unwrap();
    std::fs::create_dir_all(b.kept()).unwrap();
    mode(&b.kept(), 0o500);
    b.at(2, 9);
    b.data.remove_attachment(a.id);
    b.save();
    b.ask(Job::RetryFolder);
    mode(&b.kept(), 0o700);
    b.at(3, 9);
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    b.ask(Job::RemoveReadable { name: "Home".into() });
    assert!(!out.0.join("Home/Receipts").join(&name).exists(), "readable removed receipt sent after the password");
}

#[test]
fn one_bad_duplicate_doesnt_cost_the_others_as_a_book_is_deleted() {
    let mut b = Bench::new("s2");
    std::fs::create_dir_all(b.kept()).unwrap();
    std::fs::write(b.kept().join(".no-links"), b"").unwrap();
    let all: Vec<Attachment> = b.data.attachments().map(|(_, a)| a.clone()).collect();
    for a in &all {
        let f = b.live().join(a.stored_name().unwrap());
        std::fs::rename(&f, b.live().join(format!("{} copy.pdf", a.file))).unwrap();
        std::fs::write(&f, b"cut").unwrap();
    }
    b.edit_on(2);
    // The first in the folder's own order is the bad one.
    let first = crate::books::strays::list(&b.live()).unwrap().remove(0).path;
    mode(&first, 0o000);
    let src = b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    let r = b.ask(Job::Trash { name: "Home".into() });
    assert!(r.iter().any(|r| matches!(r, Reply::Trashed { result: Ok(_), .. })), "{r:?}");
    let n = brings(&TempDir::new("s2-other").0, &src, None);
    assert_eq!(n, 3);
}

#[test]
fn a_password_is_removed_though_a_duplicate_cant_be_read() {
    let mut b = Bench::new("s3");
    b.password(None, Some("one")).unwrap();
    b.edit_on(2);
    let dup = b.live().join(format!("{}.pdf 2", "ab".repeat(16)));
    std::fs::write(&dup, pdf(9)).unwrap();
    mode(&dup, 0o000);
    let r = b.password(Some("one"), None);
    assert!(r.is_ok());
}

#[test]
fn a_duplicate_too_large_to_protect_is_named() {
    let mut b = returned("s3b");
    b.edit_on(2);
    let dup = b.live().join(format!("{}.pdf 2", "ab".repeat(16)));
    std::fs::write(&dup, [b"%PDF-1.4 ".to_vec(), vec![0; 27 << 20]].concat()).unwrap();
    let r = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) });
    assert!(format!("{r:?}").contains(&"ab".repeat(16)));
}

#[test]
fn a_duplicate_taken_before_another_failed_reaches_the_extra_disk() {
    let mut b = Bench::new("s4");
    std::fs::create_dir_all(b.kept()).unwrap();
    std::fs::write(b.kept().join(".no-links"), b"").unwrap();
    let out = TempDir::new("s4-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let all: Vec<Attachment> = b.data.attachments().map(|(_, a)| a.clone()).collect();
    let away = b.root().join("away");
    std::fs::create_dir(&away).unwrap();
    for a in &all {
        std::fs::rename(b.live().join(a.stored_name().unwrap()), away.join(format!("{} copy.pdf", a.file))).unwrap();
    }
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    std::fs::create_dir_all(b.live()).unwrap();
    for f in walk(&away) { std::fs::rename(&f, b.live().join(f.file_name().unwrap())).unwrap(); }
    // The last in the folder's order can't be read at first.
    let last = crate::books::strays::list(&b.live()).unwrap().pop().unwrap().path;
    mode(&last, 0o000);
    assert!(b.password(None, Some("one")).is_err());
    mode(&last, 0o600);
    assert!(b.password(None, Some("one")).is_ok());
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let src = "Home/2027-01-02 090000/Home.json";
    let here = brings(&TempDir::new("s4-a").0, &history::backups_dir(b.root()).join(src), None);
    let there = brings(&TempDir::new("s4-b").0, &out.0.join(src), None);
    assert_eq!((here, there), (4, 4));
}

#[test]
fn a_late_receipt_reaches_the_extra_disk_though_the_save_that_took_it_failed() {
    let mut b = Bench::new("s5");
    let out = TempDir::new("s5-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let a = b.data.attachments().next().unwrap().1.clone();
    std::fs::create_dir_all(b.kept()).unwrap();
    mode(&b.kept(), 0o500);
    b.at(2, 9);
    b.data.remove_attachment(a.id);
    b.save();
    b.ask(Job::RetryFolder);
    mode(&b.kept(), 0o700);
    b.reopen(None);
    // The copy can't be written (a folder that refuses), the receipts folder can.
    let hist = b.kept().parent().unwrap().to_owned();
    mode(&hist, 0o500);
    b.at(3, 9);
    b.data.bills.last_mut().unwrap().note = "day 3".into();
    assert!(b.try_save().is_some());
    mode(&hist, 0o700);
    b.edit_on(4);
    b.edit_on(5);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let src = "Home/2027-01-02 090000/Home.json";
    let here = brings(&TempDir::new("s5-a").0, &history::backups_dir(b.root()).join(src), None);
    let there = brings(&TempDir::new("s5-b").0, &out.0.join(src), None);
    assert_eq!((here, there), (4, 4));
}

#[test]
fn every_change_of_password_looks_after_a_removed_receipt_in_the_folder() {
    let mut b = Bench::new("s6");
    let a = b.data.attachments().next().unwrap().1.clone();
    std::fs::create_dir_all(b.kept()).unwrap();
    mode(&b.kept(), 0o500);
    b.at(2, 9);
    b.data.remove_attachment(a.id);
    b.save();
    mode(&b.kept(), 0o700);
    b.reopen(None);
    b.at(3, 9);
    b.password(None, Some("one")).unwrap();
    let src = b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    assert_eq!(brings(&TempDir::new("s6-a").0, &src, None), 4);
    b.ask(Job::RemoveReadable { name: "Home".into() });
    assert!(b.readable().is_empty(), "{:?}", b.readable());
    let (gone, e) = (b.data.attachments().next().unwrap().1.clone(), b.kept());
    b.edit_on(4);
    mode(&e, 0o500);
    b.data.remove_attachment(gone.id);
    b.save();
    mode(&e, 0o700);
    b.reopen(Some("one"));
    b.at(5, 9);
    b.password(Some("one"), Some("two")).unwrap();
    assert!(b.readable().is_empty(), "{:?}", b.readable());
    b.at(6, 9);
    b.password(Some("two"), None).unwrap();
    let held = walk(&b.kept());
    assert!(holds_readable(&b.kept()).is_empty(), "{held:?}");
    assert_eq!(brings(&TempDir::new("s6-b").0, &b.kept().parent().unwrap().join("2027-01-04 090000/Home.json"), Some("one")), 3);
    b.check(2);
}
