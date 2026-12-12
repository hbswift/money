//! Choosing a file to import or a place to export to: the system's Open and Save dialogs.
//!
//! Through Rune's `Tx::open_file` / `Tx::save_file` (scripted in headless tests), which show
//! the system's own panels (Rune's `native-file-dialog` feature, on in `Cargo.toml`). If that
//! call reports an error, on macOS the same dialog is asked of `osascript` (`choose file` /
//! `choose file name`) on a thread of its own, its answer picked up in `poll`; elsewhere the
//! error is shown. Either failure goes in the log (`crate::log`), with what the system said.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use rune::{FileDialogOptions, Tx};

use crate::app::App;

type Then = Box<dyn FnOnce(&mut App, Option<PathBuf>)>;
type Slot = Arc<Mutex<Option<Result<Option<PathBuf>, String>>>>;

/// A chooser shown by the fallback, waiting for its answer.
pub struct Waiting {
    slot: Slot,
    then: Then,
}

/// The Open dialog for a Money file; `then` gets the chosen path (`None`: cancelled).
pub fn open_money_file(tx: &mut Tx, then: impl FnOnce(&mut App, Option<PathBuf>) + 'static) {
    let options = FileDialogOptions::new()
        .filter("Money file", &["json"])
        .confirm_label("Choose")
        .message("Choose a Money file: a backup, or a book from another Mac.");
    let options = FileDialogOptions { title: "Choose a Money file".into(), ..options };
    tx.open_file(options, move |s: &mut App, result, _: &mut Tx| match result {
        Ok(picked) => then(s, picked),
        Err(e) => fallback(s, Kind::Open, String::new(), e.to_string(), Box::new(then)),
    });
}

/// The Save dialog for a copy of a book named `suggested`.
pub fn save_money_file(tx: &mut Tx, suggested: &str, then: impl FnOnce(&mut App, Option<PathBuf>) + 'static) {
    let mut options = FileDialogOptions::new().filter("Money file", &["json"]).confirm_label("Export");
    options.title = "Export a copy".into();
    options.file_name = Some(suggested.to_owned());
    let name = suggested.to_owned();
    tx.save_file(options, move |s: &mut App, result, _: &mut Tx| match result {
        Ok(picked) => then(s, picked),
        Err(e) => fallback(s, Kind::Save, name, e.to_string(), Box::new(then)),
    });
}

#[derive(Clone, Copy)]
enum Kind {
    Open,
    Save,
}

fn fallback(s: &mut App, kind: Kind, suggested: String, error: String, then: Then) {
    let which = match kind {
        Kind::Open => "Open",
        Kind::Save => "Save",
    };
    s.log.line("chooser", format!("the {which} dialog couldn't be shown ({error}); asking osascript instead where there is one"));
    if !cfg!(target_os = "macos") || rune::is_headless() {
        s.notice = Some(format!("Money couldn't show a file chooser ({error})."));
        return;
    }
    if s.books.chooser.is_some() {
        // One is already up (it doesn't block the window): its answer is the one that counts.
        s.notice = Some("A file chooser is already open; it may be behind this window. Answer or cancel it first.".into());
        return;
    }
    let slot: Slot = Arc::new(Mutex::new(None));
    let filled = slot.clone();
    let waker = s.waker();
    let spawned = std::thread::Builder::new().name("money-chooser".into()).spawn(move || {
        let answer = ask(kind, &suggested);
        *filled.lock().unwrap_or_else(PoisonError::into_inner) = Some(answer);
        if let Some(w) = waker {
            w();
        }
    });
    match spawned {
        Ok(_) => s.books.chooser = Some(Waiting { slot, then }),
        Err(e) => s.notice = Some(format!("Money couldn't show a file chooser ({e}).")),
    }
}

/// `poll`: runs the waiting chooser's callback once it has answered. True when it did.
pub fn poll(s: &mut App) -> bool {
    let answered = s.books.chooser.as_ref().and_then(|w| w.slot.lock().unwrap_or_else(PoisonError::into_inner).take());
    let Some(answer) = answered else { return false };
    let Some(waiting) = s.books.chooser.take() else { return false };
    match answer {
        Ok(picked) => (waiting.then)(s, picked),
        Err(e) => {
            s.log.line("chooser", format!("osascript's file chooser failed: {e}"));
            s.notice = Some(format!("Money couldn't show a file chooser ({e})."));
        }
    }
    true
}

/// macOS: asks `osascript` for a file (blocks this thread until the user answers).
#[cfg(target_os = "macos")]
fn ask(kind: Kind, suggested: &str) -> Result<Option<PathBuf>, String> {
    let script = match kind {
        Kind::Open => "POSIX path of (choose file with prompt \"Choose a Money file\" of type {\"public.json\", \"json\"})".to_owned(),
        Kind::Save => {
            let name: String = suggested.chars().filter(|c| *c != '"' && *c != '\\').collect();
            format!("POSIX path of (choose file name with prompt \"Export a copy\" default name \"{name}\")")
        }
    };
    let out = std::process::Command::new("/usr/bin/osascript").args(["-e", &script]).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
    }
    let err = String::from_utf8_lossy(&out.stderr);
    // -128 is "User canceled".
    if err.contains("-128") { Ok(None) } else { Err(err.trim().to_owned()) }
}

#[cfg(not(target_os = "macos"))]
fn ask(_: Kind, _: &str) -> Result<Option<PathBuf>, String> {
    Err("no file chooser on this system".into())
}
