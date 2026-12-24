//! Where updates come from: the releases of `hbswift/money` on GitHub, read, checked and
//! downloaded with Rune's `rune-update`.
//!
//! - **What is asked for:** `latest.json` of the newest release, and after the person presses
//!   Download that release's ZIP. The requests name Money and its version (`Money/0.1.0`) and
//!   nothing about the person, the Mac or their books.
//! - **What is trusted:** only what a key in [`PUBLIC_KEYS`] signed. That Ed25519
//!   signature is required, and Apple's (a release has one) isn't asked for in its place. It
//!   covers the app, the channel, the version, its sequence, the size and the SHA-256. The
//!   sequence may never go down (kept in `updates.json` beside this Mac's preferences).
//! - **What isn't signed:** the notes (`model::release` treats them as untrusted text) and the
//!   download's address, which has to be this project's ZIP for that version.
//!
//! `UpdaterService`, the crate's own runner, goes from a check straight to the download. The
//! owner wants the person between the two, so its parts are called here one at a time.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune_update::config::UpdaterConfig;
use rune_update::engine::UpdateEngine;
use rune_update::feed::{FeedCandidate, FeedOutcome, StaticJsonFeed};
use rune_update::model::{InstallKind, TargetArch, TargetOs, TargetPlatform, UpdateError, UpdateErrorKind};
use rune_update::store::UpdateStore;
use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError};
use rune_update::trust::{MacTeamPolicy, SignatureMode, TrustPolicy};

use super::source::{PROJECT, Source};
use crate::log::Log;
use crate::model::release::{Notes, Offer, Version};
use crate::model::updates::{Event, Trouble};

/// What the releases are signed for (`scripts/release` passes the same three).
pub const APP: &str = "money";
pub const ARTIFACT: &str = "desktop";
pub const CHANNEL: &str = "stable";
/// The other half of the owner's signing key. **The first signs this release**; a second one is
/// there only while changing keys (docs/build.md, "Releasing").
#[rustfmt::skip]
pub const PUBLIC_KEYS: &[[u8; 32]] = &[[
    0xad, 0x92, 0x4a, 0x1f, 0xd4, 0x38, 0x6c, 0x68, 0xd9, 0x09, 0x1c, 0x04, 0x07, 0x66, 0x6c, 0x8a,
    0x97, 0xc4, 0x3f, 0x5a, 0x6f, 0x65, 0xfe, 0x33, 0xa8, 0x24, 0xf3, 0x8a, 0x20, 0xe7, 0xec, 0xcc,
]];

/// The app bundle being replaced: `mac.rs`, or a folder in tests.
pub trait Bundle: Send + Sync {
    /// Whether this copy of Money can be replaced where it is.
    fn replaceable(&self) -> Result<(), Trouble>;
    /// Downloads `candidate`'s payload, verifies it and keeps it ready.
    fn stage(&self, engine: &UpdateEngine, candidate: &FeedCandidate, report: &dyn Fn(Event)) -> Result<(), Trouble>;
    fn install(&self) -> Result<(), Trouble>;
}

/// The transport, keeping the status of its last answer: the crate's error for a refusal (a
/// 404) is of the same kind as the one for no answer.
struct Heard {
    transport: Arc<dyn Transport>,
    /// 0 while nothing has answered since `newest` began.
    status: AtomicU16,
}

impl Transport for Heard {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let answer = self.transport.get(request)?;
        self.status.store(answer.status, Ordering::Relaxed);
        Ok(answer)
    }
}

pub struct Releases {
    installed: Version,
    engine: UpdateEngine,
    heard: Arc<Heard>,
    bundle: Box<dyn Bundle>,
    log: Log,
    /// The bundle's work is one thing at a time.
    working: Mutex<()>,
}

/// The updater's settings: a signature from one of `keys` required, never a lower sequence, nothing by
/// itself.
pub fn config(installed: Version, keys: &[[u8; 32]], updates_dir: PathBuf) -> UpdaterConfig {
    let mut config = UpdaterConfig::new("Money", installed.to_string())
        .with_updates_dir(updates_dir)
        .with_user_agent(format!("Money/{installed}"))
        .with_manifest_timeout(Duration::from_secs(20))
        // The whole download, and the only limit on one that stalls: 60 MB at about 0.6 Mbit/s.
        .with_download_timeout(Duration::from_secs(15 * 60))
        .with_trust(TrustPolicy {
            ed25519_public_keys: keys.to_vec(),
            signature_mode: SignatureMode::Required,
            enforce_monotonic_sequence: true,
            // Not asked for: a release has to have the owner's own signature, whatever Apple's says.
            mac_team: MacTeamPolicy::Disabled,
            ..TrustPolicy::default()
        });
    config.bundle_id = crate::view_prefs::PREFS_ID.to_owned();
    config.auto_check = false;
    config.auto_install_on_ready = false;
    config.install_on_quit = false;
    // Prewarming runs the new app before the person has agreed to install it.
    config.prewarm = false;
    // The swap ends other processes of the old copy: never one that may have edits to save.
    config.excluded_sibling_binaries = vec!["money".to_owned()];
    config
}

/// The published manifest's address, and the checks on whose it is.
pub fn feed() -> StaticJsonFeed {
    StaticJsonFeed::new(format!("{PROJECT}/releases/latest/download/latest.json"))
        .with_expected_identity(APP, ARTIFACT, CHANNEL)
        // Only the format the release script writes, not the crate's looser flat one.
        .with_require_rollout_percent(true)
}

/// Releases are for Apple silicon only.
fn platform() -> TargetPlatform {
    TargetPlatform { os: TargetOs::Macos, arch: TargetArch::Aarch64, install: InstallKind::MacosApp }
}

impl Releases {
    pub fn new(installed: Version, config: UpdaterConfig, transport: Arc<dyn Transport>, store: Arc<dyn UpdateStore>, bundle: Box<dyn Bundle>, log: Log) -> Releases {
        let heard = Arc::new(Heard { transport, status: AtomicU16::new(0) });
        let engine = UpdateEngine::new(config, Arc::new(feed()), heard.clone(), store);
        Releases { installed, engine, heard, bundle, log, working: Mutex::new(()) }
    }

    /// The newest release after the installed one, its signature checked.
    fn newest(&self) -> Result<Option<(Offer, FeedCandidate)>, Trouble> {
        self.heard.status.store(0, Ordering::Relaxed);
        let outcome = self.engine.check_feed_required(platform(), &[]).map_err(|e| {
            self.log.line("updates", format!("the check failed: {e}"));
            let status = self.heard.status.load(Ordering::Relaxed);
            match e.kind() {
                UpdateErrorKind::Format(_) if status != 0 => Trouble::NoRelease,
                // A good answer cut off on its way (200) is the connection's failure.
                UpdateErrorKind::Io(_) if !matches!(status, 0 | 200) => Trouble::NoRelease,
                _ => trouble(&e),
            }
        })?;
        let FeedOutcome::Available(candidate) = outcome else { return Ok(None) };
        match self.offer(&candidate) {
            Some(offer) => Ok(Some((offer, *candidate))),
            None => {
                self.log.line("updates", "the release is signed but isn't one of Money's: refused");
                Err(Trouble::Signature)
            }
        }
    }

    /// The release as the app shows it; `None` for one the release script can't have made.
    fn offer(&self, candidate: &FeedCandidate) -> Option<Offer> {
        let version = Version::parse(&candidate.offer.version)?;
        let payload = candidate.offer.payload.as_ref()?;
        // The address isn't signed: it has to be the one file the release script uploads for it.
        let ours = payload.url == format!("{PROJECT}/releases/download/v{version}/Money-{version}.zip") && candidate.offer.sequence == Some(version.sequence());
        ours.then(|| Offer {
            version,
            size: payload.size,
            digest: payload.checksum.to_hex(),
            notes: Notes::parse(candidate.offer.notes.as_deref().unwrap_or_default()),
        })
    }
}

impl Source for Releases {
    fn check(&self) -> Result<Option<Offer>, Trouble> {
        let _one = self.working.lock().unwrap_or_else(PoisonError::into_inner);
        let found = self.newest()?.map(|(offer, _)| offer);
        self.log.line("updates", match &found {
            Some(offer) => format!("checked: {} is available", offer.version),
            None => format!("checked: {} is the newest", self.installed),
        });
        Ok(found)
    }

    fn download(&self, offer: &Offer, report: &dyn Fn(Event)) -> Event {
        let _one = self.working.lock().unwrap_or_else(PoisonError::into_inner);
        // The feed is asked again: what was offered may have been replaced since.
        let candidate = match self.newest() {
            Err(why) => return Event::Failed(why),
            Ok(None) => return Event::Moved(None),
            Ok(Some((now, _))) if !now.same_release(offer) => return Event::Moved(Some(now)),
            Ok(Some((_, candidate))) => candidate,
        };
        let staged = self.bundle.replaceable().and_then(|()| self.bundle.stage(&self.engine, &candidate, report));
        match staged {
            Ok(()) => {
                self.log.line("updates", format!("{} is downloaded and verified", offer.version));
                Event::Staged
            }
            Err(why) => {
                self.log.line("updates", format!("{} wasn't downloaded ({why:?})", offer.version));
                Event::Failed(why)
            }
        }
    }

    fn install(&self) -> Result<(), Trouble> {
        let _one = self.working.lock().unwrap_or_else(PoisonError::into_inner);
        self.bundle.replaceable()?;
        self.bundle.install()
    }
}

/// What an error of the updater's means for the person: something untrustworthy, or no answer.
pub fn trouble(e: &UpdateError) -> Trouble {
    match e.kind() {
        UpdateErrorKind::Verification(_) | UpdateErrorKind::DowngradeRejected { .. } | UpdateErrorKind::EquivocationRejected { .. } => Trouble::Signature,
        _ => Trouble::Network,
    }
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
