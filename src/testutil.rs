//! Helpers for tests: temp folders and headless UI driving.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use rune::{Env, Key, KeyEvent, Runtime};
use rune::rune_json::Value;

use crate::app::App;

/// Seconds per frame in headless tests.
pub const DT: f64 = 1.0 / 60.0;

/// A fresh empty folder under the system temp dir, removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("money-test-{tag}-{}-{n}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).ok();
        TempDir(dir)
    }

    /// File names in the folder, sorted.
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A headless runtime of the real app (its view, poll, keys and quit hook) over `app`, at the
/// default window size, light theme, scale 1. Call `rt.frame(0.0)` to build the first frame.
pub fn runtime(app: App) -> Runtime<App> {
    runtime_with(app, false)
}

/// [`runtime`] on the heap, for a test that makes many of them. Unoptimised code gives each one
/// its own place on the stack (some 150 KB with its temporaries), and a test's thread has 2 MB.
pub fn boxed_runtime(app: App) -> Box<Runtime<App>> {
    boxed_runtime_at(app, crate::shell::WINDOW_SIZE)
}

/// [`boxed_runtime`] at a custom window `size`.
pub fn boxed_runtime_at(app: App, size: (f32, f32)) -> Box<Runtime<App>> {
    let mut rt = Box::new(
        crate::rune_app()
            .init(move || app)
            .headless_runtime(size, Env::new(false, 1.0)),
    );
    rt.set_strict_keys(true);
    rt
}

pub fn runtime_with(app: App, dark: bool) -> Runtime<App> {
    let mut rt = crate::rune_app()
        .init(move || app)
        .headless_runtime(crate::shell::WINDOW_SIZE, Env::new(dark, 1.0));
    rt.set_strict_keys(true);
    rt
}

/// Types `text` one character per frame into whatever has focus.
pub fn type_text(rt: &mut Runtime<App>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        rt.frame(DT);
    }
}

/// Presses `key` and runs a frame.
pub fn press(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent::from(key));
    rt.frame(DT);
}

/// Runs `n` frames.
pub fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(DT);
    }
}

/// The accessibility tree node whose key is `key`, if shown.
pub fn node<'a>(tree: &'a Value, key: &str) -> Option<&'a Value> {
    find(tree, &|n| n.get("key").and_then(Value::as_str) == Some(key))
}

/// The first node matching `pred`, depth first.
pub fn find<'a>(node: &'a Value, pred: &impl Fn(&Value) -> bool) -> Option<&'a Value> {
    if pred(node) {
        return Some(node);
    }
    node.get("children")?.as_array()?.iter().find_map(|c| find(c, pred))
}

/// Whether any node's name, description or value contains `text`.
pub fn shows_text(tree: &Value, text: &str) -> bool {
    let has = |n: &Value, field: &str| n.get(field).and_then(Value::as_str).is_some_and(|s| s.contains(text));
    find(tree, &|n| has(n, "name") || has(n, "description") || has(n, "value")).is_some()
}

/// Whether the node has accessibility state `state` (`"focused"`, `"invalid"`, `"modal"`...).
pub fn has_state(node: &Value, state: &str) -> bool {
    node.get("states").and_then(Value::as_array).is_some_and(|s| s.iter().any(|x| x.as_str() == Some(state)))
}

/// The book tiles on screen, each as `{colour id}/{icon id}` (`ui::book::book_tile`'s test id).
pub fn tiles(rt: &Runtime<App>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.test_id?.strip_prefix("book-tile/").map(str::to_owned)).collect()
}

/// The key of the element with keyboard focus, if any.
pub fn focused_key(rt: &Runtime<App>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

/// Where a test's deleted books go: a folder beside its books, never the real Trash.
pub fn trash_of(root: &std::path::Path) -> crate::books::trash::Trash {
    crate::books::trash::Trash::Folder(root.join("Trash"))
}

/// A store over the test folder `root` (books in `root/Books`, deletions in `root/Trash`).
pub fn store(root: &std::path::Path) -> crate::store::Store {
    crate::store::Store::open(root.to_path_buf(), trash_of(root))
}

/// The book `name` as saved in `root`.
pub fn saved(root: &std::path::Path, name: &str) -> crate::model::Data {
    let path = crate::books::folder::book_path(root, name);
    crate::books::folder::read(&path).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()))
}

/// The app as `main` starts it over `root` (migrating, opening `last` or the first book).
pub fn start(root: &std::path::Path, last: Option<&str>) -> App {
    let startup = crate::books::migrate::startup(root, last);
    App::start(startup, Some(root.to_path_buf()), trash_of(root), crate::model::demo::today())
}

/// Runs frames until the store has answered everything asked of it (at most 5 s).
pub fn settle(rt: &mut Runtime<App>) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        rt.frame(DT);
        let busy = rt.state.store.as_ref().is_some_and(crate::store::Store::busy);
        if !busy || std::time::Instant::now() > until {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    frames(rt, 2);
}

/// The app as `main` starts it over `root`, with `vault` standing in for the Keychain (its
/// clock and fingerprint sensor are the test's): what was unlocked within the set time opens
/// without asking, as after quitting and reopening the app.
pub fn start_with_vault(root: &std::path::Path, last: Option<&str>, vault: &crate::books::vault::Vault) -> App {
    let keys = crate::books::vault::Keys::default();
    let startup = crate::books::migrate::startup_with(root, last, &keys);
    App::start_with(startup, Some(root.to_path_buf()), trash_of(root), crate::model::demo::today(), (keys, vault.clone()))
}

/// A withdrawal of so many cents from one account in May 2028, and a deposit into another each
/// month from January 2029.
pub fn add_life_events(d: &mut crate::model::Data, out_of: (crate::model::AccountId, i64), into: (crate::model::AccountId, i64)) {
    use crate::model::life_events::{EventInput, Flow, When};
    for (name, (account, cents), flow, when) in [
        ("New roof", out_of, Flow::Withdrawal, When::Once((2028, 5))),
        ("Pay more", into, Flow::Deposit, When::From((2029, 1))),
    ] {
        d.add_life_event(&EventInput { name: name.into(), account: Some(account), flow, amount: Some(crate::model::Money::from_cents(cents)), when });
    }
}

/// Expected's forecast from the book's first snapshot, beside the later ones, its groups open.
pub fn add_saved_forecast(s: &mut App) {
    let d = &mut s.data;
    let later = d.snapshots.split_off(1);
    if let (Some(first), Some(sc)) = (d.latest_snapshot().map(|x| x.date), d.expected_scenario().map(|sc| sc.id)) {
        d.save_forecast(sc, 10, "", first);
    }
    d.snapshots.extend(later);
    s.projections.saved.open = crate::model::projection_compare::Group::ALL.to_vec();
}
