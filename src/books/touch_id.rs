//! Touch ID: LocalAuthentication's `LAContext`, called from the app's own process, so the
//! system's sheet names Money and its answer comes back as it was given. (It used to be asked
//! of `osascript` with a JavaScript function as the reply block, which never answered.)
//!
//! Biometrics only (`LAPolicyDeviceOwnerAuthenticationWithBiometrics`): no fall-back to the
//! Mac's login password, because the book's own password is the fall-back, and the sheet's
//! "Use Password…" button is hidden for the same reason.
//!
//! **This is the crate's one module with `unsafe`** (the crate denies it everywhere else):
//! `objc2-local-authentication` marks every `LAContext` call unsafe, and no crate offers a
//! safe way to ask whether Touch ID can be used without showing its sheet. Four calls and one
//! pointer read, each with its reason beside it. Nothing here needs an entitlement, a usage
//! description in `Info.plist`, or a permission in System Settings, and it works in an ad-hoc
//! signed app. Both calls block (the second until the person answers, two minutes at most, or
//! until the app quits: `stop_waiting`):
//! they are made on the store's thread, never the UI's.
//! Build 317 logged setup on a Mac. The sheet and unlock flow still need a human check.

/// Why a fingerprint can't be asked for, or wasn't given: LocalAuthentication's error code
/// (`LAError`: -1 failed, -2 cancelled, -4 cancelled by the system, -5 no passcode, -6 not
/// available, -7 none enrolled, -8 locked out…) and its own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: isize,
    pub message: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 0 is Money's own (the sheet timed out, the app is quitting): no code of the system's.
        if self.code == 0 { f.write_str(&self.message) } else { write!(f, "{} (LocalAuthentication error {})", self.message, self.code) }
    }
}

/// How long the sheet may stay up before the app stops waiting for it.
#[cfg(target_os = "macos")]
const WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// The app is quitting. The wait for a fingerprint is on the store's thread, with every save
/// queued behind it: a sheet left unanswered would hold back what was changed meanwhile for
/// longer than quitting waits.
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `App::flush` (quitting): a Touch ID sheet still up is taken down and its wait ends as "not
/// given", so the store's thread goes on to write what is waiting. Nothing is asked after it.
pub fn stop_waiting() {
    QUITTING.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A failed or timed-out save cancelled the quit request.
pub fn resume() {
    QUITTING.store(false, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "macos")]
fn quitting() -> bool {
    QUITTING.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether a fingerprint can be asked for on this Mac now (a sensor, and a fingerprint
/// enrolled). Shows nothing.
pub fn available() -> Result<(), Refusal> {
    system::available()
}

/// Shows the system's Touch ID sheet, "Money is trying to `reason`", and waits for the answer.
/// `Ok(())`: a fingerprint was given. `Err`: it wasn't (cancelled, no match, not available),
/// with the system's code and words.
pub fn confirm(reason: &str) -> Result<(), Refusal> {
    if reason.trim().is_empty() {
        // LocalAuthentication raises an exception for an empty reason.
        return Err(Refusal { code: 0, message: "no reason was given for the Touch ID sheet".into() });
    }
    system::confirm(reason)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod system {
    use std::sync::mpsc;

    use block2::RcBlock;
    use objc2::rc::autoreleasepool;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};

    use super::{Refusal, WAIT, quitting};

    /// How often the wait looks up to see whether the app is quitting.
    const STEP: std::time::Duration = std::time::Duration::from_millis(100);

    const POLICY: LAPolicy = LAPolicy::DeviceOwnerAuthenticationWithBiometrics;

    fn refusal(e: &NSError) -> Refusal {
        Refusal { code: e.code(), message: e.localizedDescription().to_string() }
    }

    pub fn available() -> Result<(), Refusal> {
        autoreleasepool(|_| {
            // SAFETY: `+[LAContext new]` takes nothing and returns an object this thread
            // alone uses and releases.
            let context = unsafe { LAContext::new() };
            // SAFETY: `canEvaluatePolicy:error:` only reads the policy; the binding owns the
            // error it hands back.
            unsafe { context.canEvaluatePolicy_error(POLICY) }.map_err(|e| refusal(&e))
        })
    }

    pub fn confirm(reason: &str) -> Result<(), Refusal> {
        if quitting() {
            return Err(Refusal { code: 0, message: "Money is quitting".into() });
        }
        autoreleasepool(|_| {
            // A context of its own for every question: a used one can answer without asking.
            // SAFETY: as in `available`.
            let context = unsafe { LAContext::new() };
            // SAFETY: as in `available`.
            unsafe { context.canEvaluatePolicy_error(POLICY) }.map_err(|e| refusal(&e))?;
            // SAFETY: a property setter given a valid string, which it copies.
            unsafe { context.setLocalizedFallbackTitle(Some(&NSString::from_str(""))) };
            let (answer, answered) = mpsc::channel::<Result<(), Refusal>>();
            let reply = RcBlock::new(move |given: Bool, error: *mut NSError| {
                let said = if given.as_bool() {
                    Ok(())
                } else {
                    // SAFETY: the framework passes nil or an error that is valid for the
                    // length of this call; it is only read here.
                    Err(unsafe { error.as_ref() }.map(refusal).unwrap_or(Refusal { code: 0, message: "no fingerprint was given".into() }))
                };
                // The app may have stopped waiting: then nobody is listening, and that's fine.
                answer.send(said).ok();
            });
            // SAFETY: the reply block may run on any thread, and all it owns is a channel
            // sender, which is `Send`. The reason is a valid, non-empty string (checked by
            // the caller: an empty one raises). `context` outlives the wait below.
            unsafe { context.evaluatePolicy_localizedReason_reply(POLICY, &NSString::from_str(reason), &reply) };
            // Waited for in short steps, so that quitting ends the wait at once.
            let asked = std::time::Instant::now();
            loop {
                match answered.recv_timeout(STEP) {
                    Ok(said) => break said,
                    Err(mpsc::RecvTimeoutError::Timeout) if !quitting() && asked.elapsed() < WAIT => {}
                    Err(_) => {
                        // SAFETY: `invalidate` takes nothing; it takes the sheet down, and a
                        // reply that still comes finds no listener.
                        unsafe { context.invalidate() };
                        let message = if quitting() { "Money was quit while the Touch ID sheet was up" } else { "the Touch ID sheet wasn't answered in two minutes" };
                        break Err(Refusal { code: 0, message: message.into() });
                    }
                }
            }
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::Refusal;

    fn none() -> Refusal {
        Refusal { code: 0, message: "Touch ID is only on a Mac".into() }
    }

    pub fn available() -> Result<(), Refusal> {
        Err(none())
    }

    pub fn confirm(_: &str) -> Result<(), Refusal> {
        Err(none())
    }
}
