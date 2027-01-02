//! Permissions that go and come back, names nobody gave on purpose, and many changes in a row:
//! what each leaves of the receipts here, in the history, in the extra folder and the Trash.

use super::sealed::{brings, holds_readable, protect, returned};
use super::*;
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt as _;

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_folder_money_cant_look_into_isnt_an_empty_one_to_a_delete() {
    let b = returned("rh-dir");
    mode(&b.live(), 0o300);
    let result = b.ask(Job::Trash { name: "Home".into() });
    let moved = b.root().join("Trash/Home Receipts");
    let dir = if moved.exists() { moved } else { b.live() }; mode(&dir, 0o700);
    assert!(holds_readable(&b.root().join("Trash")).is_empty(), "{result:?}");
}

#[test]
fn a_book_money_cant_read_isnt_taken_for_one_without_a_password() {
    let mut b = returned("rh-book");
    let file = holds_readable(&b.live()).pop().unwrap();
    let away = b.root().join("away");
    std::fs::rename(&file, &away).unwrap();
    let out = TempDir::new("rh-disk");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(2);
    b.ask(Job::Create { name:"Cabin".into(),data:Box::new(Data::new_file()),password:None });
    std::fs::rename(&away, &file).unwrap();
    mode(&book_path(b.root(),"Home"), 0);
    b.ask(Job::Trash { name: "Home".into() });
    b.ask(Job::RetryFolder);
    assert_eq!((holds_readable(&b.kept()),holds_readable(&out.0),holds_readable(&b.root().join("Trash"))), (vec![],vec![],vec![]));
}

#[test]
fn a_second_removal_counts_even_when_the_file_never_came_back() {
    let mut b = Bench::new("rh-relist");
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
    b.data.remove_attachment(a.id);
    b.save();
    let source = b.kept().parent().unwrap().join("2027-01-20 090000/Home.json");
    assert_eq!(brings(&TempDir::new("rh-before").0, &source, None), 4);
    b.edit_on(75);
    assert_eq!(brings(&TempDir::new("rh-after").0, &source, None), 4);
}

#[test]
fn an_export_leaves_a_file_of_its_own_beside_a_link() {
    let b = Bench::new("rh-link");
    let out = TempDir::new("rh-link-exp");
    let dest = out.0.join("Copy.json");
    let to = receipts::dir_of(&dest);
    std::fs::create_dir(&to).unwrap();
    let n = b.data.attachments().next().unwrap().1.stored_name().unwrap();
    std::os::unix::fs::symlink(b.live().join(&n), to.join(&n)).unwrap();
    let replies = b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest: dest.clone() });
    assert!(matches!(replies[0], Reply::Exported { result: Ok(0), .. }));
    assert_eq!(brings(&TempDir::new("rh-receive").0, &dest, None), 4);
}

#[test]
fn a_file_called_encrypted_that_cant_be_looked_at_isnt_kept_as_one() {
    let mut b = Bench::new("rh-denied");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, pdf(1)).unwrap();
    let out=TempDir::new("rh-denied-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    mode(&file, 0);
    b.edit_on(2);
    mode(&file, 0o600);
    protect(&mut b);
    b.check(4);
    b.ask(Job::RemoveReadable { name: "Home".into() });
    b.ask(Job::RetryFolder);
    assert_eq!((b.readable(),holds_readable(&out.0)),(vec![],vec![]));
}

#[test]
fn a_refused_password_leaves_a_duplicate_where_its_book_finds_it() {
    let mut b = Bench::new("rh-renamed");
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    let odd = file.with_file_name(format!("{} copy.pdf",a.file));
    std::fs::rename(file,&odd).unwrap();
    let src=book_path(b.root(),"Home");
    assert_eq!(brings(&TempDir::new("rh-odd1").0,&src,None),4);
    std::fs::write(b.live().join(".room"),"0").unwrap();
    assert!(b.password(None,Some("one")).is_err());
    assert_eq!(brings(&TempDir::new("rh-odd2").0,&src,None),4);
}

#[test]
fn a_receipt_put_back_as_finders_duplicate_is_still_its_backups() {
    let mut b = returned("rh-odd-return");
    let a = b.data.attachments().next().unwrap().1.clone();
    let file = b.live().join(a.stored_name().unwrap());
    let odd = file.with_file_name(format!("{} copy.pdf", a.file));
    std::fs::rename(file, &odd).unwrap();
    b.edit_on(2);
    let src = b.kept().parent().unwrap().join("2027-01-02 090000/Home.json");
    assert_eq!(brings(b.root(), &src, Some("one")), 4);
    protect(&mut b);
    b.check(4);
    assert_eq!(brings(b.root(), &src, Some("one")), 4);
}

#[test]
fn a_duplicate_of_a_readable_file_called_encrypted_is_seen() {
    let mut b = Bench::new("rh-enc-copy");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let a = b.data.attachments().next().unwrap().1.clone();
    std::fs::write(b.live().join(format!("{} copy.enc",a.file)), pdf(1)).unwrap();
    b.ask(Job::Trash { name: "Home".into() });
    assert!(holds_readable(&b.root().join("Trash")).is_empty());
}

#[test]
fn an_encrypted_copys_folder_gets_no_readable_receipt_of_a_deleted_book() {
    let mut b = Bench::new("rh-unlisted");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    let out = TempDir::new("rh-unlisted-disk");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    b.edit_on(2);
    b.password(Some("one"), None).unwrap();
    b.ask(Job::Trash { name: "Home".into() });
    b.ask(Job::RetryFolder);
    let copies:Vec<_> = walk(&out.0).into_iter().filter(|p| p.extension().is_some_and(|e| e=="json")).collect();
    assert_eq!(copies.len(),1);
    assert!(folder::is_encrypted(&copies[0]));
    assert_eq!(holds_readable(&out.0), Vec::<PathBuf>::new());
}

#[test]
fn many_changes_in_a_row_lose_nothing_here_or_in_the_extra_folder() {
    let mut b = Bench::new("rh-sequence");
    let other = TempDir::new("rh-clean");
    let out = TempDir::new("rh-offline");
    let dest = out.0.join("extra");
    std::fs::create_dir_all(&dest).unwrap();
    b.ask(Job::SetFolder { path: Some(dest.clone()) });
    let mut seed = 59127_u64;
    let mut cache = HashMap::<Vec<u8>, Data>::new();
    let mut pass = None;
    for i in 0..45 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let n = (seed >> 32) as usize;
        let day = 3 + (i * 3 / 2) as i64 - if n % 7 == 2 { 2 } else { 0 };
        b.at(day, 9);
        let count = b.data.attachments().count();
        let a = b.data.attachments().nth(n % count).unwrap().1.clone();
        let file = b.live().join(a.stored_name().unwrap());
        match n % 10 {
            0|1 => { b.attach(b.bills[n % 4], 100+i); b.save(); }
            2 if count > 1 => { b.data.remove_attachment(a.id); b.save(); }
            3 => b.reopen(pass),
            4|5 => {
                let next = match pass { None => Some("one"), Some("one") => Some("two"), _ => None };
                b.password(pass, next).unwrap();
                pass = next;
                if pass.is_some() { b.ask(Job::RemoveReadable { name:"Home".into() }); }
            }
            6 => {
                let away = b.root().join("away");
                std::fs::rename(&file,&away).unwrap();
                b.edit_on(day);
                std::fs::rename(away,file).unwrap();
            }
            7 => {
                let away = out.0.join("away");
                std::fs::rename(&dest, &away).unwrap();
                b.edit_on(day);
                std::fs::rename(away, &dest).unwrap();
            }
            8 => {
                std::fs::create_dir_all(b.kept()).unwrap();
                std::fs::write(b.kept().join(".no-links"),"").unwrap();
            }
            _ => b.ask(Job::Backups).clear()
        }
        b.edit_on(day);
        b.ask(Job::RetryFolder);
        b.ask(Job::RetryFolder);
        b.check(b.data.attachments().count());
        if pass.is_some() { assert!(b.readable().is_empty(), "step {i} {:?}",b.readable()); }
        for dir in [history::backups_dir(b.root()),dest.clone()] {
            for p in walk(&dir).into_iter().filter(|p| p.ends_with("Home.json")) {
                let bytes = std::fs::read(&p).unwrap();
                let d = cache.entry(bytes).or_insert_with(|| {
                    [folder::Access::None,folder::Access::Password("one"),folder::Access::Password("two")].into_iter().find_map(|a| folder::read_with(&p,a).ok().map(|r|r.0)).unwrap()
                });
                let found=receipts::Found::near(&other.0,&p);
                for (_,a) in d.attachments() {
                    assert!(found.read(a).is_some(), "step {i} action {} backup {p:?} missing {:?}", n%10, a.stored_name());
                }
            }
        }
    }
}

#[test]
fn another_password_encrypts_a_returned_receipt_and_rewrites_no_other() {
    let mut b = returned("rh-change");
    let before: BTreeSet<String> = receipts::stored_in(&b.live()).into_iter().filter(|n| n.ends_with(".enc")).collect();
    b.password(Some("one"), Some("two")).unwrap();
    b.check(4);
    assert_eq!(b.readable(), Vec::<String>::new());
    assert!(before.len() == 3 && before.iter().all(|n| b.live().join(n).exists()));
}

#[test]
fn a_crash_while_a_stray_is_taken_away_is_finished_at_the_next_start() {
    let mut b = Bench::new("rh-stray-crash");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    b.store = None;
    std::fs::write(b.live().join(format!("{}.pdf", "a".repeat(32))), &*pdf(77)).unwrap();
    let listed = b.data.stored_files();
    receipt_change::prepare(&book_path(b.root(), "Home"), &b.data, true, &listed, &BTreeSet::new()).unwrap();
    crate::books::migrate::startup(b.root(), None);
    assert_eq!(b.readable(), Vec::<String>::new(), "still locked");
    b.reopen(Some("one"));
    b.check(4);
}

#[test]
fn a_link_that_leads_nowhere_in_the_extra_folder_is_written_beside() {
    let mut b = Bench::new("rh-dangling");
    let out = TempDir::new("rh-dangling-out");
    b.ask(Job::SetFolder { path: Some(out.0.clone()) });
    let there = out.0.join("Home/Receipts");
    std::fs::create_dir_all(&there).unwrap();
    std::os::unix::fs::symlink("/nonexistent/target", there.join(b.data.attachments().next().unwrap().1.stored_name().unwrap())).unwrap();
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    assert_eq!(brings(&TempDir::new("rh-dangling-other").0, &out.0.join("Home/2027-01-02 090000/Home.json"), None), 4);
}
