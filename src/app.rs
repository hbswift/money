//! `App`: the one state struct. Holds the document, the route, each feature's UI state, and the
//! save plumbing. Views read `&App`; handlers mutate `&mut App`.
//!
//! **Saved data changes only through [`App::edit`]**, which marks the document dirty; the next
//! `poll` (start of every frame and right after handlers) hands a copy to the background
//! [`Store`], which coalesces and writes it. Feature-specific mutations are `impl App` blocks in
//! the feature's own `actions.rs` that call `self.edit(..)`.

use std::path::PathBuf;
use std::time::Duration;

use rune::Tx;
use rune_kit::shell::PaneState;

use crate::model::{Data, Date, demo};
use crate::store::{Loaded, Store};

/// A named headless state for `--scene`: `(name, fn(&mut App))`. Each feature lists its own
/// in `SCENES`; `main.rs` collects them.
pub type Scene = (&'static str, fn(&mut App));

/// Which screen shows. Every variant exists in every build; the shell lists only the ones
/// whose feature is compiled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Overview,
    NetWorth,
    Expenses,
    Projections,
    Settings,
    /// The shared-widget gallery (`--scene widgets`); not in the sidebar.
    Widgets,
}

pub struct App {
    /// The document. Read freely; change only through [`App::edit`].
    pub data: Data,
    /// Today's date, fixed when the app starts (the demo's date in scenes). Use this, never
    /// `Date::today()`, so scenes and tests are deterministic.
    pub today: Date,
    pub route: Route,
    /// A problem the user must see (the data file couldn't be read, a save failed). The shell
    /// shows it above every screen.
    pub notice: Option<String>,
    /// Where the document is saved; `None` in scenes, tests, or when saving is off.
    pub data_path: Option<PathBuf>,
    /// The shell's sidebar width and open state.
    pub sidebar: PaneState,
    /// The window's last place on the desktop (`App::on_placement`), remembered on quit.
    pub placement: Option<rune::WindowPlacement>,
    /// Whether quitting saves the view choices (`view_prefs`): only the real app, never scenes
    /// or tests.
    pub remember_view: bool,

    // Each feature's transient view state (open dialogs, drafts, selections, hover). The type
    // lives in the feature's module and is the feature's to extend.
    #[cfg(feature = "overview")] // feature-gate: remove when screens merge
    pub overview: crate::overview::Ui,
    #[cfg(feature = "networth")] // feature-gate: remove when screens merge
    pub networth: crate::networth::Ui,
    #[cfg(feature = "expenses")] // feature-gate: remove when screens merge
    pub expenses: crate::expenses::Ui,
    #[cfg(feature = "projections")] // feature-gate: remove when screens merge
    pub projections: crate::projections::Ui,
    pub settings: crate::settings::Ui,
    pub gallery: crate::ui::gallery::Ui,

    store: Option<Store>,
    dirty: bool,
    /// The store's error as last shown, so a poll only redraws when it changes.
    save_error: Option<String>,
}

impl App {
    /// The app over `data`, saving through `store` (none: never saves).
    pub fn new(data: Data, store: Option<Store>, today: Date) -> App {
        let settings = crate::settings::Ui::new(&data);
        App {
            data,
            today,
            route: crate::shell::first_route(),
            notice: None,
            data_path: store.as_ref().map(Store::path),
            sidebar: PaneState::new(220.0).range(180.0, 320.0),
            placement: None,
            remember_view: false,
            #[cfg(feature = "overview")] // feature-gate: remove when screens merge
            overview: Default::default(),
            #[cfg(feature = "networth")] // feature-gate: remove when screens merge
            networth: Default::default(),
            #[cfg(feature = "expenses")] // feature-gate: remove when screens merge
            expenses: Default::default(),
            #[cfg(feature = "projections")] // feature-gate: remove when screens merge
            projections: Default::default(),
            settings,
            gallery: Default::default(),
            store,
            dirty: false,
            save_error: None,
        }
    }

    /// The real app: what `store::load` found, saving to `dir` unless loading said not to.
    pub fn from_loaded(loaded: Loaded, dir: Option<PathBuf>) -> App {
        let store = dir.filter(|_| loaded.writable).map(Store::open);
        let mut app = App::new(loaded.data, store, Date::today());
        app.notice = loaded.notice;
        if app.store.is_none() && app.notice.is_none() {
            app.notice = Some("Money couldn't find a folder to save in, so changes won't be kept.".into());
        }
        app
    }

    /// A scene or test: `data` on the demo's date, never saved.
    pub fn scene(data: Data, route: Route) -> App {
        let mut app = App::new(data, None, demo::today());
        app.route = route;
        app
    }

    /// The configured currency symbol.
    pub fn symbol(&self) -> &str {
        self.data.symbol()
    }

    /// Changes the document and schedules a save. The only way views and handlers modify
    /// [`App::data`].
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Data) -> R) -> R {
        self.dirty = true;
        f(&mut self.data)
    }

    /// Whether this app writes to a data file (false in scenes and most tests).
    pub fn saves(&self) -> bool {
        self.store.is_some()
    }

    /// Whether there are edits the store hasn't been handed yet.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn navigate(&mut self, route: Route) {
        self.route = route;
    }

    /// Gives the store's saver a way to wake the UI when a save fails or recovers.
    pub fn set_waker(&mut self, waker: rune::Waker) {
        if let Some(store) = &self.store {
            store.set_waker(waker);
        }
    }

    /// `AppSpec::poll`: hands unsaved edits to the store and picks up save errors. Returns
    /// whether anything on screen changed.
    pub fn poll(&mut self) -> bool {
        if self.dirty {
            self.dirty = false;
            if let Some(store) = &self.store {
                store.save(self.data.clone());
            }
        }
        let error = self.store.as_ref().and_then(Store::error);
        if error == self.save_error {
            return false;
        }
        self.save_error = error.clone();
        match error {
            Some(e) => self.notice = Some(e),
            None if self.notice.as_deref().is_some_and(|n| n.starts_with("Couldn't save")) => self.notice = None,
            None => {}
        }
        true
    }

    /// `App::on_quit`: writes everything now, waiting a few seconds at most, and remembers the
    /// view (`view_prefs`) in the real app.
    pub fn flush(&mut self) {
        self.poll();
        if let Some(store) = &self.store {
            store.flush(Duration::from_secs(5));
        }
        if self.remember_view {
            crate::view_prefs::ViewPrefs::capture(self).save();
        }
    }

    /// Hides the notice banner.
    pub fn dismiss_notice(&mut self, _: &mut Tx) {
        self.notice = None;
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
