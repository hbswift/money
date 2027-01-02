//! In a book with a password nothing Money does leaves a readable receipt, in any place it
//! writes, and no backup loses one for it.

use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

pub(super) fn holds_readable(dir: &Path) -> Vec<PathBuf> {
    walk(dir).into_iter().filter(|p| std::fs::read(p).is_ok_and(|b| b.windows(MARK.len()).any(|w| w == MARK))).collect()
}

/// A protected book whose first receipt was away when its password was set, and is back.
pub(super) fn returned(tag: &str) -> Bench {
    let mut b = Bench::new(tag);
    let (file, away) = (b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap()), b.root().join("away"));
    std::fs::rename(&file, &away).unwrap();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    std::fs::rename(&away, &file).unwrap();
    b
}

pub(super) fn protect(b: &mut Bench) {
    let Some(Reply::ReceiptsProtected { result: Ok(r), .. }) = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) }).into_iter().next() else { panic!("not protected") };
    b.data.refile(&r.changes);
}

/// How many of the receipts in the book file `source` an import under `password` brings along.
pub(super) fn brings(root: &Path, source: &Path, password: Option<&str>) -> usize {
    let (_, path, d, ..) = folder::import_with(root, "Brought", source, password).unwrap();
    d.attachments().filter(|(_, a)| receipts::read(&receipts::dir_of(&path), a).is_ok()).count()
}

#[test]
fn a_returned_receipt_reaches_neither_the_history_nor_the_extra_folder_readable() {
    let mut b = returned("rz-returned");
    let out = TempDir::new("rz-returned-extra");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.at(2, 9);
    protect(&mut b);
    b.ask(Job::RetryFolder);
    assert_eq!((b.readable(), holds_readable(&out.0)), (vec![], vec![]));
    b.ask(Job::RemoveReadable { name: "Home".into() });
    // The backup of the book as it was, which lists the readable file, has all four, here and
    // on another Mac.
    let source = b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    assert_eq!(brings(b.root(), &source, Some("one")), 4);
    let other = TempDir::new("rz-returned-other");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-02 090000/Home.json"), Some("one")), 4);
}

#[test]
fn an_exported_copy_of_a_protected_book_holds_nothing_readable() {
    let b = returned("rz-export");
    let out = TempDir::new("rz-export-to");
    let dest = out.0.join("Copy.json");
    for _ in 0..2 {
        let replies = b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest: dest.clone() });
        assert!(matches!(&replies[0], Reply::Exported { result: Ok(0), .. }), "{replies:?}");
    }
    assert_eq!((holds_readable(&out.0), files_in(&receipts::dir_of(&dest))), (vec![], 4));
    // As an export and as a book with its folder put in Books by hand.
    let other = TempDir::new("rz-export-other");
    assert_eq!(brings(&other.0, &dest, Some("one")), 4);
    let (d, _) = folder::read_with(&dest, folder::Access::Password("one")).unwrap();
    assert!(d.attachments().all(|(_, a)| receipts::read(&receipts::dir_of(&dest), a).is_ok()));
    // The file's own bytes, as a newer Money's book is copied.
    let raw = out.0.join("Raw.json");
    b.ask(Job::ExportRaw { book: "Home".into(), dest: raw.clone() });
    assert_eq!(holds_readable(&out.0), Vec::<PathBuf>::new());
    assert_eq!(brings(&other.0, &raw, Some("one")), 4);
}

#[test]
fn nothing_is_exported_through_a_link() {
    let b = Bench::new("rz-link");
    let (dest, elsewhere) = (b.root().join("Copy.json"), b.root().join("elsewhere"));
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, receipts::dir_of(&dest)).unwrap();
    let replies = b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest });
    assert!(matches!(&replies[0], Reply::Exported { result: Err(_), .. }));
    assert_eq!(files_in(&elsewhere), 0);
}

#[test]
fn a_receipt_removed_and_then_put_back_in_the_same_session_doesnt_stay_readable() {
    let mut b = Bench::new("rz-same-session");
    let a = b.data.attachments().next().unwrap().1.clone();
    let (file, away) = (b.live().join(a.stored_name().unwrap()), b.root().join("away"));
    std::fs::rename(&file, &away).unwrap();
    b.data.remove_attachment(a.id);
    b.save();
    std::fs::rename(&away, &file).unwrap();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    assert_eq!(b.readable(), Vec::<String>::new());
}

#[test]
fn readable_backups_are_never_said_to_be_gone_while_one_is_left() {
    let mut b = Bench::new("rz-closed");
    b.edit_on(2);
    b.password(None, Some("one")).unwrap();
    mode(&b.kept(), 0o000);
    let replies = b.ask(Job::RemoveReadable { name: "Home".into() });
    mode(&b.kept(), 0o700);
    assert!(matches!(&replies[0], Reply::ReadableBackups { count: None, .. }), "{:?}", replies[0]);
    // A copy that can't be removed keeps its receipts, and both are said.
    let copy = b.kept().parent().unwrap().join("2027-01-02 090000");
    mode(&copy, 0o500);
    let replies = b.ask(Job::RemoveReadable { name: "Home".into() });
    mode(&copy, 0o700);
    assert!(matches!(&replies[0], Reply::ReadableRemoved { removed: Left { copies: 1, receipts: 0 }, failed: Left { copies: 1, receipts: 4 }, .. }), "{:?}", replies[0]);
    assert_eq!(brings(b.root(), &copy.join("Home.json"), None), 4);
}

#[test]
fn removing_readable_receipts_leaves_an_encrypted_backup_what_it_lists() {
    // Readable in the history from before the password, gone from the folder when it was set,
    // and listed by the encrypted backups since.
    let mut b = Bench::new("rz-listed-by-both");
    b.edit_on(2);
    std::fs::remove_file(b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap())).unwrap();
    b.password(None, Some("one")).unwrap();
    b.edit_on(3);
    b.edit_on(4);
    b.ask(Job::RemoveReadable { name: "Home".into() });
    assert_eq!(b.readable(), Vec::<String>::new());
    assert_eq!(brings(b.root(), &b.kept().parent().unwrap().join("2027-01-03 090000/Home.json"), Some("one")), 4);
}

#[test]
fn a_receipt_the_history_takes_late_goes_to_the_extra_folder_too() {
    let mut b = Bench::new("rz-late");
    let out = TempDir::new("rz-late-extra");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let a = b.data.attachments().next().unwrap().1.clone();
    let (file, away) = (b.live().join(a.stored_name().unwrap()), b.root().join("away"));
    std::fs::rename(&file, &away).unwrap();
    b.edit_on(2);
    std::fs::rename(&away, &file).unwrap();
    b.data.remove_attachment(a.id);
    b.save();
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rz-late-other");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-02 090000/Home.json"), None), 4);
}

#[test]
fn a_delete_cut_short_never_leaves_a_book_without_its_receipts() {
    for fails in [false, true] {
        let mut b = Bench::new(&format!("rz-trash-{fails}"));
        if fails {
            // The folder can't go: the book comes back.
            std::fs::write(b.root().join("Books/.keep-folders"), "").unwrap();
            let replies = b.ask(Job::Trash { name: "Home".into() });
            assert!(replies.iter().any(|r| matches!(r, Reply::Trashed { result: Err(_), .. })), "{replies:?}");
            b.check(4);
            b.save();
            continue;
        }
        // Stopped between the two: the book is in the Trash and its folder where it was.
        trash_of(b.root()).put(&book_path(b.root(), "Home"), b.vault.log()).unwrap();
        crate::books::migrate::startup(b.root(), None);
        assert_eq!(receipts::stored_in(&b.live()).len(), 4);
        std::fs::rename(b.root().join("Trash/Home.json"), book_path(b.root(), "Home")).unwrap();
        b.reopen(None);
        b.check(4);
    }
}

#[test]
fn a_copy_cut_short_in_the_history_is_swept_whatever_its_number() {
    let b = Bench::new("rz-sweep");
    let dir = history::backups_dir(b.root()).join("Home/Receipts");
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["", " 2"] {
        std::fs::write(dir.join(format!(".{}.pdf{n}.999-1.tmp", "a".repeat(32))), MARK).unwrap();
    }
    history::sweep_temps(b.root());
    assert_eq!(files_in(&dir), 0);
}

#[test]
fn a_moment_when_the_history_cant_be_read_forgets_nothing_that_waits_for_the_extra_folder() {
    let mut b = Bench::new("rz-waiting");
    let out = TempDir::new("rz-waiting-extra");
    let extra = out.0.join("Drive");
    std::fs::create_dir(&extra).unwrap();
    b.ask(Job::SetFolder { path: Some(extra.clone()) });
    std::fs::rename(&extra, out.0.join("away")).unwrap();
    b.edit_on(2);
    mode(&b.kept(), 0o000);
    b.ask(Job::RetryFolder);
    mode(&b.kept(), 0o700);
    std::fs::rename(out.0.join("away"), &extra).unwrap();
    b.ask(Job::RetryFolder);
    assert_eq!(receipts::stored_in(&extra.join("Home/Receipts")).len(), 4);
}

#[test]
fn a_returned_receipt_isnt_left_readable_in_a_deleted_books_history_while_the_catalog_is_away() {
    let mut b = Bench::new("rz-outage");
    b.edit_on(2);
    b.ask(Job::Trash { name: "Home".into() });
    b.data.bills.iter_mut().for_each(|x| x.files.clear());
    b.at(3, 9);
    b.ask(Job::Create { name: "Home".into(), data: Box::new(b.data.clone()), password: None });
    b.attach(b.bills[0], 10);
    b.save();
    let name = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    let away = b.root().join("away");
    std::fs::rename(b.live().join(&name), &away).unwrap();
    b.at(4, 9);
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    std::fs::rename(&away, b.live().join(&name)).unwrap();
    let catalog = history::backups_dir(b.root()).join("catalog.json");
    mode(&catalog, 0o000);
    b.at(5, 9);
    protect(&mut b);
    mode(&catalog, 0o600);
    let left = |b: &Bench| b.readable().into_iter().filter(|p| p.contains(&name)).collect::<Vec<_>>();
    assert_eq!(left(&b), [format!("Books/Home Receipts/{name}")], "not knowing what the history needs, it stays for now");
    b.edit_on(6);
    assert_eq!(left(&b), Vec::<String>::new(), "the next save takes it");
    b.check(1);
}

fn is_listed_and_there(b: &Bench) -> (usize, usize) {
    (b.data.attachments().count(), b.data.attachments().filter(|(_, a)| receipts::read(&b.live(), a).is_ok()).count())
}

#[test]
fn another_disk_or_a_tidied_extra_folder_gets_every_receipt_its_next_backup_lists() {
    for how in ["another disk", "tidied", "cut short"] {
        let mut b = Bench::new(&format!("rz-swapped-{}", &how[..3]));
        let out = TempDir::new(&format!("rz-swapped-{}-extra", &how[..3]));
        let extra = out.0.join("Backup");
        std::fs::create_dir(&extra).unwrap();
        b.ask(Job::SetFolder { path: Some(extra.clone()) });
        b.edit_on(2);
        b.ask(Job::RetryFolder);
        match how {
            "another disk" => {
                std::fs::rename(&extra, out.0.join("disk A")).unwrap();
                std::fs::create_dir(&extra).unwrap();
            }
            "tidied" => std::fs::remove_dir_all(extra.join("Home/Receipts")).unwrap(),
            _ => walk(&extra.join("Home/Receipts")).iter().for_each(|p| std::fs::write(p, b"%P").unwrap()),
        }
        b.attach(b.bills[3], 5);
        b.edit_on(3);
        b.edit_on(4);
        b.ask(Job::RetryFolder);
        b.ask(Job::RetryFolder);
        let other = TempDir::new("rz-swapped-other");
        assert_eq!(brings(&other.0, &extra.join("Home/2027-01-04 090000/Home.json"), None), 5, "{how}");
        let count = files_in(&extra.join("Home/Receipts"));
        b.edit_on(5);
        b.ask(Job::RetryFolder);
        assert_eq!(files_in(&extra.join("Home/Receipts")), count, "{how}: and each once");
    }
}

#[test]
fn a_receipt_held_since_before_the_password_reaches_the_extra_folder_encrypted() {
    let mut b = Bench::new("rz-held-before");
    let out = TempDir::new("rz-held-before-extra");
    b.edit_on(2);
    std::fs::remove_file(b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap())).unwrap();
    b.at(3, 9);
    b.password(None, Some("one")).unwrap();
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(4);
    b.edit_on(5);
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    assert_eq!(holds_readable(&out.0), Vec::<PathBuf>::new());
    let other = TempDir::new("rz-held-before-other");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-05 090000/Home.json"), Some("one")), 4);
    // The readable backup that was kept has it still.
    assert_eq!(brings(b.root(), &b.kept().parent().unwrap().join("2027-01-02 090000/Home.json"), None), 4);
}

#[test]
fn a_folder_put_back_from_before_the_password_brings_its_receipts_back() {
    for damaged in [false, true] {
        let mut b = Bench::new(&format!("rz-put-back-{damaged}"));
        let old: Vec<(String, Vec<u8>)> = receipts::stored_in(&b.live()).into_iter().map(|n| (n.clone(), std::fs::read(b.live().join(&n)).unwrap())).collect();
        b.password(None, Some("one")).unwrap();
        b.ask(Job::RemoveReadable { name: "Home".into() });
        for p in walk(&b.live()) {
            if damaged { std::fs::write(&p, b"cut").unwrap() } else { std::fs::remove_file(&p).unwrap() }
        }
        std::fs::create_dir_all(b.live()).unwrap();
        for (n, bytes) in &old {
            std::fs::write(b.live().join(n), bytes).unwrap();
        }
        protect(&mut b);
        assert_eq!(is_listed_and_there(&b), (4, 4));
        b.check(4);
        assert_eq!(b.readable(), Vec::<String>::new());
        assert_eq!(receipts::stored_in(&b.live()).len(), 4);
    }
}

#[test]
fn readable_receipts_of_an_earlier_copy_are_said_and_a_differing_file_blocks_nothing() {
    let mut b = Bench::new("rz-again");
    let out = TempDir::new("rz-again-to");
    let dest = out.0.join("Home.json");
    let export = |b: &Bench| match b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest: dest.clone() }).into_iter().next() {
        Some(Reply::Exported { result: Ok(missing), readable, .. }) => (missing, readable),
        r => panic!("{r:?}"),
    };
    assert_eq!(export(&b), (0, 0));
    // One in the export's folder is damaged: the next goes beside it, and comes back.
    std::fs::write(&walk(&receipts::dir_of(&dest))[0], b"%PDF").unwrap();
    assert_eq!(export(&b), (0, 0));
    let other = TempDir::new("rz-again-other");
    assert_eq!(brings(&other.0, &dest, None), 4);
    b.password(None, Some("one")).unwrap();
    assert_eq!(export(&b), (0, 5), "nothing there is removed, and it is said");
}

#[test]
fn an_extra_folder_chosen_after_the_password_gets_nothing_readable() {
    let mut b = Bench::new("rw-plain-extra");
    b.edit_on(2);
    let file = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    std::fs::remove_file(b.live().join(&file)).unwrap();
    b.password(None, Some("one")).unwrap();
    // Keep the readable local backups. Only now choose an extra folder.
    let out = TempDir::new("rw-cloud");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(3);
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rw-destination");
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-03 090000/Home.json"), Some("one")), 4);
    assert!(holds_readable(&out.0).is_empty(), "{:?}", holds_readable(&out.0));
}

#[test]
fn what_waits_for_a_disk_follows_its_receipt_into_its_twin() {
    let mut b = Bench::new("rw-offline");
    b.edit_on(2);
    let file = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    std::fs::remove_file(b.live().join(&file)).unwrap();
    b.password(None, Some("one")).unwrap();
    let out = TempDir::new("rw-offline-out");
    let drive = out.0.join("Drive");
    std::fs::create_dir(&drive).unwrap();
    b.ask(Job::SetFolder { path: Some(drive.clone()) });
    std::fs::remove_dir(&drive).unwrap();
    b.edit_on(3);
    b.password(Some("one"), Some("two")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    std::fs::create_dir(&drive).unwrap();
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rw-fresh-mac");
    assert_eq!(brings(&other.0, &drive.join("Home/2027-01-03 090000/Home.json"), Some("one")), 4);
}

#[test]
fn a_receipt_taken_as_its_book_is_deleted_goes_to_the_extra_folder_too() {
    let mut b = Bench::new("rw-late-delete");
    let out = TempDir::new("rw-late-drive");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let file = b.live().join(b.data.attachments().next().unwrap().1.stored_name().unwrap());
    let away = b.root().join("away");
    std::fs::rename(&file, &away).unwrap();
    b.edit_on(2);
    std::fs::rename(&away, &file).unwrap();
    b.ask(Job::Trash { name: "Home".into() });
    b.ask(Job::RetryFolder);
    let other = TempDir::new("rw-restore");
    assert_eq!(brings(b.root(), &b.kept().parent().unwrap().join("2027-01-02 090000/Home.json"), None), 4);
    assert_eq!(brings(&other.0, &out.0.join("Home/2027-01-02 090000/Home.json"), None), 4);
}

#[test]
fn a_history_copy_damaged_without_changing_size_isnt_what_the_next_backup_gets() {
    let mut b = Bench::new("rw-history-damage");
    std::fs::create_dir_all(b.kept()).unwrap();
    std::fs::write(b.kept().join(".no-links"), "").unwrap();
    b.edit_on(2);
    let a = b.data.attachments().next().unwrap().1.clone();
    std::fs::write(b.kept().join(a.stored_name().unwrap()), vec![0; a.size as usize]).unwrap();
    b.check(4);
    b.edit_on(3);
    std::fs::remove_dir_all(b.live()).unwrap();
    let source = b.kept().parent().unwrap().join("2027-01-03 090000/Home.json");
    assert_eq!(brings(b.root(), &source, None), 4);
}

#[test]
fn a_link_in_the_folders_place_loses_nothing_of_where_it_leads() {
    let mut b = Bench::new("rw-note");
    std::fs::rename(b.live(), b.root().join("away")).unwrap();
    let other = TempDir::new("rw-unrelated");
    let note = other.0.join(".changing.json");
    std::fs::write(&note, "another folder's file").unwrap();
    std::os::unix::fs::symlink(&other.0, b.live()).unwrap();
    b.password(None, Some("one")).unwrap();
    assert!(note.exists());
}

#[test]
fn nothing_is_copied_through_a_link_in_the_extra_folder() {
    let mut b = Bench::new("rw-link-extra");
    let out = TempDir::new("rw-link-out");
    let other = TempDir::new("rw-link-elsewhere");
    std::fs::create_dir(out.0.join("Home")).unwrap();
    std::os::unix::fs::symlink(&other.0, out.0.join("Home/Receipts")).unwrap();
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    assert!(holds_readable(&other.0).is_empty());
}

#[test]
fn a_receipt_attached_and_removed_around_a_failed_save_leaves_the_folder() {
    let mut b = Bench::new("rw-unsaved");
    b.attach(b.bills[3], 9);
    let a = b.data.bill(b.bills[3]).unwrap().files[0].clone();
    let path = b.live().join(a.stored_name().unwrap());
    let refuse = b.root().join("Books/Home.json.tmp");
    std::fs::create_dir(&refuse).unwrap();
    assert!(b.try_save().is_some());
    b.data.remove_attachment(a.id);
    std::fs::remove_dir(&refuse).unwrap();
    b.save();
    let report = b.password(None, Some("one")).unwrap();
    assert_eq!(report.left, 0);
    b.ask(Job::RemoveReadable { name: "Home".into() });
    b.check(4);
    assert_ne!(std::fs::read(path).ok().as_deref(), Some(pdf(9).as_ref()));
}

#[test]
fn a_book_left_with_a_returned_receipt_still_readable_is_left_encrypted() {
    for leaves in ["locked", "another made", "another opened", "quit"] {
        let mut b = returned(&format!("rz-left-{}", leaves.len()));
        if leaves == "locked" {
            b.ask(Job::Lock { name: "Home".into() });
        } else if leaves == "quit" {
            b.store = None;
        } else if leaves == "another made" {
            b.ask(Job::Create { name: "Cabin".into(), data: Box::new(Data::new_file()), password: None });
        } else {
            folder::create(b.root(), "Cabin", &Data::new_file()).unwrap();
            b.ask(Job::Open { name: "Cabin".into() });
        }
        assert_eq!(b.readable(), Vec::<String>::new(), "{leaves}");
        let (d, _) = folder::read_with(&book_path(b.root(), "Home"), folder::Access::Password("one")).unwrap();
        assert_eq!(d.attachments().filter(|(_, a)| a.key.is_some() && receipts::read(&b.live(), a).is_ok()).count(), 4, "{leaves}");
    }
}

#[test]
fn a_book_that_wouldnt_open_leaves_the_one_on_screen_as_the_app_has_it() {
    let mut b = returned("rz-wont-open");
    std::fs::write(book_path(b.root(), "Broken"), b"not a book").unwrap();
    let replies = b.ask(Job::Open { name: "Broken".into() });
    assert!(replies.iter().any(|r| matches!(r, Reply::Opened { result: Err(_), .. })), "{replies:?}");
    // The app is still in Home, with what it had, and goes on saving.
    b.edit_on(2);
    b.check(4);
}
