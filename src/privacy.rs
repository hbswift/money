//! Privacy mode: hiding financial figures during screen sharing without locking the book.
//!
//! `App::hide_amounts` is a display preference kept with this Mac's view choices
//! (`view_prefs`), outside every book. Saved records, passwords and calculations are untouched.

use rune::Tx;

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
        self.networth.change_hover = None;
        self.expenses.hover = None;
        self.expenses.flow.clear_hover();
        self.expenses.trends.hover = None;
        self.projections.hover = None;
        self.projections.invest.hover = None;
        self.retirement.hover = None;
        self.gallery.hover = None;
    }
}
