use super::*;
use crate::model::{AccountCategory, demo};
use crate::testutil::TempDir;

const WAIT: Duration = Duration::from_secs(5);

#[test]
fn round_trip() {
    let dir = TempDir::new("round-trip");
    let data = demo::data();
    let store = Store::open(dir.0.clone());
    store.save(data.clone());
    assert!(store.flush(WAIT));
    assert_eq!(store.error(), None);
    assert_eq!(dir.files(), [FILE_NAME], "no temp file left behind");

    let loaded = load(&dir.0);
    assert_eq!(loaded.data, data);
    assert!(loaded.notice.is_none() && loaded.writable);
    let text = std::fs::read_to_string(store.path()).unwrap_or_default();
    assert!(text.contains("\"version\": 1"), "versioned JSON");
}

#[test]
fn missing_file_is_a_new_document() {
    let dir = TempDir::new("missing");
    let loaded = load(&dir.0.join("not-yet"));
    assert_eq!(loaded.data, Data::new_file());
    assert!(loaded.notice.is_none() && loaded.writable);
    assert!(dir.files().is_empty(), "loading creates nothing");
}

#[test]
fn corrupt_file_is_kept_and_never_overwritten() {
    let dir = TempDir::new("corrupt");
    let original = b"{\"version\": 1, \"accounts\": [ this is not json";
    std::fs::write(dir.0.join(FILE_NAME), original).ok();

    let loaded = load(&dir.0);
    assert_eq!(loaded.data, Data::new_file(), "starts empty");
    assert!(loaded.writable);
    let notice = loaded.notice.unwrap_or_default();
    assert!(notice.contains("couldn't read") && notice.contains(".corrupt-"), "{notice}");

    let files = dir.files();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].starts_with("money.json.corrupt-"), "{files:?}");
    let kept = dir.0.join(&files[0]);
    assert_eq!(std::fs::read(&kept).unwrap_or_default(), original, "the bad file is kept byte for byte");

    // Saving afterwards writes a new file beside the kept one, which stays untouched.
    let store = Store::open(dir.0.clone());
    let mut data = loaded.data;
    data.add_account("Checking", AccountCategory::Cash);
    store.save(data.clone());
    assert!(store.flush(WAIT));
    assert_eq!(load(&dir.0).data, data);
    assert_eq!(std::fs::read(&kept).unwrap_or_default(), original);

    // A second bad file gets its own name rather than replacing the first copy.
    std::fs::write(dir.0.join(FILE_NAME), b"[]").ok();
    let again = load(&dir.0);
    assert!(again.notice.is_some());
    assert_eq!(dir.files().iter().filter(|f| f.contains(".corrupt-")).count(), 2);
}

#[test]
fn newer_or_unversioned_files_are_set_aside() {
    for (tag, json, says) in [
        ("newer", r#"{"version": 99, "accounts": []}"#, "newer version"),
        ("unversioned", r#"{"accounts": []}"#, "no version"),
        ("wrong-shape", r#"{"version": 1, "accounts": 7}"#, "unexpected contents"),
    ] {
        let dir = TempDir::new(tag);
        std::fs::write(dir.0.join(FILE_NAME), json).ok();
        let loaded = load(&dir.0);
        let notice = loaded.notice.unwrap_or_default();
        assert!(notice.contains(says), "{tag}: {notice}");
        assert!(!dir.0.join(FILE_NAME).exists(), "{tag}: original moved aside");
    }
}

#[test]
fn unknown_fields_load() {
    let dir = TempDir::new("unknown");
    let json = r#"{"version": 1, "someday": true, "settings": {"currency_symbol": "€", "theme": "x"}}"#;
    std::fs::write(dir.0.join(FILE_NAME), json).ok();
    let loaded = load(&dir.0);
    assert!(loaded.notice.is_none());
    assert_eq!(loaded.data.symbol(), "€");
}

#[test]
fn quick_edits_coalesce_into_few_writes() {
    let dir = TempDir::new("coalesce");
    let store = Store::with_timing(dir.0.clone(), Duration::from_millis(200), Duration::from_secs(10));
    let mut data = Data::new_file();
    for i in 0..50 {
        data.add_account(&format!("Account {i}"), AccountCategory::Cash);
        store.save(data.clone());
    }
    assert!(store.flush(WAIT));
    assert_eq!(store.writes(), 1);
    assert_eq!(load(&dir.0).data.accounts.len(), 50);
}

#[test]
fn debounced_write_happens_without_flush_and_on_drop() {
    let dir = TempDir::new("debounce");
    let store = Store::with_timing(dir.0.clone(), Duration::from_millis(20), Duration::from_millis(100));
    store.save(Data::new_file());
    let start = Instant::now();
    while store.writes() == 0 && start.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(store.writes(), 1);

    let mut data = Data::new_file();
    data.settings.currency_symbol = "£".into();
    let slow = Store::with_timing(dir.0.clone(), Duration::from_secs(60), Duration::from_secs(60));
    slow.save(data);
    drop(slow);
    assert_eq!(load(&dir.0).data.symbol(), "£", "dropping the store writes what was pending");
}

#[test]
fn write_errors_are_reported() {
    let dir = TempDir::new("error");
    // The data "folder" is a file, so creating it fails.
    let blocker = dir.0.join("blocker");
    std::fs::write(&blocker, b"x").ok();
    let store = Store::open(blocker.join("inner"));
    store.save(Data::new_file());
    assert!(store.flush(WAIT));
    assert!(store.error().is_some_and(|e| e.starts_with("Couldn't save")));
}

#[test]
fn data_dir_prefers_the_environment_override() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| std::ffi::OsString::from(v))
    };
    assert_eq!(data_dir_with(env(&[("MONEY_DATA_DIR", "/tmp/m"), ("HOME", "/h")])), Some(PathBuf::from("/tmp/m")));
    let fallback = data_dir_with(env(&[("MONEY_DATA_DIR", ""), ("HOME", "/h")]));
    assert!(fallback.as_deref().is_some_and(|p| p.starts_with("/h") && p.ends_with("Money")), "{fallback:?}");
}
