//! Privacy mode: hiding financial figures during screen sharing without locking the book.
//!
//! `App::hide_amounts` is a display preference kept with this Mac's view choices
//! (`view_prefs`), outside every book. Saved records, passwords and calculations are untouched.

use crate::app::App;
use crate::model::MoneyFmt;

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
}
