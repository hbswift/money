//! Receipts when their book is renamed, deleted, exported or imported, in the extra folder,
//! and exported themselves.

use super::*;

// ---- Renaming, deleting, importing and exporting ----

#[test]
fn a_renamed_books_receipts_follow_it_and_a_taken_folder_stops_it() {
    let mut b = Bench::new("rc-rename");
    b.edit_on(2);
    let rename = |b: &Bench, from: &str, to: &str| match b.ask(Job::Rename { from: from.into(), to: to.into() }).into_iter().next() {
        Some(Reply::Renamed { result, .. }) => result,
        r => panic!("{r:?}"),
    };
    // Someone's folder, without a book.
    let taken = receipts::dir(b.root(), "Cabin");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("notes.txt"), "mine").unwrap();
    assert!(rename(&b, "Home", "Cabin").unwrap_err().contains("Cabin Receipts"));
    b.check(4);
    assert!(matches!(&b.ask(Job::Create { name: "Cabin".into(), data: Box::new(Data::new_file()), password: None })[0], Reply::Created { result: Err(_), .. }));
    assert_eq!(std::fs::read(taken.join("notes.txt")).unwrap(), b"mine");
    std::fs::remove_dir_all(&taken).unwrap();
    std::fs::create_dir(&taken).unwrap();
    assert_eq!(rename(&b, "Home", "Cabin"), Ok(()), "an empty folder is in nobody's way");
    assert!(!b.live().exists() && !b.root().join("Books/.renaming.json").exists());
    let d = folder::read(&book_path(b.root(), "Cabin")).unwrap();
    assert!(d.attachments().all(|(_, a)| receipts::read(&taken, a).is_ok()));
    // A save after the rename still takes a removed receipt away, from the right folder.
    let store = b.store.as_ref().unwrap();
    b.data.delete_bill(b.bills[1]);
    store.save(book_path(b.root(), "Home"), b.data.clone());
    assert!(store.flush(Duration::from_secs(10)));
    assert_eq!(receipts::stored_in(&taken).len(), 3);
}

#[test]
fn a_rename_cut_short_is_finished_at_the_next_start() {
    let mut b = Bench::new("rc-rename-crash");
    b.store = None;
    let note = b.root().join("Books/.renaming.json");
    std::fs::write(&note, r#"{"from":"Home","to":"Cabin"}"#).unwrap();
    // Before the book's file moved: nothing to do.
    receipts::finish_rename(b.root());
    assert!(b.live().exists() && !note.exists());
    std::fs::write(&note, r#"{"from":"Home","to":"Cabin"}"#).unwrap();
    std::fs::rename(book_path(b.root(), "Home"), book_path(b.root(), "Cabin")).unwrap();
    receipts::finish_rename(b.root());
    assert!(!b.live().exists() && receipts::stored_in(&receipts::dir(b.root(), "Cabin")).len() == 4);
    std::fs::write(&note, r#"{"from":"../Backups","to":"Cabin"}"#).unwrap();
    receipts::finish_rename(b.root());
    assert!(!note.exists(), "a note naming another place does nothing");
}

#[test]
fn a_deleted_book_takes_its_receipts_to_the_trash_and_keeps_them_60_days_here() {
    let mut b = Bench::new("rc-delete");
    b.password(None, Some("one")).unwrap();
    b.edit_on(2);
    // Attached after the last backup; then the book is locked, so it can't say what it lists.
    b.attach(b.bills[3], 5);
    b.save();
    b.ask(Job::Lock { name: "Home".into() });
    b.at(3, 9);
    let replies = b.ask(Job::Trash { name: "Home".into() });
    assert!(replies.iter().any(|r| matches!(r, Reply::Trashed { result: Ok(_), .. })), "{replies:?}");
    let trash = b.root().join("Trash");
    assert_eq!(receipts::stored_in(&trash.join("Home Receipts")).len(), 5);
    assert!(trash.join("Home.json").is_file() && !b.live().exists() && folder::names(b.root()).is_empty());
    let day = |d: i64| chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap() + chrono::Duration::days(d - 1);
    history::list(b.root(), day(62));
    assert!(crate::backups::receipts::held(b.kept().parent().unwrap()).len() >= 5);
    history::list(b.root(), day(63));
    assert!(!b.kept().parent().unwrap().exists(), "gone with its copies");
}

#[test]
fn a_trash_that_fails_leaves_the_book_and_its_receipts_together() {
    let b = Bench::with("rc-trash-fails", |_| Trash::Pretends);
    let Some(Reply::Trashed { result: Err(_), .. }) = b.ask(Job::Trash { name: "Home".into() }).into_iter().find(|r| matches!(r, Reply::Trashed { .. })) else { panic!() };
    b.check(4);
}

#[test]
fn an_exported_copy_and_an_imported_book_carry_the_receipts() {
    for password in [None, Some("one")] {
        let mut b = Bench::new(&format!("rc-export-{}", password.is_some()));
        if password.is_some() {
            b.password(None, password).unwrap();
        }
        let out = TempDir::new("rc-export-to");
        let dest = out.0.join("Copy.json");
        let gone = b.data.attachments().next().unwrap().1.stored_name().unwrap();
        std::fs::remove_file(b.live().join(&gone)).unwrap();
        for _ in 0..2 {
            let replies = b.ask(Job::Export { book: "Home".into(), data: Box::new(b.data.clone()), dest: dest.clone() });
            assert!(matches!(&replies[0], Reply::Exported { result: Ok(1), .. }), "one is missing, and that stops nothing: {replies:?}");
        }
        assert_eq!(files_in(&out.0.join("Copy Receipts")), 3);
        assert_eq!(walk(&out.0).iter().filter(|p| std::fs::read(p).unwrap().windows(MARK.len()).any(|w| w == MARK)).count(), if password.is_some() { 0 } else { 3 });
        // On another Mac, and then here, where the first import's files mustn't be shared.
        let other = TempDir::new("rc-import");
        for (root, name) in [(&other.0, "Copy"), (&other.0, "Copy 2")] {
            let preview = folder::inspect_with(root, &dest, password).unwrap();
            assert_eq!((preview.summary.receipts, preview.receipts_found), (4, 3));
            assert_eq!(preview.receipt_words().as_deref(), Some("4 receipts, 3 of them found"));
            let (made, path, d, lock, _) = folder::import_with(root, "Copy", &dest, password).unwrap();
            assert_eq!(made, name);
            let dir = receipts::dir_of(&path);
            assert_eq!(d.attachments().filter(|(_, a)| receipts::read(&dir, a).is_ok()).count(), 3);
            assert_eq!(d.attachments().count(), 4, "the missing one keeps its entry");
            assert_eq!(receipts::stored_in(&dir).iter().all(|n| n.ends_with(".enc")), lock.is_some());
            assert!(receipts::stored_in(&dir).iter().all(|n| !b.data.stored_files().contains(n)), "two books never share a file");
        }
        assert_ne!(receipts::stored_in(&receipts::dir(&other.0, "Copy")), receipts::stored_in(&receipts::dir(&other.0, "Copy 2")));
    }
}

#[test]
fn a_copy_saved_while_quitting_finds_its_receipts_where_they_were() {
    let b = Bench::new("rc-recovered");
    // Only the book is written then; its receipts are still in Home's folder.
    let out = TempDir::new("rc-recovered-to");
    folder::export(&out.0.join("Home recovered.json"), &b.data, None).unwrap();
    let (_, path, d, ..) = folder::import_with(b.root(), "Home recovered", &out.0.join("Home recovered.json"), None).unwrap();
    assert_eq!(d.attachments().filter(|(_, a)| receipts::read(&receipts::dir_of(&path), a).is_ok()).count(), 4);
    b.check(4);
}

#[test]
fn an_import_that_cant_write_its_receipts_makes_no_book() {
    let b = Bench::new("rc-import-full");
    let dir = receipts::dir(b.root(), "Cabin");
    // An empty folder may be used, and this one can't be written.
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o500)).unwrap();
    let result = folder::import_with(b.root(), "Cabin", &book_path(b.root(), "Home"), None);
    std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).ok();
    assert!(result.is_err());
    assert!(!book_path(b.root(), "Cabin").exists());
}

#[test]
fn books_with_similar_names_keep_their_receipts_apart() {
    let b = Bench::new("rc-similar");
    for name in ["Home Receipts", "Home 2"] {
        let (made, path, d, ..) = folder::import_with(b.root(), name, &book_path(b.root(), "Home"), None).unwrap();
        assert_eq!(made, name);
        assert!(d.attachments().all(|(_, a)| receipts::read(&receipts::dir_of(&path), a).is_ok()));
    }
    b.check(4);
    let all: Vec<String> = receipts::folders(b.root()).iter().flat_map(|(_, d)| receipts::stored_in(d)).collect();
    assert_eq!((all.len(), all.iter().collect::<BTreeSet<_>>().len()), (12, 12));
    // Deleting one takes only its own.
    b.ask(Job::Trash { name: "Home Receipts".into() });
    b.check(4);
    assert_eq!(receipts::stored_in(&receipts::dir(b.root(), "Home 2")).len(), 4);
}

// ---- The extra folder ----

#[test]
fn the_extra_folder_gets_each_receipt_once_and_waits_while_it_is_away() {
    let mut b = Bench::new("rc-extra");
    let out = TempDir::new("rc-extra-to");
    let extra = out.0.join("Drive");
    std::fs::create_dir(&extra).unwrap();
    b.ask(Job::SetFolder { path: Some(extra.clone()) });
    b.edit_on(2);
    b.ask(Job::RetryFolder);
    let there = extra.join("Home/Receipts");
    assert_eq!(receipts::stored_in(&there).len(), 4);
    let made = |name: &String| std::fs::metadata(there.join(name)).unwrap().modified().unwrap();
    let first: Vec<_> = receipts::stored_in(&there).into_iter().map(|n| (made(&n), n)).collect();
    // Away: nothing waits for it, and the save goes through.
    std::fs::rename(&extra, out.0.join("unplugged")).unwrap();
    b.attach(b.bills[3], 5);
    b.edit_on(3);
    b.data.delete_bill(b.bills[1]);
    b.edit_on(4);
    std::fs::rename(out.0.join("unplugged"), &extra).unwrap();
    b.ask(Job::RetryFolder);
    b.ask(Job::RetryFolder);
    assert_eq!(receipts::stored_in(&there).len(), 5, "and the removed one is still there");
    assert!(first.iter().all(|(at, name)| made(name) == *at), "none was written twice");
    let c = Catalog::load(b.root(), chrono::NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()).unwrap();
    assert!(c.extra.unwrap().pending.is_empty());
    // A book renamed since still restores from the copies there, on another Mac.
    b.ask(Job::Rename { from: "Home".into(), to: "Cabin".into() });
    let copies: Vec<PathBuf> = walk(&extra).into_iter().filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    let other = TempDir::new("rc-extra-restore");
    for copy in copies {
        let p = folder::inspect_with(&other.0, &copy, None).unwrap();
        assert_eq!(p.receipts_found, p.summary.receipts, "{}", copy.display());
    }
}

#[test]
fn a_receipt_cut_short_in_the_extra_folder_isnt_replaced_and_the_right_one_is_found() {
    let out = TempDir::new("rc-place");
    let name = format!("{}.pdf", "a".repeat(32));
    std::fs::write(out.0.join(&name), b"%PD").unwrap();
    for _ in 0..2 {
        crate::backups::receipts::place(&out.0, &name, &pdf(1), |_| false).unwrap();
    }
    assert_eq!(out.files(), [name.clone(), format!("{name} 2")]);
    assert_eq!(std::fs::read(out.0.join(&name)).unwrap(), b"%PD");
}

// ---- Exporting receipts ----

#[test]
fn the_issues_example_exports_four_files_and_a_list_of_four_bills() {
    let mut b = Bench::new("rc-out");
    b.password(None, Some("one")).unwrap();
    let out = TempDir::new("rc-out-to");
    let list = b.data.receipt_list(crate::model::expenses::Period::year(2026), Default::default(), None, &crate::model::tags::TagFilter { tags: vec!["HSA".into()], all: false }, |_| true);
    let rows = crate::model::receipt_export::rows(&b.data, &list.all(&b.data));
    let export = |b: &Bench, dest: &Path| match b.ask(Job::ExportReceipts { book: "Home".into(), dest: dest.to_owned(), rows: rows.clone(), list: "Receipts".into(), code: "USD".into() }).into_iter().next() {
        Some(Reply::ReceiptsExported { result, .. }) => result,
        r => panic!("{r:?}"),
    };
    std::fs::write(out.0.join("2026-02-24 Fernwick Pharmacy $112.78.pdf"), "mine").unwrap();
    let x = export(&b, &out.0).unwrap();
    assert_eq!((x.files, x.missing, x.list.as_str()), (4, 0, "Receipts.csv"));
    assert_eq!(
        out.files(),
        [
            "2026-01-27 Orchard Hill Clinic $171.79.pdf",
            "2026-02-24 Fernwick Pharmacy $112.78 2.pdf",
            "2026-02-24 Fernwick Pharmacy $112.78.pdf",
            "2026-03-14 Riverside Clinic $216.04 2.pdf",
            "2026-03-14 Riverside Clinic $216.04.pdf",
            "Receipts.csv",
        ]
    );
    assert_eq!(std::fs::read(out.0.join("2026-02-24 Fernwick Pharmacy $112.78.pdf")).unwrap(), b"mine", "a file there is never replaced");
    assert_eq!(std::fs::read(out.0.join("2026-03-14 Riverside Clinic $216.04.pdf")).unwrap(), &*pdf(1));
    let text = std::fs::read_to_string(out.0.join("Receipts.csv")).unwrap();
    assert_eq!(text.lines().count(), 5);
    assert!(text.lines().last().unwrap().ends_with("48.50,HSA,No receipt,"), "{text}");
    // Without the folder the list still says what it can.
    std::fs::remove_dir_all(b.live()).unwrap();
    let bare = TempDir::new("rc-out-bare");
    let x = export(&b, &bare.0).unwrap();
    assert_eq!((x.files, x.missing), (0, 4));
    assert!(std::fs::read_to_string(bare.0.join("Receipts.csv")).unwrap().contains("Missing file"));
    // Never into Books or the history.
    std::fs::create_dir(b.live()).unwrap();
    for inside in [b.root().join("Books"), b.live()] {
        assert!(export(&b, &inside).is_err());
    }
    let one = b.data.attachments().next().unwrap().1.clone();
    for (from, ok) in [(ReceiptSource::Form(pdf(7)), true), (ReceiptSource::Book(Box::new(one)), false)] {
        let dest = bare.0.join("saved.pdf");
        assert!(matches!(&b.ask(Job::SaveReceipt { book: "Home".into(), from, dest })[0], Reply::ReceiptSaved { result, .. } if result.is_ok() == ok));
    }
}

#[test]
fn a_folder_money_cant_lock_still_shows_and_saves_receipts_and_takes_none() {
    let mut b = Bench::new("rc-read-only");
    b.store = None;
    b.store = Some(Store::open_with(b.root().to_owned(), trash_of(b.root()), Default::default(), b.vault.clone(), false, Default::default()));
    assert!(look(&b).0.is_empty());
    let one = Box::new(b.data.attachments().next().unwrap().1.clone());
    assert!(matches!(&b.ask(Job::ReadReceipt { book: "Home".into(), file: one.clone() })[0], Reply::ReceiptRead { result: Ok(_), .. }));
    let dest = b.root().join("copy.pdf");
    assert!(matches!(&b.ask(Job::SaveReceipt { book: "Home".into(), from: ReceiptSource::Book(one), dest })[0], Reply::ReceiptSaved { result: Ok(()), .. }));
    assert!(matches!(&b.ask(Job::AddReceipts { book: "Home".into(), request: 1, files: vec![(pdf(9), FileKind::Pdf)] })[0], Reply::ReadOnly));
    assert_eq!(receipts::stored_in(&b.live()).len(), 4);
}
