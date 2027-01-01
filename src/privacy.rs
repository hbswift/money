//! Privacy mode: hiding financial figures during screen sharing without locking the book.
//!
//! `App::hide_amounts` is a display preference kept with this Mac's view choices
//! (`view_prefs`), outside every book. Saved records, passwords and calculations are untouched.

use rune::Tx;

use crate::app::{App, Route, Scene};
use crate::model::{MoneyFmt, demo};

/// Reads `MONEY_HIDE_AMOUNTS` for headless scene rendering (`--snap` with privacy mode on).
pub fn scene_hide_amounts(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    env("MONEY_HIDE_AMOUNTS")
        .and_then(|v| v.into_string().ok())
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// Scenes showcasing privacy mode across key screens and dialogs.
pub const SCENES: &[Scene] = &[
    ("privacy-overview", |a| mask_route(a, Route::Overview)),
    ("privacy-networth", |a| mask_route(a, Route::NetWorth)),
    ("privacy-expenses", |a| mask_route(a, Route::Expenses)),
    ("privacy-cashflow", |a| mask_route(a, Route::CashFlow)),
    ("privacy-projections", |a| mask_route(a, Route::Projections)),
    ("privacy-pay", |a| mask_route(a, Route::Pay)),
    ("privacy-retirement", |a| { *a = App::scene(crate::model::demo_more::retiring(), Route::Retirement); a.hide_amounts = true; }),
    ("privacy-settings", |a| mask_route(a, Route::Settings)),
    ("privacy-add-bill", |a| { mask_route(a, Route::Expenses); a.open_add_bill(); }),
    ("privacy-csv", |a| { mask_route(a, Route::Settings); a.open_csv_export(None); }),
    ("privacy-switcher", |a| { mask_route(a, Route::Overview); a.books.switcher_open = true; }),
];

fn mask_route(a: &mut App, route: Route) {
    *a = App::scene(demo::data(), route);
    a.hide_amounts = true;
}

impl App {
    /// Display formatting context for the open book: carries its currency symbol and whether
    /// privacy mode is hiding financial figures. Use this for everything drawn on screen.
    pub fn money_fmt(&self) -> MoneyFmt<'_> {
        MoneyFmt::new(self.data.symbol(), self.hide_amounts)
    }

    /// Display formatting context for another book's currency symbol (book switcher, import
    /// and restore previews), carrying the same privacy-mode state.
    pub fn money_fmt_for<'a>(&self, symbol: &'a str) -> MoneyFmt<'a> {
        MoneyFmt::new(symbol, self.hide_amounts)
    }

    /// The open book's raw currency symbol, for parsing input (`Money::parse`,
    /// `AmountDraft::validate`) and non-display code (CSV files, price lookups).
    pub fn currency_symbol(&self) -> &str {
        self.data.symbol()
    }

    /// Turns privacy mode on or off immediately, clearing chart caches and open hover
    /// details when turning on, updating the View menu title, and persisting the choice.
    pub fn set_hide_amounts(&mut self, hide: bool, tx: &mut Tx) {
        if self.hide_amounts == hide {
            return;
        }
        self.hide_amounts = hide;
        if hide {
            crate::ui::plot::clear_cache();
            self.clear_privacy_hovers();
            // Settle any already-fading dialog or popover immediately so unmasked exiting
            // text cannot linger on screen after privacy mode turns on.
            tx.settle();
        }
        if let Some(handle) = &self.menu_handle {
            let _ = handle.set_menu(crate::menu::items_for(self.hide_amounts));
        }
        self.remember_view_now();
        self.land_switch(tx);
    }

    /// Toggles privacy mode (toolbar button, dialog reveal button, and View › Hide/Show Amounts).
    pub fn toggle_hide_amounts(&mut self, tx: &mut Tx) {
        self.set_hide_amounts(!self.hide_amounts, tx);
    }

    /// Drops transient hover readouts so turning privacy mode on leaves no open hover detail
    /// behind from an earlier frame.
    fn clear_privacy_hovers(&mut self) {
        self.overview.hover = None;
        self.networth.hover = None;
        self.networth.account_hover = None;
        self.networth.change_hover = None;
        self.expenses.hover = None;
        self.expenses.focused_month = None;
        self.expenses.flow.clear_hover();
        self.expenses.trends.hover = None;
        self.expenses.trends.focused_month = None;
        self.projections.hover = None;
        self.projections.invest.hover = None;
        self.retirement.hover = None;
        self.gallery.hover = None;
        if self.expenses.status.as_ref().is_some_and(|st| st.words.contains("Refund")) {
            self.expenses.status = None;
        }
        if self.cashflow.calendar.status.as_ref().is_some_and(|st| st.contains("Refund")) {
            self.cashflow.calendar.status = None;
        }
    }
}

#[cfg(test)]
#[path = "privacy_leak_tests.rs"]
mod leak_tests;

#[cfg(test)]
#[path = "privacy_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "privacy_diff_tests.rs"]
mod diff_tests;
