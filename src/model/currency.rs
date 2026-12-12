//! The currencies a book can be in: a fixed list of thirty, each a code and its everyday
//! symbol, chosen from a list in Settings (and, for a file that doesn't say, where Refresh
//! prices would otherwise ask). The owner's list, December 2026.
//!
//! The code (`USD`) is the currency: it is what fetched prices are asked for and compared in,
//! and what decides whether two books' net worths can be added up. The symbol (`$`) is only
//! what is written before an amount, and several currencies share one: `$` is eight of these,
//! `¥` is the yen and the yuan, `kr` three crowns. Two books are in the same currency only
//! when their codes are the same.
//!
//! A book stores both (`Settings::currency_code`, `Settings::currency_symbol`), always set
//! together ([`Data::set_currency`]). A new book is US dollars.

use super::Data;

/// One currency of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Currency {
    /// The ISO 4217 code: `USD`.
    pub code: &'static str,
    /// What is written before an amount: `$`.
    pub symbol: &'static str,
}

const fn c(code: &'static str, symbol: &'static str) -> Currency {
    Currency { code, symbol }
}

/// Every currency a book can be in, by code.
pub const CURRENCIES: [Currency; 30] = [
    c("AUD", "$"),
    c("BRL", "R$"),
    c("CAD", "$"),
    c("CHF", "CHF"),
    c("CLP", "$"),
    c("CNY", "\u{a5}"),
    c("COP", "$"),
    c("CZK", "K\u{10d}"),
    c("DKK", "kr"),
    c("EUR", "\u{20ac}"),
    c("GBP", "\u{a3}"),
    c("HKD", "$"),
    c("HUF", "Ft"),
    c("IDR", "Rp"),
    c("ILS", "\u{20aa}"),
    c("INR", "\u{20b9}"),
    c("JPY", "\u{a5}"),
    c("KRW", "\u{20a9}"),
    c("MXN", "$"),
    c("NOK", "kr"),
    c("NZD", "$"),
    c("PHP", "\u{20b1}"),
    c("PLN", "z\u{142}"),
    c("SEK", "kr"),
    c("SGD", "$"),
    c("THB", "\u{e3f}"),
    c("TRY", "\u{20ba}"),
    c("TWD", "NT$"),
    c("USD", "$"),
    c("ZAR", "R"),
];

/// What a new book is in.
pub const DEFAULT: Currency = c("USD", "$");

impl Currency {
    /// The row in the list, and what the closed list shows: `USD $`.
    pub fn label(&self) -> String {
        format!("{} {}", self.code, self.symbol)
    }

    /// The currency with this code (as stored: outer space and case don't matter).
    pub fn by_code(code: &str) -> Option<&'static Currency> {
        let code = code.trim();
        CURRENCIES.iter().find(|x| x.code.eq_ignore_ascii_case(code))
    }

    /// The currency a symbol stands for, when only one of the list uses it (`€`); a bare `$`
    /// is taken as the US dollar, what a new book is in. `¥` and `kr` say nothing. Only what
    /// the list starts on when a file doesn't say its currency: never acted on unseen.
    pub fn for_symbol(symbol: &str) -> Option<&'static Currency> {
        let symbol = symbol.trim();
        if symbol == DEFAULT.symbol {
            return Currency::by_code(DEFAULT.code);
        }
        let mut with = CURRENCIES.iter().filter(|x| x.symbol == symbol);
        match (with.next(), with.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }
}

impl Data {
    /// The book's currency: the one of the list its stored code names. `None` for a file that
    /// doesn't say (or names one that isn't in the list): Refresh prices asks before sending.
    pub fn currency(&self) -> Option<&'static Currency> {
        Currency::by_code(&self.settings.currency_code)
    }

    /// Puts the book in `currency`: its code and its symbol, together.
    pub fn set_currency(&mut self, currency: &Currency) {
        self.settings.currency_code = currency.code.to_owned();
        self.settings.currency_symbol = currency.symbol.to_owned();
    }
}

#[cfg(test)]
#[path = "currency_tests.rs"]
mod tests;
