//! View choices remembered between launches: the window's place and size, the screen shown,
//! the sidebar, Projections' horizon and edited scenario, and this Mac's settings (how long
//! books stay unlocked, the appearance, the text size).
//!
//! They are not part of the document: moving `money.json` to another Mac shouldn't move a
//! window, and a view choice shouldn't make the data file "changed". They live in Rune's
//! preferences store (`rune::prefs`, `prefs.json` in `~/Library/Application Support/
//! local.money.app/` on macOS), read once in `main` before the event loop and written in
//! `on_quit` (a few also as they change, on a thread of their own), never during frames.
//! Headless runs (scenes, `--snap`, tests) neither read nor write them. Anything missing or
//! out of range is ignored, so an old or hand-edited file can't break a launch.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use rune::WindowPlacement;
use rune::prefs::{FromPrefsValue, Prefs, ToPrefsValue};
use rune::rune_json;
use serde::{Deserialize, Serialize};

use crate::app::{App, Route};

/// The preferences store's app id (the bundle id) and the key the view choices are under.
pub const PREFS_ID: &str = "local.money.app";
const KEY: &str = "view";

/// What is remembered. Every field optional: absent means "the default".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewPrefs {
    pub route: Option<String>,
    pub sidebar_open: Option<bool>,
    pub sidebar_width: Option<f32>,
    pub horizon: Option<u32>,
    pub scenario: Option<u64>,
    pub window: Option<SavedWindow>,
    /// The book open when the app quit.
    pub book: Option<String>,
    /// The migration note not yet dismissed: the book the old file became.
    pub note: Option<String>,
    /// How long books with a password stay unlocked on this Mac (`LockAfter::id`).
    pub lock_after: Option<String>,
    pub window_guard: crate::books::vault::WindowGuard,
    /// The books shown locked since they were last unlocked: no remembered unlock opens them.
    /// A lock can also still be queued when quitting with a recovery copy.
    /// Only the affected book's salt is kept here, never its key.
    pub blocked_windows: Vec<String>,
    /// The encrypted books (by salt) the Touch ID offer has been made for on this Mac.
    pub touch_id_asked: Vec<String>,
    /// Books with a previous offer whose password has since been removed, by name.
    pub touch_id_asked_plain: std::collections::BTreeSet<String>,
    /// An unanswered readable-backup decision survives locking. The name identifies
    /// its history and the salt distinguishes this book from a replacement.
    pub pending_readable: std::collections::BTreeMap<String, String>,
    /// Light, dark or as the system (`Appearance::id`); absent: as the system.
    pub appearance: Option<String>,
    /// How large everything is drawn (`TextSize::id`); absent: the default size.
    pub text_size: Option<String>,
    /// Privacy mode: whether financial figures are hidden across windows and launches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_amounts: Option<bool>,
    /// The books whose Projections show today's money (B5).
    pub todays_money: Vec<String>,
    /// Books saved at the last quit without a backup of the version they replaced: said once
    /// at this launch.
    pub unkept: Vec<String>,
    /// The version being installed when the app last quit (`updates`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installing: Option<String>,
}

impl ToPrefsValue for ViewPrefs {
    fn to_prefs_value(&self) -> Result<rune_json::Value, String> {
        let json = serde_json::to_string(self).map_err(|e| e.to_string())?;
        rune_json::parse_owned(&json).map_err(|e| e.to_string())
    }
}

impl FromPrefsValue for ViewPrefs {
    fn from_prefs_value(value: &rune_json::Value) -> Option<ViewPrefs> {
        serde_json::from_str(&rune_json::to_string(value).ok()?).ok()
    }
}

/// [`WindowPlacement`]'s fields that reopen a window where it was (it isn't serde).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindow {
    pub position: (i32, i32),
    pub content_size: (u32, u32),
    pub scale: f64,
    pub maximized: bool,
    pub full_screen: bool,
}

impl SavedWindow {
    pub fn from_placement(p: &WindowPlacement) -> SavedWindow {
        SavedWindow { position: p.position, content_size: p.content_size, scale: p.scale, maximized: p.maximized, full_screen: p.full_screen }
    }

    /// The placement to reopen at, or `None` if this one is unusable (no size, a bad scale).
    pub fn placement(&self) -> Option<WindowPlacement> {
        let (w, h) = self.content_size;
        let usable = w > 0 && h > 0 && self.scale.is_finite() && self.scale > 0.0;
        usable.then(|| WindowPlacement {
            position: self.position,
            content_size: self.content_size,
            scale: self.scale,
            maximized: self.maximized,
            full_screen: self.full_screen,
            ..Default::default()
        })
    }
}

fn route_name(r: Route) -> &'static str {
    match r {
        Route::Overview => "overview",
        Route::NetWorth => "networth",
        Route::Expenses => "expenses",
        Route::CashFlow => "cashflow",
        Route::Projections => "projections",
        Route::Pay => "pay",
        Route::Retirement => "retirement",
        Route::Settings => "settings",
        Route::Widgets => "widgets",
    }
}

fn route_named(name: &str) -> Option<Route> {
    crate::shell::routes().into_iter().find(|r| route_name(*r) == name)
}

/// Keeps writes of the view choices in the order they were asked for. A setting changed in
/// Settings is written at once on a thread of its own ([`ViewPrefs::save_soon`]); two changed
/// quickly are two threads, and nothing else says which writes last. Each write takes a
/// number when it is asked for, and one that finds a later number taken has been overtaken
/// and writes nothing, so an older picture of the settings never lands on a newer one.
pub(crate) struct Turns {
    /// The number of the last write asked for. Taken without waiting: a setting is changed
    /// on the UI thread, which must never wait for a file.
    asked: AtomicU64,
    /// Held for the length of a write, by the thread that writes.
    writing: Mutex<()>,
}

impl Turns {
    pub(crate) const fn new() -> Turns {
        Turns { asked: AtomicU64::new(0), writing: Mutex::new(()) }
    }

    /// A write is asked for: its number. Never waits.
    pub(crate) fn take(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Runs `write` unless a later write has been asked for since `mine` was taken (looked
    /// at once the write before has finished). Returns whether it ran.
    pub(crate) fn write_if_latest(&self, mine: u64, write: impl FnOnce()) -> bool {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let latest = self.asked.load(Ordering::Acquire) == mine;
        if latest {
            write();
        }
        latest
    }
}

static TURNS: Turns = Turns::new();

impl ViewPrefs {
    /// Reads them from Rune's preferences store (once, in `main`).
    pub fn load() -> ViewPrefs {
        Prefs::open(PREFS_ID).get(KEY).unwrap_or_default()
    }

    /// Writes them and waits (in `on_quit`, and in `main` after a migration). A failure
    /// costs the remembered view, and the blocks in `blocked_windows`. A write still waiting on
    /// a thread of its own is older than this one and is passed over.
    pub fn save(&self) {
        let mine = TURNS.take();
        TURNS.write_if_latest(mine, || {
            Prefs::open(PREFS_ID).set(KEY, self).ok();
        });
    }

    /// Writes them now, off the UI thread (a setting was changed). Writes land in the order
    /// they were asked for, the last one winning ([`Turns`]).
    pub fn save_soon(self) {
        let mine = TURNS.take();
        std::thread::Builder::new()
            .name("money-prefs".into())
            .spawn(move || {
                TURNS.write_if_latest(mine, || {
                    Prefs::open(PREFS_ID).set(KEY, &self).ok();
                });
            })
            .ok();
    }

    /// What `app` shows now, and the window's last placement.
    pub fn capture(app: &App) -> ViewPrefs {
        let mut blocked_windows = app.store.as_ref().map(|s| s.vault().blocked_windows()).unwrap_or_default();
        if (app.books.busy == Some(crate::books::Busy::Locking) || app.books.lock_refused.is_some())
            && let Some(sec) = app.security()
            && !blocked_windows.contains(&sec.id)
        {
            blocked_windows.push(sec.id.clone());
        }
        let mut p = ViewPrefs {
            route: (app.route != Route::Widgets).then(|| route_name(app.route).to_owned()),
            sidebar_open: Some(app.sidebar.is_open()),
            sidebar_width: Some(app.sidebar.width()),
            window: app.placement.as_ref().map(SavedWindow::from_placement),
            book: app.book.clone(),
            note: app.books.note.clone(),
            lock_after: Some(app.books.lock_after.id().to_owned()),
            window_guard: app.books.window_guard,
            blocked_windows,
            pending_readable: app.books.pending_readable.clone(),
            touch_id_asked: app.books.touch_id_asked.clone(),
            touch_id_asked_plain: app.books.touch_id_asked_plain.clone(),
            appearance: Some(app.appearance.id().to_owned()),
            text_size: Some(app.text_size.id().to_owned()),
            hide_amounts: Some(app.hide_amounts),
            installing: app.updates.installing.clone(),
            ..ViewPrefs::default()
        };
        {
            p.horizon = Some(app.projections.horizon);
            p.scenario = app.projections.selected.map(|id| id.0);
            p.todays_money = app.projections.real_books.clone();
            p.unkept = app.books.unkept.clone();
        }
        p
    }

    /// Puts the remembered view back on a freshly loaded `app`, skipping anything that no longer
    /// makes sense (a screen not in this build, a deleted scenario).
    /// The time-to-lock setting remembered, or the default (12 hours).
    pub fn lock_after(&self) -> crate::books::vault::LockAfter {
        self.lock_after.as_deref().and_then(crate::books::vault::LockAfter::from_id).unwrap_or_default()
    }

    /// The appearance remembered, or as the system.
    pub fn appearance(&self) -> crate::ui::theme::Appearance {
        self.appearance.as_deref().and_then(crate::ui::theme::Appearance::from_id).unwrap_or_default()
    }

    /// The text size remembered, or the default.
    pub fn text_size(&self) -> crate::ui::theme::TextSize {
        self.text_size.as_deref().and_then(crate::ui::theme::TextSize::from_id).unwrap_or_default()
    }

    /// Whether financial figures were hidden when the app last ran.
    pub fn hide_amounts(&self) -> bool {
        self.hide_amounts.unwrap_or(false)
    }

    pub fn apply(&self, app: &mut App) {
        app.set_lock_after(self.lock_after());
        app.books.pending_readable = self.pending_readable.clone();
        app.books.touch_id_asked = self.touch_id_asked.clone();
        app.books.touch_id_asked_plain = self.touch_id_asked_plain.clone();
        app.appearance = self.appearance();
        app.text_size = self.text_size();
        app.hide_amounts = self.hide_amounts();
        app.updates.installing = self.installing.clone();
        // The note shows only over the book it's about (renamed since? then it was seen).
        if app.books.note.is_none() {
            app.books.note = self.note.clone().filter(|n| app.books.list.iter().any(|b| &b.name == n));
        }
        if let Some(route) = self.route.as_deref().and_then(route_named) {
            app.route = route;
        }
        if let Some(w) = self.sidebar_width.filter(|w| w.is_finite()) {
            app.sidebar.set_width(w);
        }
        if let Some(open) = self.sidebar_open {
            app.sidebar.set_open(open);
        }
        {
            app.projections.real_books = self.todays_money.clone();
            // Added to what the start already said (a book set aside, put back, the lock).
            if let Some(words) = unkept_words(&self.unkept) {
                app.notice = Some(match app.notice.take() {
                    Some(before) => format!("{before} {words}"),
                    None => words,
                });
            }
            if let Some(h) = self.horizon {
                app.set_projection_horizon(h);
            }
            let scenario = self.scenario.map(crate::model::ScenarioId).filter(|id| app.data.scenario(*id).is_some());
            if let Some(id) = scenario {
                app.select_scenario(id);
            }
        }
    }
}

/// What the next launch says about books saved at quit without a backup.
pub fn unkept_words(books: &[String]) -> Option<String> {
    match books {
        [] => None,
        [one] => Some(format!("When Money last quit, it saved {one} without a backup of the version it replaced: the backup history couldn\u{2019}t be written.")),
        many => Some(format!("When Money last quit, it saved {} without a backup of the versions they replaced: the backup history couldn\u{2019}t be written.", many.join(", "))),
    }
}

#[cfg(test)]
#[path = "view_prefs_tests.rs"]
mod tests;
