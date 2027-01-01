//! Receipts through a book's whole life, with the real store over a temp folder: kept,
//! protected, backed up, restored, and never lost or left readable.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;
use crate::backups::history::{self, Catalog};
use crate::backups::readable::Left;
use crate::books::crypt::Secret;
use crate::books::folder::book_path;
use crate::books::trash::Trash;
use crate::books::vault::Vault;
use crate::model::attachments::{FileKind, Refiled};
use crate::model::attachments::{Attachment, tests::example};
use crate::model::{AttachmentId, BillId};
use crate::store::Store;
use crate::testutil::{TempDir, trash_of};

/// What every made-up receipt holds: found on disk only where a receipt is readable.
const MARK: &[u8] = b"secret-receipt";

fn pdf(n: usize) -> Arc<[u8]> {
    [b"%PDF-1.4 ".as_slice(), MARK, format!(" {n}").as_bytes()].concat().into()
}

/// A store over a folder of its own, with a clock the test moves.
struct Bench {
    dir: TempDir,
    store: Option<Store>,
    vault: Vault,
    data: Data,
    bills: Vec<BillId>,
}

impl Bench {
    /// The issue's example saved as Home: four files on three of four bills, attached on
    /// January 1, 2027 at 9:00.
    fn new(tag: &str) -> Bench {
        Bench::with(tag, trash_of)
    }

    fn with(tag: &str, trash: impl FnOnce(&Path) -> Trash) -> Bench {
        let dir = TempDir::new(tag);
        let (mut data, bills) = example();
        data.bills.iter_mut().for_each(|b| b.files.clear());
        let vault = Vault::scripted(false);
        let store = Store::with_vault(dir.0.clone(), trash(&dir.0), vault.clone());
        let mut b = Bench { dir, store: Some(store), vault, data, bills };
        b.at(1, 9);
        b.ask(Job::Create { name: "Home".into(), data: Box::new(b.data.clone()), password: None });
        for (i, bill) in [(1, 0), (2, 0), (3, 1), (4, 2)] {
            b.attach(b.bills[bill], i);
        }
        b.save();
        b
    }

    fn root(&self) -> &Path {
        &self.dir.0
    }

    /// The `day` of January 2027 (or later), at `hour`.
    fn at(&self, day: i64, hour: i64) {
        use chrono::TimeZone as _;
        let t = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap() + chrono::Duration::hours((day - 1) * 24 + hour);
        self.vault.set_now(chrono::Local.from_local_datetime(&t).earliest().unwrap().timestamp() as u64);
    }

    fn ask(&self, job: Job) -> Vec<Reply> {
        let store = self.store.as_ref().unwrap();
        store.run(job);
        let mut got = Vec::new();
        let until = Instant::now() + Duration::from_secs(20);
        while store.busy() && Instant::now() < until {
            got.extend(store.take_replies());
            std::thread::sleep(Duration::from_millis(1));
        }
        got
    }

    /// Writes a file and lists it on `bill`, as the bill form does; the book isn't saved yet.
    fn attach(&mut self, bill: BillId, n: usize) {
        let bytes = pdf(n);
        let replies = self.ask(Job::AddReceipts { book: "Home".into(), request: 1, files: vec![(bytes.clone(), FileKind::Pdf)] });
        let Some(Reply::ReceiptsAdded { result: Ok(stored), .. }) = replies.into_iter().next() else { panic!("not written") };
        let mut files = self.data.bill(bill).unwrap().files.clone();
        files.push(Attachment {
            id: AttachmentId(0),
            name: format!("Receipt {n}.pdf"),
            kind: FileKind::Pdf,
            size: bytes.len() as u64,
            added: crate::model::demo::today(),
            sha256: receipts::checksum(&bytes),
            file: stored[0].file.clone(),
            key: stored[0].key.clone(),
        });
        self.data.set_bill_files(bill, files);
    }

    fn try_save(&self) -> Option<String> {
        let store = self.store.as_ref().unwrap();
        store.save(book_path(self.root(), "Home"), self.data.clone());
        store.flush(Duration::from_secs(10));
        store.error()
    }

    fn save(&self) {
        assert_eq!(self.try_save(), None);
    }

    /// A save on another day, so that the version before it is kept.
    fn edit_on(&mut self, day: i64) {
        self.at(day, 9);
        self.data.bills.last_mut().unwrap().note = format!("day {day}");
        self.save();
    }

    fn password(&mut self, current: Option<&str>, new: Option<&str>) -> Result<Refile, Option<String>> {
        let job = Job::SetPassword { name: "Home".into(), data: Box::new(self.data.clone()), current: current.map(Secret::new), new: new.map(Secret::new) };
        for r in self.ask(job) {
            if let Reply::PasswordSet { result, .. } = r {
                return result.map(|(_, r)| {
                    self.data.refile(&r.changes);
                    r
                });
            }
        }
        panic!("no answer")
    }

    fn live(&self) -> PathBuf {
        receipts::dir(self.root(), "Home")
    }

    fn kept(&self) -> PathBuf {
        history::backups_dir(self.root()).join("Home").join("Receipts")
    }

    /// The book as it is on disk, and that every receipt it lists can be read.
    fn check(&self, n: usize) -> Data {
        let keys = self.store.as_ref().map(|s| s.timers.clone()).unwrap_or_default();
        let d = folder::read_keyed(&book_path(self.root(), "Home"), &keys).unwrap();
        let found = d.attachments().filter(|(_, a)| receipts::read(&self.live(), a).is_ok()).count();
        assert_eq!((d.attachments().count(), found), (n, n), "every receipt is there");
        d
    }

    /// Quits and opens the book again.
    fn reopen(&mut self, password: Option<&str>) {
        self.store = None;
        crate::books::migrate::startup(self.root(), None);
        self.store = Some(Store::with_vault(self.root().to_owned(), trash_of(self.root()), self.vault.clone()));
        let job = match password {
            Some(p) => Job::Unlock { name: "Home".into(), password: Secret::new(p) },
            None => Job::Open { name: "Home".into() },
        };
        let opened = self.ask(job).into_iter().find_map(|r| if let Reply::Opened { result: Ok(d), .. } = r { Some(d) } else { None });
        self.data = opened.expect("the book opens");
    }

    /// Every file under the data folder that holds a receipt's readable bytes.
    fn readable(&self) -> Vec<String> {
        walk(self.root()).into_iter().filter(|p| std::fs::read(p).is_ok_and(|b| b.windows(MARK.len()).any(|w| w == MARK))).map(|p| p.strip_prefix(self.root()).unwrap().display().to_string()).collect()
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
        if e.file_type().is_ok_and(|t| t.is_dir()) { all.extend(walk(&e.path())) } else { all.push(e.path()) }
    }
    all
}

fn files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.count())
}

// ---- A plain book ----

#[test]
fn receipts_are_beside_the_book_under_names_of_their_own_and_survive_a_restart() {
    let mut b = Bench::new("rc-plain");
    assert_eq!(b.live(), b.root().join("Books/Home Receipts"));
    assert_eq!((receipts::stored_in(&b.live()).len(), files_in(&b.live())), (4, 4), "no temp file is left");
    assert!(!walk(b.root()).iter().any(|p| p.to_string_lossy().contains("Receipt 1")), "the person's name for it is only in the book");
    b.check(4);
    b.reopen(None);
    assert_eq!(b.data.bill(b.bills[0]).unwrap().files.len(), 2);
    b.check(4);
    assert_eq!(folder::names(b.root()), ["Home"], "the folder is no book");
    // A file of any kind comes back as it was.
    let a = b.data.attachments().next().unwrap().1.clone();
    let Some(Reply::ReceiptRead { result: Ok(bytes), .. }) = b.ask(Job::ReadReceipt { book: "Home".into(), file: Box::new(a) }).into_iter().next() else { panic!() };
    assert_eq!(bytes, pdf(1));
}

#[test]
fn a_file_goes_only_after_the_book_without_it_is_saved() {
    let mut b = Bench::new("rc-remove");
    let bill = b.bills[1];
    b.data.delete_bill(bill);
    // The save is refused: the book on disk still lists the file, so it stays.
    std::fs::create_dir(b.root().join("Books/Home.json.tmp")).unwrap();
    assert!(b.try_save().is_some());
    assert_eq!(receipts::stored_in(&b.live()).len(), 4);
    std::fs::remove_dir(b.root().join("Books/Home.json.tmp")).unwrap();
    b.save();
    b.check(3);
    assert_eq!(receipts::stored_in(&b.live()).len(), 3);
    assert_eq!(files_in(&b.kept()), 0, "no backup lists it, so nothing else keeps it");
    // The last one takes the folder with it.
    b.data.bills.iter_mut().for_each(|x| x.files.clear());
    b.save();
    assert!(!b.live().exists());
}

#[test]
fn a_refused_write_leaves_nothing_behind_and_says_why() {
    let b = Bench::new("rc-full");
    std::fs::write(b.live().join(".room"), "1").unwrap();
    let add = || b.ask(Job::AddReceipts { book: "Home".into(), request: 7, files: vec![(pdf(8), FileKind::Pdf), (pdf(9), FileKind::Pdf)] });
    match &add()[0] {
        Reply::ReceiptsAdded { request: 7, result: Err(why) } => assert!(why.contains("enough space"), "{why}"),
        r => panic!("{r:?}"),
    }
    assert_eq!(receipts::stored_in(&b.live()).len(), 4, "the one that fitted went too");
    std::fs::remove_file(b.live().join(".room")).unwrap();
    // A file, or a link, where the folder would be.
    std::fs::rename(b.live(), b.root().join("away")).unwrap();
    std::os::unix::fs::symlink(b.root().join("away"), b.live()).unwrap();
    assert!(matches!(&add()[0], Reply::ReceiptsAdded { result: Err(_), .. }));
    assert_eq!(receipts::stored_in(&b.root().join("away")).len(), 4, "nothing was written through the link");
}

#[test]
fn what_is_chosen_is_read_and_refused_in_plain_words() {
    let b = Bench::new("rc-pick");
    let at = |name: &str, bytes: &[u8]| {
        let p = b.root().join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    let paths = vec![at("a.pdf", &pdf(1)), at("b.pdf", b"\x89PNG\r\n\x1a\nx"), at("c.pdf", b""), at("d.txt", b"hello"), b.root().join("gone.pdf"), b.root().join("Books")];
    let big = at("big.pdf", b"%PDF-1.4");
    std::fs::File::options().write(true).open(&big).unwrap().set_len(MAX_BYTES + 1).unwrap();
    let Some(Reply::FilesRead { files, .. }) = b.ask(Job::ReadFiles { request: 1, paths: [paths, vec![big]].concat() }).into_iter().next() else { panic!() };
    let what: Vec<Result<FileKind, Refused>> = files.iter().map(|f| f.result.as_ref().map(|p| p.kind).map_err(|e| *e)).collect();
    assert_eq!(what, [Ok(FileKind::Pdf), Ok(FileKind::Png), Err(Refused::Empty), Err(Refused::WrongType), Err(Refused::Unreadable), Err(Refused::WrongType), Err(Refused::TooLarge)]);
}

// ---- Missing and damaged files ----

fn look(b: &Bench) -> (std::collections::HashMap<String, Lost>, bool) {
    let files = b.data.attachments().filter_map(|(_, a)| Some((a.stored_name()?, a.stored_size()))).collect();
    match b.ask(Job::LookReceipts { book: "Home".into(), files }).into_iter().next() {
        Some(Reply::ReceiptsLooked { lost, readable, .. }) => (lost, readable),
        r => panic!("{r:?}"),
    }
}

#[test]
fn every_way_a_file_can_be_missing_is_told_apart_and_the_book_goes_on() {
    let mut b = Bench::new("rc-missing");
    assert!(look(&b).0.is_empty());
    let name = |b: &Bench, i: usize| b.data.attachments().nth(i).unwrap().1.stored_name().unwrap();
    let (gone, cut, odd) = (name(&b, 0), name(&b, 1), name(&b, 2));
    std::fs::remove_file(b.live().join(&gone)).unwrap();
    std::fs::write(b.live().join(&cut), b"%PDF").unwrap();
    // The same length, other bytes: only reading it tells.
    let mut other = std::fs::read(b.live().join(&odd)).unwrap();
    *other.last_mut().unwrap() ^= 1;
    std::fs::write(b.live().join(&odd), other).unwrap();
    let (lost, _) = look(&b);
    assert_eq!((lost.len(), lost[&gone], lost[&cut]), (2, Lost::Missing, Lost::Damaged));
    let read = |b: &Bench, i: usize| receipts::read(&b.live(), b.data.attachments().nth(i).unwrap().1);
    assert_eq!((read(&b, 1), read(&b, 2)), (Err(Lost::Damaged), Err(Lost::Damaged)));
    // No folder, an empty one, and one Money may not look in.
    let away = b.root().join("away");
    std::fs::rename(b.live(), &away).unwrap();
    assert!(look(&b).0.values().all(|l| *l == Lost::Missing));
    b.edit_on(1);
    b.reopen(None);
    assert_eq!(b.data.attachments().count(), 4, "no entry is dropped");
    std::fs::create_dir(b.live()).unwrap();
    assert_eq!(look(&b).0.len(), 4);
    b.edit_on(2);
    assert_eq!(b.data.attachments().count(), 4);
    std::fs::remove_dir(b.live()).unwrap();
    std::fs::rename(&away, b.live()).unwrap();
    std::fs::set_permissions(b.live(), std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    let denied = look(&b).0;
    std::fs::set_permissions(b.live(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    assert!(denied.len() == 4 && denied.values().all(|l| *l == Lost::Denied), "{denied:?}");
    assert_eq!(look(&b).0.len(), 2, "put back, they show again");
    // Attaching makes the folder again.
    std::fs::remove_dir_all(b.live()).unwrap();
    b.attach(b.bills[3], 5);
    b.save();
    assert_eq!(look(&b).0.len(), 4);
    assert!(!b.store.as_ref().unwrap().vault().log().recent_text().contains(&gone), "no file's name is logged");
}

// ---- Passwords ----

#[test]
fn a_password_leaves_no_readable_receipt_and_removing_it_brings_them_back() {
    let mut b = Bench::new("rc-password");
    let before = receipts::stored_in(&b.live());
    b.at(2, 9);
    let r = b.password(None, Some("one")).unwrap();
    assert_eq!((r.changes.len(), r.missing, r.left), (4, 0, 0));
    b.check(4);
    assert!(receipts::stored_in(&b.live()).iter().all(|n| n.ends_with(".enc") && !before.contains(n)));
    assert!(!b.live().join(".changing.json").exists());
    // The day's first change was the password's: its readable copy has its receipts with it.
    // (The first day's copy is of the book before it had any.)
    assert!(b.readable().iter().all(|p| p.starts_with("Backups/")), "{:?}", b.readable());
    let count = crate::backups::readable::count(b.root(), "Home", chrono::NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()).unwrap();
    assert_eq!(count, Left { copies: 2, receipts: 4 }, "and both are counted");
    assert!(matches!(b.ask(Job::RemoveReadable { name: "Home".into() })[0], Reply::ReadableRemoved { removed: Left { copies: 2, receipts: 4 }, failed: Left { copies: 0, receipts: 0 }, .. }));
    assert_eq!(b.readable(), Vec::<String>::new(), "nothing readable is left anywhere");
    // More receipts, and another day's backup.
    b.attach(b.bills[3], 5);
    b.edit_on(3);
    b.check(5);
    assert_eq!(b.readable(), Vec::<String>::new());
    // Another password rewrites no file.
    let files = receipts::stored_in(&b.live()).into_iter().collect::<BTreeSet<_>>();
    b.password(Some("one"), Some("two")).unwrap();
    assert_eq!(receipts::stored_in(&b.live()).into_iter().collect::<BTreeSet<_>>(), files);
    b.reopen(Some("two"));
    b.check(5);
    let keys: BTreeSet<String> = b.data.attachments().map(|(_, a)| a.key.clone().unwrap().0).collect();
    assert_eq!(keys.len(), 5, "a key for each file");
    b.password(Some("two"), None).unwrap();
    let d = b.check(5);
    assert!(d.attachments().all(|(_, a)| a.key.is_none()));
    assert_eq!(b.readable().iter().filter(|p| p.starts_with("Books/")).count(), 5);
    let log = b.store.as_ref().unwrap().vault().log().recent_text();
    assert!(!log.contains("Receipt 1") && keys.iter().all(|k| !log.contains(k)), "no name and no key is logged");
}

#[test]
fn a_password_that_cant_be_set_changes_nothing_whatever_step_fails() {
    for (step, encrypted) in [("first", false), ("third", false), ("note", false), ("book", false), ("first", true), ("third", true), ("note", true), ("book", true)] {
        let mut b = Bench::new(&format!("rc-fail-{step}-{encrypted}"));
        if encrypted {
            b.password(None, Some("one")).unwrap();
        }
        let (files, book) = (receipts::stored_in(&b.live()).into_iter().collect::<BTreeSet<_>>(), std::fs::read(book_path(b.root(), "Home")).unwrap());
        match step {
            "first" => std::fs::write(b.live().join(".room"), "0").unwrap(),
            "third" => std::fs::write(b.live().join(".room"), "2").unwrap(),
            "note" => std::fs::create_dir(b.live().join(".changing.json")).unwrap(),
            _ => std::fs::create_dir(b.root().join("Books/Home.json.tmp")).unwrap(),
        }
        let result = if encrypted { b.password(Some("one"), None) } else { b.password(None, Some("one")) };
        assert!(matches!(result, Err(Some(_))), "{step} {encrypted}");
        assert_eq!(std::fs::read(book_path(b.root(), "Home")).unwrap(), book, "{step}: the book is as it was");
        assert_eq!(receipts::stored_in(&b.live()).into_iter().collect::<BTreeSet<_>>(), files, "{step}: and so is its folder");
        b.check(4);
    }
}

/// Stops a password change after `steps` of its steps, as a crash would, and starts again.
fn crash(b: &mut Bench, sealing: bool, steps: usize) -> Data {
    let (path, dir, now) = (book_path(b.root(), "Home"), b.live(), crate::model::demo::today().naive().and_hms_opt(9, 0, 0).unwrap());
    let current = folder::read_keyed(&path, &b.store.as_ref().unwrap().timers).unwrap();
    b.store = None;
    let change = receipt_change::prepare(&dir, &current, sealing).unwrap();
    if steps > 0 {
        change.note(&dir).unwrap();
    }
    if steps > 1 {
        let mut next = current;
        next.refile(&change.refiled);
        let lock = sealing.then(|| Lock::with_cost("one", crate::books::crypt::Cost::TEST).unwrap());
        folder::write_with(&path, &next, lock.as_ref()).unwrap();
    }
    receipt_change::recover(b.root(), now);
    let access = if sealing == (steps > 1) { folder::Access::Password("one") } else { folder::Access::None };
    folder::read_with(&path, access).unwrap().0
}

#[test]
fn a_crash_at_any_step_leaves_a_book_whose_files_are_all_there_and_none_readable_that_shouldnt_be() {
    for sealing in [true, false] {
        for steps in 0..3 {
            let mut b = Bench::new(&format!("rc-crash-{sealing}-{steps}"));
            if !sealing {
                b.password(None, Some("one")).unwrap();
            }
            let d = crash(&mut b, sealing, steps);
            let found = d.attachments().filter(|(_, a)| receipts::read(&b.live(), a).is_ok()).count();
            assert_eq!(found, 4, "sealing {sealing}, {steps} steps: every listed file is there");
            let encrypted = d.attachments().all(|(_, a)| a.key.is_some());
            assert_eq!(encrypted, sealing == (steps > 1));
            let readable = receipts::stored_in(&b.live()).iter().filter(|n| is_readable_name(n)).count();
            if encrypted && (steps > 0 || sealing) {
                assert_eq!(readable, 0, "sealing {sealing}, {steps} steps: the start took the readable ones away, still locked");
            }
            assert!(!b.live().join(".changing.json").exists());
            // Before the note the new files are on no book's list: harmless, and left.
            assert_eq!(receipts::stored_in(&b.live()).len(), if steps == 0 { 8 } else { 4 });
        }
    }
}

#[test]
fn files_that_are_gone_damaged_or_closed_to_money_when_a_password_is_set() {
    let mut b = Bench::new("rc-odd-password");
    let name = |b: &Bench, i: usize| b.data.attachments().nth(i).unwrap().1.stored_name().unwrap();
    let (gone, cut) = (name(&b, 0), name(&b, 1));
    let (away, bytes) = (b.root().join("away.pdf"), std::fs::read(b.live().join(&gone)).unwrap());
    std::fs::rename(b.live().join(&gone), &away).unwrap();
    std::fs::write(b.live().join(&cut), &bytes[..20]).unwrap();
    let closed = b.live().join(name(&b, 2));
    std::fs::set_permissions(&closed, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    let Err(Some(why)) = b.password(None, Some("one")) else { panic!("a readable file would have stayed") };
    assert!(why.contains("can\u{2019}t be protected"), "{why}");
    std::fs::set_permissions(&closed, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let r = b.password(None, Some("one")).unwrap();
    assert_eq!((r.changes.len(), r.missing), (3, 1));
    b.ask(Job::RemoveReadable { name: "Home".into() });
    std::fs::remove_file(&away).unwrap();
    assert_eq!(b.readable(), Vec::<String>::new(), "the damaged one is encrypted too");
    let (lost, readable) = look(&b);
    assert_eq!((lost.len(), lost[&gone], readable), (2, Lost::Missing, false));
    // The missing one comes back, readable, in a book with a password: it is encrypted then.
    std::fs::write(b.live().join(&gone), &bytes).unwrap();
    assert!(look(&b).1);
    let Some(Reply::ReceiptsProtected { result: Ok(r), .. }) = b.ask(Job::ProtectReceipts { name: "Home".into(), data: Box::new(b.data.clone()) }).into_iter().next() else { panic!() };
    b.data.refile(&r.changes);
    assert!(!look(&b).1);
    assert!(b.readable().iter().all(|p| !p.starts_with("Books/")), "{:?}", b.readable());
    assert!(receipts::read(&b.live(), b.data.attachments().next().unwrap().1).is_ok());
}

#[test]
fn nothing_is_written_for_a_locked_book() {
    let mut b = Bench::new("rc-locked");
    b.password(None, Some("one")).unwrap();
    b.ask(Job::Lock { name: "Home".into() });
    let before = receipts::stored_in(&b.live()).len();
    assert!(matches!(&b.ask(Job::AddReceipts { book: "Home".into(), request: 1, files: vec![(pdf(9), FileKind::Pdf)] })[0], Reply::ReceiptsAdded { result: Err(_), .. }));
    assert_eq!(receipts::stored_in(&b.live()).len(), before);
}

#[test]
fn one_encrypted_file_cant_stand_in_for_another() {
    let mut b = Bench::new("rc-swap");
    b.password(None, Some("one")).unwrap();
    let all: Vec<Attachment> = b.data.attachments().map(|(_, a)| a.clone()).collect();
    std::fs::copy(b.live().join(all[1].stored_name().unwrap()), b.live().join(all[0].stored_name().unwrap())).unwrap();
    assert_eq!(receipts::read(&b.live(), &all[0]), Err(Lost::Damaged));
    b.data.refile(&[Refiled { id: all[0].id, file: all[0].file.clone(), key: all[1].key.clone() }]);
    assert_eq!(receipts::read(&b.live(), b.data.attachment(all[0].id).unwrap().1), Err(Lost::Damaged), "not even under its own key");
}

#[path = "store_receipts_history_tests.rs"]
mod history_tests;
#[path = "store_receipts_trips_tests.rs"]
mod trips;
