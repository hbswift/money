//! The Keychain's side of a book with a password: the unlock window and Touch ID ([`Vault`]),
//! this Mac's time-to-lock ([`LockAfter`]) and what the app is told about a book's lock
//! ([`Security`]). This session's keys are [`Keys`] (`keys.rs`).
//!
//! See `ENCRYPTION.md` beside this file for what is kept where and why.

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

#[path = "window.rs"]
mod window;
pub use window::{LockAfter, Security, WindowGuard, locks_at};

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
    #[serde(default)]
    generation: u64,
}

/// The item's copy of the key (base64, as written and as read back) doesn't outlive it.
impl Drop for Item {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.key);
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
    guard: Arc<Mutex<WindowGuard>>,
    /// Seconds since 1970; tests move it.
    clock: Arc<AtomicU64>,
    real_clock: bool,
    /// Where every Keychain and Touch ID call, and what it answered, is written down (never
    /// what an item holds, or the salt that names it).
    log: Log,
    /// Tests: the Keychain refuses to delete (a failure the in-memory one can't have).
    refuse_deletes: Arc<std::sync::atomic::AtomicBool>,
    /// Books (by salt) shown locked, or whose window a lock could not finish removing.
    /// Only a password or fingerprint can re-enable automatic opening.
    kept: Arc<Mutex<Vec<String>>>,
}

/// A Keychain item's kind, in the log's words.
fn kind(service: &str) -> &'static str {
    if service == TOUCH_ID { "the Touch ID item" } else { "the unlock-window item" }
}

impl Vault {
    /// Apply before the store tries the first remembered unlock. A recovery
    /// quit can finish before the queued lock reaches the Keychain.
    pub fn with_blocked_windows(mut self, ids: &[String]) -> Self {
        self.kept = Arc::new(Mutex::new(ids.to_vec()));
        self
    }

    pub fn blocked_windows(&self) -> Vec<String> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The real one: the Mac's Keychain (in a headless run, Rune's in-memory stand-in) and
    /// Touch ID, with the log the app writes.
    pub fn system(policy: LockAfter, guard: WindowGuard, log: Log) -> Vault {
        let device = system_device();
        if device.is_none() {
            log.line("keychain", "this Mac's hardware UUID couldn't be read (ioreg), so no key will be kept in the Keychain: books ask for their password every time, and Touch ID can't be turned on");
        }
        Vault { guard: Arc::new(Mutex::new(guard)), creds: Credentials::system(), device, presence: Presence::System, policy: Arc::new(Mutex::new(policy)), clock: Arc::default(), real_clock: true, log, refuse_deletes: Arc::default(), kept: Arc::default() }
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
            guard: Arc::default(),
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

    pub fn guard(&self) -> WindowGuard {
        *self.guard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Only the worker calls this. On macOS and in memory, deleting the service
    /// deletes all its accounts. The separate Touch ID service is untouched.
    pub fn apply_guard(&self, guard: WindowGuard) {
        let previous = std::mem::replace(&mut *self.guard.lock().unwrap_or_else(PoisonError::into_inner), guard);
        if previous.generation != guard.generation {
            let result = if self.refuse_deletes.load(Ordering::Relaxed) {
                Err("refused (scripted)".to_owned())
            } else {
                self.creds.delete(WINDOW).map_err(|e| e.to_string())
            };
            match result {
                Ok(_) => self.log.line("keychain", "cleared remembered unlocks"),
                Err(e) => self.log.line("keychain", format!("clearing remembered unlocks: {e}")),
            }
        }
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
        let item = Item { v: 1, device, key: B64.encode(lock.key_bytes()), at, until, generation: self.guard().generation };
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
        // Unlocked properly: the window counts again.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).retain(|k| *k != id);
        self.save_window(lock, now, window);
        self.security(&id, now, window)
    }

    /// Checkpoint an existing window without starting a new one or asking about Touch ID.
    pub fn save_window(&self, lock: &Lock, at: u64, window: u64) {
        let until = at.saturating_add(window);
        let now = self.now();
        if window == 0 || now < at || now >= until {
            self.forget_window(&lock.salt_id()).ok();
        } else {
            self.write(WINDOW, lock, at, until).ok();
        }
    }

    /// What the app shows about a book whose lock is `id`, unlocked at `at` for `window`.
    pub fn security(&self, id: &str, at: u64, window: u64) -> Security {
        Security { id: id.to_owned(), last_active: at, window, touch_id: self.touch_id_on(id), can_touch_id: self.can_touch_id() }
    }

    /// Check the saved deadline and current policy before returning a remembered key.
    /// Merely opening a book never extends its window.
    pub fn recall(&self, e: &Envelope) -> Option<(Lock, Security)> {
        let id = e.salt_id();
        // A lock screen shown takes priority even if the Keychain still has the key.
        if self.kept.lock().unwrap_or_else(PoisonError::into_inner).contains(&id) {
            self.log.line("keychain", "the book was locked: if an unlock-window item is still kept, it isn't used");
            return None;
        }
        let item = self.read(WINDOW, &id)?;
        let window = item.until.saturating_sub(item.at).min(self.policy().seconds());
        let now = self.now();
        let guard = self.guard();
        if item.generation != guard.generation || item.at <= guard.expired_through || now >= item.at.saturating_add(window) || now < item.at {
            self.log.line("keychain", "the unlock window has run out: the book asks again");
            // Through `forget_window`: an item the Keychain keeps is marked as not to be
            // used, or a longer time-to-lock set afterwards would bring it back.
            self.forget_window(&id).ok();
            return None;
        }
        let lock = Self::lock_of(&item, e)?;
        Some((lock, self.security(&id, item.at, window)))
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
    /// `Err`: the Keychain kept it. Also block the window through preferences.
    pub fn forget_window(&self, id: &str) -> Result<(), String> {
        let said = self.delete(WINDOW, id);
        if said.is_err() {
            self.block_window(id);
        }
        said
    }

    /// The book is shown locked: its window opens nothing until [`Vault::remember`], whatever
    /// the Keychain still holds. An item that couldn't be read this time may be readable later.
    pub fn block_window(&self, id: &str) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if !kept.iter().any(|k| k == id) {
            kept.push(id.to_owned());
        }
    }

    /// Forgets both items (the password was removed, the book deleted).
    pub fn forget(&self, id: &str) {
        self.forget_window(id).ok();
        self.disable_touch_id(id).ok();
    }
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
