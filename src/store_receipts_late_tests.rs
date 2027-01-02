//! Receipts that were late for something: a save that failed, a backup already made, a history
//! that refused them once.

use super::sealed::{brings, returned};
use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_good_duplicate_is_kept_for_the_backups_of_a_deleted_book() {
    let mut b = Bench::new("rk-delete");
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    std::fs::rename(&file, b.live().join(format!("{} copy.pdf",a.file))).unwrap();
    std::fs::write(&file, b"cut").unwrap();
    b.edit_on(2);
    let src = b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    assert_eq!(brings(b.root(), &src, None), 4);
    assert!(b.ask(Job::Trash { name:"Home".into() }).iter().any(|r| matches!(r,Reply::Trashed{result:Ok(_),..})));
    assert_eq!(brings(b.root(), &src, None), 4);
}

#[test]
fn a_good_duplicate_is_kept_for_backups_though_its_bill_is_without_it() {
    let mut b = Bench::new("rk-duplicate-password");
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    std::fs::rename(&file, b.live().join(format!("{} copy.pdf",a.file))).unwrap();
    std::fs::write(&file, b"cut").unwrap();
    b.edit_on(2);
    b.data.remove_attachment(a.id);
    b.save();
    let src = b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    assert_eq!(brings(b.root(), &src, None), 4);
    b.password(None,Some("one")).unwrap();
    assert_eq!(brings(b.root(), &src, None), 4);
}

#[test]
fn a_half_written_receipt_in_the_history_is_no_readable_backup_left() {
    let mut b = Bench::new("rk-history-temp");
    std::fs::create_dir_all(b.kept()).unwrap();
    b.store=None;
    let name=b.data.attachments().next().unwrap().1.stored_name().unwrap();
    let tmp=write::write_tmp(&b.kept().join(name), &pdf(1)).unwrap();
    mode(&b.kept(),0o500);
    b.reopen(None);
    b.at(2, 9);
    mode(&b.kept(),0o700);
    assert!(tmp.exists());
    b.password(None,Some("one")).unwrap();
    b.ask(Job::RemoveReadable {name:"Home".into()});
    assert!(b.readable().is_empty(),"{:?}", b.readable());
}

#[test]
fn an_older_backup_on_the_extra_disk_gets_its_late_receipt_too() {
    let mut b = Bench::new("rk-late");
    let out=TempDir::new("rk-late-out");
    b.ask(Job::SetFolder{path:Some(out.0.clone())});
    let a = b.data.attachments().next().unwrap().1.clone();
    let file=b.live().join(a.stored_name().unwrap());
    let away=b.root().join("away");
    std::fs::rename(&file,&away).unwrap();
    b.edit_on(2);
    b.data.remove_attachment(a.id);
    b.save();
    b.edit_on(3);
    std::fs::rename(&away, &file).unwrap();
    b.ask(Job::Trash {name:"Home".into()});
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let old="Home/2027-01-02 090000/Home.json";
    assert_eq!(brings(&TempDir::new("rk-here").0, &history::backups_dir(b.root()).join(old),None),4);
    assert_eq!(brings(&TempDir::new("rk-there").0, &out.0.join(old),None),4);
}

#[test]
fn a_receipt_not_saved_yet_isnt_taken_for_a_removed_one() {
    let mut b = returned("rk-unsaved");
    b.attach(b.bills[3], 99);
    let new = b.data.bill(b.bills[3]).unwrap().files[0].clone();
    let block = b.root().join("Books/Home.json.tmp");
    std::fs::create_dir(&block).unwrap();
    assert!(b.try_save().is_some());
    assert!(receipts::read(&b.live(), &new).is_ok());
    std::fs::remove_dir(&block).unwrap();
    let s = b.store.as_ref().unwrap();
    assert!(s.flush_quitting(Duration::from_secs(10)).is_err());
    for r in s.take_replies() {
        if let Reply::ReceiptsProtected { result: Ok(r), .. } = r {
            b.data.refile(&r.changes);
        }
    }
    b.save();
    assert!(receipts::Found::near(b.root(), &book_path(b.root(),"Home")).read(&new).is_some());
    b.check(5);
}

#[test]
fn a_receipt_the_history_refused_once_reaches_the_extra_disk() {
    let mut b = Bench::new("rk-denied");
    let out=TempDir::new("rk-denied-out");
    b.ask(Job::SetFolder{path:Some(out.0.clone())});
    std::fs::create_dir_all(b.kept()).unwrap();
    mode(&b.kept(),0o500);
    b.edit_on(2);
    let a = b.data.attachments().next().unwrap().1.clone();
    b.data.remove_attachment(a.id);
    b.save();
    assert!(receipts::read(&b.live(), &a).is_ok());
    mode(&b.kept(),0o700);
    b.edit_on(3);
    b.ask(Job::Trash {name:"Home".into()});
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let old="Home/2027-01-02 090000/Home.json";
    assert_eq!(brings(&TempDir::new("rk-good").0, &history::backups_dir(b.root()).join(old),None),4);
    assert_eq!(brings(&TempDir::new("rk-bad").0, &out.0.join(old),None),4);
}

#[test]
fn an_exported_copy_says_which_receipts_cant_be_opened() {
    let b=Bench::new("rk-export");
    let a=b.data.attachments().next().unwrap().1.clone();
    std::fs::write(b.live().join(a.stored_name().unwrap()),b"cut").unwrap();
    let out=TempDir::new("rk-export-out");
    let dest=out.0.join("Saved.json");
    let replies=b.ask(Job::Export{book:"Home".into(),data:Box::new(b.data.clone()),dest:dest.clone()});
    assert_eq!(brings(&TempDir::new("rk-import").0,&dest,None),3);
    assert!(matches!(replies[0],Reply::Exported{result:Ok(1),..}),"{replies:?}");
}

#[test]
fn a_half_written_readable_receipt_beside_an_encrypted_copy_is_counted() {
    let mut b = Bench::new("rk-export-temp");
    let out = TempDir::new("rk-export-temp-out");
    let dest = out.0.join("Saved.json");
    let a = b.data.attachments().next().unwrap().1.clone();
    let bytes = receipts::read(&b.live(),&a).unwrap();
    let temp = write::write_tmp(&receipts::dir_of(&dest).join(a.stored_name().unwrap()), &bytes).unwrap();
    b.password(None,Some("one")).unwrap();
    let replies = b.ask(Job::Export{book:"Home".into(),data:Box::new(b.data.clone()),dest:dest.clone()});
    assert!(folder::is_encrypted(&dest));
    assert_eq!(std::fs::read(temp).unwrap(), bytes);
    assert!(matches!(replies[0],Reply::Exported{result:Ok(0),readable:1,..}),"{replies:?}");
}
