//! Keys of unlocked books. [`Keys`] is this session's: the keys of the books unlocked since
//! the app started, by file, shared by the store's thread (which encrypts every save of such a
//! book) and `main` (which opens the first book before the event loop). The Keychain's side
//! (the unlock window, Touch ID) is [`Vault`], further down.
//!
//! See `ENCRYPTION.md` beside this file for what is kept where and why.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::crypt::Lock;

/// The keys of the books unlocked in this session, by the book's file.
#[derive(Clone, Default)]
pub struct Keys(Arc<Mutex<HashMap<PathBuf, Lock>>>);

impl Keys {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Lock>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, path: &Path) -> Option<Lock> {
        self.lock().get(path).cloned()
    }

    pub fn put(&self, path: &Path, lock: Lock) {
        self.lock().insert(path.to_path_buf(), lock);
    }

    /// Forgets a book's key (locked, moved to the Trash, its password removed).
    pub fn remove(&self, path: &Path) -> Option<Lock> {
        self.lock().remove(path)
    }

    /// The key follows a renamed book to its new file.
    pub fn rename(&self, from: &Path, to: &Path) {
        let mut keys = self.lock();
        if let Some(lock) = keys.remove(from) {
            keys.insert(to.to_path_buf(), lock);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The Keychain's side: the unlock window and Touch ID. See ENCRYPTION.md.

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
    /// Touch ID, where the Mac has it.
    System,
    /// Tests: whether there is a sensor, and what the next fingerprints answer.
    Scripted { available: bool, answers: Arc<Mutex<Vec<bool>>> },
}

impl Presence {
    /// Whether a fingerprint can be asked for on this Mac.
    pub fn available(&self) -> bool {
        match self {
            Presence::System => system_presence(None).unwrap_or(false),
            Presence::Scripted { available, .. } => *available,
        }
    }

    /// Asks for a fingerprint, saying `reason`. `Ok(false)`: it wasn't given (cancelled, no
    /// match).
    pub fn confirm(&self, reason: &str) -> Result<bool, String> {
        match self {
            Presence::System => system_presence(Some(reason)),
            Presence::Scripted { available: false, .. } => Err("Touch ID isn't available".into()),
            Presence::Scripted { answers, .. } => {
                let mut a = answers.lock().unwrap_or_else(PoisonError::into_inner);
                Ok(if a.is_empty() { false } else { a.remove(0) })
            }
        }
    }
}

/// Touch ID through LocalAuthentication, reached with `osascript`'s JavaScript bridge as
/// `books::trash` reaches the Trash (the crate forbids `unsafe`, and the pinned Rune answers
/// "unavailable" for user presence on macOS). Biometrics only: no fall-back to the login
/// password, since the book's own password is the fall-back. `None`: only ask whether Touch ID
/// can be used. NOT RUN ON A MAC YET (see ENCRYPTION.md); any failure reads as "not available",
/// and the app asks for the password.
#[cfg(target_os = "macos")]
fn system_presence(reason: Option<&str>) -> Result<bool, String> {
    const SCRIPT: &str = "ObjC.import('LocalAuthentication'); ObjC.import('Foundation');\
        function run(argv) {\
          var ctx = $.LAContext.alloc.init;\
          var policy = 1;\
          if (!ctx.canEvaluatePolicyError(policy, Ref())) { return 'unavailable'; }\
          if (argv.length === 0) { return 'available'; }\
          var done = false, ok = false;\
          ctx.evaluatePolicyLocalizedReasonReply(policy, argv[0], function (success, error) { ok = success; done = true; });\
          var until = $.NSDate.dateWithTimeIntervalSinceNow(120);\
          while (!done && $.NSDate.date.compare(until) < 0) {\
            $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(0.1));\
          }\
          return ok ? 'yes' : 'no';\
        }";
    let mut cmd = std::process::Command::new("/usr/bin/osascript");
    cmd.args(["-l", "JavaScript", "-e", SCRIPT]);
    if let Some(r) = reason {
        cmd.arg(r);
    }
    let out = cmd.output().map_err(|e| format!("Touch ID couldn't be asked for ({e})"))?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "available" | "yes" => Ok(true),
        "no" | "unavailable" => Ok(false),
        _ => Err(format!("Touch ID couldn't be asked for ({})", String::from_utf8_lossy(&out.stderr).trim())),
    }
}

#[cfg(not(target_os = "macos"))]
fn system_presence(_: Option<&str>) -> Result<bool, String> {
    Ok(false)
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

impl Security {
    /// When the book asks again under `policy` now (shortening applies at once, lengthening
    /// from the next unlock); `None`: not on a timer ("every time the app opens").
    pub fn locks_at(&self, policy: LockAfter) -> Option<u64> {
        let window = self.window.min(policy.seconds());
        (window > 0).then(|| self.unlocked_at + window)
    }
}

/// The Keychain as Money uses it: the unlock window and Touch ID.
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
}

impl Vault {
    /// The real one: the Mac's Keychain (in a headless run, Rune's in-memory stand-in) and
    /// Touch ID.
    pub fn system(policy: LockAfter) -> Vault {
        Vault {
            creds: Credentials::system(),
            device: system_device(),
            presence: Presence::System,
            policy: Arc::new(Mutex::new(policy)),
            clock: Arc::default(),
            real_clock: true,
        }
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
        }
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
        let found = self.creds.read_account(service, id).ok()??;
        let item: Item = serde_json::from_slice(found.secret()).ok()?;
        // Made on another Mac (a migrated Keychain): it unlocks nothing here.
        if self.device.as_deref() != Some(item.device.as_str()) {
            self.creds.delete_account(service, id).ok();
            return None;
        }
        Some(item)
    }

    fn write(&self, service: &str, lock: &Lock, at: u64, until: u64) -> Result<(), String> {
        let Some(device) = self.device.clone() else { return Err("this Mac couldn't be identified".into()) };
        let item = Item { v: 1, device, key: B64.encode(lock.key_bytes()), at, until };
        let bytes = zeroize::Zeroizing::new(serde_json::to_vec(&item).map_err(|e| e.to_string())?);
        self.creds.write_account(service, &lock.salt_id(), &bytes).map_err(|e| e.to_string())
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
        if window == 0 {
            self.creds.delete_account(WINDOW, &id).ok();
        } else {
            self.write(WINDOW, lock, now, now + window).ok();
        }
        self.security(&id, now, window)
    }

    /// What the app shows about a book whose lock is `id`, unlocked at `at` for `window`.
    pub fn security(&self, id: &str, at: u64, window: u64) -> Security {
        Security { id: id.to_owned(), unlocked_at: at, window, touch_id: self.touch_id_on(id), can_touch_id: self.presence.available() }
    }

    /// The key kept for the window, if it is still running: until the unlock time plus the
    /// shorter of the setting then and the setting now. An item past it is deleted.
    pub fn recall(&self, e: &Envelope) -> Option<(Lock, Security)> {
        let id = e.salt_id();
        let item = self.read(WINDOW, &id)?;
        let window = item.until.saturating_sub(item.at).min(self.policy().seconds());
        let now = self.now();
        if now >= item.at + window || now < item.at {
            self.creds.delete_account(WINDOW, &id).ok();
            return None;
        }
        let lock = Self::lock_of(&item, e)?;
        Some((lock, self.security(&id, item.at, item.until - item.at)))
    }

    /// Whether a fingerprint unlocks the book with this salt on this Mac.
    pub fn touch_id_on(&self, id: &str) -> bool {
        self.read(TOUCH_ID, id).is_some()
    }

    /// Keeps the key for Touch ID (the offer was accepted).
    pub fn enable_touch_id(&self, lock: &Lock) -> Result<(), String> {
        if !self.presence.available() {
            return Err("Touch ID isn't available on this Mac".into());
        }
        self.write(TOUCH_ID, lock, self.now(), 0)
    }

    pub fn disable_touch_id(&self, id: &str) {
        self.creds.delete_account(TOUCH_ID, id).ok();
    }

    /// Asks for a fingerprint and, only if it is given, reads the key kept for Touch ID.
    /// `Ok(None)`: no fingerprint was given (or nothing is kept).
    pub fn fingerprint(&self, e: &Envelope, book: &str) -> Result<Option<Lock>, String> {
        let id = e.salt_id();
        if !self.touch_id_on(&id) {
            return Ok(None);
        }
        if !self.presence.confirm(&format!("unlock the Money book \u{201c}{book}\u{201d}"))? {
            return Ok(None);
        }
        Ok(self.read(TOUCH_ID, &id).and_then(|item| Self::lock_of(&item, e)))
    }

    /// Forgets the window's key ("Lock now", an expired window): the book asks again.
    pub fn forget_window(&self, id: &str) {
        self.creds.delete_account(WINDOW, id).ok();
    }

    /// Forgets both items (the password changed or was removed, "Lock now", the book deleted).
    pub fn forget(&self, id: &str) {
        self.forget_window(id);
        self.disable_touch_id(id);
    }
}

/// Before the event loop: if the book at `path` is encrypted and its unlock window is still
/// running, puts its key with this session's so it opens without asking, and says what the
/// app shows about its lock.
pub fn prime(vault: &Vault, keys: &Keys, path: &Path) -> Option<Security> {
    let e = std::fs::read(path).ok().and_then(|bytes| Envelope::parse(&bytes).ok())?;
    let (lock, security) = vault.recall(&e)?;
    keys.put(path, lock);
    Some(security)
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
