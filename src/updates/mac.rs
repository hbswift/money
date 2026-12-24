//! The Mac's part of an update: the app bundle this process runs from, and the helper that
//! swaps it.
//!
//! The swap happens after Money has quit. Money starts the *new* copy's executable with
//! `--apply-update`; that process waits for this one to end, exchanges the two bundles in one
//! step, opens the new one and waits for its first frame. If it never comes the old bundle is
//! put back and opened. (When the new copy can't be started directly, or ends before `main`, it is
//! opened through NSWorkspace instead, and then only has to be running half a second later.) **So every version has to call [`at_launch`] first thing in `main`.**

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune_update::engine::UpdateEngine;
use rune_update::feed::{CheckCtx, Feed, FeedCandidate, FeedOutcome};
use rune_update::hooks::{DefaultHooks, UpdateHooks};
use rune_update::macos::bundle::{bundle_root_from_exe, check_replaceable, read_plist_identity};
use rune_update::macos::{MacPlatform, MacUpdateConfig, SupervisorOptions, receipt, run_if_asked_with};
use rune_update::machine::Target;
use rune_update::model::UpdateError;
use rune_update::platform::{Platform, StageStep};
use rune_update::store::FileUpdateStore;
use rune_update::transport::UreqTransport;

use super::github::{Bundle, PUBLIC_KEYS, Releases, config};
use super::source::Source;
use crate::log::Log;
use crate::model::release::Version;
use crate::model::updates::{Event, Trouble};
use crate::view_prefs::PREFS_ID;

/// How long a new copy has to start and draw. The first launch of a new, un-notarized app is
/// scanned by macOS; the crate's five seconds could undo an update that was only slow.
const STARTING: Duration = Duration::from_secs(30);

/// First thing in `main`: this process may be the helper of an update (then it never returns),
/// or the new copy it has just opened, which reports that it started.
pub fn at_launch() {
    run_if_asked_with(|| None, SupervisorOptions {
        excluded_sibling_binaries: vec!["money".to_owned()],
        main_timeout: STARTING,
        first_frame_timeout: STARTING,
        ..SupervisorOptions::default()
    });
    rune::handoff::init();
}

/// The real thing: GitHub, and this process's bundle.
pub fn online(installed: Version, log: Log) -> Option<Arc<dyn Source>> {
    let dirs = rune::dirs::AppDirs::new(PREFS_ID)?;
    let config = config(installed, PUBLIC_KEYS, receipt::default_updates_dir(PREFS_ID));
    // Beside the preferences, not in the caches: macOS may clear those, and with them the
    // highest sequence seen.
    let store = Arc::new(FileUpdateStore::new(dirs.data().join("updates.json")));
    let bundle = Box::new(App { exe: std::env::current_exe().ok()?, installed, ready: Mutex::new(None), log: log.clone() });
    Some(Arc::new(Releases::new(installed, config, Arc::new(UreqTransport::new()), store, bundle, log)))
}

/// A feed that is one release, already chosen: what a download is staged from, so that nothing
/// published in the meantime can take its place.
struct Chosen(FeedCandidate);

impl Feed for Chosen {
    fn id(&self) -> &str {
        "chosen"
    }

    fn check(&self, _: &CheckCtx<'_>) -> Result<FeedOutcome, UpdateError> {
        Ok(FeedOutcome::Available(Box::new(self.0.clone())))
    }
}

struct App {
    exe: PathBuf,
    installed: Version,
    /// The bundle's updater, holding the verified copy.
    ready: Mutex<Option<MacPlatform>>,
    log: Log,
}

impl App {
    fn note(&self, what: &str, e: &str) {
        self.log.line("updates", format!("{what}: {e}"));
    }
}

/// Whether the bundle runs from where macOS or a disk image put it, rather than a folder the
/// person chose.
fn borrowed_place(app: &Path) -> bool {
    app.components().any(|c| c.as_os_str() == "AppTranslocation") || app.starts_with("/Volumes")
}

impl Bundle for App {
    fn replaceable(&self) -> Result<(), Trouble> {
        let exe = self.exe.canonicalize().map_err(|e| {
            self.note("Money isn't where it was opened from", &e.to_string());
            Trouble::Replaced
        })?;
        let Some(app) = bundle_root_from_exe(&exe) else { return Err(Trouble::WrongPlace) };
        check_replaceable(&app, "Money").map_err(|e| {
            self.note("Money can't be replaced where it is", &e);
            if borrowed_place(&app) { Trouble::WrongPlace } else { Trouble::NotWritable }
        })?;
        // Replaced since this copy started (by hand, or by another copy's update): what is there
        // may be newer than what would be installed.
        let there = read_plist_identity(&app).ok();
        if there == Some((PREFS_ID.to_owned(), self.installed.to_string())) {
            return Ok(());
        }
        self.note("nothing is installed over another Money", &format!("in its place is {there:?}, not the one running"));
        Err(Trouble::Replaced)
    }

    fn stage(&self, engine: &UpdateEngine, candidate: &FeedCandidate, report: &dyn Fn(Event)) -> Result<(), Trouble> {
        // An engine of its own over the one release chosen, with the same signature checks.
        let chosen = UpdateEngine::new(engine.config().clone(), Arc::new(Chosen(candidate.clone())), engine.transport().clone(), engine.store().clone());
        let hooks: Arc<dyn UpdateHooks> = Arc::new(DefaultHooks);
        let mac = MacPlatform::with_engine(&self.exe, engine.config().clone(), MacUpdateConfig::default(), Arc::new(chosen), hooks).ok_or(Trouble::WrongPlace)?;
        match mac.check() {
            Ok(Some(Target::Restart(version))) if version == candidate.offer.version => {}
            other => {
                self.note("the bundle refused the release", &format!("{other:?}"));
                return Err(Trouble::Lost);
            }
        }
        let staged = mac.stage(&|step, done, _| match step {
            StageStep::Downloading { .. } => report(Event::Progress(done)),
            StageStep::Unpacking | StageStep::Patching | StageStep::Verifying => report(Event::Downloaded),
        });
        staged.map_err(|e| {
            self.note("the download wasn't kept", &e);
            if mac.stage_allows_external_fallback() { Trouble::Network } else { Trouble::Signature }
        })?;
        *self.ready.lock().unwrap_or_else(PoisonError::into_inner) = Some(mac);
        Ok(())
    }

    fn install(&self) -> Result<(), Trouble> {
        let ready = self.ready.lock().unwrap_or_else(PoisonError::into_inner);
        let mac = ready.as_ref().ok_or(Trouble::Lost)?;
        mac.install().map_err(|e| {
            self.note("the installer couldn't be started", &e);
            Trouble::Lost
        })
    }
}
