//! Receipts in the history on this Mac: kept once, for exactly as long as a copy may need them.

use super::*;

#[test]
fn a_removed_receipt_is_kept_exactly_as_long_as_a_backup_may_list_it() {
    for links in [true, false] {
        let mut b = Bench::new(&format!("rc-history-{links}"));
        // Day 2's first change keeps day 1's book, which lists four.
        if !links {
            std::fs::create_dir_all(b.kept()).unwrap();
            std::fs::write(b.kept().join(".no-links"), "").unwrap();
        }
        b.edit_on(2);
        let held = crate::backups::receipts::held(b.kept().parent().unwrap());
        assert_eq!(held.len(), 4, "once each");
        use std::os::unix::fs::MetadataExt as _;
        assert!(held.iter().all(|h| std::fs::metadata(&h.path).unwrap().nlink() == if links { 2 } else { 1 }));
        // Attached and removed the same day, after the day's copy: in no backup at all.
        b.attach(b.bills[3], 9);
        b.save();
        b.data.bills[3].files.clear();
        b.save();
        assert_eq!(crate::backups::receipts::held(b.kept().parent().unwrap()).len(), 4);
        // Day 3: a bill goes, and with it its receipt.
        b.at(3, 9);
        let gone = b.data.bill(b.bills[1]).unwrap().files[0].clone();
        b.data.delete_bill(b.bills[1]);
        b.save();
        assert_eq!(receipts::stored_in(&b.live()).len(), 3);
        // The copy of day 3 lists it. It is there while that copy is, and goes with it.
        let there = |b: &Bench| crate::backups::receipts::held(b.kept().parent().unwrap()).iter().any(|h| h.name == gone.stored_name().unwrap());
        for day in [4, 20, 32] {
            b.edit_on(day);
            assert!(there(&b), "day {day}");
        }
        // Past the daily window the month's latest copy is the one of day 20: none made by
        // day 3 is left, and the receipt goes in the same moment.
        b.edit_on(34);
        let oldest = history::list(b.root(), chrono::NaiveDate::from_ymd_opt(2027, 2, 3).unwrap()).books[0].copies.last().unwrap().at;
        assert_eq!(there(&b), oldest.date() <= chrono::NaiveDate::from_ymd_opt(2027, 1, 3).unwrap(), "oldest copy {oldest}");
        b.edit_on(75);
        b.ask(Job::Backups);
        assert!(!there(&b), "no copy is older than its removal");
        assert_eq!(crate::backups::receipts::held(b.kept().parent().unwrap()).len(), 3, "the others are still listed");
    }
}

#[test]
fn a_clock_set_back_never_drops_a_receipt_a_backup_lists() {
    let mut b = Bench::new("rc-clock");
    b.edit_on(10);
    b.at(3, 9);
    b.data.delete_bill(b.bills[1]);
    b.save();
    b.ask(Job::Backups);
    assert_eq!(crate::backups::receipts::held(b.kept().parent().unwrap()).len(), 4);
}

#[test]
fn a_receipt_the_history_cant_take_stays_in_the_books_folder() {
    let mut b = Bench::new("rc-unheld");
    // A file where the history's receipts folder would be.
    std::fs::create_dir_all(b.kept().parent().unwrap()).unwrap();
    std::fs::write(b.kept(), "in the way").unwrap();
    // (A folder without a copy isn't this book's history yet: give it one first.)
    b.edit_on(2);
    let c = Catalog::load(b.root(), chrono::NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()).unwrap();
    let folder = history::backups_dir(b.root()).join(&c.live("Home").unwrap().folder).join("Receipts");
    if !folder.is_file() {
        // The book took a folder of its own; block that one and keep another copy.
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::write(&folder, "in the way").unwrap();
        b.edit_on(3);
    }
    b.data.delete_bill(b.bills[1]);
    b.save();
    assert_eq!(receipts::stored_in(&b.live()).len(), 4, "a backup lists it and nothing else has it");
    std::fs::remove_file(&folder).unwrap();
    b.edit_on(4);
    b.check(3);
}

#[test]
fn an_old_backup_restores_its_receipts_even_with_the_folder_gone() {
    let mut b = Bench::new("rc-restore");
    b.edit_on(2);
    b.at(3, 9);
    b.data.delete_bill(b.bills[1]);
    b.save();
    b.password(None, Some("one")).unwrap();
    std::fs::remove_dir_all(b.live()).unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
    let source = history::list(b.root(), day).books[0].copies[0].path.clone();
    let Some(Reply::Inspected { result: Ok(p), .. }) = b.ask(Job::Inspect { source: source.clone(), password: None }).into_iter().next() else { panic!() };
    assert_eq!((p.summary.receipts, p.receipts_found), (4, 4), "the deleted bill's too");
    let Some(Reply::Created { name, result: Ok(d) }) = b.ask(Job::Import { name: "Home".into(), source, password: None, expect: None }).into_iter().next() else { panic!() };
    assert_eq!(name, "Home 2");
    let dir = receipts::dir(b.root(), "Home 2");
    assert!(d.attachments().all(|(_, a)| receipts::read(&dir, a).is_ok()));
    let kept: BTreeSet<String> = crate::backups::receipts::held(b.kept().parent().unwrap()).into_iter().map(|h| h.name).collect();
    assert!(d.stored_files().is_disjoint(&kept), "files of its own");
}
