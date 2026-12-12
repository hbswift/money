//! The Keychain's side of a book with a password: the unlock window and Touch ID ([`Vault`]),
//! this Mac's time-to-lock ([`LockAfter`]) and what the app is told about a book's lock
//! ([`Security`]). This session's keys are [`Keys`] (`keys.rs`).
//!
//! See `ENCRYPTION.md` beside this file for what is kept where and why.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use super::crypt::Lock;
pub use super::keys::Keys;
use super::touch_id;
use crate::log::Log;

use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use rune::credentials::Credentials;
use serde::{Deserialize, Serialize};

use super::crypt::Envelope;

/// The Keychain service of the unlock-window items, and of the Touch ID items. The account is
/// the book's salt.
const WINDOW: &str = "local.money.app.unlocked";
const TOUCH_ID: &str = "local.money.app.touch-id";

/// How long a book stays unlocked on this Mac after its password (or a fingerprint) is given.
/// One setting for every book; each book counts from its own unlock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LockAfter {
    /// Ask every time the app opens: nothing is kept for the window.
    EveryTime,
    Minutes15,
    Hour1,
    Hours4,
    #[default]
    Hours12,
    Day1,
    Week1,
}

impl LockAfter {
    pub const ALL: [LockAfter; 7] =
        [LockAfter::EveryTime, LockAfter::Minutes15, LockAfter::Hour1, LockAfter::Hours4, LockAfter::Hours12, LockAfter::Day1, LockAfter::Week1];

    pub fn seconds(self) -> u64 {
        match self {
            LockAfter::EveryTime => 0,
            LockAfter::Minutes15 => 15 * 60,
            LockAfter::Hour1 => 3_600,
            LockAfter::Hours4 => 4 * 3_600,
            LockAfter::Hours12 => 12 * 3_600,
            LockAfter::Day1 => 24 * 3_600,
            LockAfter::Week1 => 7 * 24 * 3_600,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LockAfter::EveryTime => "Every time the app opens",
            LockAfter::Minutes15 => "After 15 minutes",
            LockAfter::Hour1 => "After 1 hour",
            LockAfter::Hours4 => "After 4 hours",
            LockAfter::Hours12 => "After 12 hours",
            LockAfter::Day1 => "After 1 day",
            LockAfter::Week1 => "After 1 week",
        }
    }

    /// The name it is remembered under in this Mac's preferences.
    pub fn id(self) -> &'static str {
        match self {
            LockAfter::EveryTime => "every-time",
            LockAfter::Minutes15 => "15m",
            LockAfter::Hour1 => "1h",
            LockAfter::Hours4 => "4h",
            LockAfter::Hours12 => "12h",
            LockAfter::Day1 => "1d",
            LockAfter::Week1 => "1w",
        }
    }

    pub fn from_id(id: &str) -> Option<LockAfter> {
        LockAfter::ALL.into_iter().find(|x| x.id() == id)
    }
}

/// Asking for a fingerprint.
#[derive(Clone)]
pub enum Presence {
    /// Touch ID, where the Mac has it (`touch_id.rs`: LocalAuthentication, in this process).
    System,
    /// Tests: whether there is a sensor, and what the next fingerprints answer.
    Scripted { available: bool, answers: Arc<Mutex<Vec<bool>>> },
}

impl Presence {
    /// Whether a fingerprint can be asked for on this Mac; if not, why.
    fn available(&self) -> Result<(), String> {
        match self {
            Presence::System => touch_id::available().map_err(|r| r.to_string()),
            Presence::Scripted { available: true, .. } => Ok(()),
            Presence::Scripted { available: false, .. } => Err("no fingerprint sensor (scripted)".into()),
        }
    }

    /// Asks for a fingerprint, saying `reason`. `Ok(false)`: it wasn't given (cancelled, no
    /// match), with the system's words for it. `Err`: it couldn't be asked for.
    fn confirm(&self, reason: &str) -> Result<(bool, String), String> {
        match self {
            Presence::System => match touch_id::confirm(reason) {
                Ok(()) => Ok((true, "a fingerprint was given".into())),
                // Failed to match, cancelled by the person, "Use Password…", cancelled by the
                // system (the Mac slept, another app came forward) or by the app.
                Err(r) if matches!(r.code, -1 | -2 | -3 | -4 | -9) => Ok((false, r.to_string())),
                Err(r) => Err(r.to_string()),
            },
            Presence::Scripted { available: false, .. } => Err("Touch ID isn't available".into()),
            Presence::Scripted { answers, .. } => {
                let mut a = answers.lock().unwrap_or_else(PoisonError::into_inner);
                let given = if a.is_empty() { false } else { a.remove(0) };
                Ok((given, "scripted".into()))
            }
        }
    }
}

/// This Mac's hardware UUID (`ioreg`), which the Keychain items carry so that they unlock
/// nothing on another Mac. Without one, nothing is remembered.
#[cfg(target_os = "macos")]
fn system_device() -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().find(|l| l.contains("IOPlatformUUID"))?;
    let id = line.rsplit('"').nth(1)?.trim().to_owned();
    (id.len() >= 8).then_some(id)
}

#[cfg(not(target_os = "macos"))]
fn system_device() -> Option<String> {
    None
}

/// What a Keychain item holds: the key, which Mac it is for, and for the window when it was
/// unlocked and when that stops counting.
#[derive(Serialize, Deserialize)]
struct Item {
    v: u32,
    device: String,
    key: String,
    #[serde(default)]
    at: u64,
    #[serde(default)]
    until: u64,
}

/// The item's copy of the key (base64, as written and as read back) doesn't outlive it.
impl Drop for Item {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.key);
    }
}

/// What the app is told about the open book's lock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Security {
    /// The book's salt: what names it in this Mac's preferences.
    pub id: String,
    /// When it was unlocked (seconds since 1970), and how long the setting then gave it.
    pub unlocked_at: u64,
    pub window: u64,
    /// A fingerprint unlocks it on this Mac.
    pub touch_id: bool,
    /// This Mac can ask for a fingerprint.
    pub can_touch_id: bool,
}

/// When a book unlocked at `at` for `window` seconds asks again under `policy` now (shortening
/// applies at once, lengthening from the next unlock); `None`: not on a timer ("every time
/// the app opens").
pub fn locks_at(at: u64, window: u64, policy: LockAfter) -> Option<u64> {
    let window = window.min(policy.seconds());
    (window > 0).then(|| at + window)
}

impl Security {
    /// When the book asks again under `policy` now ([`locks_at`]).
    pub fn locks_at(&self, policy: LockAfter) -> Option<u64> {
        locks_at(self.unlocked_at, self.window, policy)
    }
}

/// The Keychain as Money uses it: the unlock window and Touch ID. It also carries the app's
/// log to the store's thread, which is where every file, Keychain and Touch ID call is made.
#[derive(Clone)]
pub struct Vault {
    creds: Credentials,
    /// This Mac's hardware UUID; `None`: unknown, so nothing is remembered.
    device: Option<String>,
    pub presence: Presence,
    policy: Arc<Mutex<LockAfter>>,
    /// Seconds since 1970; tests move it.
    clock: Arc<AtomicU64>,
    real_clock: bool,
    /// Where every Keychain and Touch ID call, and what it answered, is written down (never
    /// what an item holds, or the salt that names it).
    log: Log,
    /// Tests: the Keychain refuses to delete (a failure the in-memory one can't have).
    refuse_deletes: Arc<std::sync::atomic::AtomicBool>,
    /// Books (by salt) whose unlock-window key the Keychain wouldn't delete when they were
    /// locked: for the rest of this session that key opens nothing, until the book is
    /// unlocked with its password or a fingerprint. ("Locked here" has to mean locked.)
    kept: Arc<Mutex<Vec<String>>>,
}

/// A Keychain item's kind, in the log's words.
fn kind(service: &str) -> &'static str {
    if service == TOUCH_ID { "the Touch ID item" } else { "the unlock-window item" }
}

impl Vault {
    /// The real one: the Mac's Keychain (in a headless run, Rune's in-memory stand-in) and
    /// Touch ID, with the log the app writes.
    pub fn system(policy: LockAfter, log: Log) -> Vault {
        let device = system_device();
        if device.is_none() {
            log.line("keychain", "this Mac's hardware UUID couldn't be read (ioreg), so no key will be kept in the Keychain: books ask for their password every time, and Touch ID can't be turned on");
        }
        Vault { creds: Credentials::system(), device, presence: Presence::System, policy: Arc::new(Mutex::new(policy)), clock: Arc::default(), real_clock: true, log, refuse_deletes: Arc::default(), kept: Arc::default() }
    }

    /// A vault of its own in memory, with no fingerprint sensor: what every `Store` gets unless
    /// `main` hands it the real one. Tests and scenes can never reach the Keychain through it.
    pub fn memory() -> Vault {
        Vault::scripted(false)
    }

    /// In memory, with a scripted fingerprint sensor (`touch_id`: whether there is one) and a
    /// clock tests set with [`Vault::set_now`].
    pub fn scripted(touch_id: bool) -> Vault {
        Vault {
            creds: Credentials::memory(),
            device: Some("test-device".into()),
            presence: Presence::Scripted { available: touch_id, answers: Arc::default() },
            policy: Arc::default(),
            clock: Arc::new(AtomicU64::new(1_800_000_000)),
            real_clock: false,
            log: Log::memory(),
            refuse_deletes: Arc::default(),
            kept: Arc::default(),
        }
    }

    /// The log (the app's, in the real app; in memory in tests).
    pub fn log(&self) -> &Log {
        &self.log
    }

    /// Whether a fingerprint can be asked for on this Mac now.
    pub fn can_touch_id(&self) -> bool {
        match self.presence.available() {
            Ok(()) => true,
            Err(why) => {
                self.log.line("touch-id", format!("not available: {why}"));
                false
            }
        }
    }

    /// Asks for a fingerprint, saying `reason`; what was answered goes in the log.
    fn ask_fingerprint(&self, reason: &str) -> Result<bool, String> {
        let said = self.presence.confirm(reason);
        match &said {
            Ok((true, _)) => self.log.line("touch-id", format!("asked to {reason}: a fingerprint was given")),
            Ok((false, why)) => self.log.line("touch-id", format!("asked to {reason}: not given: {why}")),
            Err(why) => self.log.line("touch-id", format!("asked to {reason}: couldn't be asked: {why}")),
        }
        said.map(|(given, _)| given)
    }

    pub fn now(&self) -> u64 {
        if self.real_clock {
            return std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        }
        self.clock.load(Ordering::Relaxed)
    }

    /// Tests: the time.
    pub fn set_now(&self, secs: u64) {
        self.clock.store(secs, Ordering::Relaxed);
    }

    /// Tests: what the next fingerprints answer.
    pub fn script_fingerprints(&self, next: &[bool]) {
        if let Presence::Scripted { answers, .. } = &self.presence {
            *answers.lock().unwrap_or_else(PoisonError::into_inner) = next.to_vec();
        }
    }

    /// Tests: a copy of this vault as another Mac would see the same Keychain.
    pub fn on_another_mac(&self) -> Vault {
        Vault { device: Some("another-device".into()), ..self.clone() }
    }

    pub fn policy(&self) -> LockAfter {
        *self.policy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes how long books stay unlocked (this Mac's setting).
    pub fn set_policy(&self, policy: LockAfter) {
        *self.policy.lock().unwrap_or_else(PoisonError::into_inner) = policy;
    }

    fn read(&self, service: &str, id: &str) -> Option<Item> {
        let found = match self.creds.read_account(service, id) {
            Ok(Some(found)) => found,
            Ok(None) => return None,
            Err(e) => {
                // Denied is what a Keychain prompt answered "Deny" gives (a new build of an
                // ad-hoc signed app is a stranger to the items an older build made).
                self.log.line("keychain", format!("reading {}: {e}", kind(service)));
                return None;
            }
        };
        let Ok(item) = serde_json::from_slice::<Item>(found.secret()) else {
            self.log.line("keychain", format!("reading {}: it isn't one Money wrote", kind(service)));
            return None;
        };
        // This Mac couldn't be told just now (`ioreg` gave no id): the item unlocks nothing
        // this time, and it is kept, since it may well be this Mac's.
        let Some(device) = self.device.as_deref() else {
            self.log.line("keychain", format!("reading {}: this Mac's id isn't known, so it isn't used", kind(service)));
            return None;
        };
        // Made on another Mac (a migrated Keychain): it unlocks nothing here.
        if device != item.device.as_str() {
            self.log.line("keychain", format!("{} was made on another Mac: deleted", kind(service)));
            self.delete(service, id).ok();
            return None;
        }
        Some(item)
    }

    fn write(&self, service: &str, lock: &Lock, at: u64, until: u64) -> Result<(), String> {
        let Some(device) = self.device.clone() else { return Err("this Mac couldn't be identified".into()) };
        let item = Item { v: 1, device, key: B64.encode(lock.key_bytes()), at, until };
        let bytes = zeroize::Zeroizing::new(serde_json::to_vec(&item).map_err(|e| e.to_string())?);
        let said = self.creds.write_account(service, &lock.salt_id(), &bytes).map_err(|e| e.to_string());
        match &said {
            Ok(()) => self.log.line("keychain", format!("wrote {}", kind(service))),
            Err(e) => self.log.line("keychain", format!("writing {}: {e}", kind(service))),
        }
        said
    }

    /// Deletes an item. `Err`: the Keychain kept it (logged); an item that wasn't there is
    /// no failure.
    fn delete(&self, service: &str, id: &str) -> Result<(), String> {
        let said = if self.refuse_deletes.load(Ordering::Relaxed) {
            Err("refused (scripted)".to_owned())
        } else {
            self.creds.delete_account(service, id).map_err(|e| e.to_string())
        };
        match said {
            Ok(true) => self.log.line("keychain", format!("deleted {}", kind(service))),
            Ok(false) => {}
            Err(e) => {
                self.log.line("keychain", format!("deleting {}: {e}", kind(service)));
                return Err(e);
            }
        }
        Ok(())
    }

    /// Tests: from now on the Keychain refuses to delete.
    #[cfg(test)]
    pub fn refuse_deletes(&self) {
        self.refuse_deletes.store(true, Ordering::Relaxed);
    }

    fn lock_of(item: &Item, e: &Envelope) -> Option<Lock> {
        let key = zeroize::Zeroizing::new(B64.decode(&item.key).ok()?);
        Lock::from_key(&key, e.cost, e.salt)
    }

    /// After a successful unlock: keeps the key for the window (nothing under "every time").
    /// Returns what the app shows about it.
    pub fn remember(&self, lock: &Lock) -> Security {
        let (now, window) = (self.now(), self.policy().seconds());
        let id = lock.salt_id();
        // Unlocked properly: a key the Keychain kept at an earlier lock is in use again.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).retain(|k| *k != id);
        if window == 0 {
            self.delete(WINDOW, &id).ok();
        } else {
            self.write(WINDOW, lock, now, now + window).ok();
        }
        self.security(&id, now, window)
    }

    /// What the app shows about a book whose lock is `id`, unlocked at `at` for `window`.
    pub fn security(&self, id: &str, at: u64, window: u64) -> Security {
        Security { id: id.to_owned(), unlocked_at: at, window, touch_id: self.touch_id_on(id), can_touch_id: self.can_touch_id() }
    }

    /// The key kept for the window, if it is still running: until the unlock time plus the
    /// shorter of the setting then and the setting now. An item past it is deleted.
    pub fn recall(&self, e: &Envelope) -> Option<(Lock, Security)> {
        let id = e.salt_id();
        // Locked this session, though the Keychain kept its key: the key isn't used.
        if self.kept.lock().unwrap_or_else(PoisonError::into_inner).contains(&id) {
            self.log.line("keychain", "the unlock-window item couldn't be deleted when the book was locked: it isn't used");
            return None;
        }
        let item = self.read(WINDOW, &id)?;
        let window = item.until.saturating_sub(item.at).min(self.policy().seconds());
        let now = self.now();
        if now >= item.at + window || now < item.at {
            self.log.line("keychain", "the unlock window has run out: the book asks again");
            // Through `forget_window`: an item the Keychain keeps is marked as not to be
            // used, or a longer time-to-lock set afterwards would bring it back.
            self.forget_window(&id).ok();
            return None;
        }
        let lock = Self::lock_of(&item, e)?;
        Some((lock, self.security(&id, item.at, item.until - item.at)))
    }

    /// Whether a fingerprint unlocks the book with this salt on this Mac.
    pub fn touch_id_on(&self, id: &str) -> bool {
        self.read(TOUCH_ID, id).is_some()
    }

    /// Turns Touch ID on for the book `book`: asks for a fingerprint (so it is known to work
    /// here before it is relied on), then keeps the key for it. `Err` says why not, in words
    /// for the screen.
    pub fn enable_touch_id(&self, lock: &Lock, book: &str) -> Result<(), String> {
        if let Err(why) = self.presence.available() {
            self.log.line("touch-id", format!("turning on for \u{201c}{book}\u{201d}: not available: {why}"));
            return Err(format!("Touch ID can't be used on this Mac now ({why}). Check Touch ID in System Settings, then turn it on in Money's Settings"));
        }
        match self.ask_fingerprint(&format!("turn on Touch ID for the Money book \u{201c}{book}\u{201d}")) {
            Ok(true) => {}
            Ok(false) => return Err("no fingerprint was given, so Touch ID stays off. It can be turned on in Settings".into()),
            Err(why) => return Err(format!("the fingerprint couldn't be asked for ({why})")),
        }
        self.write(TOUCH_ID, lock, self.now(), 0).map_err(|e| format!("the Keychain didn't keep the book's key ({e}). Unlock the Mac's login keychain and allow Money, then turn Touch ID on in Settings"))?;
        // Read back: what was written must be there to be used.
        if !self.touch_id_on(&lock.salt_id()) {
            return Err("the Keychain kept the book's key but wouldn't give it back. Allow Money in the Keychain's prompt, then turn Touch ID on in Settings".into());
        }
        self.log.line("touch-id", format!("turned on for \u{201c}{book}\u{201d}"));
        Ok(())
    }

    /// Keeps `lock` for Touch ID without asking for a fingerprint: the book's password was
    /// changed (its current one given a moment ago) and Touch ID was on for the old key.
    pub fn carry_touch_id(&self, lock: &Lock) {
        self.write(TOUCH_ID, lock, self.now(), 0).ok();
    }

    /// Turns Touch ID off for the book: its key leaves the Keychain. `Err`: the Keychain
    /// kept it, so a fingerprint still opens the book.
    pub fn disable_touch_id(&self, id: &str) -> Result<(), String> {
        self.delete(TOUCH_ID, id)
    }

    /// Asks for a fingerprint and, only if it is given, reads the key kept for Touch ID.
    /// `Ok(None)`: no fingerprint was given (or nothing is kept).
    pub fn fingerprint(&self, e: &Envelope, book: &str) -> Result<Option<Lock>, String> {
        let id = e.salt_id();
        if !self.touch_id_on(&id) {
            self.log.line("touch-id", format!("unlocking \u{201c}{book}\u{201d}: no key is kept for Touch ID"));
            return Ok(None);
        }
        if !self.ask_fingerprint(&format!("unlock the Money book \u{201c}{book}\u{201d}"))? {
            return Ok(None);
        }
        Ok(self.read(TOUCH_ID, &id).and_then(|item| Self::lock_of(&item, e)))
    }

    /// Forgets the window's key ("Lock now", an expired window): the book asks again.
    /// `Err`: the Keychain kept it, so until its time is up the book may still open without
    /// its password at the next launch.
    pub fn forget_window(&self, id: &str) -> Result<(), String> {
        let said = self.delete(WINDOW, id);
        if said.is_err() {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if !kept.iter().any(|k| k == id) {
                kept.push(id.to_owned());
            }
        }
        said
    }

    /// Forgets both items (the password was removed, the book deleted).
    pub fn forget(&self, id: &str) {
        self.forget_window(id).ok();
        self.disable_touch_id(id).ok();
    }
}

/// Before the event loop: if the book at `path` is encrypted and its unlock window is still
/// running, puts its key with this session's so it opens without asking, and says what the
/// app shows about its lock.
pub fn prime(vault: &Vault, keys: &Keys, path: &Path) -> Option<Security> {
    let e = std::fs::read(path).ok().and_then(|bytes| Envelope::parse(&bytes).ok())?;
    let (lock, security) = vault.recall(&e)?;
    keys.put(path, lock, security.unlocked_at, security.window);
    Some(security)
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
