use super::*;
use crate::books::crypt::{Cost, Lock};
use crate::books::folder::{book_path, file_bytes, to_bytes};
use crate::model::demo;
use crate::testutil::TempDir;

fn aside(root: &Path, file: &str, bytes: &[u8]) -> PathBuf {
    let dir = books_dir(root);
    std::fs::create_dir_all(&dir).ok();
    let p = dir.join(file);
    std::fs::write(&p, bytes).unwrap_or_else(|e| panic!("{e}"));
    p
}

#[test]
fn a_book_an_older_money_set_aside_is_put_back() {
    let dir = TempDir::new("recover-back");
    let bytes = to_bytes(&demo::data()).unwrap_or_default();
    let kept = aside(&dir.0, "Home.json.corrupt-20261120-091500", &bytes);
    assert_eq!(put_back(&dir.0), vec![Recovered::PutBack { file: "Home.json".into() }]);
    assert!(!kept.exists());
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).unwrap_or_default(), bytes);
    assert_eq!(Recovered::PutBack { file: "Home.json".into() }.words(), "Put Home.json back in Books.");
}

#[test]
fn a_damaged_file_stays_aside() {
    let dir = TempDir::new("recover-damaged");
    let kept = aside(&dir.0, "Home.json.corrupt-20261120-091500", b"{\"version\": 1, \"accounts\": [");
    assert!(put_back(&dir.0).is_empty());
    assert!(kept.exists());
    assert!(!book_path(&dir.0, "Home").exists());
}

#[test]
fn a_taken_name_leaves_the_file_aside_and_says_so() {
    let dir = TempDir::new("recover-taken");
    let bytes = to_bytes(&demo::data()).unwrap_or_default();
    aside(&dir.0, "Home.json", b"{\"version\": 2, \"accounts\": [], \"settings\": {}}");
    let kept = aside(&dir.0, "Home.json.corrupt-20261120-091500", &bytes);
    let found = put_back(&dir.0);
    assert!(matches!(&found[..], [Recovered::Taken { file, aside }] if file == "Home.json" && aside.starts_with("Home.json.corrupt-")));
    assert!(found[0].words().starts_with("Home.json is already in Books. The other file was left where it was, as Home.json.corrupt-"));
    assert!(kept.exists());
}

#[test]
fn the_newest_of_several_is_the_one_put_back() {
    let dir = TempDir::new("recover-newest");
    let mut older = demo::data();
    older.settings.currency_symbol = "€".into();
    aside(&dir.0, "Home.json.corrupt-20261101-080000", &to_bytes(&older).unwrap_or_default());
    let newer = to_bytes(&demo::data()).unwrap_or_default();
    aside(&dir.0, "Home.json.corrupt-20261120-091500", &newer);
    assert_eq!(put_back(&dir.0).len(), 1);
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).unwrap_or_default(), newer);
}

/// Opus round 3, 3: a tenth file set aside in the same second is newer than the ninth.
#[test]
fn a_tenth_set_aside_in_one_second_is_newer_than_the_ninth() {
    let dir = TempDir::new("recover-tenth");
    let mut older = demo::data();
    older.settings.currency_symbol = "€".into();
    aside(&dir.0, "Home.json.corrupt-20261120-091500-9", &to_bytes(&older).unwrap_or_default());
    let newer = to_bytes(&demo::data()).unwrap_or_default();
    aside(&dir.0, "Home.json.corrupt-20261120-091500-10", &newer);
    aside(&dir.0, "Home.json.corrupt-20261120-091500", &to_bytes(&older).unwrap_or_default());
    assert_eq!(put_back(&dir.0).len(), 1);
    assert_eq!(std::fs::read(book_path(&dir.0, "Home")).unwrap_or_default(), newer);
}

#[test]
fn an_encrypted_book_is_recognised_without_its_password() {
    let dir = TempDir::new("recover-encrypted");
    let lock = Lock::with_cost("example only", Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    let bytes = file_bytes(&demo::data(), Some(&lock)).unwrap_or_default();
    aside(&dir.0, "Cabin.json.corrupt-20261120-091500", &bytes);
    assert_eq!(put_back(&dir.0), vec![Recovered::PutBack { file: "Cabin.json".into() }]);
}

/// Astra round 2, 13: a live book whose name merely contains the marker is left alone; only
/// the corrupt-file rule's own names (a stamp, and a number when taken) are files aside.
#[test]
fn a_live_book_whose_name_contains_the_marker_is_left_alone() {
    let dir = TempDir::new("recover-live");
    let bytes = to_bytes(&demo::data()).unwrap_or_default();
    let live = aside(&dir.0, "House.json.corrupt-recovery.json", &bytes);
    let other = aside(&dir.0, "Cabin.json.corrupt-20261120-091500.json", &bytes);
    assert!(put_back(&dir.0).is_empty());
    assert!(live.exists() && other.exists());
    assert!(!book_path(&dir.0, "House").exists());
    assert_eq!(aside_parts("Home.json.corrupt-20261120-091500"), Some(("Home".into(), "20261120-091500".into())));
    assert_eq!(aside_parts("Home.json.corrupt-20261120-091500-2"), Some(("Home".into(), "20261120-091500-2".into())));
    assert_eq!(aside_parts("A.json.corrupt-x.json.corrupt-20261120-091500"), Some(("A.json.corrupt-x".into(), "20261120-091500".into())));
    assert_eq!(aside_parts("Home.json.corrupt-2026112-091500"), None);
    assert_eq!(aside_parts("Home.json.corrupt-20261120-091500-"), None);
}
