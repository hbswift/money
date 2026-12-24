use super::*;
use crate::model::{BookColor, BookIcon, demo};
use crate::testutil::TempDir;

fn names(root: &Path) -> Vec<String> {
    list(root, &Default::default()).into_iter().map(|b| b.name).collect()
}

#[test]
fn the_folder_is_the_list() {
    let dir = TempDir::new("list");
    assert!(list(&dir.0, &Default::default()).is_empty(), "no Books folder: no books");
    create(&dir.0, "nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let books = books_dir(&dir.0);
    // Not books: other extensions, hidden files, kept-aside copies, temp files, folders.
    for junk in ["notes.txt", ".Theo.json", "Old.json.corrupt-20260101-000000", "Home.json.tmp"] {
        std::fs::write(books.join(junk), b"{}").ok();
    }
    std::fs::create_dir_all(books.join("Folder.json")).ok();
    std::fs::write(books.join("Broken.json"), b"{ nope").ok();
    let listed = list(&dir.0, &Default::default());
    assert_eq!(listed.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Broken", "Home", "nora"], "sorted ignoring case");
    let home = &listed[1];
    assert_eq!(home.summary.as_ref().map(|s| s.net_worth).ok(), Some(demo::data().current_totals().net_worth));
    assert!(home.size > 0 && home.modified.is_some());
    assert!(matches!(listed[0].summary, Err(ReadError::Damaged(_))), "a bad book is listed with its error, not hidden");
    assert_eq!(std::fs::read(books.join("Broken.json")).ok().as_deref(), Some(&b"{ nope"[..]), "listing changes nothing");
}

#[test]
fn reading_tells_apart_what_isnt_a_book() {
    assert!(matches!(parse(b"{ cut short"), Err(ReadError::Damaged(_))));
    assert_eq!(parse(b"[1, 2]").err(), Some(ReadError::NotMoney));
    assert_eq!(parse(br#"{"budget": 2025, "rows": []}"#).err(), Some(ReadError::NotMoney));
    assert!(matches!(parse(br#"{"accounts": []}"#), Err(ReadError::Damaged(e)) if e.contains("no version")));
    assert_eq!(parse(br#"{"version": 99}"#).err(), Some(ReadError::Newer(99)));
    assert!(matches!(parse(br#"{"version": 1, "accounts": 7}"#), Err(ReadError::Damaged(e)) if e.contains("unexpected")));
    let ok = parse(br#"{"version": 1, "someday": true, "settings": {"currency_symbol": "\u20ac", "theme": "x"}}"#);
    assert_eq!(ok.map(|d| d.symbol().to_owned()).ok().as_deref(), Some("€"), "unknown fields load");
    assert_eq!(ReadError::NotMoney.to_string(), "This isn't a Money file");
    assert_eq!(ReadError::Newer(2).to_string(), "This file is from a newer Money");
    assert_eq!(ReadError::Damaged(String::new()).to_string(), "Money couldn't read this file");
}

#[test]
fn a_corrupt_book_is_kept_aside_and_never_overwritten() {
    let dir = TempDir::new("corrupt");
    std::fs::create_dir_all(books_dir(&dir.0)).ok();
    let path = book_path(&dir.0, "Home");
    let original = b"{\"version\": 1, \"accounts\": [ this is not json";
    std::fs::write(&path, original).ok();
    let Opened::SetAside { kept, .. } = open(&path) else { panic!("set aside") };
    assert!(!path.exists());
    assert!(kept.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Home.json.corrupt-")));
    assert_eq!(std::fs::read(&kept).ok().as_deref(), Some(&original[..]), "kept byte for byte");
    assert!(names(&dir.0).is_empty(), "the kept copy isn't a book");
    // A second bad file of the same name gets its own copy.
    std::fs::write(&path, b"[]").ok();
    assert!(matches!(open(&path), Opened::SetAside { .. }));
    let kept_count = std::fs::read_dir(books_dir(&dir.0)).map(|r| r.filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().contains(".corrupt-")).count()).unwrap_or(0);
    assert_eq!(kept_count, 2);
    // A newer file is never set aside: it is left as it is, to be shown as a newer Money's.
    std::fs::write(&path, br#"{"version": 99}"#).ok();
    assert!(matches!(open(&path), Opened::Newer { .. }));
    assert!(path.exists());
}

#[test]
fn create_and_rename_refuse_names_in_use() {
    let dir = TempDir::new("rename");
    create(&dir.0, "Home", &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    create(&dir.0, "Nora", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(create(&dir.0, "Home", &Data::new_file()), Err(PlaceError::Exists)));
    assert_eq!(read(&book_path(&dir.0, "Home")).ok(), Some(demo::data()), "untouched");
    assert!(matches!(rename(&dir.0, "Nora", "Home"), Err(PlaceError::Exists)));
    assert_eq!(read(&book_path(&dir.0, "Home")).ok(), Some(demo::data()), "untouched");
    rename(&dir.0, "Nora", "Nora's savings").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(names(&dir.0), ["Home", "Nora's savings"]);
    // Only the case changes: the same file, renamed.
    rename(&dir.0, "Nora's savings", "nora's savings").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(names(&dir.0), ["Home", "nora's savings"]);
    assert!(rename(&dir.0, "Gone", "Here").is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn a_rename_vacates_the_old_name_in_the_same_move_that_claims_the_new_one() {
    use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};

    let dir = TempDir::new("rename-outside");
    let original = create(&dir.0, "Home", &Data::new_file()).unwrap();
    let outside = dir.0.join("Outside.json");
    std::fs::write(&outside, b"external replacement").unwrap();
    let watch = inotify::init(CreateFlags::NONBLOCK).unwrap();
    inotify::add_watch(&watch, books_dir(&dir.0), WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::MOVE).unwrap();
    let renamed = rename(&dir.0, "Home", "Household").unwrap();
    std::fs::rename(outside, &original).unwrap();
    // Observe the move directly so this fails reliably for link + unlink, without
    // needing a second thread to win the race between those two system calls.
    let mut buf = [std::mem::MaybeUninit::uninit(); 512];
    let mut events = inotify::Reader::new(watch, &mut buf);
    let from = events.next().unwrap();
    assert_eq!(from.events(), ReadFlags::MOVED_FROM);
    let cookie = from.cookie();
    let to = events.next().unwrap();
    assert_eq!((to.events(), to.cookie()), (ReadFlags::MOVED_TO, cookie));
    assert_eq!(std::fs::read(original).unwrap(), b"external replacement");
    assert_eq!(read(&renamed).unwrap(), Data::new_file());
}

#[test]
fn a_case_change_cannot_overwrite_a_link_at_the_new_name() {
    let dir = TempDir::new("rename-link");
    let original = create(&dir.0, "Home", &Data::new_file()).unwrap();
    let dest = book_path(&dir.0, "home");
    if dest.exists() { return; } // These are already one entry on a case-insensitive volume.
    for target in [&original, &dir.0.join("missing")] {
        std::os::unix::fs::symlink(target, &dest).unwrap();
        assert!(matches!(rename(&dir.0, "Home", "home"), Err(PlaceError::Exists)));
        assert_eq!(&std::fs::read_link(&dest).unwrap(), target);
        assert!(original.is_file());
        std::fs::remove_file(&dest).unwrap();
    }
}

#[test]
fn import_reads_first_and_copies_without_touching_the_original() {
    let dir = TempDir::new("import");
    let source = dir.0.join("Parents-backup.json");
    let mut theirs = demo::data();
    theirs.settings.color = BookColor::Teal;
    theirs.settings.icon = BookIcon::Sprout;
    write(&source, &theirs).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&source).unwrap_or_default();
    let p = inspect(&source).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.summary.accounts, demo::data().accounts.len());
    assert_eq!((p.summary.color, p.summary.icon), (BookColor::Teal, BookIcon::Sprout), "the preview has the file's own colour and icon");
    assert!(names(&dir.0).is_empty(), "inspecting creates nothing");
    // The book is named for the file, as it is.
    assert_eq!(import_name(&source, &[]), "Parents-backup");
    import(&dir.0, "Parents-backup", &source).unwrap_or_else(|e| panic!("{e}"));
    let book = read(&book_path(&dir.0, "Parents-backup")).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((book.settings.color, book.settings.icon), (BookColor::Teal, BookIcon::Sprout), "the colour and icon from inside the file");
    assert_eq!(book.accounts, demo::data().accounts);
    assert_eq!(std::fs::read(&source).unwrap_or_default(), before, "the original is left as it was");

    let bad = dir.0.join("budget-2025.json");
    std::fs::write(&bad, br#"{"rows": []}"#).ok();
    assert_eq!(inspect(&bad).err(), Some(ReadError::NotMoney));
    assert!(import(&dir.0, "Budget", &bad).is_err());
    assert!(inspect(&dir.0).is_err(), "a folder isn't a file");
    assert_eq!(names(&dir.0), ["Parents-backup"], "nothing created from a bad file");
}

#[test]
fn an_import_never_takes_an_existing_books_name() {
    let dir = TempDir::new("import-numbered");
    let source = dir.0.join("Home.json");
    let mut theirs = demo::data();
    theirs.settings.color = BookColor::Rose;
    write(&source, &theirs).unwrap_or_else(|e| panic!("{e}"));
    let mine = Data::new_file();
    create(&dir.0, "home", &mine).unwrap_or_else(|e| panic!("{e}"));
    // What the preview shows: numbered on, ignoring case.
    assert_eq!(import_name(&source, &names(&dir.0)), "Home 2");
    // And if a book takes that name in the moment before the import (or the name asked
    // for is simply taken), the store counts on rather than failing or writing over it.
    let (name, path, ..) = import_with(&dir.0, "home", &source, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((name.as_str(), path), ("home 2", book_path(&dir.0, "home 2")));
    let (name, ..) = import_with(&dir.0, "home 2", &source, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(name, "home 3");
    assert_eq!(names(&dir.0), ["home", "home 2", "home 3"]);
    assert_eq!(read(&book_path(&dir.0, "home")).ok(), Some(mine), "the book that was there is untouched");
    // A file whose name can't be a book's gets the nearest one that can.
    assert_eq!(import_name(std::path::Path::new("/tmp/.a:b.json"), &[]), "a b");
    assert_eq!(import_name(std::path::Path::new("/tmp/.json"), &[]), "json");
    assert_eq!(import_name(std::path::Path::new("/"), &["Imported book".into()]), "Imported book 2");
}

#[test]
fn a_temp_name_left_linked_to_the_book_doesnt_make_saves_write_in_place() {
    // A create (by an older build) interrupted after the link and before the temp name was
    // removed: two names, one file. Saves write to a temp file of their own, so nothing is
    // ever written through that name into the book in place.
    let dir = TempDir::new("folder-linked-tmp");
    let path = create(&dir.0, "Home", &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let tmp = std::path::PathBuf::from(format!("{}.old", path.display()));
    std::fs::hard_link(&path, &tmp).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&tmp).unwrap_or_default();
    let mut next = Data::new_file();
    next.settings.currency_symbol = "€".into();
    write(&path, &next).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read(&path).ok(), Some(next));
    assert_eq!(std::fs::read(&tmp).unwrap_or_default(), before, "the other name still holds the old file: nothing was written in place");
}

#[test]
fn a_version_number_alone_isnt_a_money_file() {
    assert!(matches!(parse(br#"{"version":1,"rows":[{"amount":123}]}"#), Err(ReadError::NotMoney)));
    assert!(parse(br#"{"version":1,"settings":{}}"#).is_ok(), "any of Money's sections will do");
}

#[test]
fn an_export_leaves_its_neighbours_alone() {
    // The folder an export goes to isn't Money's: a file there that happens to be called
    // `<name>.tmp` is someone's, and no temp file of ours is left behind.
    let dir = TempDir::new("folder-export");
    let dest = dir.0.join("Home.json");
    let neighbour = dir.0.join("Home.json.tmp");
    std::fs::write(&neighbour, b"mine").ok();
    let mut d = Data::new_file();
    d.settings.currency_symbol = "kr".into();
    export(&dest, &d, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read(&dest).ok(), Some(d));
    assert_eq!(std::fs::read(&neighbour).ok().as_deref(), Some(&b"mine"[..]));
    assert_eq!(dir.files(), ["Home.json", "Home.json.tmp"], "nothing else left in the folder");
}

#[test]
fn a_write_that_fails_leaves_no_temp_file_behind() {
    // While a password is being removed the temp file is the book in plain text: it must
    // not stay beside the encrypted one when the rename (or the write) fails.
    let dir = TempDir::new("tmp-left");
    let path = book_path(&dir.0, "Home");
    // A folder where the book should go: the temp file is written, the rename over it fails.
    std::fs::create_dir_all(&path).unwrap_or_else(|e| panic!("{e}"));
    assert!(write(&path, &Data::new_file()).is_err());
    let left: Vec<String> = std::fs::read_dir(books_dir(&dir.0)).map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    assert_eq!(left, ["Home.json"], "only the folder that was in the way");
}

#[test]
fn an_imported_book_doesnt_carry_the_sources_price_consent() {
    // The file may be someone else's export: what they allowed to be sent isn't allowed here.
    let dir = TempDir::new("import-consent");
    let source = dir.0.join("Theirs.json");
    let mut theirs = demo::data();
    theirs.allow_prices_in("CAD");
    write(&source, &theirs).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&source).unwrap_or_default();
    let (_, imported) = import(&dir.0, "Theirs", &source).unwrap_or_else(|e| panic!("{e}"));
    let book = read(&book_path(&dir.0, "Theirs")).unwrap_or_else(|e| panic!("{e:?}"));
    for d in [&imported, &book] {
        assert!(!d.settings.price_consent && d.settings.price_services.is_empty());
        assert!(!d.prices_on(), "Refresh prices starts switched off");
        assert_eq!(d.settings.currency_code, "CAD", "its currency is still its currency");
    }
    assert_eq!(std::fs::read(&source).unwrap_or_default(), before, "the source keeps what it said");
}

#[test]
fn what_is_said_of_a_damaged_book_never_quotes_what_it_holds() {
    // serde's own message quotes the value it didn't expect; these words reach notices and
    // the log, which must never carry an amount, a name, a payee or a note.
    let book = br#"{"version": 1, "accounts": [], "bills": [{"id": 1, "date": "2026-01-02", "category": 1, "amount": "4321.99", "payee": "Dr Smith-Private"}]}"#;
    let Err(e) = parse(book) else { panic!("an amount that is text isn't a book") };
    let said = format!("{e}: {}", e.detail());
    assert!(said.contains("unexpected contents") && said.contains("wrong kind"), "{said}");
    assert!(!said.contains("4321") && !said.contains("Smith"), "{said}");
    // A deserializer of Money's own words its error with the value (a date that isn't one),
    // and the value may hold the very phrase serde ends its own messages with.
    let book = br#"{"version": 1, "bills": [{"id": 1, "date": "invoice, expected $4321.99 from Dr Smith", "category": 1, "amount": 100}]}"#;
    let said = parse(book).err().map(|e| e.detail()).unwrap_or_default();
    assert!(said.contains("unexpected contents") && !said.contains("4321") && !said.contains("Smith") && !said.contains("invoice"), "{said}");
    // The same for an encrypted file's readable part.
    let envelope = br#"{"money_encrypted": 1, "kdf": {"name": "argon2id", "version": 19, "m_kib": "Dr Smith 4321.99", "t": 3, "p": 1, "salt": ""}, "cipher": "aes-256-gcm", "color": "blue", "nonce": "", "data": "", "check": ""}"#;
    let said = match open_envelope(envelope, Access::None) {
        Err(e) => e.detail(),
        Ok(_) => panic!("a damaged envelope isn't a book"),
    };
    assert!(said.contains("damaged") && !said.contains("4321") && !said.contains("Smith"), "{said}");
    // A number where a name belongs, and JSON cut short inside a payee.
    for bytes in [&br#"{"version": 1, "accounts": [{"id": 1, "name": 5550199}]}"#[..], &br#"{"version": 1, "bills": [{"payee": "Dr Smith-Priv"#[..]] {
        let said = parse(bytes).err().map(|e| e.detail()).unwrap_or_default();
        assert!(!said.is_empty() && !said.contains("5550199") && !said.contains("Smith"), "{said}");
    }
    // Where in the file is still said, for JSON that doesn't parse.
    assert!(parse(b"{ nope").err().is_some_and(|e| e.detail().contains("line 1")));
}

#[test]
fn a_file_that_stopped_being_encrypted_after_its_preview_isnt_imported() {
    // Its preview said "encrypted, and keeps its password" (a password was typed for it). A
    // readable file at that path now is another file: it isn't made a book without one.
    let dir = TempDir::new("import-swapped");
    let source = dir.0.join("Export.json");
    write(&source, &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    let why = import_with(&dir.0, "Export", &source, Some("hunter2")).err().unwrap_or_else(|| panic!("refused"));
    assert!(why.contains("has changed since it was read"), "{why}");
    assert!(names(&dir.0).is_empty(), "no book was made");
    assert!(import_with(&dir.0, "Export", &source, None).is_ok(), "chosen again, as the plain file it is");
}

/// `parse` as it was: the file into a `serde_json::Value`, then into `Data`.
fn parse_as_it_was(bytes: &[u8]) -> Result<Data, ReadError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| ReadError::Damaged(format!("not valid JSON: {}", json_fault(&e))))?;
    let Some(obj) = value.as_object() else { return Err(ReadError::NotMoney) };
    match obj.get("version").and_then(serde_json::Value::as_u64) {
        None if ["accounts", "bills", "snapshots"].iter().any(|k| obj.contains_key(*k)) => {
            return Err(ReadError::Damaged("it has no version number".into()));
        }
        None => return Err(ReadError::NotMoney),
        Some(v) if v > u64::from(VERSION) => return Err(ReadError::Newer(v)),
        Some(_) if !["accounts", "snapshots", "bills", "categories", "scenarios", "settings"].iter().any(|k| obj.contains_key(*k)) => {
            return Err(ReadError::NotMoney);
        }
        Some(_) => {}
    }
    let mut data: Data =
        serde_json::from_value(value).map_err(|e| ReadError::Damaged(format!("unexpected contents: {}", json_fault(&e))))?;
    data.version = VERSION;
    data.normalize();
    Ok(data)
}

/// `parse_with`, with no way into an encrypted file, as it was.
fn parse_with_as_it_was(bytes: &[u8]) -> Result<Data, ReadError> {
    if serde_json::from_slice::<serde_json::Value>(bytes).is_ok_and(|v| v.get(crypt::MARKER).is_some()) {
        return open_envelope(bytes, Access::None).map(|(d, _)| d);
    }
    parse_as_it_was(bytes)
}

fn through_a_value(bytes: &[u8]) -> Option<Data> {
    parse_as_it_was(bytes).ok()
}

#[test]
fn a_file_that_is_damaged_or_odd_is_read_as_it_always_was() {
    // What is wrong inside a field Money doesn't know is still damage: `Data` skips such a
    // field without looking, so the pass before it is the one that must (`sniff::Checked`).
    for file in super::sniff::tests::odd_files() {
        let shown = String::from_utf8_lossy(&file[..file.len().min(90)]).into_owned();
        assert_eq!(parse(&file), parse_as_it_was(&file), "{shown}");
        assert_eq!(parse_with(&file, Access::None).map(|(d, _)| d), parse_with_as_it_was(&file), "{shown}");
    }
    // The ones a save would have gone on to lose the damaged copy of.
    let bad_text = b"{\"version\": 1, \"accounts\": [], \"later\": \"\xff\"}";
    for file in [&bad_text[..], br#"{"version": 1, "accounts": [], "later": "\ud800"}"#, br#"{"version": 1, "accounts": [], "later": 1e400}"#] {
        assert!(matches!(parse(file), Err(ReadError::Damaged(e)) if e.starts_with("not valid JSON")), "{}", String::from_utf8_lossy(file));
    }
}

#[test]
fn a_wrong_value_in_a_book_is_said_as_it_always_was_with_its_place() {
    // Each is JSON, and each has a value Money can't take where it reads one. serde_json
    // calls some of these faults of syntax when it reads from the bytes (the kinds, the
    // amount-or-percent, the pair), which a file that is JSON must never be told.
    for book in [
        r#"{"version": 1, "accounts": 7}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "a", "category": 0}]}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "a", "category": null}]}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "a", "category": {}}]}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "a", "category": []}]}"#,
        r#"{"version": 1, "accounts": [{"id": 1, "name": "a", "category": "castle"}]}"#,
        r#"{"version": 1, "accounts": [{"id": "one", "name": "a", "category": "cash"}]}"#,
        r#"{"version": 1, "accounts": [{"name": "a", "category": "cash"}]}"#,
        r#"{"version": 1, "bills": [{"id": 1, "date": "2026-02-30", "category": 1, "amount": 100}]}"#,
        r#"{"version": 1, "bills": [{"id": 1, "date": "2026-02-03", "category": 1, "amount": 1.5}]}"#,
        r#"{"version": 1, "bills": [{"id": 1, "date": "2026-02-03", "category": 1, "amount": 9223372036854775808}]}"#,
        r#"{"version": 1, "settings": {}, "retire": {"counted": [[1, true, 99]]}}"#,
        r#"{"version": 1, "settings": {}, "invest": {"cadence": 12}}"#,
        r#"{"version": 1, "settings": {}, "pay": {"people": [{"id": 1, "name": "a", "lines": [{"id": 2, "name": "tax", "value": {"amount": 100, "percent": 10}}]}]}}"#,
        r#"{"version": 1, "settings": {}, "pay": {"people": [{"id": 1, "name": "a", "lines": [{"id": 2, "name": "tax", "value": {}}]}]}}"#,
        r#"{"version": 1, "settings": {}, "pay": {"people": [{"id": 1, "name": "a", "bonuses": [{"id": 2, "name": "b", "value": 7}]}]}}"#,
        r#"{"version": 1, "settings": ["$", "blue", "book", "", false, [], 1, 2, 3]}"#,
    ] {
        let (Err(ReadError::Damaged(now)), Err(ReadError::Damaged(before))) = (parse(book.as_bytes()), parse_as_it_was(book.as_bytes())) else {
            panic!("{book}: {:?}, and as it was {:?}", parse(book.as_bytes()).err(), parse_as_it_was(book.as_bytes()).err())
        };
        assert_eq!(before, "unexpected contents: a value is missing, of the wrong kind or out of range", "{book}");
        let (words, place) = now.split_once(", at line 1, column ").unwrap_or((&now, ""));
        assert_eq!(words, before, "{book}");
        assert!(place.parse::<usize>().is_ok_and(|column| column > 14 && column <= book.len() + 1), "{book}: {now}");
    }
}

#[test]
fn a_book_read_straight_from_its_bytes_is_the_book_read_through_a_value() {
    use crate::model::demo_more as more;
    let books = [
        Data::new_file(),
        demo::data(),
        demo::extreme(),
        more::placed(),
        more::overpaid(),
        more::tagged(),
        more::held(),
        more::hoard(),
        more::paid(),
        more::paid_typed(),
        more::retiring(),
    ];
    for book in books {
        let bytes = to_bytes(&book).unwrap_or_else(|e| panic!("{e}"));
        let read = parse(&bytes).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(Some(&read), through_a_value(&bytes).as_ref());
        assert_eq!(read, book, "and it is the book that was saved");
        // The same bytes, however they are told apart from an encrypted file.
        assert_eq!(parse_with(&bytes, Access::None).map(|(d, lock)| (d, lock.is_some())).ok(), Some((read, false)));
    }
    // Written by hand, out of order, with what a later version might add.
    let odd = br#"
        {"bills": [{"amount": 1250, "category": 3, "date": "2026-02-28", "id": 9, "later": [1, {"x": null}]}],
         "settings": {"currency_symbol": "kr", "color": "mauve"}, "someday": {"deep": [[], {}]}, "version": 1}"#;
    assert_eq!(parse(odd).ok(), through_a_value(odd));
    assert!(parse(odd).is_ok());
}

#[test]
fn the_rules_come_before_the_contents_and_a_fault_names_its_place() {
    // A newer file is a newer file, whatever this version would make of what is in it.
    assert_eq!(parse(br#"{"accounts": 7, "version": 99}"#).err(), Some(ReadError::Newer(99)));
    // A version that isn't a whole number is no version.
    for odd in [r#""1""#, "1.0", "-1", "null"] {
        let book = format!(r#"{{"version": {odd}, "accounts": []}}"#);
        assert!(matches!(parse(book.as_bytes()), Err(ReadError::Damaged(e)) if e.contains("no version")), "{odd}");
    }
    // What is wrong inside a book is said with where it is.
    let said = parse(b"{\"version\": 1,\n \"accounts\": 7}").err().map(|e| e.detail()).unwrap_or_default();
    assert!(said.starts_with("unexpected contents") && said.contains("at line 2, column"), "{said}");
    // A section or a field Money reads, given twice, is damage (there is no saying which was
    // meant), never one of the two taken silently. One it doesn't read is skipped as ever.
    let twice = br#"{"version": 1, "accounts": [], "bills": [], "bills": []}"#;
    assert!(matches!(parse(twice), Err(ReadError::Damaged(e)) if e.contains("unexpected contents")));
    let twice = br#"{"version": 1, "accounts": [{"id": 1, "name": "a", "name": "b", "category": "cash"}]}"#;
    assert!(matches!(parse(twice), Err(ReadError::Damaged(e)) if e.contains("unexpected contents")));
    assert!(parse(br#"{"version": 1, "accounts": [], "later": 1, "later": 2}"#).is_ok());
    assert!(parse_as_it_was(br#"{"version": 1, "accounts": [], "bills": [], "bills": []}"#).is_ok(), "which is the one change");
    // An encrypted file is one whatever else it carries, and is never read as a plain book.
    let envelope = br#"{"version": 1, "accounts": [], "money_encrypted": 1}"#;
    assert!(matches!(parse_with(envelope, Access::None), Err(ReadError::Damaged(e)) if e.contains("encrypted file is damaged")));
    assert!(matches!(parse_with(b"{ cut short", Access::None), Err(ReadError::Damaged(e)) if e.contains("not valid JSON")));
    assert_eq!(parse_with(b"[1, 2]", Access::None).err(), Some(ReadError::NotMoney));
}

#[test]
fn a_misspelled_section_or_nested_field_never_becomes_an_empty_default() {
    use crate::books::crypt::{Cost, Lock, seal};
    let data = crate::model::demo::data();
    let mut json = serde_json::to_value(&data).unwrap();
    json["biIls"] = json.as_object_mut().unwrap().remove("bills").unwrap();
    let damaged = serde_json::to_vec(&json).unwrap();
    let lock = Lock::with_cost("test", Cost::TEST).unwrap();
    for bytes in [damaged.clone(), seal(&damaged, &lock, data.settings.color, data.settings.icon).unwrap()] {
        let dir = crate::testutil::TempDir::new("shape");
        let path = book_path(&dir.0, "Home");
        create_bytes(&path, &bytes).unwrap();
        let (Opened::SetAside { kept, reason }, _) = open_with(&path, Access::Key(&lock), true, &mut Revisions::new()) else { panic!("should be kept aside") };
        assert!(reason.detail().contains("unrecognized"));
        assert_eq!(std::fs::read(kept).unwrap(), bytes);
    }
    json.as_object_mut().unwrap().remove("biIls");
    assert!(parse(&serde_json::to_vec(&json).unwrap()).is_err(), "missing bills");
    json["bills"] = serde_json::json!([]);
    json["settings"]["curreny_code"] = "private".into();
    let error = parse(&serde_json::to_vec(&json).unwrap()).unwrap_err().detail();
    assert!(error.contains("unrecognized") && !error.contains("private"));
    json["level"] = (crate::model::LEVEL + 1).into();
    assert!(parse(&serde_json::to_vec(&json).unwrap()).unwrap().is_newer());
}

/// A book of this build's level with one cash account and whatever else is spliced in.
fn hand_edited(accounts: &str, snapshots: &str, next_id: &str) -> Vec<u8> {
    format!(
        r#"{{"version":2,"level":{},"settings":{{"currency_symbol":"$","currency_code":"USD"}},"accounts":{accounts},"snapshots":{snapshots},"bills":[],"categories":[],"scenarios":[],"next_id":{next_id}}}"#, crate::model::LEVEL
    )
    .into_bytes()
}

#[test]
fn any_id_a_file_holds_opens_takes_new_records_and_saves() {
    // A file with an id above 2^53 used to be called damaged and set aside, a newer Money's
    // too; one at 2^53, or just under it plus one new record, then failed every save's read-back.
    let dir = TempDir::new("huge-ids");
    std::fs::create_dir(books_dir(&dir.0)).unwrap();
    let path = book_path(&dir.0, "Home");
    let top = u64::MAX;
    for (accounts, next_id) in [
        (format!(r#"[{{"id":{top},"name":"A","category":"cash"}}]"#), "5".to_owned()),
        (format!(r#"[{{"id":{top},"name":"A","category":"cash"}},{{"id":{},"name":"B","category":"cash"}}]"#, top - 1), "5".to_owned()),
        (r#"[{"id":1,"name":"A","category":"cash"}]"#.to_owned(), top.to_string()),
        (r#"[{"id":1,"name":"A","category":"cash"}]"#.to_owned(), (top - 1).to_string()),
        (format!(r#"[{{"id":{},"name":"A","category":"cash"}}]"#, 1u64 << 53), "2".to_owned()),
        (format!(r#"[{{"id":{},"name":"A","category":"cash"}}]"#, (1u64 << 53) - 1), "5".to_owned()),
    ] {
        let mut d = parse(&hand_edited(&accounts, "[]", &next_id)).unwrap();
        // New records of several kinds, every id distinct from each other and from the file's.
        for n in 0..4 {
            d.add_account(&format!("New {n}"), crate::model::AccountCategory::Cash);
        }
        d.upsert_snapshot(crate::model::demo::today(), "", Vec::new());
        d.add_category("Pets", false);
        let mut ids: Vec<u64> = d.accounts.iter().map(|a| a.id.0).chain(d.snapshots.iter().map(|s| s.id.0)).chain(d.categories.iter().map(|c| c.id.0)).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "an id handed out twice: {accounts} / {next_id}");
        // Saved (read back before it replaces anything) and opened again, the same book.
        write(&path, &d).unwrap();
        let again = read(&path).unwrap();
        let mut expected = d.clone();
        expected.normalize();
        assert_eq!(to_bytes(&again).unwrap(), to_bytes(&expected).unwrap());
        // And it goes on taking records after reopening.
        let mut again = again;
        let before: Vec<u64> = again.accounts.iter().map(|a| a.id.0).collect();
        let next = again.add_account("After", crate::model::AccountCategory::Cash);
        assert!(!before.contains(&next.0));
        write(&path, &again).unwrap();
    }
    // A newer Money's book holding such an id is still newer: never damage, never set aside.
    let newer = String::from_utf8(hand_edited(&format!(r#"[{{"id":{top},"name":"A","category":"cash"}}]"#), "[]", &top.to_string()))
        .unwrap()
        .replace(&format!(r#""level":{}"#, crate::model::LEVEL), &format!(r#""level":{}"#, crate::model::LEVEL + 1));
    assert!(parse(newer.as_bytes()).unwrap().is_newer());
    std::fs::write(&path, &newer).unwrap();
    assert!(matches!(open(&path), Opened::Ok(d) if d.is_newer()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
}

#[test]
fn new_ids_at_the_top_of_a_u64_are_the_largest_free_ones() {
    use crate::model::{AccountId, Data};
    // Built in memory at the very top: neither panics nor wraps.
    let mut d = Data { next_id: u64::MAX, ..Data::default() };
    assert_eq!(d.new_id(), u64::MAX);
    d.normalize();
    assert_eq!(d.next_id, u64::MAX);
    // Records at the top and a gap below them: the gap first, then on down past what is held.
    let mut d = Data::default();
    for id in [u64::MAX, u64::MAX - 1, u64::MAX - 3] {
        d.accounts.push(crate::model::Account { id: AccountId(id), name: String::new(), category: crate::model::AccountCategory::Cash, archived: false, place: String::new(), tax: None, breakdown: None, credit_limit: None });
    }
    d.normalize();
    assert_eq!(d.next_id, u64::MAX);
    let a = d.add_account("a", crate::model::AccountCategory::Cash);
    assert_eq!(a.0, u64::MAX - 2);
    let b = d.add_account("b", crate::model::AccountCategory::Cash);
    assert_eq!(b.0, u64::MAX - 4);
    // A record deleted frees its id again; nothing a record holds is ever handed out.
    d.accounts.retain(|x| x.id != a);
    assert_eq!(d.new_id(), u64::MAX - 2);
}

#[test]
fn two_balances_for_one_account_in_a_snapshot_keep_the_last() {
    let bytes = hand_edited(
        r#"[{"id":1,"name":"A","category":"cash"}]"#,
        r#"[{"id":2,"date":"2026-01-01","balances":[{"account":1,"amount":10000},{"account":1,"amount":20000}]}]"#,
        "5",
    );
    let d = parse(&bytes).unwrap();
    let s = d.latest_snapshot().unwrap();
    // `balance` read $100 and `totals` added both to $300.
    assert_eq!(s.balances.len(), 1);
    assert_eq!(s.balance(crate::model::AccountId(1)), Some(crate::model::Money::from_units(200)));
    assert_eq!(s.totals(&d.accounts).assets, crate::model::Money::from_units(200));
}

#[test]
fn setting_aside_never_writes_over_a_file_at_the_name() {
    let dir = TempDir::new("set-aside");
    let book = dir.0.join("Home.json");
    std::fs::write(&book, b"damaged").unwrap();
    // A file already at the first name, and one that appears while names are tried (the
    // closure makes it just before handing the name over): both are passed by.
    let first = dir.0.join("aside-1");
    std::fs::write(&first, b"someone else's").unwrap();
    let moved = claim_free(&book, |n| {
        let at = dir.0.join(format!("aside-{n}"));
        if n == 2 {
            std::fs::write(&at, b"appeared").unwrap();
        }
        at
    })
    .unwrap();
    assert_eq!(moved, dir.0.join("aside-3"));
    assert_eq!(std::fs::read(&first).unwrap(), b"someone else's");
    assert_eq!(std::fs::read(dir.0.join("aside-2")).unwrap(), b"appeared");
    assert_eq!(std::fs::read(&moved).unwrap(), b"damaged");
    assert!(!book.exists());
    // A dangling link at a name: `exists()` doesn't see it, so only the exclusive rename keeps
    // it (a plain rename put the book in its place).
    std::fs::write(&book, b"damaged").unwrap();
    let dangling = |n: u32| dir.0.join(format!("linked-{n}"));
    std::os::unix::fs::symlink(dir.0.join("nowhere"), dangling(1)).unwrap();
    assert!(!dangling(1).exists());
    let moved = claim_free(&book, dangling).unwrap();
    assert_eq!(moved, dangling(2));
    assert!(std::fs::symlink_metadata(dangling(1)).is_ok_and(|m| m.file_type().is_symlink()));
    assert_eq!(std::fs::read(&moved).unwrap(), b"damaged");
    // And the corrupt-file rule's own names.
    std::fs::write(&book, b"damaged again").unwrap();
    let kept = set_aside(&book).unwrap();
    assert!(kept.to_string_lossy().contains("Home.json.corrupt-"));
    assert_eq!(std::fs::read(&kept).unwrap(), b"damaged again");
}

#[test]
fn renaming_a_book_syncs_its_folder_whichever_way_it_is_renamed() {
    let dir = TempDir::new("rename-sync");
    create(&dir.0, "Home", &Data::new_file()).unwrap();
    let books = books_dir(&dir.0);
    assert!(crate::books::write::take_synced_under(&dir.0).contains(&books), "a new book");
    rename(&dir.0, "Home", "House").unwrap();
    assert!(crate::books::write::take_synced_under(&dir.0).contains(&books), "a rename");
    // Only the case changing, on a disk that ignores case, is a plain rename of the one entry
    // (this host's disk doesn't ignore case, so the step is called directly): it returned
    // without syncing.
    rename_case(&book_path(&dir.0, "House"), &book_path(&dir.0, "house")).unwrap();
    assert_eq!(crate::books::write::take_synced_under(&dir.0), [books]);
    assert!(book_path(&dir.0, "house").exists());
}
