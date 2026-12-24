//! The feed, the signatures and the download with the crate's own code and a key of the
//! tests'. Only GitHub (`Hub`) and the app bundle (`Folder`) are stood in for.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use rune_update::packaging::manifest::{Ed25519Keypair, ManifestBuildInput, TargetArtifactInput, build_and_sign_manifest, sha256_checksum};
use rune_update::store::FileUpdateStore;
use rune_update::transport::{HttpRequest, HttpResponse, TransportError};
use rune_update::zeroize::Zeroizing;

use super::*;
use crate::testutil::TempDir;

const SEED: [u8; 32] = [7; 32];

fn key(seed: [u8; 32]) -> [u8; 32] {
    Ed25519Keypair::from_secret(Zeroizing::new(seed)).public_key
}

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn asset(version: &str) -> String {
    format!("{PROJECT}/releases/download/v{version}/Money-{version}.zip")
}

fn zip(version: &str) -> Vec<u8> {
    format!("the app, version {version}. ").repeat(50_000).into_bytes()
}

/// A release as `scripts/release` describes it, before it is signed.
fn release(version: &str) -> ManifestBuildInput {
    let bytes = zip(version);
    let target = |key: &str| TargetArtifactInput { target_key: key.into(), url: asset(version), size: bytes.len() as u64, checksum: sha256_checksum(&bytes), patches: Vec::new() };
    ManifestBuildInput {
        app: APP.into(),
        artifact: ARTIFACT.into(),
        channel: CHANNEL.into(),
        sequence: v(version).sequence(),
        version: version.into(),
        rollout_percent: 100,
        required: false,
        notes: Some("published 2026-12-23T18:00:00Z\n- Something new.\n".into()),
        targets: vec![target("darwin-aarch64")],
    }
}

fn signed(input: &ManifestBuildInput, seed: [u8; 32]) -> String {
    build_and_sign_manifest(input, Some(&seed)).unwrap()
}

/// GitHub: what it answers by address, and every request made of it.
#[derive(Default)]
struct Hub {
    answers: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<HttpRequest>>,
    offline: AtomicBool,
    /// The connection drops partway through every answer.
    cut: AtomicBool,
}

/// A body whose connection is lost.
struct Lost;

impl std::io::Read for Lost {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::ConnectionReset.into())
    }
}

impl Hub {
    fn publish(&self, version: &str, manifest: String) {
        let mut answers = self.answers.lock().unwrap();
        answers.insert(feed().manifest_url().to_owned(), manifest.into_bytes());
        answers.insert(asset(version), zip(version));
    }

    fn asked_for(&self) -> Vec<String> {
        self.asked.lock().unwrap().iter().map(|r| r.url.clone()).collect()
    }
}

impl Transport for Hub {
    fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.asked.lock().unwrap().push(req.clone());
        if self.offline.load(Ordering::Relaxed) {
            return Err(TransportError::Network("no route to host".into()));
        }
        if self.cut.load(Ordering::Relaxed) {
            return Ok(HttpResponse { status: 200, headers: Vec::new(), body: Box::new(Lost) });
        }
        let body = self.answers.lock().unwrap().get(&req.url).cloned();
        let status = if body.is_some() { 200 } else { 404 };
        Ok(HttpResponse { status, headers: Vec::new(), body: Box::new(Cursor::new(body.unwrap_or_default())) })
    }
}

/// The app bundle: a folder the verified download is kept in.
struct Folder {
    dir: PathBuf,
    trouble: Option<Trouble>,
}

impl Bundle for Folder {
    fn replaceable(&self) -> Result<(), Trouble> {
        self.trouble.map_or(Ok(()), Err)
    }

    fn stage(&self, engine: &UpdateEngine, candidate: &FeedCandidate, _: &dyn Fn(Event)) -> Result<(), Trouble> {
        let payload = candidate.offer.payload.as_ref().ok_or(Trouble::Lost)?;
        engine.download_verified_payload(payload, &self.dir, "update.zip", |_| {}).map(|_| ()).map_err(|e| trouble(&e))
    }

    fn install(&self) -> Result<(), Trouble> {
        Ok(())
    }
}

struct Bench {
    dir: TempDir,
    hub: Arc<Hub>,
}

impl Bench {
    fn new() -> Bench {
        Bench { dir: TempDir::new("updates"), hub: Arc::default() }
    }

    fn offering(version: &str) -> Bench {
        let bench = Bench::new();
        bench.hub.publish(version, signed(&release(version), SEED));
        bench
    }

    /// The app at `installed`, as it starts: what it remembers is in the folder.
    fn money(&self, installed: &str) -> Releases {
        self.with(installed, None)
    }

    fn with(&self, installed: &str, trouble: Option<Trouble>) -> Releases {
        let config = config(v(installed), &[key(SEED)], self.dir.0.join("updates"));
        let store = Arc::new(FileUpdateStore::new(self.dir.0.join("updates.json")));
        let bundle = Box::new(Folder { dir: self.dir.0.join("staged"), trouble });
        Releases::new(v(installed), config, self.hub.clone(), store, bundle, Log::memory())
    }

    fn staged(&self) -> Option<Vec<u8>> {
        std::fs::read(self.dir.0.join("staged/update.zip")).ok()
    }
}

#[test]
fn a_check_reads_the_release_and_downloads_nothing() {
    let bench = Bench::offering("0.2.0");
    let offer = bench.money("0.1.0").check().unwrap().unwrap();
    assert_eq!((offer.version, offer.size), (v("0.2.0"), zip("0.2.0").len() as u64));
    assert_eq!(offer.notes.bullets, ["Something new."]);
    assert_eq!(bench.hub.asked_for(), [feed().manifest_url()]);
    assert_eq!(bench.staged(), None);
    assert_eq!(bench.money("0.2.0").check(), Ok(None));
    assert_eq!(bench.money("0.3.0").check(), Ok(None));
}

#[test]
fn a_download_is_the_offer_and_requests_say_only_the_version() {
    let bench = Bench::offering("0.2.0");
    let money = bench.money("0.1.0");
    let offer = money.check().unwrap().unwrap();
    assert_eq!(money.download(&offer, &|_| {}), Event::Staged);
    assert_eq!(bench.staged(), Some(zip("0.2.0")));
    assert_eq!(money.install(), Ok(()));
    let manifest = feed().manifest_url().to_owned();
    assert_eq!(bench.hub.asked_for(), [manifest.clone(), manifest, asset("0.2.0")]);
    for request in bench.hub.asked.lock().unwrap().iter() {
        let rest: Vec<_> = request.headers.iter().filter(|(name, _)| name != "Accept").cloned().collect();
        assert_eq!(rest, [("User-Agent".to_owned(), "Money/0.1.0".to_owned())]);
    }
}

#[test]
fn a_feed_that_moved_on_is_offered_and_not_fetched() {
    let bench = Bench::offering("0.2.0");
    let money = bench.money("0.1.0");
    let offer = money.check().unwrap().unwrap();
    bench.hub.publish("0.3.0", signed(&release("0.3.0"), SEED));
    let Event::Moved(Some(now)) = money.download(&offer, &|_| {}) else { panic!("fetched") };
    assert_eq!(now.version, v("0.3.0"));
    assert!(!bench.hub.asked_for().iter().any(|url| url.ends_with(".zip")));
    assert_eq!(bench.staged(), None);
    // And once it is accepted, it is what comes.
    assert_eq!(money.download(&now, &|_| {}), Event::Staged);
    assert_eq!(bench.staged(), Some(zip("0.3.0")));
}

#[test]
fn only_the_owners_signature_is_accepted() {
    let good = release("0.2.0");
    let text = signed(&good, SEED);
    let digest = good.targets[0].checksum.to_hex();
    let other = sha256_checksum(b"something else").to_hex();
    let size = format!("\"size\": {}", good.targets[0].size);
    let bad = [
        ("another key", signed(&good, [8; 32])),
        ("no signature", build_and_sign_manifest(&good, None).unwrap()),
        ("another version", text.replace("\"version\": \"0.2.0\"", "\"version\": \"0.9.0\"")),
        ("another digest", text.replace(&digest, &other)),
        ("another size", text.replace(&size, "\"size\": 5")),
        ("another sequence", text.replace("\"sequence\": 2000", "\"sequence\": 9000")),
        ("another app", signed(&ManifestBuildInput { app: "other".into(), ..good.clone() }, SEED)),
        ("another channel", signed(&ManifestBuildInput { channel: "beta".into(), ..good.clone() }, SEED)),
        ("a sequence that isn't the version's", signed(&ManifestBuildInput { sequence: 999_999, ..good.clone() }, SEED)),
        ("a version Money doesn't use", signed(&ManifestBuildInput { version: "0.2.0-beta".into(), ..good.clone() }, SEED)),
    ];
    for (what, manifest) in bad {
        assert_ne!(manifest, text, "{what}");
        let bench = Bench::new();
        bench.hub.publish("0.2.0", manifest);
        assert_eq!(bench.money("0.1.0").check(), Err(Trouble::Signature), "{what}");
    }
}

#[test]
fn any_other_address_is_refused_before_it_is_asked() {
    for url in ["https://example.com/hbswift/money/releases/download/v0.2.0/Money-0.2.0.zip".to_owned(), asset("0.1.1"), asset("0.2.0") + "?x"] {
        let mut elsewhere = release("0.2.0");
        for target in &mut elsewhere.targets {
            target.url = url.clone();
        }
        let bench = Bench::offering("0.2.0");
        let money = bench.money("0.1.0");
        let offer = money.check().unwrap().unwrap();
        // The signature is as good as before: it doesn't cover the address.
        bench.hub.publish("0.2.0", signed(&elsewhere, SEED));
        assert_eq!(money.download(&offer, &|_| {}), Event::Failed(Trouble::Signature));
        assert!(!bench.hub.asked_for().iter().any(|asked| asked.contains(".zip")), "{url}");
    }
}

#[test]
fn what_arrives_has_to_be_what_was_signed() {
    let whole = zip("0.2.0");
    let mut altered = whole.clone();
    altered[1_000] ^= 1;
    let longer = [whole.clone(), vec![0]].concat();
    for (body, ends) in [(altered, Trouble::Signature), (longer, Trouble::Signature), (whole[..whole.len() - 1].to_vec(), Trouble::Network), (Vec::new(), Trouble::Network)] {
        let bench = Bench::offering("0.2.0");
        let money = bench.money("0.1.0");
        let offer = money.check().unwrap().unwrap();
        bench.hub.answers.lock().unwrap().insert(asset("0.2.0"), body);
        assert_eq!(money.download(&offer, &|_| {}), Event::Failed(ends));
        assert_eq!(bench.staged(), None, "nothing unverified is kept");
    }
}

#[test]
fn a_release_never_goes_back_even_after_a_restart() {
    let bench = Bench::offering("0.3.0");
    assert!(bench.money("0.1.0").check().unwrap().is_some());
    bench.hub.publish("0.2.0", signed(&release("0.2.0"), SEED));
    assert_eq!(bench.money("0.1.0").check(), Err(Trouble::Signature));
    // Nor is the same version another file.
    let mut again = release("0.3.0");
    for target in &mut again.targets {
        target.checksum = sha256_checksum(b"another build");
    }
    bench.hub.publish("0.3.0", signed(&again, SEED));
    assert_eq!(bench.money("0.1.0").check(), Err(Trouble::Signature));
    bench.hub.publish("0.4.0", signed(&release("0.4.0"), SEED));
    assert!(bench.money("0.1.0").check().unwrap().is_some());
}

#[test]
fn no_answer_and_a_useless_one_are_different_failures() {
    // No release, or none with a `latest.json`: GitHub answers 404.
    let none = Bench::new();
    let money = none.money("0.1.0");
    assert_eq!(money.check(), Err(Trouble::NoRelease));
    // What answered last time says nothing about this time.
    none.hub.offline.store(true, Ordering::Relaxed);
    assert_eq!(money.check(), Err(Trouble::Network));
    for body in [String::new(), "<html>".into(), "{}".into(), " ".repeat(300_000)] {
        let bench = Bench::new();
        bench.hub.publish("0.2.0", body);
        assert_eq!(bench.money("0.1.0").check(), Err(Trouble::NoRelease));
    }
    let cut = Bench::offering("0.2.0");
    cut.hub.cut.store(true, Ordering::Relaxed);
    assert_eq!(cut.money("0.1.0").check(), Err(Trouble::Network));
    let bench = Bench::offering("0.2.0");
    let money = bench.money("0.1.0");
    let offer = money.check().unwrap().unwrap();
    bench.hub.offline.store(true, Ordering::Relaxed);
    assert_eq!(money.check(), Err(Trouble::Network));
    assert_eq!(money.download(&offer, &|_| {}), Event::Failed(Trouble::Network));
}

#[test]
fn a_place_that_cant_be_replaced_is_said_before_anything_is_fetched() {
    for why in [Trouble::WrongPlace, Trouble::NotWritable] {
        let bench = Bench::offering("0.2.0");
        let money = bench.with("0.1.0", Some(why));
        let offer = money.check().unwrap().unwrap();
        assert_eq!(money.download(&offer, &|_| {}), Event::Failed(why));
        assert!(!bench.hub.asked_for().iter().any(|url| url.ends_with(".zip")));
        assert_eq!(money.install(), Err(why));
    }
}

/// `scripts/release` runs this over what it made, with the first key the app carries, the one
/// that copies already out know:
/// `MONEY_RELEASE_DIR` holds `latest.json` and the ZIP.
#[test]
#[ignore = "needs a release made by scripts/release"]
fn the_release_just_made_verifies_with_the_apps_own_key() {
    let made = PathBuf::from(std::env::var_os("MONEY_RELEASE_DIR").expect("MONEY_RELEASE_DIR"));
    let version = crate::menu::VERSION;
    let hub = Arc::new(Hub::default());
    let file = |name: String| std::fs::read(made.join(name)).unwrap();
    hub.answers.lock().unwrap().extend([(feed().manifest_url().to_owned(), file("latest.json".into())), (asset(version), file(format!("Money-{version}.zip")))]);
    let dir = TempDir::new("release");
    let config = config(v("0.0.0"), &PUBLIC_KEYS[..1], dir.0.clone());
    let store = Arc::new(FileUpdateStore::new(dir.0.join("updates.json")));
    let bundle = Box::new(Folder { dir: dir.0.join("staged"), trouble: None });
    let money = Releases::new(v("0.0.0"), config, hub, store, bundle, Log::memory());
    let offer = money.check().unwrap().unwrap();
    assert_eq!(offer.version, v(version));
    assert!(!offer.notes.bullets.is_empty() && offer.notes.published.is_some());
    assert_eq!(money.download(&offer, &|_| {}), Event::Staged);
}
