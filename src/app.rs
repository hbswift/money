//! `App`: the one state struct. Holds the open book's document, the route, each feature's UI
//! state, and the save plumbing. Views read `&App`; handlers mutate `&mut App`.
//!
//! **Saved data changes only through [`App::edit`]**, which marks the document dirty; the next
//! `poll` (start of every frame and right after handlers) hands a copy, with the path of the
//! book it belongs to, to the background [`Store`], which coalesces and writes it. Book
//! operations (switch, create, rename, delete) go to the same thread, in order
//! (`crate::books`). Feature-specific mutations are `impl App` blocks in the feature's own
//! `actions.rs` that call `self.edit(..)`.

use std::path::PathBuf;
#[cfg(test)]
use std::time::Duration;

use rune::Tx;
use rune_kit::shell::PaneState;

use crate::books::migrate::Startup;
use crate::books::trash::Trash;
use crate::books::vault::{Keys, Vault};
use crate::model::{Data, Date, demo};
use crate::store::Store;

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
    /// Income against spending (`crate::cashflow`).
    CashFlow,
    Projections,
    Pay,
    Retirement,
    Settings,
    /// The shared-widget gallery (`--scene widgets`); not in the sidebar.
    Widgets,
}

/// The book a scene or test opens on.
pub const SCENE_BOOK: &str = "Home";

/// Renders every scene at another text size (`smallest`, `small`, `large`, `largest`): a
/// snapshot aid, so any screen can be looked at at any size (`MONEY_TEXT_SIZE=largest
/// scripts/snaps.sh`). Only scenes read it; the app's own size is this Mac's preference.
pub const TEXT_SIZE_ENV: &str = "MONEY_TEXT_SIZE";

/// The text size scenes are built at: [`TEXT_SIZE_ENV`]'s, looked up through `var` (tests
/// can't set process env), else the default.
pub fn scene_text_size(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> crate::ui::theme::TextSize {
    var(TEXT_SIZE_ENV).and_then(|v| crate::ui::theme::TextSize::from_id(v.to_str()?.trim())).unwrap_or_default()
}

pub struct App {
    /// The open book's document. Read freely; change only through [`App::edit`].
    pub data: Data,
    /// The open book's name; `None` when there is no book (the first-launch screen).
    pub book: Option<String>,
    /// Today's date: use this, never `Date::today()`, so scenes and tests are deterministic.
    /// The real app keeps it up with the calendar ([`App::roll_date`], from `poll`), so
    /// something recorded after midnight goes under the new day; in scenes and tests it stays
    /// the date they were given (the demo's).
    pub today: Date,
    pub route: Route,
    /// A problem the user must see (a book couldn't be read, a save failed). The shell shows it
    /// above every screen.
    pub notice: Option<String>,
    /// The shell's sidebar width and open state.
    pub sidebar: PaneState,
    /// The window's last place on the desktop (`App::on_placement`), remembered on quit.
    pub placement: Option<rune::WindowPlacement>,
    /// Whether quitting saves the view choices (`view_prefs`): only the real app, never scenes
    /// or tests.
    pub remember_view: bool,
    /// Light, dark or as the system: this Mac's choice (Settings › This Mac, `view_prefs`).
    pub appearance: crate::ui::theme::Appearance,
    /// How large everything is drawn: this Mac's choice too.
    pub text_size: crate::ui::theme::TextSize,
    /// Privacy mode: hides financial figures across screens, charts and dialogs (`view_prefs`).
    pub hide_amounts: bool,
    /// The log (`crate::log`): off in scenes, in memory in tests, the file in the real app.
    pub log: crate::log::Log,

    // Each feature's transient view state (open dialogs, drafts, selections, hover). The type
    // lives in the feature's module and is the feature's to extend.
    pub books: crate::books::Ui,
    pub overview: crate::overview::Ui,
    pub networth: crate::networth::Ui,
    pub expenses: crate::expenses::Ui,
    pub cashflow: crate::cashflow::Ui,
    /// The Go to palette (`crate::goto`).
    pub goto: crate::goto::Ui,
    /// The CSV export dialog (`crate::csv`).
    pub csv: crate::csv::Ui,
    /// CSV import state (`crate::import`).
    pub import: crate::import::Ui,
    pub projections: crate::projections::Ui,
    pub pay: crate::pay::Ui,
    pub retirement: crate::retirement::Ui,
    pub settings: crate::settings::Ui,
    /// Backups (`crate::backups`): this Mac's, kept when another book opens.
    pub backups: crate::backups::Ui,
    pub gallery: crate::ui::gallery::Ui,
    /// "Refresh prices": its state, and where prices come from (`None` in scenes and tests
    /// unless a test supplies canned ones; only `main` supplies the network).
    pub prices: crate::prices::Ui,
    pub price_source: Option<std::sync::Arc<dyn crate::prices::Source>>,
    pub receipts: crate::receipts::Ui,
    pub receipt_system: std::sync::Arc<dyn crate::receipts::draw::System>,

    /// Updates of Money itself, and where they come from (`None` in scenes and in tests that
    /// bring none; only `main` supplies GitHub).
    pub updates: crate::updates::Ui,
    pub update_source: Option<std::sync::Arc<dyn crate::updates::Source>>,

    pub(crate) store: Option<Store>,
    /// Live handle to update the native menu bar (e.g. Hide Amounts / Show Amounts).
    pub(crate) menu_handle: Option<rune::AppHandle<App>>,
    waker: Option<rune::Waker>,
    dirty: bool,
    /// Incremented on every document mutation or book open so views can tell when `data` changed.
    pub(crate) data_revision: u64,
    /// The store's error as last shown, so a poll only redraws when it changes.
    pub(crate) save_error: Option<String>,
    pub(crate) exit: crate::exit::Exit,
    /// The screen, page and view as the last poll saw them (`crate::instant`).
    pub(crate) shown: Option<crate::instant::Shown>,
    /// Switches a handler left for the poll to land (`crate::instant`): tests keep it at 0.
    pub(crate) unlanded: u32,
    /// Whether the main window is currently focused (due recording only runs in the foreground).
    pub(crate) window_focused: bool,
    /// Deferred due-schedule check queued while the window was unfocused, locked, or busy.
    pub(crate) due_check_pending: bool,
}

impl App {
    /// The app over the book [`SCENE_BOOK`] holding `data`, saving through `store` (none:
    /// never saves; with one, to `<store root>/Books/Home.json`).
    pub fn new(data: Data, store: Option<Store>, today: Date) -> App {
        let books = crate::books::Ui { root: store.as_ref().map(|s| s.root().to_path_buf()), ..Default::default() };
        App {
            data,
            book: Some(SCENE_BOOK.to_owned()),
            today,
            route: crate::shell::first_route(),
            notice: None,
            sidebar: PaneState::new(207.0).range(180.0, 320.0),
            placement: None,
            remember_view: false,
            appearance: Default::default(),
            text_size: Default::default(),
            hide_amounts: false,
            // The store's log, so the app and its thread write to one place.
            log: store.as_ref().map(|s| s.vault().log().clone()).unwrap_or_default(),
            books,
            overview: Default::default(),
            networth: Default::default(),
            expenses: Default::default(),
            cashflow: Default::default(),
            goto: Default::default(),
            csv: Default::default(),
            import: Default::default(),
            projections: Default::default(),
            pay: Default::default(),
            retirement: Default::default(),
            settings: Default::default(),
            backups: Default::default(),
            gallery: Default::default(),
            prices: Default::default(),
            price_source: None,
            receipts: Default::default(),
            receipt_system: std::sync::Arc::new(crate::receipts::draw::Mac),
            updates: Default::default(),
            update_source: None,
            store,
            menu_handle: None,
            waker: None,
            dirty: false,
            data_revision: 0,
            save_error: None,
            exit: Default::default(),
            shown: None,
            unlanded: 0,
            window_focused: true,
            due_check_pending: false,
        }
    }

    /// The real app: what `books::migrate::startup` found in the data folder `root` (`None`:
    /// no folder could be found, so nothing is saved).
    pub fn start(startup: Startup, root: Option<PathBuf>, trash: Trash, today: Date) -> App {
        // Never the real Keychain from here: `main` passes the system's vault itself.
        App::start_with(startup, root, trash, today, (Keys::default(), Vault::memory()))
    }

    /// [`App::start`] with the session keys and the vault to use (the Keychain).
    pub fn start_with(startup: Startup, root: Option<PathBuf>, trash: Trash, today: Date, (keys, vault): (Keys, Vault)) -> App {
        let policy = vault.policy();
        let guard = vault.guard();
        // The store's thread is told which book is on screen (its key is never timed out
        // from under it: the app locks it, after saving).
        if let (Some(r), Some((name, _))) = (&root, &startup.open) {
            keys.set_open(Some(&crate::books::folder::book_path(r, name)));
        }
        let store = root.map(|r| Store::open_with(r, trash, keys, vault, startup.owns_folder, startup.revisions));
        let mut app = App::new(Data::new_file(), store, today);
        app.books.list = startup.books;
        app.books.note = startup.migrated;
        app.books.lock_after = policy;
        app.books.window_guard = guard;
        match (startup.open, startup.locked) {
            (Some((name, data)), _) => {
                app.open_book(name, data);
                app.look_for_receipts();
            }
            (None, _) if startup.newer.is_some() => {
                if let Some((name, color, icon)) = startup.newer {
                    app.show_newer(name, color, icon);
                }
            }
            (None, Some((name, color, icon))) => {
                // Its lock screen; the store says in a moment whether a fingerprint opens it.
                app.show_locked(name.clone(), color, icon, false);
                // Opening the app is asking for the book: where a fingerprint opens it, the
                // sheet comes up by itself (`handle_reply`), as it never does after a lock.
                if let Some(l) = &mut app.books.locked {
                    l.at_launch = true;
                }
                if let Some(store) = &app.store {
                    app.books.busy = Some(crate::books::Busy::Opening(name.clone()));
                    store.run(crate::store::Job::Open { name });
                }
            }
            (None, None) => app.book = None,
        }
        let notices = startup.notices;
        if app.store.is_none() {
            app.books.no_folder = true;
            if app.book.is_none() {
                app.book = Some(SCENE_BOOK.to_owned());
            }
        }
        app.notice = (!notices.is_empty()).then(|| notices.join(" "));
        // The backups: Settings shows them, and the first-launch screen offers a deleted
        // book's.
        app.refresh_backups();
        app
    }

    /// A scene or test: `data` as the book [`SCENE_BOOK`] on the demo's date, never saved.
    pub fn scene(data: Data, route: Route) -> App {
        let mut app = App::new(data, None, demo::today());
        app.route = route;
        app.books.list = crate::books::scenes::listed(&app);
        app.text_size = scene_text_size(|k| std::env::var_os(k));
        app.hide_amounts = crate::privacy::scene_hide_amounts(|k| std::env::var_os(k));
        app
    }

    /// Changes the document and schedules a save. The only way views and handlers modify
    /// [`App::data`].
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Data) -> R) -> R {
        // A book saved by a newer Money is only looked at (`books::guard`): a change goes to a
        // copy that is thrown away, and nothing is marked to be saved.
        if self.read_only() || self.changing_book() {
            let mut scratch = self.data.clone();
            return f(&mut scratch);
        }
        self.dirty = true;
        self.data_revision = self.data_revision.wrapping_add(1);
        let done = f(&mut self.data);
        self.keep_all_years();
        done
    }

    /// Do not accept late edits into a document the worker may already have
    /// closed. Price replies wait until the job finishes or the book changes.
    pub fn changing_book(&self) -> bool {
        use crate::books::Busy;
        matches!(self.books.busy, Some(Busy::Opening(_) | Busy::Locking | Busy::Creating(_) | Busy::Trashing(_) | Busy::Securing(_)))
    }

    /// Whether this app writes to a data file (false in scenes and most tests).
    pub fn saves(&self) -> bool {
        self.store.is_some() && self.book.is_some() && self.books.locked.is_none() && !self.read_only()
    }

    /// Whether there are edits the store hasn't been handed yet.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Forgets unsaved edits (a book just opened, or one gone to the Trash).
    pub(crate) fn mark_clean(&mut self) {
        self.dirty = false;
    }

    pub fn navigate(&mut self, route: Route) {
        self.finish_forecast_inputs();
        self.route = route;
        // Net worth from the sidebar or the menu lands on Overview, clearing any open detail
        // page, info tip, or chart hover while preserving the book's chosen comparison pair.
        self.networth.tab = crate::networth::Tab::Overview;
        self.networth.account = None;
        self.networth.overview_page = None;
        self.networth.overview_tip = None;
        self.networth.hover = None;
        self.networth.change_open.clear();
        self.networth.change_hover = None;
        // The same for the other screens' pages: Expenses opens on Spending, Cash flow on By
        // month, Holdings on its list, Goals on its list. (What opens a page sets it after.)
        self.set_expenses_view(crate::expenses::View::Spending);
        if self.import.open {
            self.leave_import_draft();
        }
        self.set_cashflow_view(crate::cashflow::View::Months);
        self.networth.portfolio.group = None;
        self.projections.goals.open = None;
        // Settings from the sidebar or the menu is its own page, not the Backups page left
        // open.
        self.backups.close_page();
        if route == Route::Settings {
            self.refresh_books();
            self.refresh_backups();
        }
    }

    /// Gives the store's thread a way to wake the UI when a reply arrives or a save fails.
    pub fn set_waker(&mut self, waker: rune::Waker) {
        if let Some(store) = &self.store {
            store.set_waker(waker.clone());
        }
        self.waker = Some(waker);
        self.arm_lock_timer();
    }

    /// The UI's waker, for other threads' answers.
    pub fn waker(&self) -> Option<rune::Waker> {
        self.waker.clone()
    }

    /// After a failed save the file is behind the app: marks the book unsaved again, so the
    /// next hand-over retries (before switching books, say).
    pub(crate) fn resave_after_failure(&mut self) {
        self.finish_forecast_inputs();
        // The store's own word, not the copy `poll` last took: a failure may be newer than it.
        let failed = self.save_error.is_some() || self.store.as_ref().is_some_and(|s| s.error().is_some());
        if failed && self.book.is_some() && !self.changing_book() {
            self.dirty = true;
        }
    }

    /// Hands unsaved edits, with the open book's path, to the store.
    pub(crate) fn send_save(&mut self) {
        if !self.dirty {
            return;
        }
        // A locked book has nothing in memory to save: its file is never written from here.
        // Nor is a newer Money's book (`books::guard`).
        if self.books.locked.is_some() || self.read_only() {
            self.dirty = false;
            return;
        }
        if let (Some(store), Some(path)) = (&self.store, self.book_path()) {
            self.dirty = false;
            store.save(path, self.data.clone());
        } else if self.store.is_none() {
            self.dirty = false;
        }
    }

    /// `AppSpec::poll`: hands unsaved edits to the store, acts on its replies and picks up save
    /// errors. Returns whether anything on screen changed.
    pub fn poll(&mut self) -> bool {
        self.send_save();
        let mut changed = crate::books::chooser::poll(self) | self.poll_receipts();
        // Only the real app follows the clock: scenes and tests keep the date they were given.
        if self.remember_view {
            changed |= self.roll_date(Date::today());
        }
        if !self.changing_book() && !self.exit.pending() {
            changed |= self.poll_prices();
        }
        if let Some(state) = self.store.as_ref().and_then(Store::take_backups) {
            self.take_backups_state(state);
            changed = true;
        }
        let replies = self.store.as_ref().map(Store::take_replies).unwrap_or_default();
        for reply in replies {
            changed = true;
            self.handle_reply(reply);
        }
        // Include a just-completed open or password change in a pending system lock.
        changed |= self.lock_if_time_is_up();
        self.check_background_locks();
        // Retry a due-schedule check deferred while unfocused, locked, or busy (e.g. Busy::Securing).
        if self.due_check_pending
            && self.window_focused
            && !self.changing_book()
            && !self.exit.pending()
            && !self.cover_book()
            && self.books.locked.is_none()
        {
            changed |= self.run_due_schedules();
        }
        if self.route == Route::Expenses
            && !self.import.open
            && self.expenses.view == crate::expenses::View::Spending
            && self.data.import.draft.is_some()
            && (self.import.draft_synced_rev != Some(self.data_revision)
                || self.import.draft_synced_today != Some(self.today))
        {
            self.recompute_import_draft();
            changed = true;
        }
        // A switch may have left the new book's edits (none) or a reply's edits to hand over.
        self.send_save();
        let error = self.store.as_ref().and_then(Store::error);
        let previous = std::mem::replace(&mut self.save_error, error.clone());
        let news = error != previous;
        if news && let (Some(old), Some(n)) = (&previous, &self.notice) {
            // The failure the notice told of is over or has changed: take it out, or put the
            // new one in its place.
            self.notice = match &error {
                Some(new) if n.contains(old.as_str()) => Some(n.replace(old.as_str(), new)),
                None if n.contains(old.as_str()) || n.starts_with("Couldn't save") => None,
                _ => self.notice.take(),
            };
        }
        // While a save is failing, whatever the notice says, it says that too, and first:
        // another message arriving (in this poll, a later one, or from a handler) never hides
        // it. A reply that already tells of the failure in full (a switch or a delete refused
        // because of it) is left in its own words. Dismissing the notice still works.
        let mut restated = false;
        if let Some(e) = &error {
            match &self.notice {
                Some(n) if n.contains(e.as_str()) => {}
                Some(n) => {
                    self.notice = Some(format!("{}. {n}", e.trim_end_matches('.')));
                    restated = true;
                }
                None if news => self.notice = Some(e.clone()),
                None => {}
            }
        }
        changed || news || restated
    }

    /// Writes the view choices now, off the UI thread, rather than only at quit: for the few
    /// that must not be lost to a crash (that the Touch ID offer has been made) and the ones
    /// a person expects to stick the moment they choose them (appearance, text size).
    pub(crate) fn remember_view_now(&self) {
        if !self.remember_view {
            return;
        }
        crate::view_prefs::ViewPrefs::capture(self).save_soon();
    }

    /// The calendar date is now `now`: `today` follows it, so what is recorded from here on
    /// (a price refresh's snapshot, a new balance, a bill's default date) goes under the day
    /// it happens on, not the day the app was opened. Returns whether the date changed.
    pub fn roll_date(&mut self, now: Date) -> bool {
        let moved = now != self.today;
        if moved {
            self.today = now;
            // Drop any pristine Monthly spending draft so it tracks the new month's average.
            if !self.cashflow.ahead_draft_dirty {
                self.cashflow.ahead_draft = None;
            }
            if self.cashflow.calendar.month.is_none()
                && self.cashflow.calendar.selected_date.is_some_and(|d| d.year() != now.year() || d.month() != now.month())
            {
                self.cashflow.calendar.selected_date = None;
                self.cashflow.calendar.selected_entry = None;
            }
            (self.cashflow.schedules_undo, self.cashflow.calendar.undo) = (None, None);
            self.prune_freshness_filter();
            if let Some(f) = &mut self.networth.update {
                f.on_date_roll(now);
            }
            self.run_due_schedules();
            self.recompute_import_draft();
        }
        moved
    }

    /// Hides the notice banner.
    pub fn dismiss_notice(&mut self, _: &mut Tx) {
        self.notice = None;
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
