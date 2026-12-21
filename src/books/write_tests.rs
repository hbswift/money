use super::*;
use crate::books::crypt::{Cost, Lock};
use crate::books::folder::{book_path, books_dir, names, read};
use crate::model::demo;
use crate::testutil::TempDir;

#[test]
fn temp_files_are_this_processs_own_and_never_books() {
    let dir = TempDir::new("write-temp");
    let path = book_path(&dir.0, "Home");
    let a = write_tmp(&path, b"one").unwrap_or_else(|e| panic!("{e}"));
    let b = write_tmp(&path, b"two").unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(a, b);
    let name = a.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    assert!(name.starts_with(".Home.json.") && name.contains(&std::process::id().to_string()) && is_temp_name(&name));
    assert!(names(&dir.0).is_empty());
    assert_eq!(sweep_temps(&books_dir(&dir.0)), 2);
    assert!(!a.exists() && !b.exists());
}

#[test]
fn a_new_copy_never_replaces_a_file_created_while_it_was_being_checked() {
    let dir = TempDir::new("write-new");
    let path = dir.0.join("Copy.json");
    let result = create_checked(&path, b"local", |tmp| {
        assert_eq!(std::fs::read(tmp)?, b"local");
        std::fs::write(&path, b"outside")
    });
    assert!(matches!(result, Err(PlaceError::Exists)));
    assert_eq!(std::fs::read(path).unwrap(), b"outside");
    assert_eq!(dir.files(), ["Copy.json"]);
}

#[test]
fn a_save_reads_its_file_back_before_it_replaces_the_book() {
    let dir = TempDir::new("write-verify");
    let path = book_path(&dir.0, "Home");
    write(&path, &demo::data()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read(&path).map(|d| d.accounts.len()).ok(), Some(demo::data().accounts.len()));
    // A file that doesn't hold the document is caught.
    let tmp = write_tmp(&path, &to_bytes(&Data::new_file()).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    let err = verify(&tmp, &demo::data(), None).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(err.contains("didn't read back the same"), "{err}");
    // An encrypted file is read back with the key held.
    let lock = Lock::with_cost("example only", Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    write_with(&path, &demo::data(), Some(&lock)).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn a_failure_before_the_rename_leaves_the_book_as_it_was() {
    let dir = TempDir::new("write-before");
    let path = book_path(&dir.0, "Home");
    write(&path, &Data::new_file()).unwrap_or_else(|e| panic!("{e}"));
    let before = std::fs::read(&path).unwrap_or_default();
    let r = replace(&path, &demo::data(), None, || Err(std::io::Error::other("no backup")));
    assert!(r.is_err());
    assert_eq!(std::fs::read(&path).unwrap_or_default(), before);
    // No temp file is left behind.
    assert_eq!(std::fs::read_dir(books_dir(&dir.0)).map(|d| d.count()).unwrap_or(0), 1);
}

#[test]
fn every_file_carries_this_builds_version_and_level_and_a_newer_book_is_never_written() {
    let mut old = demo::data();
    old.version = 1;
    old.level = 0;
    let json: serde_json::Value = serde_json::from_slice(&to_bytes(&old).unwrap_or_default()).unwrap_or_default();
    assert_eq!(json["version"], VERSION);
    assert_eq!(json["level"], LEVEL);
    let mut newer = demo::data();
    newer.level = LEVEL + 1;
    assert!(to_bytes(&newer).is_err());
    let dir = TempDir::new("write-newer");
    assert!(write(&book_path(&dir.0, "Home"), &newer).is_err());
    assert!(names(&dir.0).is_empty());
}

#[test]
fn a_book_saved_by_this_build_opens_read_only_in_the_build_before() {
    // This build writes level 7 (level 2's budgets, reminders, receipts and "Pays debt";
    // level 3's amounts between snapshots, holding costs, goals and an inflation rate; level
    // 4's answers kept from a reminder's earlier schedule; level 5's starting amount of a
    // regular investment; level 6's recurring income schedules and receipt schedule links;
    // level 7's schedule Pay origin `pay_link`).
    // A build before knew level 6: it reads the file (the new field is skipped, as every
    // build skips fields it doesn't know) and its guard opens a higher level read-only.
    const BEFORE: u32 = 6;
    let mut d = crate::model::household::with_goals(crate::model::household::with_paid_in(crate::model::household::household()));
    d.inflation.custom_bp = Some(250);
    d.invest.start = crate::model::Money::from_units(10_000);
    // Unused level-6/7 fields are omitted from the JSON.
    let without_sched: serde_json::Value = serde_json::from_slice(&to_bytes(&d).unwrap_or_default()).unwrap_or_default();
    assert!(without_sched.get("income_schedules").is_none());
    d.income_schedules.push(crate::model::schedules::IncomeSchedule {
        id: crate::model::IncomeScheduleId(1),
        source: "Acme Corp".into(),
        amount: crate::model::Money::from_units(3_100),
        cadence: crate::model::schedules::Cadence::EveryTwoWeeks,
        first_date: crate::model::Date::new(2026, 4, 3).unwrap(),
        end_date: None,
        processed_through: None,
        exceptions: Vec::new(),
        consumed_early: Vec::new(),
        pending_matches: Vec::new(),
        pay_link: None,
    });
    let bytes_unlinked = to_bytes(&d).unwrap_or_default();
    let json_unlinked: serde_json::Value = serde_json::from_slice(&bytes_unlinked).unwrap_or_default();
    assert!(json_unlinked["income_schedules"][0].get("pay_link").is_none(), "unset pay_link is omitted");
    // A level-6 file (without pay_link) loads cleanly unchanged.
    let mut level6_json = json_unlinked.clone();
    level6_json["level"] = 6.into();
    let level6_bytes = serde_json::to_vec(&level6_json).unwrap();
    let from_level6 = crate::books::folder::parse(&level6_bytes).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!from_level6.is_newer());
    assert_eq!(from_level6.income_schedules.len(), 1);
    assert_eq!(from_level6.income_schedules[0].pay_link, None);

    // With pay_link set, round-trip preserves it and stamps the current format LEVEL.
    let alex = d.pay.people[0].id;
    let link = d.pay_link_for(alex, crate::model::demo::today()).unwrap();
    d.income_schedules[0].pay_link = Some(link);
    let bytes = to_bytes(&d).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    assert_eq!(json["level"], LEVEL);
    assert_eq!(json["invest"]["start"], 1_000_000);
    assert!(json["income_schedules"].is_array());
    assert!(json["income_schedules"][0].get("pay_link").is_some());
    assert!(json["budgets"].is_array() && json["reminders"].is_array() && json["receipts"].is_array());
    assert!(json["paid_in"].is_array() && json["goals"].is_array() && json["inflation"].is_object());
    assert!(json["bills"].as_array().is_some_and(|b| b.iter().any(|b| b.get("debt").is_some())));
    // Earlier document shape, with none of the new fields: it still parses.
    #[derive(serde::Deserialize)]
    #[allow(dead_code)]
    struct Before {
        version: u32,
        level: u32,
        accounts: Vec<serde_json::Value>,
        bills: Vec<serde_json::Value>,
    }
    let before: Before = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert!(before.level > BEFORE, "the build before opens it read-only");
    // And this build reads its own file as its own, preserving pay_link.
    let read = crate::books::folder::parse(&bytes).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!read.is_newer());
    assert_eq!(read.income_schedules[0].pay_link, Some(link));
}

#[test]
fn a_fetched_price_reads_back_the_same_so_the_book_saves_and_saves_again() {
    // Prices as Yahoo and CoinGecko write them (a float32 widened, more digits than an f64
    // holds). Keep the actual decimal, including any exponent, through verified saves.
    let dir = TempDir::new("write-quote");
    let path = book_path(&dir.0, "Home");
    let mut d = crate::model::demo_more::held();
    let mut priced = 0;
    for (n, raw) in ["18.821670532226563", "15.28322989154136995", "0.1", "47426.000000000001", "1e-7"].iter().enumerate() {
        let body = format!(r#"{{"chart":{{"result":[{{"meta":{{"regularMarketPrice":{raw},"currency":"USD","regularMarketTime":1763640000}}}}],"error":null}}}}"#);
        let quote = crate::prices::source::parse_yahoo(&body).unwrap_or_else(|e| panic!("{e:?}"));
        if let Some(h) = d.holdings.get_mut(n) {
            h.quote = Some(quote);
            priced += 1;
        }
    }
    assert!(priced >= 2, "the demo holds enough holdings to carry the prices");
    write(&path, &d).unwrap_or_else(|e| panic!("{e}"));
    let back = read(&path).unwrap_or_else(|e| panic!("{e:?}"));
    let quotes = |d: &Data| d.holdings.iter().filter_map(|h| h.quote.as_ref().map(|q| q.price.clone())).collect::<Vec<_>>();
    assert_eq!(quotes(&back), quotes(&d));
    // Reopened and saved again (and again), it still reads back the same.
    write(&path, &back).unwrap_or_else(|e| panic!("{e}"));
    let again = read(&path).unwrap_or_else(|e| panic!("{e:?}"));
    write(&path, &again).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(quotes(&again), quotes(&d));
}

fn no_rename(_: &Path, _: &Path) -> Result<(), PlaceError> {
    Err(PlaceError::Io(io::ErrorKind::Unsupported.into()))
}

fn no_links(_: &Path, _: &Path) -> io::Result<()> {
    Err(rustix::io::Errno::PERM.into())
}

#[test]
fn external_copies_on_disks_without_links_or_exclusive_rename_reopen_with_their_own_revision() {
    use crate::books::{folder, revision};
    let key = Lock::with_cost("example only", Cost::TEST).unwrap();
    let data = demo::data();
    for lock in [None, Some(&key)] {
        let dir = TempDir::new("write-external");
        let path = dir.0.join("Copy.json");
        let bytes = file_bytes(&data, lock).unwrap();
        let check = |file: &Path| revision::verify(file, &data, lock, &bytes);
        let written = create_on(&path, &bytes, check, Destination::External, no_rename, no_links).unwrap();
        assert_eq!(written.check(&path).unwrap(), bytes);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(dir.files(), ["Copy.json"]);
        assert_eq!(read(&path).is_err(), lock.is_some());
        let access = if lock.is_some() { Access::Password("example only") } else { Access::None };
        let (reopened, reopened_key) = folder::read_with(&path, access).unwrap();
        assert_eq!(reopened_key.is_some(), lock.is_some());
        assert_eq!(to_bytes(&reopened).unwrap(), to_bytes(&data).unwrap());
    }
}

#[test]
fn only_external_copies_can_fall_back_and_only_after_both_operations_are_unsupported() {
    let dir = TempDir::new("write-atomic");
    let path = dir.0.join("Home.json");
    let checked = |tmp: &Path| {
        assert_ne!(tmp, path);
        assert!(!path.exists());
        Ok(fs::symlink_metadata(tmp)?.ino())
    };
    assert!(create_on(&path, b"book", checked, Destination::Book, no_rename, no_links).is_err());
    assert!(create_on(&path, b"copy", checked, Destination::External, no_rename, |_, _| Err(io::Error::other("disk error"))).is_err());
    assert!(dir.files().is_empty());
    let ino = create_on(&path, b"linked", checked, Destination::External, no_rename, |a, b| fs::hard_link(a, b)).unwrap();
    assert_eq!(ino, fs::metadata(&path).unwrap().ino());
    fs::remove_file(&path).unwrap();
    let ino = create_external_checked(&path, b"normal", checked).unwrap();
    assert_eq!(ino, fs::metadata(&path).unwrap().ino());
    assert_eq!(dir.files(), ["Home.json"]);
}

#[test]
fn direct_copy_refuses_an_existing_file_even_if_it_arrived_during_publication() {
    let dir = TempDir::new("write-race");
    let path = dir.0.join("Copy.json");
    let result = create_on(&path, b"copy", |_| Ok(()), Destination::External, no_rename, |_, dest| {
        fs::write(dest, b"outside")?;
        Err(io::ErrorKind::Unsupported.into())
    });
    assert!(matches!(result, Err(PlaceError::Exists)));
    assert!(matches!(create_external_checked(&path, b"local", |_| Ok(())), Err(PlaceError::Exists)));
    assert_eq!(fs::read(path).unwrap(), b"outside");
    assert_eq!(dir.files(), ["Copy.json"]);
}

#[test]
fn failed_direct_writes_and_checks_clean_up_only_our_own_file() {
    let dir = TempDir::new("write-direct");
    let path = dir.0.join("Copy.json");
    let failed = create_direct(&path, |file| {
        file.write_all(b"partial")?;
        Err::<(), _>(io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert!(dir.files().is_empty());
    for outside in [false, true] {
        let check = |file: &Path| {
            assert_eq!(fs::read(file)?, b"copy");
            if file != path { return Ok(()); }
            if outside {
                let other = dir.0.join("outside");
                fs::write(&other, b"outside")?;
                fs::rename(other, file)?;
            }
            Err(io::Error::other("verification failed"))
        };
        assert!(create_on(&path, b"copy", check, Destination::External, no_rename, no_links).is_err());
        if outside {
            assert_eq!(fs::read(&path).unwrap(), b"outside");
            assert_eq!(dir.files(), ["Copy.json"]);
        } else {
            assert!(dir.files().is_empty());
        }
    }
}

#[test]
fn a_folder_sync_that_fails_is_noted_never_an_error() {
    let dir = TempDir::new("dir-sync");
    let mut noted = Vec::new();
    sync_dir_with(&dir.0, |f| noted.push(f));
    assert!(noted.is_empty(), "a folder that is there syncs: {noted:?}");
    let gone = dir.0.join("not-there");
    sync_dir_with(&gone, |f| noted.push(f));
    assert_eq!(noted.len(), 1);
    assert!(noted[0].starts_with(&gone.display().to_string()), "{noted:?}");
    // A book written, exported and moved: each publish syncs its folder and still succeeds.
    let path = dir.0.join("Home.json");
    write(&path, &crate::model::demo::data()).unwrap();
    export(&dir.0.join("copy.json"), &crate::model::demo::data(), None).unwrap();
    move_no_clobber(&dir.0.join("copy.json"), &dir.0.join("moved.json")).unwrap();
    assert!(dir.0.join("moved.json").exists() && path.exists());
}
