//! What must never lose a receipt or leave a readable one behind, however things went wrong
//! before: a save that failed halfway, a history Money can't read, files put back by hand.

use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn nth(b: &Bench, i: usize) -> Attachment {
    b.data.attachments().nth(i).unwrap().1.clone()
}

fn stored(a: &Attachment) -> String {
    a.stored_name().unwrap()
}

/// Every copy in the book's history, restored on its own: how many of its receipts come back.
fn restored(b: &Bench) -> Vec<(usize, usize)> {
    let day = b.store.as_ref().unwrap().vault().now();
    let today = { use chrono::TimeZone as _; chrono::Local.timestamp_opt(day as i64, 0).unwrap().date_naive() };
    let copies = history::list(b.root(), today).books.into_iter().flat_map(|h| h.copies).map(|c| c.path).collect::<Vec<_>>();
    copies.iter().map(|source| {
        let (_, path, d, ..) = folder::import_with(b.root(), "Restored", source, None).unwrap();
        let back = d.attachments().filter(|(_, a)| receipts::read(&receipts::dir_of(&path), a).is_ok()).count();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir_all(receipts::dir_of(&path)).ok();
        (d.attachments().count(), back)
    }).collect()
}

/// [`restored`] for the encrypted copies, under `password`.
fn restored_with(b: &Bench, password: &str) -> Vec<(usize, usize)> {
    let copies: Vec<PathBuf> = history::list(b.root(), chrono::NaiveDate::from_ymd_opt(2027, 1, 9).unwrap()).books.into_iter().flat_map(|h| h.copies).filter(|c| c.encrypted).map(|c| c.path).collect();
    copies.iter().map(|source| {
        let (_, path, d, ..) = folder::import_with(b.root(), "Restored", source, Some(password)).unwrap();
        let back = d.attachments().filter(|(_, a)| receipts::read(&receipts::dir_of(&path), a).is_ok()).count();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir_all(receipts::dir_of(&path)).ok();
        (d.attachments().count(), back)
    }).collect()
}

/// Puts a file where the history's receipts folder is, so that it can take none.
fn block_history(b: &Bench) {
    std::fs::remove_dir_all(b.kept()).ok();
    std::fs::write(b.kept(), "in the way").unwrap();
}

#[test]
fn a_receipt_put_back_with_an_older_book_is_kept_for_the_backups_that_list_it_again() {
    let mut b = Bench::new("rs-relisted");
    b.edit_on(2);
    let path = book_path(b.root(), "Home");
    let (old, a) = (std::fs::read(&path).unwrap(), nth(&b, 0));
    let bytes = std::fs::read(b.live().join(stored(&a))).unwrap();
    b.data.remove_attachment(a.id);
    b.edit_on(3);
    assert!(!b.live().join(stored(&a)).exists());
    b.store = None;
    std::fs::write(&path, &old).unwrap();
    std::fs::write(b.live().join(stored(&a)), &bytes).unwrap();
    b.reopen(None);
    b.edit_on(4);
    b.edit_on(5);
    assert!(b.kept().join(stored(&a)).exists(), "a backup from day 5 lists it, so it isn't due to go");
}

#[test]
fn a_save_that_failed_with_the_new_book_in_place_keeps_the_files_that_book_lists() {
    for encrypted in [false, true] {
        let mut b = Bench::new(&format!("rs-stuck-{encrypted}"));
        if encrypted {
            b.password(None, Some("one")).unwrap();
        }
        // The exchange happened, and neither the check after it nor putting the old one back did.
        let stuck = b.root().join("Books/.stuck-exchange");
        std::fs::write(&stuck, "").unwrap();
        let result = if encrypted { b.password(Some("one"), None) } else { b.password(None, Some("one")) };
        assert!(matches!(result, Err(Some(_))));
        std::fs::remove_file(&stuck).unwrap();
        let access = if encrypted { folder::Access::None } else { folder::Access::Password("one") };
        let (d, _) = folder::read_with(&book_path(b.root(), "Home"), access).expect("the new book is in place");
        let found = |b: &Bench| d.attachments().filter(|(_, a)| receipts::read(&b.live(), a).is_ok()).count();
        assert_eq!(found(&b), 4);
        b.reopen((!encrypted).then_some("one"));
        assert_eq!(found(&b), 4);
        assert_eq!(receipts::stored_in(&b.live()).len(), 4, "the next start takes the old ones away");
    }
}

#[test]
fn a_book_that_cant_be_read_isnt_taken_to_list_nothing() {
    let mut b = Bench::new("rs-unread");
    b.edit_on(2);
    b.reopen(None);
    let (path, name) = (book_path(b.root(), "Home"), stored(&nth(&b, 0)));
    b.store = None;
    b.store = Some(Store::with_vault(b.root().to_owned(), trash_of(b.root()), b.vault.clone()));
    mode(&path, 0o000);
    b.ask(Job::DropReceipts { book: "Home".into(), files: vec![name.clone()] });
    mode(&path, 0o600);
    assert!(b.live().join(&name).exists());
    b.edit_on(3);
    b.check(4);
    assert!(crate::backups::receipts::held(b.kept().parent().unwrap()).iter().all(|h| h.removed.is_none()), "and nothing in the history is due to go");
}

#[test]
fn readable_files_one_password_change_couldnt_remove_go_with_the_next() {
    let mut b = Bench::new("rs-twice");
    b.edit_on(2);
    block_history(&b);
    b.at(3, 9);
    let r = b.password(None, Some("one")).unwrap();
    assert_eq!(r.left, 4, "backups list them and nothing else has them");
    std::fs::remove_file(b.kept()).unwrap();
    b.password(Some("one"), None).unwrap();
    b.check(4);
    b.password(None, Some("two")).unwrap();
    b.check(4);
    assert_eq!(b.readable().iter().filter(|p| p.starts_with("Books/")).count(), 0, "{:?}", b.readable());
    assert!(!b.live().join(".changing.json").exists());
}

#[test]
fn a_receipt_that_was_away_when_its_backup_was_made_is_kept_for_it() {
    for lose_catalog in [false, true] {
        let mut b = Bench::new(&format!("rs-away-{lose_catalog}"));
        let (a, away) = (nth(&b, 2), b.root().join("away"));
        std::fs::rename(b.live().join(stored(&a)), &away).unwrap();
        b.edit_on(2);
        std::fs::rename(&away, b.live().join(stored(&a))).unwrap();
        if lose_catalog {
            std::fs::remove_file(history::backups_dir(b.root()).join("catalog.json")).unwrap();
        }
        b.data.remove_attachment(a.id);
        b.save();
        assert!(!b.live().join(stored(&a)).exists());
        assert!(restored(&b).iter().all(|(listed, back)| listed == back), "{:?}", restored(&b));
    }
}

#[test]
fn a_history_money_cant_read_isnt_an_empty_one() {
    let mut b = Bench::new("rs-closed");
    let (a, away) = (nth(&b, 2), b.root().join("away"));
    std::fs::rename(b.live().join(stored(&a)), &away).unwrap();
    b.edit_on(2);
    std::fs::rename(&away, b.live().join(stored(&a))).unwrap();
    let book = b.kept().parent().unwrap().to_owned();
    mode(&book, 0o000);
    b.data.remove_attachment(a.id);
    b.try_save();
    mode(&book, 0o700);
    b.try_save();
    assert!(restored(&b).iter().all(|(listed, back)| listed == back), "{:?}", restored(&b));
    // One copy's folder closed: what it lists doesn't go with what is left.
    let mut b = Bench::new("rs-closed-copy");
    b.edit_on(2);
    b.at(3, 9);
    b.data.delete_bill(b.bills[1]);
    b.save();
    b.edit_on(4);
    let book = b.kept().parent().unwrap().to_owned();
    let copies: Vec<PathBuf> = ["2027-01-02 090000", "2027-01-03 090000"].map(|n| book.join(n)).into();
    copies.iter().for_each(|c| mode(c, 0o000));
    b.ask(Job::Backups);
    copies.iter().for_each(|c| mode(c, 0o700));
    assert!(restored(&b).iter().all(|(listed, back)| listed == back), "{:?}", restored(&b));
}

#[test]
fn a_good_file_isnt_dropped_for_a_damaged_one_in_the_history() {
    let mut b = Bench::new("rs-damaged");
    let a = nth(&b, 2);
    let (path, good) = (b.live().join(stored(&a)), std::fs::read(b.live().join(stored(&a))).unwrap());
    std::fs::write(&path, &good[..5]).unwrap();
    b.edit_on(2);
    // Put back from somewhere else: another file under the same name.
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, &good).unwrap();
    b.data.remove_attachment(a.id);
    b.save();
    assert!(!path.exists());
    assert_eq!(restored(&b), [(4, 4), (0, 0)]);
}

#[test]
fn a_readable_file_no_bill_lists_doesnt_outlive_setting_a_password() {
    let mut b = Bench::new("rs-orphan");
    b.edit_on(2);
    // Written, and then Money stopped before the book that lists it was saved.
    b.ask(Job::AddReceipts { book: "Home".into(), request: 1, files: vec![(pdf(8), FileKind::Pdf)] });
    b.reopen(None);
    assert_eq!(receipts::stored_in(&b.live()).len(), 5);
    b.at(3, 9);
    b.password(None, Some("one")).unwrap();
    b.check(4);
    assert_eq!(b.readable().iter().filter(|p| p.starts_with("Books/")).count(), 0, "{:?}", b.readable());
    b.ask(Job::RemoveReadable { name: "Home".into() });
    assert_eq!(b.readable(), Vec::<String>::new());
}

#[test]
fn a_receipt_written_while_a_password_was_being_set_isnt_lost_and_is_encrypted_next() {
    let mut b = Bench::new("rs-between");
    b.edit_on(2);
    let before = b.data.clone();
    // Written and not yet listed (its answer is on its way) as the password is set.
    b.attach(b.bills[3], 8);
    let with = b.data.clone();
    b.data = before;
    b.password(None, Some("one")).unwrap();
    let added = with.bill(b.bills[3]).unwrap().files.clone();
    b.data.set_bill_files(b.bills[3], added);
    b.save();
    b.check(5);
    assert!(look(&b).1, "Money sees it is readable");
    let replies = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) });
    let Some(Reply::ReceiptsProtected { result: Ok(r), .. }) = replies.iter().find(|r| matches!(r, Reply::ReceiptsProtected { .. })) else { panic!("{replies:?}") };
    b.data.refile(&r.changes);
    b.check(5);
    assert_eq!(b.readable().iter().filter(|p| p.starts_with("Books/")).count(), 0, "{:?}", b.readable());
}

#[test]
fn a_book_opened_again_after_a_change_outside_money_keeps_what_it_lists_now() {
    let mut b = Bench::new("rs-outside");
    b.edit_on(2);
    let path = book_path(b.root(), "Home");
    let (old, a) = (std::fs::read(&path).unwrap(), nth(&b, 0));
    let bytes = std::fs::read(b.live().join(stored(&a))).unwrap();
    b.data.remove_attachment(a.id);
    b.edit_on(3);
    // While Money runs: an older copy of the book and its file, then the book opened again.
    std::fs::write(&path, &old).unwrap();
    std::fs::write(b.live().join(stored(&a)), &bytes).unwrap();
    let opened = b.ask(Job::Open { name: "Home".into() }).into_iter().find_map(|r| if let Reply::Opened { result: Ok(d), .. } = r { Some(d) } else { None });
    b.data = opened.unwrap();
    b.edit_on(4);
    b.data.remove_attachment(a.id);
    b.save();
    assert!(!b.live().join(stored(&a)).exists(), "removed again, it leaves the folder");
    for day in [5, 20, 33, 34] {
        b.edit_on(day);
    }
    assert!(restored(&b).iter().all(|(listed, back)| listed == back), "{:?}", restored(&b));
}

#[test]
fn files_for_a_book_renamed_meanwhile_go_to_its_folder() {
    let b = Bench::new("rs-renamed");
    b.ask(Job::Rename { from: "Home".into(), to: "Cabin".into() });
    let replies = b.ask(Job::AddReceipts { book: "Home".into(), request: 1, files: vec![(pdf(8), FileKind::Pdf)] });
    assert!(matches!(&replies[0], Reply::ReceiptsAdded { result: Ok(_), .. }));
    assert!(!b.live().exists(), "no folder without a book");
    assert_eq!(receipts::stored_in(&receipts::dir(b.root(), "Cabin")).len(), 5);
    b.ask(Job::Trash { name: "Cabin".into() });
    let replies = b.ask(Job::AddReceipts { book: "Home".into(), request: 2, files: vec![(pdf(8), FileKind::Pdf)] });
    assert!(matches!(&replies[0], Reply::ReceiptsAdded { result: Err(_), .. }), "a deleted book takes none");
    assert!(!b.live().exists() && !receipts::dir(b.root(), "Cabin").exists());
}

/// The book's file as it is, or under `password`.
fn on_disk(b: &Bench, password: Option<&str>) -> Data {
    folder::read_with(&book_path(b.root(), "Home"), password.map_or(folder::Access::None, folder::Access::Password)).unwrap().0
}

fn found(b: &Bench, d: &Data) -> usize {
    d.attachments().filter(|(_, a)| receipts::read(&b.live(), a).is_ok()).count()
}

/// How far a change of form gets before Money stops.
const STEPS: [&str; 6] = ["planned", "half written", "written", "noted", "exchanged", "saved since"];

/// A book with four receipts going from one password to another: `one` to `one` is a readable
/// receipt that came back to a protected book. Stopped at `step`; nothing has started again.
fn stopped(tag: &str, from: Option<&str>, to: Option<&str>, step: &str) -> Bench {
    let mut b = Bench::new(tag);
    if from.is_some() {
        let (a, away) = (nth(&b, 0), b.root().join("away"));
        if to.is_some() {
            std::fs::rename(b.live().join(stored(&a)), &away).unwrap();
        }
        b.password(None, from).unwrap();
        b.ask(Job::RemoveReadable { name: "Home".into() });
        b.store = None;
        if to.is_some() {
            std::fs::rename(&away, b.live().join(stored(&a))).unwrap();
        }
    }
    b.store = None;
    let (path, current) = (book_path(b.root(), "Home"), on_disk(&b, from));
    let change = receipt_change::prepare(&path, &current, to.is_some(), &current.stored_files(), &BTreeSet::new()).unwrap();
    let old = std::fs::read(&path).unwrap();
    let mut next = current.clone();
    next.refile(&change.refiled);
    let lock = to.map(|p| Lock::with_cost(p, crate::books::crypt::Cost::TEST).unwrap());
    let new = folder::file_bytes(&next, lock.as_ref()).unwrap();
    let written: Vec<String> = next.stored_files().difference(&current.stored_files()).cloned().collect();
    assert!(!written.is_empty());
    match step {
        "planned" => written.iter().for_each(|n| std::fs::remove_file(b.live().join(n)).unwrap()),
        "half written" => written.iter().skip(1).for_each(|n| std::fs::remove_file(b.live().join(n)).unwrap()),
        "written" => {}
        "noted" => change.note(&old, &new).unwrap(),
        _ => {
            change.note(&old, &new).unwrap();
            std::fs::write(&path, &new).unwrap();
        }
    }
    if step == "saved since" {
        next.bills.last_mut().unwrap().note = "later".into();
        std::fs::write(&path, folder::file_bytes(&next, lock.as_ref()).unwrap()).unwrap();
    }
    b
}

#[test]
fn a_crash_at_any_step_leaves_a_book_whose_files_are_all_there_and_none_readable_that_shouldnt_be() {
    for (from, to) in [(None, Some("one")), (Some("one"), None), (Some("one"), Some("one"))] {
        for step in STEPS {
            let case = format!("{from:?} to {to:?}, {step}");
            let mut b = stopped(&format!("rs-crash-{}-{}-{}", from.is_some(), to.is_some(), step.replace(' ', "-")), from, to, step);
            let now = if matches!(step, "exchanged" | "saved since") { to } else { from };
            crate::books::migrate::startup(b.root(), None);
            let d = on_disk(&b, now);
            assert_eq!((d.attachments().count(), found(&b, &d)), (4, 4), "{case}: every listed file is there");
            // Saved since under a password, only the opened book can tell which files go.
            let tells = step != "saved since" || to.is_none();
            let listed = d.stored_files();
            if tells {
                assert_eq!(receipts::stored_in(&b.live()).into_iter().collect::<BTreeSet<_>>(), listed, "{case}: and nothing else");
                assert!(!b.live().join(".changing.json").exists(), "{case}");
            }
            b.reopen(now);
            b.check(4);
            assert_eq!(receipts::stored_in(&b.live()).into_iter().collect::<BTreeSet<_>>(), listed, "{case}: opened, nothing else is left");
            if now.is_some() && !(from == to && now == from && step != "exchanged" && step != "saved since") {
                assert_eq!(b.readable().iter().filter(|p| p.starts_with("Books/")).count(), 0, "{case}");
            }
        }
    }
}

#[test]
fn a_book_file_the_note_doesnt_know_loses_nothing_until_it_is_opened() {
    for (from, to) in [(None, Some("one")), (Some("one"), None), (Some("one"), Some("one"))] {
        let b = stopped(&format!("rs-stranger-{}-{}", from.is_some(), to.is_some()), from, to, "noted");
        let before = receipts::stored_in(&b.live()).len();
        // Another file of the book's put there by hand, under a password Money hasn't got.
        let d = on_disk(&b, from);
        let lock = Lock::with_cost("other", crate::books::crypt::Cost::TEST).unwrap();
        std::fs::write(book_path(b.root(), "Home"), folder::file_bytes(&d, Some(&lock)).unwrap()).unwrap();
        crate::books::migrate::startup(b.root(), None);
        assert_eq!(receipts::stored_in(&b.live()).len(), before, "{from:?} to {to:?}");
        assert_eq!(found(&b, &d), 4);
    }
}

#[test]
fn a_returned_receipt_no_bill_lists_any_more_doesnt_stay_readable() {
    let mut b = Bench::new("rs-returned-unlisted");
    let (a, away) = (nth(&b, 0), b.root().join("away"));
    std::fs::rename(b.live().join(stored(&a)), &away).unwrap();
    b.password(None, Some("one")).unwrap();
    b.ask(Job::RemoveReadable { name: "Home".into() });
    b.data.remove_attachment(a.id);
    b.edit_on(2);
    std::fs::rename(&away, b.live().join(stored(&a))).unwrap();
    assert!(look(&b).1, "Money sees it");
    let book = std::fs::read(book_path(b.root(), "Home")).unwrap();
    b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) });
    assert!(!look(&b).1);
    b.check(3);
    assert_eq!(std::fs::read(book_path(b.root(), "Home")).unwrap(), book, "the book itself isn't written for it");
    assert_eq!(b.readable(), Vec::<String>::new(), "nowhere");
    assert_eq!(restored_with(&b, "one"), [(4, 4)], "and the backup that lists it has it");
}

#[test]
fn a_file_an_older_book_put_back_while_money_runs_lists_isnt_taken_for_a_stray() {
    let mut b = Bench::new("rs-older-beside");
    let (a, path) = (nth(&b, 0), book_path(b.root(), "Home"));
    let (away, bytes) = (b.root().join("away"), std::fs::read(b.live().join(stored(&a))).unwrap());
    std::fs::rename(b.live().join(stored(&a)), &away).unwrap();
    b.password(None, Some("one")).unwrap();
    let older = std::fs::read(&path).unwrap();
    b.data.remove_attachment(a.id);
    b.save();
    std::fs::write(&path, &older).unwrap();
    std::fs::write(b.live().join(stored(&a)), &bytes).unwrap();
    let replies = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) });
    assert!(matches!(&replies[0], Reply::ReceiptsProtected { result: Err(_), .. }), "{replies:?}");
    assert!(b.live().join(stored(&a)).exists());
}

#[test]
fn a_repaired_receipt_goes_beside_the_damaged_one_as_the_next_backup_is_made() {
    for links in [true, false] {
        let mut b = Bench::new(&format!("rs-repaired-{links}"));
        if !links {
            b.edit_on(2);
            std::fs::write(b.kept().join(".no-links"), "").unwrap();
            for h in crate::backups::receipts::held(b.kept().parent().unwrap()) {
                std::fs::remove_file(h.path).unwrap();
            }
        }
        let path = b.live().join(stored(&nth(&b, 2)));
        let good = std::fs::read(&path).unwrap();
        std::fs::write(&path, &good[..5]).unwrap();
        b.edit_on(3);
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, &good).unwrap();
        b.edit_on(4);
        b.edit_on(5);
        assert_eq!(files_in(&b.kept()), 5 + usize::from(!links), "one beside the other, once");
        std::fs::remove_dir_all(b.live()).unwrap();
        assert_eq!(restored(&b)[0], (4, 4));
    }
}

#[test]
fn a_repaired_receipt_of_the_same_size_is_told_from_the_damaged_one_however_it_was_put_there() {
    for how in ["renamed over", "by way of the trash", "the same again"] {
        let mut b = Bench::new(&format!("rs-same-size-{}", how.len()));
        let (path, tmp, trash) = (b.live().join(stored(&nth(&b, 2))), b.root().join("good"), b.root().join("old"));
        let good = std::fs::read(&path).unwrap();
        let mut bad = good.clone();
        *bad.last_mut().unwrap() ^= 1;
        if how != "the same again" {
            std::fs::write(&path, &bad).unwrap();
        }
        b.edit_on(2);
        std::fs::write(&tmp, &good).unwrap();
        if how == "by way of the trash" {
            std::fs::rename(&path, &trash).unwrap();
        }
        std::fs::rename(&tmp, &path).unwrap();
        std::fs::remove_file(&trash).ok();
        b.edit_on(3);
        b.edit_on(4);
        assert_eq!(files_in(&b.kept()), if how == "the same again" { 4 } else { 5 }, "{how}");
        std::fs::remove_dir_all(b.live()).unwrap();
        assert_eq!(restored(&b)[0], (4, 4), "{how}");
    }
}

#[test]
fn a_second_change_that_fails_doesnt_forget_what_the_first_left() {
    let mut b = Bench::new("rs-undone");
    b.edit_on(2);
    block_history(&b);
    b.at(3, 9);
    assert_eq!(b.password(None, Some("one")).unwrap().left, 4);
    let refuse = b.root().join("Books/Home.json.tmp");
    std::fs::create_dir(&refuse).unwrap();
    assert!(b.password(Some("one"), None).is_err());
    std::fs::remove_dir(&refuse).unwrap();
    std::fs::remove_file(b.kept()).unwrap();
    b.store = None;
    crate::books::migrate::startup(b.root(), None);
    assert_eq!(b.readable().iter().filter(|p| p.starts_with("Books/")).count(), 0, "gone at the start, still locked");
    b.reopen(Some("one"));
    b.check(4);
}

#[test]
fn what_is_asked_of_a_book_renamed_meanwhile_is_answered_from_its_folder() {
    let b = Bench::new("rs-renamed-read");
    let a = Box::new(nth(&b, 0));
    b.ask(Job::Rename { from: "Home".into(), to: "Cabin".into() });
    assert!(matches!(&b.ask(Job::ReadReceipt { book: "Home".into(), file: a.clone() })[0], Reply::ReceiptRead { result: Ok(_), .. }));
    let dest = b.root().join("copy.pdf");
    assert!(matches!(&b.ask(Job::SaveReceipt { book: "Home".into(), from: ReceiptSource::Book(a), dest })[0], Reply::ReceiptSaved { result: Ok(()), .. }));
}

#[test]
fn a_pipe_chosen_for_a_bill_holds_nothing_up() {
    let b = Bench::new("rs-pipe");
    let pipe = b.root().join("pipe.pdf");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let Some(Reply::FilesRead { files, .. }) = b.ask(Job::ReadFiles { request: 1, paths: vec![pipe] }).into_iter().next() else { panic!("no answer") };
    assert_eq!(files[0].result.as_ref().map(|p| p.kind), Err(&Refused::Unreadable));
    // And one in a receipt's place isn't taken for its contents.
    let mut b = Bench::new("rs-pipe-stored");
    let path = b.live().join(stored(&nth(&b, 0)));
    std::fs::remove_file(&path).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
    assert!(matches!(b.password(None, Some("one")), Err(Some(_))));
    assert!(path.exists() && b.data.attachments().all(|(_, a)| a.key.is_none()));
}
