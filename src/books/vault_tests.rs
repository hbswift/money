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

#[test]
fn the_window_keeps_the_key_for_the_set_time_and_survives_a_restart() {
    let v = Vault::scripted(false);
    assert_eq!(v.policy(), LockAfter::Hours12, "12 hours unless changed");
    let (lock, e) = book("pw");
    assert!(v.recall(&e).is_none(), "nothing before the first unlock");
    let s = v.remember(&lock);
    assert_eq!((s.unlocked_at, s.window, s.locks_at(v.policy())), (T0, 12 * HOUR, Some(T0 + 12 * HOUR)));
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
fn shortening_the_time_applies_at_once_and_lengthening_from_the_next_unlock() {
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
    assert_eq!(v.fingerprint(&e, "Home"), Ok(None), "nothing kept until the offer is accepted");
    v.enable_touch_id(&lock).unwrap_or_else(|e| panic!("{e}"));
    assert!(v.touch_id_on(&id) && v.remember(&lock).touch_id);
    v.script_fingerprints(&[false, true]);
    assert_eq!(v.fingerprint(&e, "Home"), Ok(None), "no fingerprint, no key");
    assert!(v.fingerprint(&e, "Home").ok().flatten().is_some_and(|k| k == lock));
    // The Touch ID item outlives the window; forgetting the window leaves it.
    v.forget_window(&id);
    assert!(v.touch_id_on(&id));
    v.forget(&id);
    assert!(!v.touch_id_on(&id) && v.recall(&e).is_none());
    // A Mac without a sensor can't turn it on.
    let plain = Vault::scripted(false);
    assert!(plain.enable_touch_id(&lock).is_err() && !plain.remember(&lock).can_touch_id);
}

#[test]
fn a_keychain_carried_to_another_mac_unlocks_nothing_there() {
    let v = Vault::scripted(true);
    let (lock, e) = book("pw");
    v.remember(&lock);
    v.enable_touch_id(&lock).unwrap_or_else(|e| panic!("{e}"));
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
