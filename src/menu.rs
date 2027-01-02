//! The menu bar and the window-wide shortcuts, from one table so they can't disagree.
//!
//! macOS gives every Rune app its app menu (About, Services, Hide, Quit ⌘Q: Quit runs
//! `App::on_quit`, which flushes the document). `rune_app` asks for the standard Edit menu
//! (Undo, Redo, Cut, Copy, Paste, Select All, sent to the focused text field) and Window menu
//! (Minimize ⌘M, Close ⌘W) with `App::standard_menus`, and adds [`COMMANDS`]:
//!
//! - App menu: About Money, Check for Updates… (`crate::updates`), Settings… ⌘,
//! - File: Add Bill… ⌘N, Add Income… ⌘I, Add Account… ⇧⌘N, Update Balances… ⌘U (from any
//!   screen: each switches to its screen and opens its dialog); New Book…, Import a Money
//!   File…, Export CSV…, Manage Books… (no shortcuts; the book commands are the same as the
//!   book switcher's); Lock Now ⇧⌘L (nothing in a book without a password)
//! - View: Overview ⌘1, Net Worth ⌘2, Expenses ⌘3, Cash Flow ⌘4, Projections ⌘5, Pay ⌘6,
//!   Retirement ⌘7, Go To… ⌘K (`crate::goto`; again to close it), Toggle Sidebar ⌃⌘S
//!
//! On a Mac the menu takes a command's key before the window does. Everywhere else (and in
//! headless tests) the same keys reach [`on_key`], which runs the same command. Commands do
//! nothing while a dialog is open, as a Mac app's menu items are disabled under a sheet.
//!
//! Closing the window (⌘W, the red button) ends the app, like quitting: it is the only window,
//! and `on_quit` saves first.

use rune::{AboutPanel, KeyEvent, MenuItem, Tx};

use crate::app::{App, Route};

/// One menu command and its shortcut: ⌘ plus `key` (and ⇧ when `shift`, ⌃ when `ctrl`);
/// [`NO_KEY`] for none.
pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    /// The top-level menu; `None` for the app menu.
    pub menu: Option<&'static str>,
    pub key: char,
    pub shift: bool,
    pub ctrl: bool,
    pub run: fn(&mut App, &mut Tx),
}

/// Go To…, the one command its own dialog doesn't block: ⌘K again closes it.
const GO_TO: &str = "go-to";

/// Check for Updates…, which works with no book and over an open form: it changes neither.
const CHECK_UPDATES: &str = "check-updates";

/// Hide Amounts / Show Amounts (⇧⌘H): works over any screen, dialog or focused field.
pub const TOGGLE_HIDE_AMOUNTS: &str = "toggle-hide-amounts";

/// A command without a shortcut.
pub const NO_KEY: char = '\0';

const fn cmd(id: &'static str, title: &'static str, menu: Option<&'static str>, key: char, run: fn(&mut App, &mut Tx)) -> Command {
    Command { id, title, menu, key, shift: false, ctrl: false, run }
}

/// Every command, in menu order.
pub const COMMANDS: &[Command] = &[
    cmd(CHECK_UPDATES, "Check for Updates…", None, NO_KEY, |s, _| s.check_from_menu()),
    cmd("settings", "Settings…", None, ',', |s, _| go(s, Route::Settings)),
    cmd("add-bill", "Add Bill…", Some("File"), 'n', add_bill),
    cmd("add-income", "Add Income…", Some("File"), 'i', add_income),
    Command { shift: true, ..cmd("add-account", "Add Account…", Some("File"), 'n', add_account) },
    cmd("update-balances", "Update Balances…", Some("File"), 'u', update_balances),
    cmd("new-book", "New Book…", Some("File"), NO_KEY, |s, _| s.open_new_book()),
    cmd("import-book", "Import a Money File…", Some("File"), NO_KEY, |s, tx| s.open_import(tx)),
    cmd("import-transactions", "Import Transactions…", Some("File"), NO_KEY, |s, _| {
        s.open_csv_import(s.import.open && s.has_import_draft());
    }),
    cmd("export-csv", "Export CSV…", Some("File"), NO_KEY, |s, _| s.open_csv_export(None)),
    cmd("manage-books", "Manage Books…", Some("File"), NO_KEY, |s, _| go(s, Route::Settings)),
    Command { shift: true, ..cmd("lock-now", "Lock Now", Some("File"), 'l', |s, _| s.lock_now()) },
    cmd("go-overview", "Overview", Some("View"), '1', |s, _| go(s, Route::Overview)),
    cmd("go-networth", "Net Worth", Some("View"), '2', |s, tx| { go(s, Route::NetWorth); s.reset_networth_scroll(tx); }),
    cmd("go-expenses", "Expenses", Some("View"), '3', |s, _| go(s, Route::Expenses)),
    cmd("go-cashflow", "Cash Flow", Some("View"), '4', |s, _| go(s, Route::CashFlow)),
    cmd("go-projections", "Projections", Some("View"), '5', |s, _| go(s, Route::Projections)),
    cmd("go-pay", "Pay", Some("View"), '6', |s, _| go(s, Route::Pay)),
    cmd("go-retirement", "Retirement", Some("View"), '7', |s, _| go(s, Route::Retirement)),
    cmd(GO_TO, "Go To…", Some("View"), 'k', |s, _| s.open_go_to()),
    Command { shift: true, ..cmd(TOGGLE_HIDE_AMOUNTS, "Hide Amounts", Some("View"), 'h', |s, tx| s.toggle_hide_amounts(tx)) },
    Command { ctrl: true, ..cmd("toggle-sidebar", "Toggle Sidebar", Some("View"), 's', |s, _| s.sidebar.toggle()) },
];

impl Command {
    /// The shortcut as Rune parses it (`cmd+shift+n`); empty for none.
    pub fn shortcut(&self) -> String {
        if self.key == NO_KEY {
            return String::new();
        }
        let mut s = String::from("cmd+");
        if self.ctrl {
            s.push_str("ctrl+");
        }
        if self.shift {
            s.push_str("shift+");
        }
        match self.key {
            ',' => s.push_str("comma"),
            c => s.push(c),
        }
        s
    }

    /// Whether `ev` is this command's shortcut.
    pub fn matches(&self, ev: &KeyEvent) -> bool {
        // Off macOS `cmd` is Ctrl, so Ctrl can't be told apart there: those commands are Mac-only
        // chords (the sidebar also has ⇧⌘B everywhere).
        let ctrl_ok = if cfg!(target_os = "macos") { ev.mods.ctrl == self.ctrl } else { !self.ctrl };
        self.key != NO_KEY && ev.is_command(self.key) && ev.mods.shift == self.shift && !ev.mods.alt && ctrl_ok
    }
}

/// Whether a dialog is open on any screen (commands wait until it's closed), a book operation
/// is under way, or there's no book yet (the first-launch screen).
pub fn dialog_open(s: &App) -> bool {
    // Each feature says whether one of its dialogs is open (`Ui::dialog_open`), so a dialog
    // added to a feature is known here without being listed again.
    s.book.is_none() || s.exit.pending() || s.books.dialog_open() || s.updates.dialog.is_some() || editor_open(s)
}

/// Whether one of the dialogs over a book is open: what is typed in it would be lost with it.
pub fn editor_open(s: &App) -> bool {
    s.books.form_open()
        || s.networth.dialog_open()
        || s.expenses.dialog_open()
        || s.cashflow.dialog_open()
        || s.csv.dialog_open()
        || s.receipts.dialog_open()
        || s.import.dialog_open()
        || s.goto.open
        || s.projections.dialog_open()
        || s.backups.dialog_open()
        || s.pay.dialog_open()
        || s.retirement.dialog_open()
        || s.gallery.confirm
        || matches!(s.prices.state, crate::prices::State::AskCurrency { .. })
}

/// macOS can take a shortcut before the window sees a key. A selection from the menu
/// bar also bypasses the window's input hooks.
pub fn run(s: &mut App, command: &Command, tx: &mut Tx) {
    if !s.record_activity() {
        run_if_ready(s, command, tx);
    }
}

fn run_if_ready(s: &mut App, command: &Command, tx: &mut Tx) {
    if command.id == TOGGLE_HIDE_AMOUNTS {
        if !s.exit.pending() && !s.cover_book() {
            (command.run)(s, tx);
        }
    } else if s.goto.open && command.id == GO_TO {
        s.goto.open = false;
    } else if command.id == CHECK_UPDATES {
        if !s.exit.pending() && !s.cover_book() && s.updates.dialog.is_none() {
            s.goto.open = false;
            (command.run)(s, tx);
        }
    } else if !dialog_open(s) {
        let from = s.route;
        (command.run)(s, tx);
        if s.route != from {
            s.leave_review();
        }
        s.land_switch(tx);
    }
}

/// Top-down preview handler for `⇧⌘H` so toggling privacy mode works even when a modal
/// dialog or text input holds keyboard focus.
pub fn on_privacy_shortcut(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(cmd) = COMMANDS.iter().find(|c| c.id == TOGGLE_HIDE_AMOUNTS && c.matches(ev)) else {
        return false;
    };
    if !tx.key_repeat() {
        run_if_ready(s, cmd, tx);
    }
    true
}

/// The View menu's screens, which end the monthly review even on the screen it opened.
fn go(s: &mut App, route: Route) {
    s.leave_review();
    s.navigate(route);
}

/// File › Add Bill…: Expenses, with the bill dialog open on its first field. These four are
/// also buttons elsewhere: each lands its own switch (`crate::instant`).
pub fn add_bill(s: &mut App, tx: &mut Tx) {
    if s.route != Route::Expenses || s.import.open {
        s.navigate(Route::Expenses);
    }
    // A newer Money's book can't be changed (`books::guard`): its screen, no form.
    if !s.read_only() {
        s.open_add_bill_focused(tx);
    }
    s.land_switch(tx);
}

/// File › Add Income…: Cash flow, with the receipt form open.
pub fn add_income(s: &mut App, tx: &mut Tx) {
    if s.route != Route::CashFlow {
        s.navigate(Route::CashFlow);
    }
    if !s.read_only() {
        s.open_receipt_form(tx);
    }
    s.land_switch(tx);
}

/// File › Add Account…: Net worth, with the Add account dialog open.
pub fn add_account(s: &mut App, tx: &mut Tx) {
    s.navigate(Route::NetWorth);
    s.reset_networth_scroll(tx);
    if !s.read_only() {
        s.open_add_account();
    }
    s.land_switch(tx);
}

/// File › Update Balances…: Net worth, with the balances form open (once there are accounts;
/// before that, Net worth's empty state says to add one). Other screens' "update your
/// balances" buttons call this too.
pub fn update_balances(s: &mut App, tx: &mut Tx) {
    s.navigate(Route::NetWorth);
    s.reset_networth_scroll(tx);
    if s.data.active_accounts().next().is_some() && !s.read_only() {
        s.open_update_balances(None);
    }
    s.land_switch(tx);
}

/// The window's key handler (`AppSpec::on_key`, through the shell): a command's shortcut runs
/// it. Returns whether the key was used.
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match COMMANDS.iter().find(|c| c.matches(ev)) {
        Some(c) => {
            // The window's key capture has already checked and recorded this key.
            run_if_ready(s, c, tx);
            true
        }
        None => false,
    }
}

/// The version, as About Money, the log and the package say it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn about(s: &mut App, _: &mut Tx) {
    if s.record_activity() {
        return;
    }
    // An empty build, not none: AppKit would add `CFBundleVersion` in brackets.
    let panel = AboutPanel::new()
        .name("Money")
        .version(VERSION)
        .build("")
        .credits("Net worth, expenses and projections, kept in a file per book on this Mac.");
    if let Err(e) = panel.show() {
        s.log.line("app", format!("the About panel couldn't be shown ({e})"));
    }
}

/// The native menu items: About, then [`COMMANDS`], with Hide/Show Amounts matching `hidden`.
pub fn items_for(hidden: bool) -> Vec<MenuItem<App>> {
    let mut items = vec![MenuItem::about("About Money", about).id("about")];
    for c in COMMANDS {
        let title = if c.id == TOGGLE_HIDE_AMOUNTS && hidden { "Show Amounts" } else { c.title };
        let mut item = MenuItem::with_action(title, move |s, tx| run(s, c, tx)).id(c.id);
        if let Some(menu) = c.menu {
            item = item.menu(menu);
        }
        if c.key != NO_KEY
            && let Ok(shortcut) = c.shortcut().parse()
        {
            item = item.key_equivalent(shortcut);
        }
        items.push(item);
    }
    items
}

/// The native menu items with privacy mode off (default, for tests).
#[cfg(test)]
pub fn items() -> Vec<MenuItem<App>> {
    items_for(false)
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
