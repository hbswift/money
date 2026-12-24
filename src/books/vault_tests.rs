use super::*;
use crate::books::crypt::{Cost, seal};
use crate::model::BookColor;

fn book(password: &str) -> (Lock, Envelope) {
    let lock = Lock::with_cost(password, Cost::TEST).unwrap_or_else(|e| panic!("{e}"));
    let file = seal(b"{}", &lock, BookColor::Blue, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    (lock, Envelope::parse(&file).unwrap_or_else(|e| panic!("{e:?}")))
}

const T0: u64 = 1_800_000_000;
const HOUR: u64 = 3_600;

impl Vault {
    /// This vault in a session where `ioreg` gave no hardware UUID.
    pub(crate) fn without_this_macs_id(&self) -> Vault {
        Vault { device: None, ..self.clone() }
    }

    /// This vault in a session where the Keychain gives nothing back, which a denied prompt
    /// comes to as well. What it holds is still there afterwards.
    pub(crate) fn with_unreadable_items(&self) -> Vault {
        Vault { creds: Credentials::memory(), ..self.clone() }
    }
}

#[test]
fn the_window_keeps_the_key_for_the_set_time_and_survives_a_restart() {
    let v = Vault::scripted(false);
    assert_eq!(v.policy(), LockAfter::Hours12, "12 hours unless changed");
    let (lock, e) = book("pw");
    assert!(v.recall(&e).is_none(), "nothing before the first unlock");
    let s = v.remember(&lock);
    assert_eq!((s.last_active, s.window, s.locks_at(v.policy())), (T0, 12 * HOUR, Some(T0 + 12 * HOUR)));
    // "Quitting the app": only the Keychain (the same credentials) is left.
    let later = v.clone();
    later.set_now(T0 + 11 * HOUR);
    let (key, again) = later.recall(&e).unwrap_or_else(|| panic!("still within the window"));
    assert!(key == lock);
    assert_eq!(again.locks_at(later.policy()), Some(T0 + 12 * HOUR), "counted from the unlock, not from now");
    assert_eq!(e.open_with(&key).ok().as_deref(), Some(&b"{}"[..]), "what is kept is the key that opens the book");
    // When the time is up the item is removed, and stays gone.
    later.set_now(T0 + 12 * HOUR);
    assert!(later.recall(&e).is_none());
    later.set_now(T0 + HOUR);
    assert!(later.recall(&e).is_none(), "removed when it was found expired");
}

#[test]
fn a_stored_window_is_capped_at_its_saved_expiry_until_explicitly_updated() {
    let v = Vault::scripted(false);
    let (lock, e) = book("pw");
    v.set_policy(LockAfter::Hour1);
    let s = v.remember(&lock);
    v.set_now(T0 + 2 * HOUR / 3);
    // Lengthened to a week: this unlock still ends after its hour.
    v.set_policy(LockAfter::Week1);
    assert_eq!(s.locks_at(v.policy()), Some(T0 + HOUR));
    assert!(v.recall(&e).is_some());
    // Shortened to 15 minutes: it is already over.
    v.set_policy(LockAfter::Minutes15);
    assert_eq!(s.locks_at(v.policy()), Some(T0 + 15 * 60));
    assert!(v.recall(&e).is_none());
    // "Every time the app opens" keeps nothing at all, and removes what was kept.
    v.set_policy(LockAfter::Hours12);
    v.remember(&lock);
    v.set_policy(LockAfter::EveryTime);
    let s = v.remember(&lock);
    assert_eq!((s.window, s.locks_at(v.policy())), (0, None));
    v.set_policy(LockAfter::Week1);
    assert!(v.recall(&e).is_none());
}

#[test]
fn a_fingerprint_releases_the_key_only_when_given_and_only_once_accepted() {
    let v = Vault::scripted(true);
    let (lock, e) = book("pw");
    let id = lock.salt_id();
    assert!(!v.touch_id_on(&id));
    assert_eq!(v.fingerprint(&e, "Home"), Ok(None), "nothing kept until it is turned on");
    // Turning it on asks for a fingerprint first: without one nothing is kept, and why is said.
    let why = v.enable_touch_id(&lock, "Home").err().unwrap_or_else(|| panic!("no fingerprint was given"));
    assert!(why.contains("no fingerprint was given") && !v.touch_id_on(&id), "{why}");
    v.script_fingerprints(&[true]);
    v.enable_touch_id(&lock, "Home").unwrap_or_else(|e| panic!("{e}"));
    assert!(v.touch_id_on(&id) && v.remember(&lock).touch_id);
    v.script_fingerprints(&[false, true]);
    assert_eq!(v.fingerprint(&e, "Home"), Ok(None), "no fingerprint, no key");
    assert!(v.fingerprint(&e, "Home").ok().flatten().is_some_and(|k| k == lock));
    // The Touch ID item outlives the window; forgetting the window leaves it.
    assert_eq!(v.forget_window(&id), Ok(()));
    assert!(v.touch_id_on(&id));
    v.forget(&id);
    assert!(!v.touch_id_on(&id) && v.recall(&e).is_none());
    // A Mac without a sensor can't turn it on, and says what to do.
    let plain = Vault::scripted(false);
    let why = plain.enable_touch_id(&lock, "Home").err().unwrap_or_else(|| panic!("no sensor"));
    assert!(why.contains("can't be used on this Mac") && !plain.remember(&lock).can_touch_id, "{why}");
    // A changed password's new key takes Touch ID over without a fingerprint.
    let (next, _) = book("pw 2");
    v.carry_touch_id(&next);
    assert!(v.touch_id_on(&next.salt_id()));
}

#[test]
fn every_keychain_and_touch_id_call_is_logged_without_a_secret() {
    let v = Vault::scripted(true);
    let (lock, e) = book("the password");
    v.remember(&lock);
    v.script_fingerprints(&[true, false]);
    v.enable_touch_id(&lock, "Home").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(v.fingerprint(&e, "Home"), Ok(None));
    v.forget(&lock.salt_id());
    let log = v.log();
    for said in [
        "[keychain] wrote the unlock-window item",
        "[touch-id] asked to turn on Touch ID for the Money book \u{201c}Home\u{201d}: a fingerprint was given",
        "[keychain] wrote the Touch ID item",
        "[touch-id] turned on for \u{201c}Home\u{201d}",
        "[touch-id] asked to unlock the Money book \u{201c}Home\u{201d}: not given",
        "[keychain] deleted the unlock-window item",
        "[keychain] deleted the Touch ID item",
    ] {
        assert!(log.has(said), "{said}\n{:#?}", log.recent());
    }
    // A Mac without a sensor says so in the log.
    let plain = Vault::scripted(false);
    assert!(!plain.can_touch_id() && plain.log().has("[touch-id] not available"));
    // Nothing of the key, the salt that names the items, or the password is written down.
    let all = log.recent_text();
    let key = B64.encode(lock.key_bytes());
    assert!(!all.contains(&key) && !all.contains(&lock.salt_id()) && !all.contains("the password"), "{all}");
}

#[test]
fn a_keychain_carried_to_another_mac_unlocks_nothing_there() {
    let v = Vault::scripted(true);
    let (lock, e) = book("pw");
    v.remember(&lock);
    v.script_fingerprints(&[true]);
    v.enable_touch_id(&lock, "Home").unwrap_or_else(|e| panic!("{e}"));
    let other = v.on_another_mac();
    other.script_fingerprints(&[true]);
    assert!(other.recall(&e).is_none(), "the window's key is this Mac's only");
    assert!(!other.touch_id_on(&lock.salt_id()));
    assert_eq!(other.fingerprint(&e, "Home"), Ok(None));
    // And the stale items were removed, not left lying about.
    assert!(v.recall(&e).is_none() && !v.touch_id_on(&lock.salt_id()));
}

#[test]
fn another_books_items_dont_open_this_one_and_what_is_stored_is_not_the_password() {
    let v = Vault::scripted(true);
    let (a, ea) = book("the same password");
    let (b, eb) = book("the same password");
    v.remember(&a);
    assert!(v.recall(&eb).is_none(), "one password per book: each has its own salt, key and items");
    v.remember(&b);
    let (ka, _) = v.recall(&ea).unwrap_or_else(|| panic!("a"));
    assert!(ka == a && eb.open_with(&ka).is_err());
    let raw = v.creds.read_account(WINDOW, &a.salt_id()).ok().flatten().unwrap_or_else(|| panic!("the item"));
    let text = String::from_utf8_lossy(raw.secret()).into_owned();
    assert!(!text.contains("the same password") && text.contains("test-device"));
    assert_eq!(LockAfter::ALL.len(), 7);
    assert!(LockAfter::ALL.iter().all(|x| LockAfter::from_id(x.id()) == Some(*x)));
}

#[test]
fn a_keychain_that_wont_delete_says_so_and_an_unknown_mac_deletes_nothing() {
    let v = Vault::scripted(true);
    let (lock, e) = book("pw");
    let id = lock.salt_id();
    v.remember(&lock);
    v.script_fingerprints(&[true]);
    v.enable_touch_id(&lock, "Home").unwrap_or_else(|e| panic!("{e}"));
    // This Mac's id couldn't be read this time: the items are of no use now, and are kept,
    // since they may well be this Mac's (the Touch ID offer is never made again).
    let unknown = Vault { device: None, ..v.clone() };
    assert!(unknown.recall(&e).is_none() && !unknown.touch_id_on(&id));
    assert!(v.recall(&e).is_some() && v.touch_id_on(&id), "nothing was deleted");
    // The Keychain refuses to delete: turning Touch ID off and forgetting the window fail
    // out loud, and both items are still there.
    v.refuse_deletes();
    assert!(v.disable_touch_id(&id).is_err() && v.touch_id_on(&id));
    // The window's key is still in the Keychain, and isn't used again this session until
    // the book is unlocked properly.
    assert!(v.forget_window(&id).is_err() && v.recall(&e).is_none());
    assert!(v.log().has("it isn't used"));
    v.remember(&lock);
    assert!(v.recall(&e).is_some());
    assert!(v.log().has("deleting the Touch ID item"));
}

#[test]
fn a_window_that_ran_out_and_couldnt_be_deleted_isnt_brought_back_by_a_longer_setting() {
    let v = Vault::scripted(false);
    let (lock, e) = book("pw");
    v.remember(&lock); // twelve hours
    // Two hours on, the time is shortened to one hour: the window has run out. The Keychain
    // won't delete its item.
    v.set_now(T0 + 2 * HOUR);
    v.set_policy(LockAfter::Hour1);
    v.refuse_deletes();
    assert!(v.recall(&e).is_none());
    // Twelve hours again: the item is still there and would be within its window, but the
    // book was locked, and locked stays locked until it is unlocked properly.
    v.set_policy(LockAfter::Hours12);
    assert!(v.recall(&e).is_none());
    v.remember(&lock);
    assert!(v.recall(&e).is_some());
}
