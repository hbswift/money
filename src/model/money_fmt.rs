//! Display formatting context for amounts, quantities and derived percentages.
//!
//! Every display formatter (`Money::format`, `format_whole`, `format_signed`, `format_compact`,
//! `MoneyText`, `ChangeText`, `StatCard`, `Plot`, `MonthBars`, `AmountField`, etc.) takes a
//! [`MoneyFmt`] handed out by `App::money_fmt` (or `App::money_fmt_for` for another book's
//! symbol). Passing `hidden` through the type system ensures the compiler finds every caller
//! and new screens are masked by default.
//!
//! Code that genuinely needs unmasked text (saving, CSV export files, prefilling a field's
//! stored text, or pure model tests) uses [`Money::format_plain`], [`Money::format_plain_signed`],
//! [`Money::format_unmasked`], or [`MoneyFmt::visible`].

use super::Money;

/// The six-dot mask shown in place of any hidden financial figure: same width, no sign,
/// currency symbol, arrow or gain/loss colour.
pub const MASK: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

/// Carries both the currency symbol and whether amounts are currently hidden for screen sharing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MoneyFmt<'a> {
    symbol: &'a str,
    hidden: bool,
}

impl<'a> MoneyFmt<'a> {
    /// Display formatting for `symbol`, masked when `hidden` is true.
    pub const fn new(symbol: &'a str, hidden: bool) -> MoneyFmt<'a> {
        MoneyFmt { symbol, hidden }
    }

    /// Unmasked display formatting (pure model tests and explicit unmasked callers).
    pub const fn visible(symbol: &'a str) -> MoneyFmt<'a> {
        MoneyFmt { symbol, hidden: false }
    }

    /// Whether financial figures are hidden.
    pub const fn is_hidden(self) -> bool {
        self.hidden
    }

    /// The underlying currency symbol. Prefer formatting methods on `Money` / `MoneyFmt` over
    /// reading this directly in views.
    pub const fn currency_symbol(self) -> &'a str {
        self.symbol
    }

    /// Returns [`MASK`] when hidden, otherwise `words`. For derived percentages and computed
    /// strings formatted outside `Money::format*`.
    pub fn mask_text(self, words: impl Into<String>) -> String {
        if self.hidden { MASK.to_owned() } else { words.into() }
    }

    /// Returns [`MASK`] when hidden, otherwise calls `f`.
    pub fn mask_with(self, f: impl FnOnce() -> String) -> String {
        if self.hidden { MASK.to_owned() } else { f() }
    }

    /// `sign` (`"+"` or `"−"`) followed by `amount.format(self)`, or [`MASK`] with no sign when
    /// hidden.
    pub fn format_prefixed(self, sign: &str, amount: Money) -> String {
        if self.hidden {
            MASK.to_owned()
        } else {
            format!("{sign}{}", amount.format(self))
        }
    }

    /// The same hidden state with an empty symbol (for grids whose currency sits in a caption).
    pub const fn without_symbol(self) -> MoneyFmt<'static> {
        MoneyFmt { symbol: "", hidden: self.hidden }
    }

    /// Converts to an owned form for widget builders and cached state.
    pub fn to_owned(self) -> MoneyFmtOwned {
        MoneyFmtOwned { symbol: self.symbol.to_owned(), hidden: self.hidden }
    }
}

/// Owned counterpart to [`MoneyFmt`] for widget builders (`MoneyText`, `Plot`, `MonthBars`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MoneyFmtOwned {
    symbol: String,
    hidden: bool,
}

impl MoneyFmtOwned {
    pub fn as_fmt(&self) -> MoneyFmt<'_> {
        MoneyFmt { symbol: &self.symbol, hidden: self.hidden }
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn currency_symbol(&self) -> &str {
        &self.symbol
    }
}
