//! Receipts that were late for something: a save that failed, a backup already made, a history
//! that refused them once.

use super::sealed::{brings, holds_readable, protect, returned};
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

#[test]
fn the_only_copies_of_receipts_outlive_the_making_of_the_backup_that_lists_them() {
    let mut b = Bench::new("rk-only");
    b.edit_on(2);
    std::fs::remove_dir_all(b.live()).unwrap();
    b.password(None, Some("one")).unwrap();
    // Its copies were moved away by hand; what is left is all there is.
    for e in std::fs::read_dir(b.kept().parent().unwrap()).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name() != "Receipts") {
        std::fs::remove_dir_all(e.path()).unwrap();
    }
    b.edit_on(3);
    let copy = b.kept().parent().unwrap().join("2027-01-03 090000/Home.json");
    assert_eq!(brings(&TempDir::new("rk-only-other").0, &copy, Some("one")), 4);
    assert_eq!(b.readable(), Vec::<String>::new());
}

#[test]
fn a_history_that_cant_be_entered_for_a_moment_forgets_nothing_that_waits() {
    let mut b = returned("rk-entered");
    let file = holds_readable(&b.live()).pop().unwrap();
    let (away, out) = (b.root().join("away"), TempDir::new("rk-entered-out"));
    std::fs::rename(&file, &away).unwrap();
    let (drive, unplugged) = (out.0.join("Drive"), out.0.join("unplugged"));
    std::fs::create_dir(&drive).unwrap();
    b.ask(Job::SetFolder { path: Some(drive.clone()) });
    b.edit_on(3);
    b.ask(Job::RetryFolder);
    std::fs::rename(&drive, &unplugged).unwrap();
    std::fs::rename(&away, &file).unwrap();
    protect(&mut b);
    std::fs::rename(&unplugged, &drive).unwrap();
    let book = b.kept().parent().unwrap().to_owned();
    mode(&book, 0);
    b.ask(Job::RetryFolder);
    mode(&book, 0o700);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    assert_eq!(brings(&TempDir::new("rk-entered-other").0, &drive.join("Home/2027-01-03 090000/Home.json"), Some("one")), 4);
}

#[test]
fn a_kept_file_that_cant_be_looked_at_leaves_the_question_of_readable_backups_open() {
    let mut b = Bench::new("rk-question");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    b.edit_on(2);
    let held = b.kept().join(b.data.attachments().next().unwrap().1.stored_name().unwrap());
    std::fs::remove_file(&held).unwrap();
    std::fs::write(&held, pdf(1)).unwrap();
    mode(&held, 0);
    assert!(matches!(&b.ask(Job::CheckReadable { name: "Home".into() })[0], Reply::ReadableBackups { count: None, .. }));
}

#[test]
fn a_removed_receipt_that_couldnt_be_read_goes_with_a_later_save() {
    let mut b = Bench::new("rk-again");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let out = TempDir::new("rk-again-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    mode(&file, 0);
    b.edit_on(2);
    b.data.remove_attachment(a.id);
    b.save();
    assert!(file.exists(), "a backup lists it and the history couldn't take it");
    mode(&file, 0o600);
    b.edit_on(3);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    assert!(!file.exists());
    let copy = "Home/2027-01-02 090000/Home.json";
    for from in [history::backups_dir(b.root()), out.0.clone()] {
        assert_eq!(brings(&TempDir::new("rk-again-other").0, &from.join(copy), Some("one")), 4, "{}", from.display());
    }
}

#[test]
fn a_refused_delete_leaves_a_duplicate_as_it_was() {
    let b = Bench::new("rk-refused");
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    let duplicate = b.live().join(format!("{} 2.pdf", a.file));
    std::fs::rename(&file, &duplicate).unwrap();
    std::fs::write(&file, b"cut").unwrap();
    std::fs::write(b.root().join("Books/.keep-folders"), "").unwrap();
    b.ask(Job::Trash { name: "Home".into() });
    assert!(duplicate.exists());
    assert_eq!(brings(&TempDir::new("rk-refused-other").0, &book_path(b.root(), "Home"), None), 4);
}

#[test]
fn a_late_receipt_reaches_the_encrypted_copy_outside_though_newer_ones_are_readable() {
    let mut b = Bench::new("rk-outside");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let out = TempDir::new("rk-outside-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(2);
    b.attach(b.bills[3], 77);
    b.save();
    b.at(3, 9);
    mode(&b.kept(), 0o500);
    b.password(Some("one"), None).unwrap();
    mode(&b.kept(), 0o700);
    for day in [4, 5, 6] {
        b.edit_on(day);
        b.ask(Job::RetryFolder);
        b.ask(Job::RetryFolder);
    }
    let copy = "Home/2027-01-03 090000/Home.json";
    for from in [history::backups_dir(b.root()), out.0.clone()] {
        assert_eq!(brings(&TempDir::new("rk-outside-other").0, &from.join(copy), Some("one")), 5, "{}", from.display());
    }
}

#[test]
fn a_backup_keeps_a_receipt_listed_again_though_that_couldnt_be_noted() {
    let mut b = Bench::new("rl-unmark");
    b.edit_on(2);
    let path = book_path(b.root(), "Home");
    let old = std::fs::read(&path).unwrap();
    let a = b.data.attachments().next().unwrap().1.clone();
    b.data.remove_attachment(a.id);
    b.edit_on(3);
    b.store = None;
    std::fs::write(&path, old).unwrap();
    b.reopen(None);
    mode(&b.kept(), 0o500);
    b.edit_on(20);
    mode(&b.kept(), 0o700);
    let source = b.kept().parent().unwrap().join("2027-01-20 090000/Home.json");
    assert_eq!(brings(&TempDir::new("rl-before").0, &source, None), 4);
    b.at(75,9);
    b.ask(Job::Backups);
    assert!(source.exists());
    assert_eq!(brings(&TempDir::new("rl-after").0, &source, None), 4);
}

#[test]
fn removing_readable_backups_keeps_the_only_copy_of_a_listed_receipt() {
    let mut b = Bench::new("rl-only");
    b.edit_on(2);
    let file = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    std::fs::remove_file(b.live().join(&file)).unwrap();
    b.password(None,Some("one")).unwrap();
    let path = book_path(b.root(),"Home");
    let count = || {
        let data = folder::read_with(&path,folder::Access::Password("one")).unwrap().0;
        let found = receipts::Found::near(b.root(), &path);
        data.attachments().filter(|(_,a)|found.read(a).is_some()).count()
    };
    assert_eq!(count(),4);
    b.ask(Job::RemoveReadable{name:"Home".into()});
    assert_eq!(count(),4);
}


#[test]
fn a_duplicate_the_history_cant_take_stays_what_its_backups_find() {
    let mut b = returned("rl-dup");
    let a = b.data.attachments().next().unwrap().1.clone();
    let path = b.live().join(a.stored_name().unwrap());
    std::fs::rename(&path,b.live().join(format!("{} copy.pdf",a.file))).unwrap();
    std::fs::write(&path,b"bad").unwrap();
    b.edit_on(2);
    b.data.remove_attachment(a.id);
    b.save();
    let src=b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    assert_eq!(brings(b.root(),&src,Some("one")),4);
    mode(&b.kept(),0o500);
    let replies = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) });
    assert!(matches!(&replies[0], Reply::ReceiptsProtected { result: Err(why), .. } if why.contains("backups")), "{replies:?}");
    mode(&b.kept(),0o700);
    b.edit_on(3);
    protect(&mut b);
    assert_eq!(brings(b.root(),&src,Some("one")),4);
}

#[test]
fn a_first_password_cut_short_leaves_no_readable_receipt_in_a_new_history() {
    use rustix::fs::{CWD,RenameFlags,renameat_with};
    let b=Bench::new("rl-source");
    let other=TempDir::new("rl-clean");
    let root=&other.0;
    let (_,path,mut d,..)=folder::import_with(root,"Home",&book_path(b.root(),"Home"),None).unwrap();
    let old=std::fs::read(&path).unwrap();
    let files=d.stored_files();
    let change=receipt_change::prepare(&path,&d,true,&files,&BTreeSet::new()).unwrap();
    d.refile(&change.refiled);
    let lock=Lock::with_cost("one",crate::books::crypt::Cost::TEST).unwrap();
    let new=folder::file_bytes(&d,Some(&lock)).unwrap();
    let tmp=write::write_tmp(&path,&new).unwrap();
    let now=chrono::Local::now().naive_local();
    let pending=history::stage(root,"Home",&old,Some(&files),&d,None,now).unwrap().unwrap();
    change.note(&old,&new).unwrap();
    let exchange=tmp.with_extension("exchange");
    std::fs::rename(&tmp,&exchange).unwrap();
    renameat_with(CWD,&exchange,CWD,&path,RenameFlags::EXCHANGE).unwrap();
    std::mem::forget(pending);
    crate::books::migrate::startup(root,None);
    assert_eq!(brings(&TempDir::new("rl-ref").0,&path,Some("one")),4);
    let count=crate::backups::readable::count(root,"Home",now.date()).unwrap();
    assert_eq!(holds_readable(&history::backups_dir(root)),Vec::<PathBuf>::new(),"count={count:?}");
}

#[test]
fn a_receipt_removed_while_the_history_refused_it_reaches_the_extra_disk_after_a_restart() {
    let mut b = Bench::new("rk-restart");
    let out = TempDir::new("rk-restart-out");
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
    b.edit_on(3);
    b.edit_on(4);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let old = "Home/2027-01-02 090000/Home.json";
    assert_eq!(brings(&TempDir::new("rk-here").0, &history::backups_dir(b.root()).join(old), None), 4);
    assert_eq!(brings(&TempDir::new("rk-there").0, &out.0.join(old), None), 4);
}

#[test]
fn a_backup_made_with_the_clock_set_back_gets_its_late_receipt_on_the_extra_disk() {
    let mut b = Bench::new("rk-clock");
    let out = TempDir::new("rk-clock-out");
    b.at(10, 9);
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    let away = b.root().join("away");
    std::fs::rename(&file, &away).unwrap();
    b.edit_on(5);
    b.ask(Job::RetryFolder);
    std::fs::rename(&away, &file).unwrap();
    b.data.remove_attachment(a.id);
    b.save();
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    let old = "Home/2027-01-05 090000/Home.json";
    assert_eq!(brings(&TempDir::new("rk-there").0, &out.0.join(old), None), 4);
}

#[test]
fn a_receipt_attached_by_the_save_a_backup_is_made_for_isnt_marked_as_removed() {
    let mut b = Bench::new("rk-attached");
    b.at(2, 9);
    b.attach(b.bills[3], 99);
    b.save();
    let new = b.data.bill(b.bills[3]).unwrap().files[0].stored_name().unwrap();
    let held = std::fs::read_dir(b.kept()).unwrap().filter_map(Result::ok).map(|f| f.file_name().into_string().unwrap());
    assert_eq!(held.filter(|n| n.starts_with(&new)).collect::<Vec<_>>(), Vec::<String>::new());
}
